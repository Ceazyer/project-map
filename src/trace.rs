//! Local, read-only Git queries. No shell, checkout, staging or worktree refresh.
use crate::{
    model::{Id, Node},
    storage::File,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fmt::Write,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    pub head: String,
    pub files: Vec<(String, String)>,
}
fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git.exe")
        .creation_flags(0x08000000)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .arg("-C")
        .arg(dir)
        .args([
            "--no-pager",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "color.ui=false",
            "-c",
            "core.quotePath=false",
            "-c",
            "log.showSignature=false",
        ])
        .args(args)
        .output()
        .map_err(|_| "无法启动 Git，请检查安装和 PATH")?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"))
}
fn root(file: &File) -> Result<PathBuf, String> {
    let base = file.path.parent().ok_or("请先保存地图")?;
    let dir = git(base, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(dir.trim_end()))
}
fn fingerprint(path: &Path) -> String {
    if !path.is_file() && !path.is_dir() {
        return "缺失或不可读".into();
    }
    if path.is_dir() {
        return "目录".into();
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return "缺失或不可读".into();
    };
    let mut block = [0u8; 32768];
    // Stable content checksum for detecting edits, not a security token.
    let mut h = 0xcbf29ce484222325u64;
    loop {
        match f.read(&mut block) {
            Ok(0) => break,
            Ok(n) => {
                for &b in &block[..n] {
                    h = (h ^ b as u64).wrapping_mul(0x100000001b3)
                }
            }
            Err(_) => return "读取失败".into(),
        }
    }
    format!("{h:016x}")
}
fn fingerprints(file: &File, n: &Node) -> Vec<(String, String)> {
    n.files
        .iter()
        .map(|s| (s.clone(), fingerprint(&file.resolve(s))))
        .collect()
}
pub fn baseline(file: &File, n: &Node) -> Baseline {
    let head = file
        .path
        .parent()
        .and_then(|dir| git(dir, &["rev-parse", "--verify", "HEAD"]).ok())
        .unwrap_or_default()
        .trim()
        .into();
    Baseline {
        head,
        files: fingerprints(file, n),
    }
}
pub fn stale(file: &File, n: &Node) -> bool {
    n.baseline.as_ref().is_some_and(|b| {
        b.files != fingerprints(file, n)
            || b.files
                .iter()
                .any(|(_, s)| s == "缺失或不可读" || s == "读取失败")
    })
}
pub fn correction(file: &File, value: &str) -> Result<Vec<String>, String> {
    if value.trim().is_empty() {
        return Ok(vec![]);
    }
    let dir = root(file)?;
    let mut rules = vec![];
    for line in value.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let Some(sign @ ('+' | '-')) = line.chars().next() else {
            return Err("请在提交编号前填写 + 或 -".into());
        };
        let hash = line[1..].trim();
        if !(4..=64).contains(&hash.len()) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("请输入有效的 Git 提交编号".into());
        }
        let sha = git(
            &dir,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{hash}^{{commit}}"),
            ],
        )?;
        let rule = format!("{sign}{}", sha.trim());
        if rules.iter().any(|s: &String| s[1..] == rule[1..]) {
            return Err("每个提交只能指定一次".into());
        }
        rules.push(rule);
    }
    Ok(rules)
}
fn mentions(text: &str, id: Id) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(2).enumerate().any(|(i, prefix)| {
        if !prefix.eq_ignore_ascii_case(b"M-") || i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            return false;
        }
        let digits = &text[i + 2..];
        let len = digits.bytes().take_while(u8::is_ascii_digit).count();
        !digits
            .as_bytes()
            .get(len)
            .is_some_and(u8::is_ascii_alphabetic)
            && digits[..len].parse() == Ok(id)
    })
}
#[test]
fn exact_module_tokens() {
    assert!(mentions("修复 M-016-M-004", 16));
    assert!(mentions("关联：m-16。", 16));
    for text in ["M-0160", "AM-016", "M-016a", "M-1"] {
        assert!(!mentions(text, 16))
    }
}
fn association(dir: &Path, n: &Node) -> Result<String, String> {
    let mut out = format!("M-{:03} · 提交关联\n", n.id);
    let mut seen = std::collections::HashSet::new();
    let grep = format!("M-0*{}([^0-9]|$)", n.id);
    let log = git(
        dir,
        &[
            "log",
            "-z",
            "-i",
            "-E",
            "--grep",
            &grep,
            "--format=%H%x00%as%x00%B",
            "-n",
            "200",
            "HEAD",
        ],
    )?;
    let mut fields = log.split('\0');
    while let (Some(sha), Some(date), Some(body)) = (fields.next(), fields.next(), fields.next()) {
        if !mentions(body, n.id) || n.corrections.contains(&format!("-{sha}")) {
            continue;
        }
        seen.insert(sha);
        let _ = writeln!(out, "{date}  {sha}  {}", body.lines().next().unwrap_or(""));
    }
    for rule in &n.corrections {
        if let Some(hash) = rule
            .strip_prefix('+')
            .filter(|s| matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit()))
        {
            if seen.insert(hash) {
                let subject = git(dir, &["log", "-1", "--format=%as  %s", hash, "--"])
                    .unwrap_or_else(|_| "本地提交不可用".into());
                let _ = writeln!(out, "手动  {hash}  {}", subject.trim());
            }
        }
    }
    if seen.is_empty() {
        out.push_str("没有匹配的提交\n")
    }
    Ok(out)
}
fn renames(text: &str) -> HashMap<String, String> {
    let mut paths = HashMap::new();
    let mut it = text.split('\0');
    while let Some(status) = it.next() {
        let status = status.trim_start();
        if status.starts_with('R') {
            if let (Some(from), Some(to)) = (it.next(), it.next()) {
                paths
                    .entry(from.to_string())
                    .or_insert_with(|| to.to_string());
            }
        }
    }
    paths
}
fn relative(dir: &Path, p: &Path) -> Option<String> {
    let mut parent = p;
    while !parent.exists() {
        parent = parent.parent()?
    }
    let full = parent
        .canonicalize()
        .ok()?
        .join(p.strip_prefix(parent).ok()?);
    let rel = full.strip_prefix(dir.canonicalize().ok()?).ok()?;
    Some(
        rel.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string(),
    )
}
fn section(out: &mut String, title: &str, result: Result<String, String>) {
    let text = result.unwrap_or_else(|e| format!("读取失败 · {e}"));
    if !text.trim().is_empty() {
        let _ = writeln!(
            out,
            "\n{title}\n{}",
            text.chars()
                .take(24000)
                .collect::<String>()
                .replace('\0', " ")
        );
        if text.chars().count() > 24000 {
            out.push_str("…内容已截断\n")
        }
    }
}
pub fn inspect(file: &File, n: &Node) -> Result<String, String> {
    let dir = root(file)?;
    let head = git(&dir, &["rev-parse", "--verify", "HEAD"]).ok();
    let mut out = if head.is_some() {
        association(&dir, n)?
    } else {
        "仓库尚无提交\n".into()
    };
    if let Some(b) = &n.baseline {
        let _ = writeln!(
            out,
            "\n验收基线  {}\n{}",
            if b.head.is_empty() {
                "本地文件"
            } else {
                &b.head
            },
            if stale(file, n) {
                "文件变化 · 请重新验证，原回执保留"
            } else {
                "关联文件与验收时一致"
            }
        );
    }
    if n.files.is_empty() {
        out.push_str("\n尚未关联文件，请在详情中添加代码文件。\n")
    }
    let mut moved = None;
    for s in &n.files {
        let p = file.resolve(s);
        let _ = writeln!(out, "\n────────  {s}");
        let Some(mut path) = relative(&dir, &p) else {
            out.push_str("不在地图所在仓库中\n");
            continue;
        };
        if path.is_empty() || p.is_dir() {
            out.push_str("目录引用，请关联具体文件查看差异。\n");
            continue;
        }
        if !p.exists() {
            let changes = moved.get_or_insert_with(|| {
                let mut map = renames(
                    &git(
                        &dir,
                        &[
                            "log",
                            "--first-parent",
                            "-M",
                            "--diff-filter=R",
                            "--name-status",
                            "-z",
                            "--format=",
                            "HEAD",
                        ],
                    )
                    .unwrap_or_default(),
                );
                map.extend(renames(
                    &git(
                        &dir,
                        &[
                            "diff",
                            "--cached",
                            "--no-ext-diff",
                            "--no-textconv",
                            "-M",
                            "--diff-filter=R",
                            "--name-status",
                            "-z",
                        ],
                    )
                    .unwrap_or_default(),
                ));
                map
            });
            let mut visited = std::collections::HashSet::new();
            while let Some(next) = changes.get(&path) {
                if !visited.insert(path.clone()) {
                    break;
                }
                let _ = writeln!(out, "重命名  {path} → {next}");
                path = next.clone();
                if dir.join(&path).exists() {
                    break;
                }
            }
        }
        let state = git(
            &dir,
            &[
                "status",
                "--porcelain=v1",
                "--untracked-files=all",
                "--ignored=matching",
                "--ignore-submodules=all",
                "--",
                &path,
            ],
        )?;
        let _ = writeln!(
            out,
            "状态  {}",
            if !state.is_empty() {
                state.trim_end()
            } else if dir.join(&path).exists() {
                "工作区干净"
            } else {
                "文件已删除或缺失"
            }
        );
        for (name, cached) in [("已暂存差异", true), ("未暂存差异", false)] {
            let mut args = vec![
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--ignore-submodules=all",
            ];
            if cached {
                args.push("--cached")
            }
            args.extend(["--", &path]);
            section(&mut out, name, git(&dir, &args));
        }
        if head.is_some() {
            section(
                &mut out,
                "文件历史 · 最近 40 次",
                git(
                    &dir,
                    &[
                        "log",
                        "--follow",
                        "-M",
                        "--format=%as  %h  %s",
                        "-n",
                        "40",
                        "--",
                        &path,
                    ],
                ),
            );
            section(
                &mut out,
                "最近一次提交差异",
                git(
                    &dir,
                    &[
                        "log",
                        "-1",
                        "--no-ext-diff",
                        "--no-textconv",
                        "--format=%h %s",
                        "-p",
                        "--",
                        &path,
                    ],
                ),
            );
        }
        if out.len() > 300000 {
            out.push_str("…更多内容已省略");
            break;
        }
    }
    Ok(out)
}
