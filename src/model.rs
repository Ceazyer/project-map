use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write;

pub type Id = u32;
pub const WIDTH: i32 = 268;
pub const HEIGHT: i32 = 146;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Planned,
    Active,
    Done,
    Blocked,
}
impl Status {
    pub const ALL: [Self; 4] = [Self::Planned, Self::Active, Self::Done, Self::Blocked];
    pub fn label(self) -> &'static str {
        ["未开始", "进行中", "已完成", "已阻塞"][self as usize]
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Task {
    pub text: String,
    pub done: bool,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Node {
    pub id: Id,
    pub x: i32,
    pub y: i32,
    pub title: String,
    pub description: String,
    pub status: Status,
    pub experiment: bool,
    pub archived: bool,
    pub tasks: Vec<Task>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub report: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<crate::trace::Baseline>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported: Option<crate::import::Origin>,
}
impl Node {
    pub fn category(&self) -> &str {
        if self.experiment {
            "实验"
        } else if self.kind.is_empty() {
            "功能"
        } else {
            &self.kind
        }
    }
    pub fn has_pending(&self) -> bool {
        self.tasks.iter().any(|t| !t.done)
    }
    pub fn reopen_if_pending(&mut self) {
        if self.status == Status::Done && self.has_pending() {
            self.status = Status::Active;
        }
    }
    pub fn progress(&self) -> (usize, usize) {
        (
            self.tasks.iter().filter(|t| t.done).count(),
            self.tasks.len(),
        )
    }
    pub fn checklist(&self) -> String {
        self.tasks
            .iter()
            .map(|t| format!("[{}] {}", if t.done { "x" } else { " " }, t.text))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn set_checklist(&mut self, s: &str) {
        self.tasks = s
            .lines()
            .filter_map(|line| {
                let line = line.trim().strip_prefix("- ").unwrap_or(line.trim());
                let done = line.starts_with("[x]") || line.starts_with("[X]");
                let text = (if done || line.starts_with("[ ]") {
                    &line[3..]
                } else {
                    line
                })
                .trim();
                (!text.is_empty()).then(|| Task {
                    text: text.into(),
                    done,
                })
            })
            .collect()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Graph {
    pub version: u32,
    pub name: String,
    pub nodes: Vec<Node>,
    pub links: Vec<(Id, Id)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collapsed: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snapshots: Vec<crate::history::Snapshot>,
    next_id: Id,
}
impl Graph {
    pub fn new(name: String) -> Self {
        Self {
            version: 1,
            name,
            nodes: vec![],
            links: vec![],
            collapsed: vec![],
            next_id: 1,
            snapshots: vec![],
            handoff: None,
        }
    }
    pub fn sample() -> Self {
        use Status::*;
        let mut g = Self::new("灵感素材库  ·  示例项目".into());
        let rows = [
            (
                0,
                1,
                "需求与范围",
                "为设计师整理本地图片，支持快速查找与按组导出。",
                Done,
                "[x] 确定使用场景\n[x] 梳理素材类型\n[x] 规划首版范围",
            ),
            (
                1,
                0,
                "素材索引",
                "扫描本地目录，生成缩略图并过滤重复素材。",
                Done,
                "[x] 目录扫描\n[x] 缩略图缓存\n[x] 去重规则",
            ),
            (
                1,
                1,
                "工作台界面",
                "用网格展示素材，选中图片后在侧栏查看尺寸、标签与来源。",
                Active,
                "[x] 设计网格视图\n[x] 实现多选操作\n关联素材详情\n验证高分屏布局",
            ),
            (
                1,
                2,
                "以图搜图",
                "尝试用图片特征查找相似素材，评估速度与准确率。",
                Planned,
                "准备测试集\n对比检索结果",
            ),
            (
                2,
                0,
                "标签与检索",
                "组合标签、文件类型和颜色筛选本地素材。",
                Active,
                "[x] 标签编辑\n组合筛选\n保存常用条件",
            ),
            (
                2,
                1,
                "批量导出",
                "按指定尺寸导出选中图片，保留原始文件。",
                Planned,
                "选择导出目录\n配置文件命名\n测试导出结果",
            ),
            (
                2,
                2,
                "相似素材分组",
                "根据相似度整理图片，保留手动拆分选项。",
                Planned,
                "分组预览\n手动调整",
            ),
        ];
        for (x, y, title, desc, status, tasks) in rows {
            let id = g.add(title.into(), x * 352, y * 196, y == 2, None);
            let n = g.get_mut(id).unwrap();
            n.description = desc.into();
            n.status = status;
            n.set_checklist(tasks);
        }
        g.links = vec![(1, 2), (1, 3), (1, 4), (2, 5), (3, 6), (4, 7)];
        g
    }
    pub fn visible(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(|n| !n.archived)
    }
    pub fn get(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn get_mut(&mut self, id: Id) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }
    pub fn add(
        &mut self,
        title: String,
        x: i32,
        mut y: i32,
        experiment: bool,
        parent: Option<Id>,
    ) -> Id {
        while self
            .visible()
            .any(|n| (n.x - x).abs() < WIDTH + 12 && (n.y - y).abs() < HEIGHT + 12)
        {
            y += HEIGHT + 36
        }
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(Node {
            id,
            x,
            y,
            title,
            description: String::new(),
            status: Status::Planned,
            experiment,
            archived: false,
            tasks: vec![],
            group: vec![],
            kind: String::new(),
            date: String::new(),
            files: vec![],
            report: String::new(),
            baseline: None,
            corrections: vec![],
            imported: None,
        });
        if let Some(from) = parent {
            self.links.push((from, id))
        }
        id
    }
    pub fn remove(&mut self, id: Id) {
        self.nodes.retain(|n| n.id != id);
        self.collapsed
            .retain(|p| self.nodes.iter().any(|n| n.group.starts_with(p)));
        self.clear_inactive_handoff();
        self.links.retain(|&(a, b)| a != id && b != id)
    }
    pub fn connect(&mut self, a: Id, b: Id) -> Result<(), String> {
        if a == b || self.links.contains(&(a, b)) {
            return Err("不能连接自身或重复连线".into());
        }
        self.links.push((a, b));
        if self.levels(false).is_err() {
            self.links.pop();
            return Err("无法连接，模块依赖会形成环路".into());
        }
        Ok(())
    }
    // Longest dependency path determines the column. Keep insertion order within a column.
    fn levels(&self, visible_only: bool) -> Result<HashMap<Id, usize>, String> {
        let mut degree: HashMap<_, usize> = self
            .nodes
            .iter()
            .filter(|n| !visible_only || !n.archived)
            .map(|n| (n.id, 0))
            .collect();
        let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
        for &(a, b) in &self.links {
            if !degree.contains_key(&a) || !degree.contains_key(&b) {
                if visible_only {
                    continue;
                }
                return Err("连线引用了不存在的模块".into());
            }
            *degree.get_mut(&b).unwrap() += 1;
            children.entry(a).or_default().push(b);
        }
        let mut levels: HashMap<Id, usize> = degree.keys().map(|&id| (id, 0)).collect();
        let mut queue: VecDeque<Id> = degree
            .iter()
            .filter_map(|(&id, &d)| (d == 0).then_some(id))
            .collect();
        while let Some(id) = queue.pop_front() {
            for &to in children.get(&id).into_iter().flatten() {
                levels.insert(to, levels[&to].max(levels[&id] + 1));
                let d = degree.get_mut(&to).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.push_back(to)
                }
            }
        }
        if degree.values().any(|&d| d != 0) {
            return Err("存在循环依赖".into());
        }
        Ok(levels)
    }
    pub fn clear_inactive_handoff(&mut self) {
        if self.handoff.is_some_and(|id| {
            !self
                .get(id)
                .is_some_and(|n| !n.archived && n.status != Status::Done)
        }) {
            self.handoff = None;
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        for frame in &self.snapshots {
            if !frame.map.snapshots.is_empty() || frame.name.trim().is_empty() {
                return Err("历史快照格式无效".into());
            }
            frame.map.validate()?;
        }
        let ids: HashSet<_> = self.nodes.iter().map(|n| n.id).collect();
        if self.version != 1
            || self.handoff.is_some_and(|id| {
                !self
                    .get(id)
                    .is_some_and(|n| !n.archived && n.status != Status::Done)
            })
            || self.name.trim().is_empty()
            || self.next_id == 0
            || self.next_id > 1_000_000_000
            || self.nodes.len() > 10000
            || self.links.len() > 50000
            || ids.len() != self.nodes.len()
            || self.links.iter().collect::<HashSet<_>>().len() != self.links.len()
            || self.nodes.iter().any(|n| {
                n.title.trim().is_empty()
                    || n.group.iter().any(|p| p.trim().is_empty())
                    || n.id == 0
                    || n.id >= self.next_id
                    || n.x.unsigned_abs() > 10_000_000
                    || n.y.unsigned_abs() > 10_000_000
            })
        {
            return Err("项目格式、版本或数据范围不受支持".into());
        }
        self.levels(false).map(|_| ())
    }
    pub fn layout(&mut self) {
        let Ok(levels) = self.levels(true) else {
            return;
        };
        let mut cols: HashMap<usize, Vec<&mut Node>> = HashMap::new();
        for n in self.nodes.iter_mut().filter(|n| !n.archived) {
            cols.entry(levels[&n.id]).or_default().push(n)
        }
        for (i, col) in cols {
            let mid = (col.len() as i32 - 1) * 98;
            for (j, n) in col.into_iter().enumerate() {
                n.x = i as i32 * 352;
                n.y = j as i32 * 196 - mid
            }
        }
    }
    pub fn prompt(&self, id: Id) -> String {
        let Some(n) = self.get(id) else {
            return String::new();
        };
        let mut s=format!("# {} / {} (M-{:03})\n\n类型：{} · 状态：{}\n\n## 开发需求\n{}\n\n## 待办\n{}\n\n## 关联模块\n",self.name,n.title,id,if n.experiment{"实验分支，保持与主线隔离"}else{"主线"},n.status.label(),n.description,n.checklist());
        for &(a, b) in &self.links {
            let (label, other) = if b == id {
                ("上游", a)
            } else if a == id {
                ("下游", b)
            } else {
                continue;
            };
            if let Some(m) = self.get(other).filter(|m| !m.archived) {
                let _ = writeln!(
                    s,
                    "- {label} M-{other:03} {}（{}）：{}",
                    m.title,
                    m.status.label(),
                    m.description
                );
            }
        }
        if !n.report.is_empty() {
            let _ = writeln!(s, "\n## 最近回执\n{}", n.report);
        }
        s.push_str("\n## 关联路径（仅路径）\n");
        for f in &n.files {
            let _ = writeln!(s, "- {f}");
        }
        s.push_str("\n请按本模块范围处理未完成项。完成后列出改动文件、验证结果、仍有阻塞的任务和建议的模块状态。");
        s
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_cycles_and_dangling_edges() {
        let mut g = Graph::sample();
        for (a, b) in [(5, 1), (3, 3), (1, 2), (2, 99)] {
            assert!(g.connect(a, b).is_err())
        }
        assert_eq!(g, Graph::sample());
        g.remove(2);
        g.validate().unwrap();
        assert_eq!(g.links.len(), 4);
    }
    #[test]
    fn layout_merge_archive() {
        let mut g = Graph::sample();
        g.connect(2, 6).unwrap();
        g.connect(5, 6).unwrap();
        g.layout();
        assert_eq!(g.get(6).unwrap().x, 1056);
        g.get_mut(5).unwrap().archived = true;
        g.layout();
        assert_eq!(g.get(6).unwrap().x, 704);
        assert!(!g.prompt(6).contains("标签与检索"));
        g.get_mut(5).unwrap().archived = false;
        assert!(g.prompt(6).contains("标签与检索"));
    }
    #[test]
    fn checklist_and_prompt() {
        let mut g = Graph::sample();
        let n = g.get_mut(4).unwrap();
        n.set_checklist("- [x] 测试\r\n[ ] 复核\n新增\n");
        assert_eq!(n.progress(), (1, 3));
        let p = g.prompt(4);
        assert!(
            p.contains("实验分支")
                && p.contains("M-001")
                && p.contains("[x] 测试")
                && !p.contains("工作台界面")
        );
    }
}
