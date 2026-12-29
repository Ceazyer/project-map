use crate::model::{Graph, Id, Node};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    fmt::Write,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub at: u64,
    pub map: Graph,
}
impl Graph {
    pub fn snapshot(&mut self, name: String) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || self.snapshots.iter().any(|f| f.name == name) {
            return Err("请输入未使用的快照名称".into());
        }
        // Frames never contain earlier frames.
        let mut frames = std::mem::take(&mut self.snapshots);
        let map = self.clone();
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        frames.push(Snapshot {
            name: name.into(),
            at,
            map,
        });
        self.snapshots = frames;
        Ok(())
    }
}

pub fn compare(old: &Graph, new: &Graph) -> String {
    let mut out = String::new();
    let index = |g: &Graph| g.nodes.iter().map(|n| n.id).collect::<BTreeSet<_>>();
    let before = index(old);
    let after = index(new);
    let left: HashMap<_, _> = old.nodes.iter().map(|n| (n.id, n)).collect();
    let right: HashMap<_, _> = new.nodes.iter().map(|n| (n.id, n)).collect();
    for id in before.union(&after) {
        let tag = format!("M-{id:03}");
        match (left.get(id), right.get(id)) {
            (None, Some(n)) => {
                let _ = writeln!(out, "＋ 模块 {tag} {} · {}", n.title, n.status.label());
                tasks(&mut out, &tag, None, Some(n));
            }
            (Some(n), None) => {
                let _ = writeln!(out, "－ 模块 {tag} {} · {}", n.title, n.status.label());
                tasks(&mut out, &tag, Some(n), None);
            }
            (Some(a), Some(b)) => {
                if a.title != b.title {
                    let _ = writeln!(out, "{tag} 名称  {} → {}", a.title, b.title);
                }
                if a.status != b.status {
                    let _ = writeln!(
                        out,
                        "{tag} 状态  {} → {}",
                        a.status.label(),
                        b.status.label()
                    );
                }
                if a.archived != b.archived {
                    let _ = writeln!(out, "{tag} {}", if b.archived { "归档" } else { "恢复" });
                }
                for (changed, label) in [
                    (a.description != b.description, "需求"),
                    (a.files != b.files, "资源"),
                    (a.group != b.group, "分组"),
                    (a.category() != b.category(), "类型"),
                    (a.date != b.date, "排期"),
                    (a.report != b.report, "回执"),
                    (a.baseline != b.baseline, "基线"),
                    (a.corrections != b.corrections, "提交关联"),
                    ((a.x, a.y) != (b.x, b.y), "位置"),
                ] {
                    if changed {
                        let _ = writeln!(out, "{tag} {label}变更");
                    }
                }
                tasks(&mut out, &tag, Some(a), Some(b));
            }
            _ => unreachable!(),
        }
    }
    let a: BTreeSet<_> = old.links.iter().collect();
    let b: BTreeSet<_> = new.links.iter().collect();
    for (sign, edges) in [("＋", b.difference(&a)), ("－", a.difference(&b))] {
        for (x, y) in edges {
            let _ = writeln!(out, "{sign} 连线 M-{x:03} → M-{y:03}");
        }
    }
    if out.is_empty() {
        "模块、待办、状态与连线均无变化".into()
    } else {
        out
    }
}
fn tasks(out: &mut String, tag: &str, a: Option<&Node>, b: Option<&Node>) {
    // Repeated task descriptions are separate checklist items.
    let mut counts = std::collections::BTreeMap::new();
    for (i, n) in [a, b].into_iter().enumerate() {
        if let Some(n) = n {
            for t in &n.tasks {
                counts.entry(t.text.as_str()).or_insert([[0usize; 2]; 2])[i][t.done as usize] += 1;
            }
        }
    }
    for (text, [a, b]) in counts {
        let done = (b[1].saturating_sub(a[1])).min(a[0].saturating_sub(b[0]));
        let reopen = (a[1].saturating_sub(b[1])).min(b[0].saturating_sub(a[0]));
        for (n, action) in [
            (done, "完成"),
            (reopen, "重新打开"),
            ((b[0] + b[1]).saturating_sub(a[0] + a[1]), "＋"),
            ((a[0] + a[1]).saturating_sub(b[0] + b[1]), "－"),
        ] {
            for _ in 0..n {
                let _ = writeln!(out, "{tag} {action} 待办  {text}");
            }
        }
    }
}

pub fn downstream(g: &Graph, root: Id) -> HashMap<Id, Id> {
    let visible: HashSet<_> = g.visible().map(|n| n.id).collect();
    let mut adj: HashMap<Id, Vec<Id>> = HashMap::new();
    for &(a, b) in &g.links {
        if visible.contains(&b) {
            adj.entry(a).or_default().push(b)
        }
    }
    let mut parent = HashMap::new();
    let mut queue = VecDeque::from([root]);
    while let Some(a) = queue.pop_front() {
        for &b in adj.get(&a).into_iter().flatten() {
            if let std::collections::hash_map::Entry::Vacant(e) = parent.entry(b) {
                e.insert(a);
                queue.push_back(b);
            }
        }
    }
    parent
}
pub fn paths(g: &Graph, root: Id) -> String {
    let prev = downstream(g, root);
    let mut out = format!("M-{root:03} · 影响 {} 个下游模块\n\n", prev.len());
    for n in g.visible().filter(|n| prev.contains_key(&n.id)) {
        let mut path = vec![n.id];
        while let Some(&p) = prev.get(path.last().unwrap()) {
            path.push(p)
        }
        let chain = path
            .iter()
            .rev()
            .map(|i| format!("M-{i:03}"))
            .collect::<Vec<_>>()
            .join(" → ");
        let _ = writeln!(out, "{chain}  ·  {}", n.title);
        if out.len() > 250_000 {
            out.push_str("…更多路径见地图高亮");
            break;
        }
    }
    out
}
