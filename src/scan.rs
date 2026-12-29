//! Local-only source discovery. Drafts contain paths and line numbers, never code.
use crate::{
    import::{Draft, Entry, Link},
    storage::File,
};
use ignore::WalkBuilder;
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    io::Read,
    os::windows::fs::MetadataExt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

fn excluded(name: &str) -> bool {
    let s = name.to_ascii_lowercase();
    s.starts_with('.')
        || matches!(
            s.as_str(),
            "node_modules"
                | "target"
                | "build"
                | "dist"
                | "bin"
                | "obj"
                | "out"
                | "release"
                | "debug"
                | "coverage"
                | "vendor"
                | "cache"
                | "__pycache__"
                | "venv"
                | "env"
                | "generated"
                | "secrets"
                | "keys"
                | "bower_components"
                | "third_party"
                | "cmakefiles"
                | "pods"
        )
        || s.starts_with("cmake-build-")
        || s.ends_with(".min.js")
        || [
            "secret",
            "credential",
            "private_key",
            "private-key",
            "password",
            "apikey",
            "api_key",
            "api-key",
            "access_token",
            "access-token",
            "accesskey",
            "privatekey",
            "passwd",
            "keystore",
            "id_rsa",
            "id_ed25519",
            "token.",
            "key.",
            "config.local",
            "auth_token",
            "service-account",
            "service_account",
            "env.local",
        ]
        .iter()
        .any(|k| s.contains(k))
}
fn source(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "rs" | "js"
            | "jsx"
            | "ts"
            | "tsx"
            | "mjs"
            | "cjs"
            | "vue"
            | "svelte"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "cs"
            | "c"
            | "cpp"
            | "h"
            | "hpp"
            | "swift"
            | "rb"
            | "php"
            | "dart"
            | "scala"
    )
}
fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}
fn safe_entry(p: &Path) -> bool {
    p.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| !excluded(s) && !s.chars().any(char::is_control))
        && fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 0x400 == 0)
}
fn references() -> Regex {
    Regex::new(
        r#"(?x)
 ^\s*(?:
 (?:pub(?:\(crate\))?\s+)?(?:use|mod)\s+([\w:]+)
 |(?:from|import|using)\s+([\w.]+)
 |(?:\#\s*include|import|require)\s*[<"']([^"'>]+)
 |"([\w./-]+)"
 )
 |(?:\bfrom\s*|\b(?:require|import)\s*\(\s*)["']([^"']+)["']
 "#,
    )
    .unwrap()
}
fn aliases(path: &str) -> Vec<String> {
    let stem = path.rsplit_once('.').map_or(path, |p| p.0);
    let mut names = vec![path.to_string(), stem.to_string()];
    if let Some((folder, file)) = stem.rsplit_once('/') {
        if matches!(file, "index" | "mod" | "__init__") {
            names.push(folder.to_string())
        }
    }
    names
}
fn normalize(base: &str, target: &str) -> Option<String> {
    let mut parts = base
        .split('/')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>();
    for item in target.split('/') {
        match item {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(item),
        }
    }
    Some(parts.join("/"))
}
type Index = HashMap<String, BTreeSet<usize>>;
fn resolve(index: &Index, path: &str, spec: &str) -> (BTreeSet<usize>, bool) {
    let folder = path.rsplit_once('/').map_or("", |p| p.0);
    let mut name = spec.trim_end_matches(':').replace("::", "/");
    if path.ends_with(".py") || path.ends_with(".java") || path.ends_with(".cs") {
        let dots = spec.chars().take_while(|&c| c == '.').count();
        name = format!(
            "{}{}",
            if dots > 0 {
                format!("./{}", "../".repeat(dots - 1))
            } else {
                String::new()
            },
            spec[dots..].replace('.', "/")
        );
    }
    name = name.replace("super/", "../").replace("self/", "./");
    let absolute = name.starts_with("crate/");
    name = name
        .trim_start_matches("crate/")
        .trim_start_matches("@/")
        .to_string();
    let local = name.starts_with('.');
    let mut roots = vec![];
    if !absolute {
        if let Some(s) = normalize(folder, &name) {
            roots.push(s)
        }
    }
    if !local {
        roots.push(name.clone());
        roots.push(format!("src/{name}"));
    }
    for candidate in &roots {
        if let Some(ids) = index.get(candidate) {
            return (ids.clone(), ids.len() != 1);
        }
    }
    if !local {
        let mut prefix = name.as_str();
        while let Some((parent, _)) = prefix.rsplit_once('/') {
            for k in [
                parent.to_string(),
                format!("src/{parent}"),
                format!("{folder}/{parent}"),
            ] {
                if let Some(ids) = index.get(&k) {
                    return (ids.clone(), ids.len() != 1);
                }
            }
            prefix = parent
        }
    }
    let tail = name.rsplit('/').next().unwrap_or("");
    (
        index.get(&format!("?{tail}")).cloned().unwrap_or_default(),
        true,
    )
}

pub fn scan(root: &Path, map: &Path, cancel: &AtomicBool) -> Result<Draft, String> {
    if !root.is_dir() || !safe_entry(root) {
        return Err("请选择普通源码目录，避开隐藏目录、构建产物和链接。".into());
    }
    let root = std::path::absolute(root).map_err(|e| e.to_string())?;
    let mut file = File::default();
    file.path = map.into();
    let mut walker = WalkBuilder::new(&root);
    walker
        .require_git(false)
        .follow_links(false)
        .max_depth(Some(32))
        .filter_entry(|e| e.depth() == 0 || safe_entry(e.path()))
        .sort_by_file_path(|a, b| a.cmp(b));
    let pattern = references();
    let sensitive=Regex::new(r#"(?i)(BEGIN [A-Z ]*PRIVATE KEY|(?:api[_-]?key|access[_-]?token|secret|password|private[_-]?key)["']?\s*[:=]\s*["'][^"']+|(?:sk-|ghp_|AKIA)[\w-]{16,})"#).unwrap();
    let mut grouped = BTreeMap::new();
    let mut draft = Draft::default();
    let mut index = Index::new();
    let mut refs = vec![];
    let mut bytes = 0usize;
    let mut count = 0;
    for item in walker.build() {
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消扫描".into());
        }
        let Ok(item) = item else {
            draft.skipped += 1;
            continue;
        };
        if item.error().is_some() {
            return Err(
                "无法解析目录的忽略规则，已停止扫描。请检查 .gitignore 或 .ignore。".into(),
            );
        }
        let p = item.path();
        if !item.file_type().is_some_and(|t| t.is_file()) || !source(p) {
            continue;
        }
        let mut data = String::new();
        if fs::File::open(p)
            .and_then(|f| f.take(1048577).read_to_string(&mut data))
            .is_err()
            || data.len() > 1048576
            || data.contains('\0')
            || sensitive.is_match(&data)
        {
            draft.skipped += 1;
            continue;
        }
        bytes += data.len();
        count += 1;
        if count > 3000 || bytes > 64 * 1024 * 1024 {
            return Err("扫描超过 3000 个源码文件或 64 MiB，请缩小目录。".into());
        }
        let rel = slash(p.strip_prefix(&root).map_err(|_| "路径超出范围")?);
        let dir = p.parent().unwrap();
        let folder = dir.file_name().unwrap_or_default().to_string_lossy();
        let individual = dir == root || matches!(folder.as_ref(), "src" | "lib" | "app");
        let key = if individual { p } else { dir };
        let key = format!(
            "source:{}",
            file.attachment(key).replace('\\', "/").to_lowercase()
        );
        let id = *grouped.entry(key.clone()).or_insert_with(|| {
            let title = if individual {
                p.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else {
                folder.into_owned()
            };
            draft.entries.push(Entry {
                key,
                title,
                files: vec![],
                tasks: vec![],
            });
            draft.entries.len()
        });
        draft.entries[id - 1].files.push(file.attachment(p));
        for alias in aliases(&rel) {
            index
                .entry(format!("?{}", alias.rsplit('/').next().unwrap()))
                .or_default()
                .insert(id);
            index.entry(alias).or_default().insert(id);
        }
        if !individual {
            index
                .entry(slash(dir.strip_prefix(&root).unwrap()))
                .or_default()
                .insert(id);
        }
        for (line, s) in data.lines().enumerate() {
            let trimmed = s.trim_start();
            if trimmed.starts_with("//")
                || trimmed.starts_with("/*")
                || trimmed.starts_with('*')
                || (trimmed.starts_with('#') && !trimmed.starts_with("#include"))
            {
                continue;
            }
            for m in pattern.captures_iter(s) {
                // In JS, "import name from ..." declares a local binding. Only the quoted specifier is evidence.
                if m.get(2).is_some()
                    && !matches!(
                        p.extension().and_then(|s| s.to_str()),
                        Some("py" | "java" | "cs" | "kt" | "swift" | "scala")
                    )
                {
                    continue;
                }
                let spec = m.iter().skip(1).flatten().next().unwrap().as_str();
                if spec.len() <= 512
                    && (!s.trim_start().starts_with('"')
                        || p.extension().is_some_and(|x| x == "go"))
                {
                    refs.push((id, rel.clone(), line + 1, spec.to_string()));
                    if refs.len() > 50000 {
                        return Err("引用过多，请缩小扫描目录".into());
                    }
                }
            }
        }
    }
    if draft.entries.is_empty() {
        return Err("范围内没有可导入的源码文件。请检查目录和忽略规则。".into());
    }
    let mut links = BTreeMap::new();
    for (to, path, line, spec) in refs {
        let (targets, uncertain) = resolve(&index, &path, &spec);
        for from in targets {
            if from == to {
                continue;
            }
            let existing = links.entry((from, to)).or_insert_with(|| Link {
                from,
                to,
                source: format!("{path}:{line}"),
                uncertain,
            });
            if existing.uncertain && !uncertain {
                existing.source = format!("{path}:{line}");
                existing.uncertain = false
            }
            if links.len() > 5000 {
                return Err("依赖候选过多，请缩小目录".into());
            }
        }
    }
    draft.links = links.into_values().collect();
    draft.scope = slash(&root);
    Ok(draft)
}
