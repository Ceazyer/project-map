use crate::model::Graph;
use std::os::windows::fs::OpenOptionsExt;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn home() -> PathBuf {
    std::env::var_os("PROJECT_MAP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("ProjectMap")
        })
}
pub(crate) fn write_lock(path: &Path) -> std::io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(0x04000000) // FILE_FLAG_DELETE_ON_CLOSE
        .open(path.with_added_extension("lock"))
}
pub(crate) fn atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(
        ".{}.{}.{nonce}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let write = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    let result = write.and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
#[derive(Default)]
pub struct File {
    pub path: PathBuf,
    saved: Option<Vec<u8>>,
    stamp: Option<(std::time::SystemTime, u64)>,
}

fn stamp(path: &Path) -> Option<(std::time::SystemTime, u64)> {
    let info = fs::metadata(path).ok()?;
    Some((info.modified().ok()?, info.len()))
}

fn decode(data: &[u8]) -> Result<Graph, String> {
    let graph: Graph = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    graph.validate()?;
    Ok(graph)
}

fn reference(map: &Path, target: &Path) -> String {
    let relative = map.parent().and_then(|base| target.strip_prefix(base).ok());
    match relative {
        Some(p) if p.as_os_str().is_empty() => ".".into(),
        Some(p) => p.to_string_lossy().replace('\\', "/"),
        None => target.to_string_lossy().into_owned(),
    }
}
impl File {
    pub fn is_current(&self, path: &Path) -> bool {
        if self.path.as_os_str().is_empty() {
            return false;
        }
        path == self.path
            || self.path.as_os_str().eq_ignore_ascii_case(path.as_os_str())
            || matches!((self.path.canonicalize(),path.canonicalize()),(Ok(a),Ok(b)) if a==b)
    }
    // Optimistic concurrency token. The final write also compares every byte.
    pub fn revision(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut state = DefaultHasher::new();
        self.path.hash(&mut state);
        self.saved.hash(&mut state);
        format!("{:016x}", state.finish())
    }
    pub fn load(path: PathBuf) -> Result<(Self, Graph), String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let stamp = stamp(&path);
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        let graph = decode(&data)?;
        Ok((
            Self {
                path,
                saved: Some(data),
                stamp,
            },
            graph,
        ))
    }
    pub fn create(path: PathBuf, g: &Graph) -> Result<Self, String> {
        let mut file = Self {
            path,
            ..Self::default()
        };
        file.write(g)?;
        Ok(file)
    }
    pub fn resolve(&self, path: &str) -> PathBuf {
        self.path.parent().unwrap_or(Path::new("")).join(path)
    }
    pub fn attachment(&self, path: &Path) -> String {
        reference(&self.path, path)
    }
    pub fn rebase(&self, next: &Path, graph: &mut Graph) {
        if next.parent() == self.path.parent() {
            return;
        }
        for frame in &mut graph.snapshots {
            self.rebase(next, &mut frame.map);
        }
        for n in &mut graph.nodes {
            if let Some(origin) = &mut n.imported {
                for file in &mut origin.files {
                    *file = reference(next, &self.resolve(file));
                }
                for key in &mut origin.keys {
                    if let Some(path) = key.strip_prefix("source:") {
                        *key = format!(
                            "source:{}",
                            reference(next, &self.resolve(path))
                                .replace('\\', "/")
                                .to_lowercase()
                        );
                    }
                }
            }
            if let Some(base) = &mut n.baseline {
                for (path, _) in &mut base.files {
                    *path = reference(next, &self.resolve(path));
                }
            }
        }
        for path in graph.nodes.iter_mut().flat_map(|n| &mut n.files) {
            *path = reference(next, &self.resolve(path));
        }
    }
    // A stamp is only a cheap polling hint. Writes still compare the full file.
    pub fn changed(&mut self, force: bool) -> Result<Option<Graph>, String> {
        let current = stamp(&self.path);
        if !force && current.is_some() && current == self.stamp {
            return Ok(None);
        }
        let data = fs::read(&self.path).map_err(|e| e.to_string())?;
        if self.saved.as_ref() == Some(&data) {
            self.stamp = current;
            return Ok(None);
        }
        let g = decode(&data)?;
        self.saved = Some(data);
        self.stamp = current;
        Ok(Some(g))
    }
    pub fn write(&mut self, g: &Graph) -> Result<(), String> {
        g.validate()?;
        let bytes = serde_json::to_vec_pretty(g).map_err(|e| e.to_string())?;
        // Serialize the compare + rename across GUI and MCP processes. Windows
        // removes the lock on handle close, including abnormal process exit.
        let _lock = write_lock(&self.path)
            .map_err(|e| format!("无法取得项目写锁，请重新读取后再试。{e}"))?;
        if let Some(last) = &self.saved {
            if fs::read(&self.path).as_ref().ok() != Some(last) {
                return Err("文件已在外部更改或移动。请另存为新文件，以保留当前修改。".into());
            }
        }
        atomic(&self.path, &bytes).map_err(|e| e.to_string())?;
        self.stamp = stamp(&self.path);
        self.saved = Some(bytes);
        Ok(())
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct RecentProject {
    pub name: String,
    pub path: PathBuf,
    pub last_used: u64,
}

impl RecentProject {
    pub fn available(&self) -> bool {
        self.path.is_file() && fs::File::open(&self.path).is_ok()
    }
}

pub struct RecentProjects(pub PathBuf);

impl RecentProjects {
    pub fn list(&self) -> std::io::Result<Vec<RecentProject>> {
        match fs::read(self.0.join("recent.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut items = Vec::new();
                if let Ok(path) = fs::read_to_string(self.0.join("recent.txt")) {
                    let path = PathBuf::from(path.trim());
                    if !path.as_os_str().is_empty() {
                        items.push(RecentProject {
                            name: path
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned(),
                            path,
                            last_used: 0,
                        });
                    }
                }
                Ok(items)
            }
            Err(e) => Err(e),
        }
    }

    fn update(&self, edit: impl FnOnce(&mut Vec<RecentProject>)) -> std::io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let path = self.0.join("recent.json");
        let _lock = write_lock(&path)?;
        let mut items = self.list()?;
        edit(&mut items);
        atomic(&path, &serde_json::to_vec_pretty(&items)?)
    }

    pub fn remember(&self, file: &File, name: &str) -> std::io::Result<()> {
        if file.path.as_os_str().is_empty() {
            return Ok(());
        }
        let path = std::path::absolute(&file.path)?;
        self.update(|items| {
            items.retain(|item| !file.is_current(&item.path));
            items.insert(
                0,
                RecentProject {
                    name: name.into(),
                    path,
                    last_used: std::time::UNIX_EPOCH
                        .elapsed()
                        .unwrap_or_default()
                        .as_secs(),
                },
            );
        })
    }

    pub fn remove(&self, path: &Path) -> std::io::Result<()> {
        self.update(|items| items.retain(|item| item.path != path))
    }

    fn restore(&self) -> Option<(File, Graph)> {
        self.list()
            .ok()?
            .into_iter()
            .find_map(|item| File::load(item.path).ok())
    }
}

pub fn startup() -> Result<(File, Graph), String> {
    if let Some(p) = std::env::args_os().nth(1) {
        return File::load(p.into());
    }
    let dir = home();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if let Some(project) = RecentProjects(dir.clone()).restore() {
        return Ok(project);
    }
    let path = dir.join("示例项目.pmap");
    if path.exists() {
        return File::load(path);
    }
    let g = Graph::sample();
    Ok((File::create(path, &g)?, g))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recent_projects_migrate_deduplicate_and_recover() {
        let dir = std::env::temp_dir().join(format!("recent-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let recent = RecentProjects(dir.clone());
        assert!(recent.list().unwrap().is_empty());
        let g = Graph::sample();
        let a = File::create(dir.join("甲.pmap"), &g).unwrap();
        let b = File::create(dir.join("B.pmap"), &g).unwrap();
        fs::write(dir.join("recent.txt"), a.path.to_str().unwrap()).unwrap();
        assert_eq!(recent.restore().unwrap().1, g);
        recent.remember(&a, &g.name).unwrap();
        recent.remember(&b, &g.name).unwrap();
        let alias = File::load(dir.join("b.pmap")).unwrap().0;
        recent.remember(&alias, "改名").unwrap();
        let items = RecentProjects(dir.clone()).list().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "改名");
        assert!(items[0].last_used > 0 && items[0].available());
        assert_eq!(items[1].path, a.path);
        let locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&b.path)
            .unwrap();
        assert!(!items[0].available());
        drop(locked);
        fs::remove_file(&b.path).unwrap();
        assert!(!items[0].available());
        assert_eq!(recent.restore().unwrap().0.path, a.path);
        recent.remove(&alias.path).unwrap();
        recent.remove(&a.path).unwrap();
        assert!(recent.list().unwrap().is_empty());
        assert!(a.path.exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn moving_project_and_saving_copy() {
        let mut project = Graph::sample();
        let mut file = File {
            path: r"C:\work\map.pmap".into(),
            ..File::default()
        };
        let rel = file.attachment(Path::new(r"C:\work\src\main.rs"));
        assert_eq!(rel, "src/main.rs");
        let absolute = r"D:\资料\图.png";
        project.nodes[1].files = vec![rel, absolute.into()];
        file.path = r"C:\moved\map.pmap".into();
        let paths = &project.nodes[1].files;
        assert_eq!(file.resolve(&paths[0]), Path::new(r"C:\moved\src\main.rs"));
        assert_eq!(file.resolve(&paths[1]), Path::new(absolute));
        project.nodes[1].baseline = Some(crate::trace::Baseline {
            head: String::new(),
            files: vec![("src/main.rs".into(), "test".into())],
        });
        project.snapshot("迁移前".into()).unwrap();
        file.rebase(Path::new(r"D:\backup\copy.pmap"), &mut project);
        for g in [&project, &project.snapshots[0].map] {
            let n = &g.nodes[1];
            assert_eq!(n.baseline.as_ref().unwrap().files[0].0, n.files[0]);
        }
        assert_eq!(
            Path::new(&project.nodes[1].files[0]),
            Path::new(r"C:\moved\src\main.rs")
        );
        assert_eq!(project.nodes[1].files[1], absolute);
    }
    #[test]
    fn roundtrip_and_conflict() {
        let p = std::env::temp_dir().join(format!("地图测试-{}.pmap", std::process::id()));
        let mut g = Graph::sample();
        let mut f = File::create(p.clone(), &g).unwrap();
        assert!(f.is_current(&p));
        assert!(f.is_current(&p.with_extension("PMAP")));
        assert!(!f.is_current(&p.with_extension("copy.pmap")));
        g.name = "另一个项目".into();
        f.write(&g).unwrap();
        assert_eq!(File::load(p.clone()).unwrap().1, g);
        fs::write(&p, "changed").unwrap();
        assert!(f.write(&g).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"changed");
        fs::remove_file(p).unwrap()
    }
}
