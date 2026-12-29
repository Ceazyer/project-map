//! Shared editable preview for local source analysis and model-generated plans.
use crate::model::{Graph, Id, Task};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub keys: Vec<String>,
    pub files: Vec<String>,
    pub upstream: Vec<Id>,
}
pub struct Entry {
    pub key: String,
    pub title: String,
    pub files: Vec<String>,
    pub tasks: Vec<String>,
}
pub struct Link {
    pub from: usize,
    pub to: usize,
    pub source: String,
    pub uncertain: bool,
}
#[derive(Default)]
pub struct Draft {
    pub scope: String,
    pub entries: Vec<Entry>,
    pub links: Vec<Link>,
    pub skipped: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    modules: Vec<Module>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Module {
    title: String,
    tasks: Vec<String>,
    after: Vec<usize>,
}
fn single(s: &str) -> bool {
    !s.trim().is_empty() && !s.chars().any(char::is_control) && s.chars().count() <= 300
}
pub fn idea(text: &str) -> Result<Draft, String> {
    let text = text.trim();
    let json = if let Some(s) = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
    {
        s.trim().strip_suffix("```").ok_or("草稿不完整")?.trim()
    } else {
        text
    };
    let plan: Plan =
        serde_json::from_str(json).map_err(|_| "模型未返回正确的地图 JSON，未写入项目")?;
    let len = plan.modules.len();
    if !(1..=30).contains(&len) {
        return Err("模型应返回 1 至 30 个模块".into());
    }
    let mut draft = Draft {
        scope: "AI 想法草稿 · 请核对顺序与待办".into(),
        ..Default::default()
    };
    let mut names = HashSet::new();
    for (i, m) in plan.modules.into_iter().enumerate() {
        let title = m.title.trim().to_string();
        if !single(&m.title)
            || !names.insert(title.to_lowercase())
            || !(1..=12).contains(&m.tasks.len())
            || m.tasks.iter().any(|t| !single(t))
            || m.after.len() > len
        {
            return Err("模块名称重复、存在多行内容或待办数量不合规".into());
        }
        for from in m.after {
            if from == 0 || from > len {
                return Err("前置模块编号越界".into());
            }
            draft.links.push(Link {
                from,
                to: i + 1,
                source: "AI 建议".into(),
                uncertain: false,
            });
        }
        draft.entries.push(Entry {
            key: format!("idea:{}", title.to_lowercase()),
            title,
            files: vec![],
            tasks: m.tasks,
        });
    }
    Ok(draft)
}

fn reaches(edges: &HashMap<usize, Vec<usize>>, from: usize, to: usize) -> bool {
    let mut seen = HashSet::new();
    let mut stack = vec![from];
    while let Some(node) = stack.pop() {
        if node == to {
            return true;
        }
        if seen.insert(node) {
            if let Some(next) = edges.get(&node) {
                stack.extend(next)
            }
        }
    }
    false
}
#[derive(Default)]
struct Edits {
    titles: BTreeMap<usize, String>,
    files: Vec<(usize, String)>,
    tasks: Vec<(usize, String)>,
    merge: HashMap<usize, usize>,
    edges: BTreeSet<(usize, usize)>,
}
impl Draft {
    fn matches(&self, g: &Graph) -> Vec<Option<Id>> {
        let mut known = HashMap::new();
        for n in &g.nodes {
            if let Some(origin) = &n.imported {
                for key in &origin.keys {
                    known.insert(key.clone(), n.id);
                }
                for file in &origin.files {
                    known.insert(
                        format!("source:{}", file.replace('\\', "/").to_lowercase()),
                        n.id,
                    );
                }
            }
        }
        self.entries
            .iter()
            .map(|e| {
                known.get(&e.key).copied().or_else(|| {
                    e.files.iter().find_map(|f| {
                        known
                            .get(&format!("source:{}", f.replace('\\', "/").to_lowercase()))
                            .copied()
                    })
                })
            })
            .collect()
    }
    pub fn preview(&self, g: &Graph) -> Result<String, String> {
        let matches = self.matches(g);
        let mut out = format!(
            "# {} · {} 个模块 · {} 条候选 · 跳过 {} 项\n",
            self.scope,
            self.entries.len(),
            self.links.len(),
            self.skipped
        );
        out.push_str("# 改名请改竖线右侧。删除模块行同时忽略其文件、待办与连线。合并示例：另起一行写 合并 2 -> 1\n# 连线为前置 -> 下游。可删改或添加连线。问号开头的候选不导入，去掉问号可启用。\n");
        for (i, e) in self.entries.iter().enumerate() {
            let id = i + 1;
            if let Some(n) = matches[i].and_then(|id| g.get(id)) {
                let _ = writeln!(out, "\n# 已匹配 M-{:03} · 保留原进度、人工修改和回执", n.id);
            }
            let _ = writeln!(
                out,
                "模块 {id} | {}",
                matches[i]
                    .and_then(|id| g.get(id))
                    .map_or(&e.title, |n| &n.title)
            );
            for f in &e.files {
                let _ = writeln!(out, "文件 {id} | {f}");
            }
            for t in &e.tasks {
                let _ = writeln!(out, "待办 {id} | {t}");
            }
        }
        let mut edges: HashMap<usize, Vec<usize>> = HashMap::new();
        for &(a, b) in &g.links {
            edges.entry(a as usize).or_default().push(b as usize);
        }
        let vertex = |i: usize| matches[i - 1].map_or(1_000_000_000usize + i, |id| id as usize);
        out.push('\n');
        for e in &self.links {
            let (a, b) = (vertex(e.from), vertex(e.to));
            let cycle = reaches(&edges, b, a);
            let removed = matches[e.to - 1]
                .and_then(|id| g.get(id))
                .and_then(|n| n.imported.as_ref())
                .is_some_and(|o| {
                    o.upstream.contains(&(a as Id)) && !g.links.contains(&(a as Id, b as Id))
                });
            let warning = if cycle {
                "循环"
            } else if removed {
                "此前已断开"
            } else if e.uncertain {
                "不确定"
            } else {
                ""
            };
            if warning.is_empty() {
                edges.entry(a).or_default().push(b);
            }
            let _ = writeln!(
                out,
                "{}连线 {} -> {} | {} {}",
                if warning.is_empty() { "" } else { "?" },
                e.from,
                e.to,
                e.source,
                warning
            );
        }
        if out.encode_utf16().count() + out.lines().count() > 440000 {
            return Err("预览过长，请缩小目录范围".into());
        }
        Ok(out)
    }
    fn parse(&self, text: &str) -> Result<Edits, String> {
        let mut edits = Edits::default();
        for (line, s) in text.lines().enumerate() {
            let s = s.trim();
            if s.is_empty() || s.starts_with(['#', '?', '？']) {
                continue;
            }
            let error = || format!("第 {} 行格式或编号无效", line + 1);
            let (cmd, rest) = s.split_once(char::is_whitespace).ok_or_else(error)?;
            let (args, value) = rest.split_once('|').unwrap_or((rest, ""));
            let value = value.trim();
            let number = |s: &str| {
                s.trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|i| (1..=self.entries.len()).contains(i))
                    .ok_or_else(error)
            };
            match cmd {
                "模块" | "待办" | "文件" => {
                    let i = number(args)?;
                    match cmd {
                        "模块"
                            if single(value) && edits.titles.insert(i, value.into()).is_none() => {}
                        "待办" if single(value) => edits.tasks.push((i, value.into())),
                        "文件" if self.entries[i - 1].files.iter().any(|f| f == value) => {
                            edits.files.push((i, value.into()))
                        }
                        _ => return Err(error()),
                    }
                }
                "合并" | "连线" => {
                    let (from, to) = args
                        .split_once("->")
                        .or_else(|| args.split_once('→'))
                        .ok_or_else(error)?;
                    let (a, b) = (number(from)?, number(to)?);
                    if a == b {
                        return Err(error());
                    }
                    if cmd == "合并" {
                        if edits.merge.insert(a, b).is_some() {
                            return Err(error());
                        }
                    } else {
                        edits.edges.insert((a, b));
                    }
                }
                _ => return Err(error()),
            }
        }
        if edits.titles.is_empty() {
            return Err("至少保留一个模块".into());
        }
        Ok(edits)
    }
    // Build and validate a detached map. The caller alone may persist it after confirmation.
    pub fn prepare(&self, g: &Graph, text: &str) -> Result<Graph, String> {
        let edits = self.parse(text)?;
        let matches = self.matches(g);
        let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &id in edits.titles.keys() {
            let mut target = id;
            let mut seen = HashSet::new();
            while let Some(&next) = edits.merge.get(&target) {
                if !seen.insert(target) || !edits.titles.contains_key(&next) {
                    return Err("合并包含循环或指向被删除的模块".into());
                }
                target = next;
            }
            groups.entry(target).or_default().push(id);
        }
        let mut next = g.clone();
        let mut mapping = HashMap::new();
        let base_x = g.visible().map(|n| n.x).max().unwrap_or(-352) + 352;
        let mut added = 0;
        for (target, ids) in groups {
            let existing: BTreeSet<_> = ids.iter().filter_map(|&i| matches[i - 1]).collect();
            if existing.len() > 1 {
                return Err("无法覆盖合并多个已有模块，请仅合并新增候选".into());
            }
            let title = &edits.titles[&target];
            let id = if let Some(&id) = existing.first() {
                let n = next.get_mut(id).unwrap();
                if let Some(original) = matches[target - 1].and_then(|id| g.get(id)) {
                    if title != &original.title {
                        n.title.clone_from(title)
                    }
                }
                id
            } else {
                let id = next.add(
                    title.clone(),
                    base_x + (added % 4) * 352,
                    (added / 4) * 196,
                    false,
                    None,
                );
                added += 1;
                id
            };
            let n = next.get_mut(id).unwrap();
            let origin = n.imported.get_or_insert_with(Default::default);
            for i in ids {
                mapping.insert(i, id);
                let entry = &self.entries[i - 1];
                let fresh = !origin.keys.contains(&entry.key);
                if fresh {
                    origin.keys.push(entry.key.clone());
                }
                for (_, f) in edits.files.iter().filter(|(no, _)| *no == i) {
                    let same = |s: &String| std::path::Path::new(s) == std::path::Path::new(f);
                    if !origin.files.iter().any(same) {
                        origin.files.push(f.clone());
                        if !n.files.iter().any(same) {
                            n.files.push(f.clone())
                        }
                    }
                }
                if fresh && existing.is_empty() {
                    for (_, t) in edits.tasks.iter().filter(|(no, _)| *no == i) {
                        if !n.tasks.iter().any(|task| task.text == *t) {
                            n.tasks.push(Task {
                                text: t.clone(),
                                done: false,
                            })
                        }
                    }
                }
            }
        }
        let mut linked: HashSet<_> = next.links.iter().copied().collect();
        for (a, b) in edits.edges {
            let (Some(&from), Some(&to)) = (mapping.get(&a), mapping.get(&b)) else {
                continue;
            };
            if from == to {
                continue;
            }
            // Validate the full candidate graph once, before the caller can write it.
            if linked.insert((from, to)) {
                next.links.push((from, to));
            }
            let known = &mut next
                .get_mut(to)
                .unwrap()
                .imported
                .as_mut()
                .unwrap()
                .upstream;
            if !known.contains(&from) {
                known.push(from);
            }
        }
        next.validate()?;
        // Keep all existing positions, arranging only the imported nodes by dependency level.
        if added > 1 {
            let mut batch = Graph::new(String::new());
            batch.nodes = next.nodes.split_off(g.nodes.len());
            let ids: HashSet<_> = batch.nodes.iter().map(|n| n.id).collect();
            batch.links = next
                .links
                .iter()
                .copied()
                .filter(|(a, b)| ids.contains(a) && ids.contains(b))
                .collect();
            if !batch.links.is_empty() {
                batch.layout();
                for n in &mut batch.nodes {
                    n.x += base_x;
                }
            }
            next.nodes.append(&mut batch.nodes);
            next.validate()?;
        }
        Ok(next)
    }
}
