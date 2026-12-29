use project_map::{
    history,
    model::{Graph, Status},
    storage::File,
    trace,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Temp(PathBuf);
impl Temp {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "project-map-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(&self.0)
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_OBJECT_DIRECTORY")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "NUL")
            .args([
                "-c",
                "user.name=Local Test",
                "-c",
                "user.email=local@example.invalid",
                "-c",
                "core.autocrlf=false",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=NUL",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn state(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = vec![];
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files.extend(state(&p))
        } else {
            files.push((p.clone(), fs::read(p).unwrap()))
        }
    }
    files.sort();
    files
}
#[test]
fn git_commit_rename_dirty_revert_and_read_only_history() {
    let repo = Temp::new("git");
    repo.git(&["init", "-q"]);
    let old = "旧 代码.txt";
    let new = "新 代码.txt";
    let p = repo.0.join(old);
    fs::write(&p, "one\ntwo\nthree\n").unwrap();
    repo.git(&["add", "--", old]);
    repo.git(&["commit", "-qm", "首版", "-m", "实现 M-001，验证接口"]);
    let first = repo.git(&["rev-parse", "HEAD"]);
    let mut g = Graph::new("测试".into());
    let id = g.add("接口".into(), 0, 0, false, None);
    let mut f = File::create(repo.0.join("地图.pmap"), &g).unwrap();
    let n = g.get_mut(id).unwrap();
    n.files.push(old.into());
    n.report = "原验收回执".into();
    n.status = Status::Done;
    n.baseline = Some(trace::baseline(&f, n));
    assert_eq!(n.baseline.as_ref().unwrap().head, first);
    assert!(!trace::stale(&f, n));
    repo.git(&["mv", "--", old, new]);
    repo.git(&["commit", "-qm", "M-0010 重命名"]);
    let renamed = repo.git(&["rev-parse", "HEAD"]);
    assert!(trace::stale(&f, n));
    let next = repo.0.join(new);
    fs::write(&next, "one\ntwo\nstaged\n").unwrap();
    repo.git(&["add", "--", new]);
    fs::write(&next, "one\ntwo\nworking\n").unwrap();
    let before = state(&repo.0);
    let info = trace::inspect(&f, n).unwrap();
    assert_eq!(state(&repo.0), before, "Git 查询改动了工作区或 .git");
    assert!(info.contains(&first) && !info.contains(&renamed), "{info}");
    for part in [
        "重命名  旧 代码.txt → 新 代码.txt",
        "MM ",
        "+staged",
        "+working",
        "首版",
        "请重新验证",
    ] {
        assert!(info.contains(part), "缺少 {part}\n{info}")
    }
    n.corrections =
        trace::correction(&f, &format!("-{}\n+{}", &first[..9], &renamed[..9])).unwrap();
    assert!(trace::correction(&f, "+--help").is_err());
    let corrected = trace::inspect(&f, n).unwrap();
    let links = corrected.split("验收基线").next().unwrap();
    assert!(
        links.contains(&renamed) && !links.contains(&first),
        "{links}"
    );
    assert_eq!(state(&repo.0), before);
    repo.git(&["restore", "--staged", "--worktree", "--", new]);
    repo.git(&["revert", "--no-edit", "HEAD"]);
    assert!(!trace::stale(&f, n));
    assert_eq!(n.report, "原验收回执");
    assert!(trace::inspect(&f, n).unwrap().contains("工作区干净"));
    fs::write(&p, "changed").unwrap();
    assert!(trace::stale(&f, n));
    f.write(&g).unwrap();
    assert_eq!(File::load(f.path.clone()).unwrap().1, g);
}
#[test]
fn non_git_edit_snapshots_changes_and_paths() {
    let dir = Temp::new("plain");
    let mut g = Graph::new("非 Git".into());
    for i in 0..5 {
        g.add(format!("节点{i}"), i * 350, 0, false, None);
    }
    g.links = vec![(1, 2), (1, 3), (2, 4), (3, 4), (4, 5)];
    let path = dir.0.join("local.pmap");
    let mut file = File::create(path.clone(), &g).unwrap();
    assert!(trace::inspect(&file, g.get(1).unwrap()).is_err());
    assert_eq!(history::downstream(&g, 1).len(), 4);
    assert!(history::paths(&g, 1).contains("M-001 → M-002 → M-004 → M-005"));
    g.get_mut(1).unwrap().set_checklist("保留\n移除");
    g.snapshot("初始".into()).unwrap();
    g.remove(5);
    let id = g.add("发布".into(), 1800, 0, false, Some(4));
    assert_eq!(id, 6);
    let n = g.get_mut(1).unwrap();
    n.status = Status::Active;
    n.set_checklist("[x] 保留\n新增");
    g.snapshot("调整".into()).unwrap();
    assert!(g.snapshot("调整".into()).is_err());
    file.write(&g).unwrap();
    let reopened = File::load(path).unwrap().1;
    assert_eq!(reopened, g);
    assert!(g.snapshots.iter().all(|s| s.map.snapshots.is_empty()));
    let diff = history::compare(&g.snapshots[0].map, &g.snapshots[1].map);
    for key in [
        "－ 模块 M-005",
        "＋ 模块 M-006",
        "完成 待办",
        "－ 待办",
        "＋ 待办",
        "未开始 → 进行中",
        "－ 连线",
        "＋ 连线",
    ] {
        assert!(diff.contains(key), "{key} {diff}")
    }
}
