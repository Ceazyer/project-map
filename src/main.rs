#![windows_subsystem = "windows"]
mod timeline;
use project_map::{history, trace};
mod commands;
mod generate;
mod input;
mod navigation;
mod touch;
use project_map::{model, storage};
mod native;
mod paint;
mod ui;
mod workbench;
use model::*;
use paint::*;
use std::{collections::VecDeque, ptr::null_mut};
use storage::File;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use workbench::{Command, Workbench};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn main() {
    unsafe { native::run() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    ScanPath,
    Scanning,
    Import,
    Idea,
    Snapshot,
    Corrections,
    GitInfo,
    Paths,
    Comparison,
    Group,
    RenameGroup,
    Kind,
    Date,
    Scope,
    Brief,
    Proposal,
    Profile,
    Secret,
    Plan,
    Draft,
    Code,
    Review,
    Cross,
    Output,
    New,
    Rename,
    Add,
    Branch,
    Child,
    Title,
    Description,
    Checklist,
    TaskDetails(Option<usize>),
    Search,
}
impl Field {
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Self::ScanPath=>("导入源码 · 本地分析","选择仓库或子目录。遵循忽略规则，跳过密钥、构建目录和缓存。全程不上传。"),
            Self::Scanning=>("正在分析源码","仅在本地读取所选范围，取消将丢弃结果。"),
            Self::Import=>("地图预览 · 可编辑","可改名、删行、合并和调整依赖。? 行默认跳过。已有节点保留进度。确认后才写入当前地图。"),
            Self::Idea=>("一句话建图","只发送下方想法及固定规划要求，不附带地图、源码或文件路径。发送前请移除敏感信息。"),
            Self::Snapshot=>("创建命名快照","记录当前地图、节点、待办和依赖。不会提交 Git 或复制代码。"),
            Self::Corrections=>("纠正提交关联","每行 +提交哈希 或 -提交哈希。清空恢复自动匹配。"),
            Self::GitInfo=>("Git · 关联文件与提交","只读 · 状态左列为暂存区，右列为工作区。M 修改，A 添加，D 删除，?? 未跟踪。"),
            Self::Paths=>("下游影响路径","每个下游列出一条最短路径。关闭后可在地图上查看高亮。"),
            Self::Comparison=>("快照差异","＋ 新增    － 移除    → 前后变化"),
            Self::Group=>("新建分组","输入组名。双击组内卡片进入子地图，可继续框选分组。"),
            Self::RenameGroup=>("重命名分组","修改当前子地图名称。"),
            Self::Kind=>("节点类型","输入需求、功能、Bug、实验、测试、技术债或自定义类型。实验会切换到实验分支。"),
            Self::Date=>("计划日期","输入 YYYY-MM-DD，清空表示未排期。"),
            Self::Scope=>("选择待办与反馈","首行填原待办编号，如 2,4 或 * 表示全部未完成项。第二行起可写审查意见，最多 2000 字。"),
            Self::Brief=>("开发任务单 · 本地预览","可编辑或补充接口与源码。重新选择范围会重建任务单。仅在确认发送后调用模型。"),
            Self::Proposal=>("开发草稿 · 待审查","内容未经验证。点击「反馈优化」可把本次输出带入下一轮任务单，发送前请核对。"),
            Self::Profile=>("模型配置","首行填写模型 ID，第二行填写服务根地址或完整 Chat Completions 地址。保存会关闭该项 MCP 权限。"),
            Self::Secret=>("更新 API 密钥","同地址共用 Windows 凭据。留空并确认可清除现有密钥。"),
            Self::Plan=>("润色并拆分需求","只发送下方文字。发送前请删除敏感内容，返回后可编辑预览。"),
            Self::Code=>("请求代码建议","请填写需求或粘贴片段。只发送下方文字，不读取关联文件。"),
            Self::Review=>("独立代码审查","粘贴代码或补丁，仅发送下方文字。请先删除密钥和隐私信息。"),
            Self::Cross=>("双模型交叉审查","同一片段将分别发送给两个模型。请先删除密钥和隐私信息。"),
            Self::Draft=>("确认开发计划","确认后替换需求说明，并在原清单后追加去重待办。请保留【待办清单】分隔行。"),
            Self::Output=>("模型返回内容","内容未经验证，仅供参考。可选择复制，不会执行或自动写入地图。"),
            Self::New => ("新建项目", "输入项目名称，下一步选择本地保存位置。"),
            Self::Rename => ("修改项目名称", "修改显示名称，文件位置保持不变。"),
            Self::Add => (
                "新建模块",
                "输入独立模块名称。创建后可拖动右侧端口建立依赖。",
            ),
            Self::Child => ("添加下游模块", "新模块会自动连接到当前模块。"),
            Self::Branch => ("创建实验分支", "分支不参与主线统计，可在模块详情中转正。"),
            Self::Title => ("模块名称", "用简短的名称概括这项工作。"),
            Self::Description => ("需求说明", "可粘贴多行文字。按 Ctrl + Enter 保存。"),
            Self::TaskDetails(Some(_)) => ("待办详情", "点击左侧方框可在清单中切换完成状态。"),
            Self::TaskDetails(None) => ("待办清单", "完整清单 · 只读"),
            Self::Checklist => (
                "编辑待办",
                "每行一项，已完成项以 [x] 开头。删除对应行即可移除。",
            ),
            Self::Search => (
                "查找模块",
                "按名称、说明或模块编号查找。按 F3 跳到下一个结果。",
            ),
        }
    }
    fn multi(self) -> bool {
        matches!(
            self,
            Self::Import
                | Self::Idea
                | Self::Corrections
                | Self::GitInfo
                | Self::Paths
                | Self::Comparison
                | Self::Description
                | Self::Scope
                | Self::Brief
                | Self::Proposal
                | Self::Checklist
                | Self::TaskDetails(_)
                | Self::Profile
                | Self::Plan
                | Self::Code
                | Self::Review
                | Self::Cross
                | Self::Draft
                | Self::Output
        )
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    BrowseSource,
    Git,
    Impact,
    Replay,
    Step(i32),
    Play,
    Pin,
    Compare,
    ExitReplay,
    Tab(usize),
    CloseTab,
    View(usize),
    BoxMode,
    Fold(Id),
    Enter(Id),
    Back(usize),
    Focus,
    Relocate(usize, bool),
    Row(Id),
    Ai(Command),
    Nothing,
    Layout,
    Open,
    Projects,
    SaveAs,
    Save,
    Edit(Field),
    Cancel,
    Apply,
    Undo,
    Redo,
    Fit,
    Zoom(i32),
    Panel,
    ArchiveList,
    Select(Id),
    Link(Id),
    Pan,
    Status(Status),
    Toggle(usize),
    Attach(bool),
    Detach(usize),
    Locate(usize),
    Unlink(Id, Id),
    Experiment,
    Archive,
    Restore(Id),
    Delete,
    Copy,
    Handoff,
    Help,
    Map,
    Reveal,
}
#[derive(Clone, Copy)]
enum Drag {
    Box(i32, i32),
    Pan(f32, f32),
    Node(Id, i32, i32),
    Link(Id),
    Map,
}
struct Editor {
    field: Field,
    hwnd: HWND,
    font: HFONT,
}
struct App {
    generation: generate::Generation,
    timeline: timeline::Timeline,
    tabs: Vec<App>,
    tab_pos: usize,
    nav: navigation::Navigation,
    hwnd: HWND,
    scale: f32,
    w: i32,
    h: i32,
    g: Graph,
    file: File,
    dirty: bool,
    recent: storage::RecentProjects,
    saved_name: String,
    refresh_failed: bool,
    undo: VecDeque<Vec<u8>>,
    redo: Vec<Vec<u8>>,
    selected: Id,
    panel: bool,
    archive: bool,
    scroll: i32,
    max_scroll: i32,
    zoom: f32,
    min_zoom: f32,
    auto_fit: bool,
    tx: f32,
    ty: f32,
    mouse: (i32, i32),
    touch: touch::Touch,
    buffer: Option<BackBuffer>,
    drag: Option<Drag>,
    moved: Option<(i32, i32)>,
    hits: Vec<(R, Action)>,
    editor: Option<Editor>,
    ai: Workbench,
    status: String,
    query: String,
}
impl App {
    fn new(hwnd: HWND, scale: f32, file: File, g: Graph) -> Self {
        let selected = g
            .handoff
            .and_then(|id| g.get(id))
            .or_else(|| g.visible().find(|n| n.status == Status::Active))
            .or_else(|| {
                g.visible()
                    .find(|n| !n.experiment && n.status != Status::Done)
            })
            .or_else(|| g.visible().next())
            .map_or(0, |n| n.id);
        let dirty = file.path.as_os_str().is_empty();
        Self {
            generation: Default::default(),
            timeline: Default::default(),
            tabs: vec![],
            tab_pos: 0,
            nav: Default::default(),
            hwnd,
            scale,
            w: 0,
            h: 0,
            recent: storage::RecentProjects(storage::home()),
            saved_name: g.name.clone(),
            g,
            file,
            dirty,
            refresh_failed: false,
            selected,
            panel: true,
            archive: false,
            scroll: 0,
            max_scroll: 0,
            zoom: 1.,
            min_zoom: 0.02,
            auto_fit: true,
            tx: 0.,
            ty: 0.,
            mouse: (-1, -1),
            touch: Default::default(),
            buffer: None,
            drag: None,
            moved: None,
            hits: vec![],
            editor: None,
            ai: Default::default(),
            status: String::new(),
            query: String::new(),
            undo: VecDeque::new(),
            redo: vec![],
        }
    }
    fn remember(&mut self) {
        self.saved_name.clone_from(&self.g.name);
        if let Err(e) = self.recent.remember(&self.file, &self.g.name) {
            self.notify(&format!("无法更新项目列表。{e}"));
        }
    }
    fn replace(&mut self, file: File, g: Graph) {
        let (w, h) = (self.w, self.h);
        let mut next = Self::new(self.hwnd, self.scale, file, g);
        std::mem::swap(&mut next.recent, &mut self.recent);
        next.tabs = std::mem::take(&mut self.tabs);
        next.buffer = self.buffer.take();
        std::mem::swap(self, &mut next);
        next.hits.clear();
        let old = next.tab_pos;
        self.tabs.insert(old, next);
        self.tab_pos = self.tabs.len();
        self.w = w;
        self.h = h;
        self.fit();
        self.remember();
    }
    fn canvas(&self) -> R {
        R(
            22,
            194,
            self.w - 44 - if self.panel { 326 } else { 0 },
            self.h - 241,
        )
    }
    fn active(&self) -> Option<&Node> {
        self.g.get(self.selected).filter(|n| !n.archived)
    }
    fn screen(&self, x: i32, y: i32) -> (i32, i32) {
        (
            (self.tx + x as f32 * self.zoom).round() as i32,
            (self.ty + y as f32 * self.zoom).round() as i32,
        )
    }
    fn world(&self, x: i32, y: i32) -> (i32, i32) {
        (
            ((x as f32 - self.tx) / self.zoom).round() as i32,
            ((y as f32 - self.ty) / self.zoom).round() as i32,
        )
    }
    fn bounds(&self) -> R {
        let mut iter = self.projection().nodes.into_iter();
        let Some(n) = iter.next() else {
            return R(0, 0, WIDTH, HEIGHT);
        };
        let (mut l, mut t, mut r, mut b) = (n.x, n.y, n.x, n.y);
        for n in iter {
            l = l.min(n.x);
            t = t.min(n.y);
            r = r.max(n.x);
            b = b.max(n.y)
        }
        R(l, t, r - l + WIDTH, b - t + HEIGHT)
    }
    fn center(&mut self, a: f32, b: f32) {
        let R(x, y, w, h) = self.canvas();
        self.tx = (x + w / 2) as f32 - a * self.zoom;
        self.ty = (y + h / 2) as f32 - b * self.zoom;
    }
    fn fit(&mut self) {
        self.auto_fit = true;
        let R(a, b, r, d) = self.bounds();
        let R(_, _, w, h) = self.canvas();
        self.zoom = ((w - 72) as f32 / r as f32)
            .min((h - 80) as f32 / d as f32)
            .clamp(0.00001, 1.1);
        self.center((a + r / 2) as f32, (b + d / 2) as f32);
        // Only reserve extra space if a card actually reaches a bottom control.
        let R(x, y, _, _) = self.canvas();
        let mut reserve = 0;
        for n in self.projection().nodes {
            let (left, bottom) = self.screen(n.x, n.y + HEIGHT);
            let (right, _) = self.screen(n.x + WIDTH, n.y);
            if left < x + 180 && bottom > y + h - 122 {
                reserve = 122;
                break;
            }
            if right > x + w - 216 && bottom > y + h - 62 {
                reserve = 62
            }
        }
        if reserve > 0 {
            self.zoom = self
                .zoom
                .min(((h - reserve - 22) as f32 / d as f32).max(0.00001));
            self.center((a + r / 2) as f32, (b + d / 2) as f32);
            let overflow = self.screen(a, b + d).1 - (y + h - reserve);
            self.ty -= overflow.max(0) as f32;
        }
        self.min_zoom = self.zoom.min(0.02);
    }
    fn zoom_at(&mut self, x: i32, y: i32, m: f32) {
        let anchor = (x as f32, y as f32);
        self.transform(anchor, anchor, m);
    }
    fn transform(&mut self, from: (f32, f32), to: (f32, f32), m: f32) {
        self.auto_fit = false;
        let z = (self.zoom * m).clamp(self.min_zoom, 2.5);
        let ratio = z / self.zoom;
        self.tx = to.0 + (self.tx - from.0) * ratio;
        self.ty = to.1 + (self.ty - from.1) * ratio;
        self.zoom = z;
    }
    fn choose(&mut self, id: Id, focus: bool) {
        if focus {
            self.nav.view = 0;
            if let Some(path) = self.g.get(id).map(|n| n.group.clone()) {
                if self.nav.focus.is_some() || !path.starts_with(&self.nav.path) {
                    self.back(0)
                }
                while path.len() > self.nav.path.len()
                    && self
                        .g
                        .collapsed
                        .contains(&path[..=self.nav.path.len()].to_vec())
                {
                    self.enter(id)
                }
            }
        } else if self.nav.focus.is_some() {
            self.nav.focus = Some(id)
        }

        self.selected = id;
        self.scroll = 0;
        self.archive = false;
        if focus {
            self.auto_fit = false;
            self.panel = true;
            if let Some(n) = self.active() {
                let (x, y) = (n.x + WIDTH / 2, n.y + HEIGHT / 2);
                self.zoom = self.zoom.max(0.9);
                self.center(x as _, y as _)
            }
        }
    }
    fn hit(&self) -> Action {
        let (x, y) = self.mouse;
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.has(x, y))
            .map_or(Action::Nothing, |&(_, a)| a)
    }
    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }
    fn notify(&mut self, msg: &str) {
        self.status = msg.to_string();
        unsafe {
            SetTimer(self.hwnd, 1, 3500, None);
        }
    }
    fn checkpoint(&mut self) {
        let snap = serde_json::to_vec(&self.g).unwrap();
        let mut bytes = self.undo.iter().map(Vec::len).sum::<usize>() + snap.len();
        while !self.undo.is_empty() && (self.undo.len() >= 60 || bytes > 8 * 1024 * 1024) {
            bytes -= self.undo.front().unwrap().len();
            self.undo.pop_front();
        }
        self.undo.push_back(snap);
        self.redo.clear();
    }
    fn saved(&mut self) -> bool {
        if self.file.path.as_os_str().is_empty() {
            return self.save_as();
        }
        match self.file.write(&self.g) {
            Ok(()) => {
                if self.saved_name != self.g.name {
                    self.remember();
                }
                self.dirty = false;
                self.refresh_failed = false;
                true
            }
            Err(e) => {
                self.dirty = true;
                self.notify("未保存，请使用「另存为」");
                self.alert(&format!("保存失败。{e}"));
                false
            }
        }
    }
    fn save_as(&mut self) -> bool {
        let Some(path) = self.pick(true, false) else {
            return false;
        };
        if self.file.is_current(&path) {
            return self.saved();
        }
        if self.tabs.iter().any(|t| t.file.is_current(&path)) {
            self.alert("目标项目已在其他标签打开");
            return false;
        }
        let mut copy = self.g.clone();
        self.file.rebase(&path, &mut copy);
        match File::create(path, &copy) {
            Ok(f) => {
                if self.file.path.parent() != f.path.parent() {
                    self.undo.clear();
                    self.redo.clear();
                }
                self.g = copy;
                self.file = f;
                self.dirty = false;
                self.refresh_failed = false;
                self.notify("项目已另存，后续更改将自动保存");
                self.remember();
                true
            }
            Err(e) => {
                self.alert(&e);
                false
            }
        }
    }
    fn refresh(&mut self, force: bool) -> Result<bool, String> {
        if self.timeline.replay.is_some()
            || self.touch.active()
            || self.ai.open
            || self.dirty
            || self.drag.is_some()
            || self.editor.is_some()
            || self.file.path.as_os_str().is_empty()
        {
            return Ok(false);
        }
        let Some(next) = self.file.changed(force)? else {
            return Ok(false);
        };
        if next == self.g {
            return Ok(false);
        }
        self.g = next;
        self.invalidate_check();
        self.reconcile();
        if self.saved_name != self.g.name {
            self.remember();
        }
        self.undo.clear();
        self.redo.clear();
        self.hits.clear();
        if self.active().is_none() {
            self.selected = self
                .g
                .visible()
                .find(|n| n.status == Status::Active)
                .or_else(|| self.g.visible().next())
                .map_or(0, |n| n.id);
            self.scroll = 0;
        }
        if self.auto_fit {
            self.fit()
        }
        Ok(true)
    }
    fn refresh_view(&mut self, force: bool) {
        if self.dirty {
            if force {
                self.notify("当前更改尚未保存，请先另存为")
            }
            return;
        }
        if self.drag.is_some() || self.editor.is_some() {
            return;
        }
        let update = self.refresh(force || self.refresh_failed);
        let prior_error = self.refresh_failed;
        self.refresh_failed = update.is_err();
        match update {
            Ok(true) => self.notify("已载入外部更新，撤销记录已重置"),
            Ok(false) if force || prior_error => self.notify("当前地图与磁盘一致"),
            Err(e) if force => self.alert(&format!("刷新失败，保留当前地图。\n{e}")),
            Err(_) if !prior_error => self.status.clear(),
            _ => return,
        }
        self.redraw();
    }
    fn can_leave(&mut self) -> bool {
        !self.dirty || self.saved() || self.confirm("仍有未保存的修改。确定放弃这些修改吗？")
    }
    fn commit(&mut self) {
        self.invalidate_check();
        self.reconcile();
        self.g.clear_inactive_handoff();
        if self.active().is_none() {
            self.selected = self.g.visible().next().map_or(0, |n| n.id);
            self.scroll = 0
        }
        self.dirty = true;
        if !self.file.path.as_os_str().is_empty() {
            self.saved();
        }
    }
    fn change(&mut self, f: impl FnOnce(&mut Node)) {
        if self.active().is_none() {
            return;
        }
        self.checkpoint();
        f(self.g.get_mut(self.selected).unwrap());
        self.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        let mut a = App::new(null_mut(), 1.5, File::default(), Graph::sample());
        a.w = 1400;
        a.h = 840;
        a.fit();
        a
    }
    #[test]
    fn handoff_survives_restart_and_clears_on_archive() {
        let mut g = Graph::sample();
        g.handoff = Some(4);
        let mut a = App::new(null_mut(), 1., File::default(), g);
        assert_eq!(a.selected, 4);
        a.action(Action::Archive);
        assert!(a.g.handoff.is_none());
        a.action(Action::Undo);
        assert_eq!(a.g.handoff, Some(4));
        a.choose(4, false);
        a.action(Action::Status(Status::Done));
        assert_eq!(a.g.handoff, Some(4));
        assert_eq!(a.active().unwrap().status, Status::Planned);
        a.action(Action::Toggle(0));
        a.action(Action::Toggle(1));
        a.action(Action::Status(Status::Done));
        assert!(a.g.handoff.is_none());
        assert_eq!(a.active().unwrap().status, Status::Done);
        a.action(Action::Toggle(1));
        assert_eq!(a.active().unwrap().status, Status::Active);
    }
    #[test]
    fn history_and_archive() {
        let mut a = app();
        a.action(Action::Toggle(2));
        assert_eq!(a.active().unwrap().progress(), (3, 4));
        a.action(Action::Undo);
        assert_eq!(a.active().unwrap().progress(), (2, 4));
        a.action(Action::Redo);
        assert_eq!(a.active().unwrap().progress(), (3, 4));
        a.action(Action::Archive);
        assert_eq!(a.g.visible().count(), 6);
        a.action(Action::Restore(3));
        assert_eq!(a.g.visible().count(), 7);
        assert_eq!(a.g.links.len(), 6);
        a.action(Action::Undo);
        a.action(Action::Status(Status::Done));
        assert!(a.redo.is_empty())
    }
    #[test]
    fn switch_saves_changes_and_only_replaces_with_valid_maps() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("switch-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut a = app();
        a.recent = storage::RecentProjects(dir.clone());
        let first = dir.join("first.pmap");
        let second = dir.join("second.pmap");
        a.file = File::create(first.clone(), &a.g).unwrap();
        a.remember();
        let mut next = Graph::sample();
        next.name = "第二个项目".into();
        next.handoff = Some(4);
        File::create(second.clone(), &next).unwrap();
        a.checkpoint();
        a.g.name = "待保存".into();
        a.dirty = true;
        a.query = "旧查询".into();
        a.zoom_at(300, 300, 1.5);
        a.switch_project(second.clone()).unwrap();
        assert_eq!(a.g, next);
        assert_eq!(a.selected, 4);
        assert!(a.undo.is_empty() && a.query.is_empty() && a.auto_fit && !a.dirty);
        assert_eq!(a.recent.list().unwrap()[0].path, second);
        a.switch_project(first.clone()).unwrap();
        assert_eq!(a.g.name, "待保存");
        a.checkpoint();
        fs::write(&second, b"{").unwrap();
        assert!(a.switch_project(second).is_err());
        assert_eq!(a.file.path, first);
        assert_eq!(a.g.name, "待保存");
        assert!(!a.undo.is_empty());
        assert_eq!(a.recent.list().unwrap()[0].path, first);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn external_update_keeps_view_and_respects_edits() {
        use std::fs;
        let mut a = app();
        let path = std::env::temp_dir().join(format!("地图同步-{}.pmap", std::process::id()));
        a.file = File::create(path.clone(), &a.g).unwrap();
        a.dirty = false;
        a.zoom_at(250, 290, 1.35);
        let view = (a.tx, a.ty, a.zoom, a.selected);
        a.checkpoint();
        let mut next = a.g.clone();
        next.get_mut(a.selected).unwrap().title = "新任务".into();
        fs::write(&path, serde_json::to_vec(&next).unwrap()).unwrap();
        a.drag = Some(Drag::Link(1));
        assert!(!a.refresh(true).unwrap());
        a.drag = None;
        a.dirty = true;
        assert!(!a.refresh(true).unwrap());
        assert_ne!(a.g, next);
        a.dirty = false;
        assert!(a.refresh(false).unwrap());
        assert!(a.undo.is_empty());
        assert_eq!(a.g, next);
        assert_eq!((a.tx, a.ty, a.zoom, a.selected), view);
        fs::write(&path, b"{").unwrap();
        assert!(a.refresh(true).is_err());
        assert_eq!(a.g, next);
        assert!(a.file.write(&a.g).is_err());
        next.remove(a.selected);
        fs::write(&path, serde_json::to_vec(&next).unwrap()).unwrap();
        assert!(a.refresh(true).unwrap());
        assert!(a.active().is_some());
        assert!(a.file.write(&a.g).is_ok());
        assert!(!a.refresh(false).unwrap());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn stale_ai_plan_cannot_overwrite_codex() {
        let mut a = app();
        let path = std::env::temp_dir().join(format!("pmap-ai-{}.pmap", std::process::id()));
        a.file = File::create(path.clone(), &a.g).unwrap();
        a.dirty = false;
        a.ai.open = true;
        let (mut peer, mut next) = File::load(path.clone()).unwrap();
        next.get_mut(a.selected).unwrap().report = "Codex 已回写".into();
        peer.write(&next).unwrap();
        assert!(!a.refresh(true).unwrap());
        assert!(a
            .ai_apply(Field::Draft, "规划\n【待办清单】\n开发", true)
            .is_err());
        assert!(a.ai.open && a.undo.is_empty());
        assert_eq!(File::load(path.clone()).unwrap().1, next);
        a.ai.open = false;
        assert!(a.refresh(true).unwrap());
        assert_eq!(a.g, next);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn header_handoff_survives_canvas_clipping() {
        let mut a = app();
        a.g = Graph::new("导航测试".into());
        let id = a.g.add("交接目标".into(), 0, 0, false, None);
        a.g.handoff = Some(id);
        a.selected = a.g.add("其他模块".into(), 400, 0, false, None);
        for w in [985, 1485] {
            a.w = w;
            a.h = 630;
            a.fit();
            a.mouse = (410, 31);
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                assert!(!dc.is_null());
                a.draw(&mut Draw::new(dc, a.scale));
                DeleteDC(dc);
            }
            assert!(a.hit() == Action::Select(id));
            a.down(false);
            assert_eq!(a.selected, id);
            a.selected = 2;
        }
    }
    #[test]
    fn either_pending_item_reopens_module() {
        for i in [0, 1] {
            let mut a = app();
            a.choose(4, false);
            a.action(Action::Toggle(0));
            a.action(Action::Toggle(1));
            a.action(Action::Status(Status::Done));
            assert_eq!(a.active().unwrap().status, Status::Done);
            a.action(Action::Toggle(i));
            assert_eq!(a.active().unwrap().status, Status::Active);
        }
    }
    #[test]
    fn fit_large_map_off_origin() {
        let mut a = app();
        a.g = Graph::new("大图".into());
        for i in 0..1000 {
            a.g.add(i.to_string(), 100000 + i * 352, 5000, false, None);
        }
        a.fit();
        let R(x, y, w, h) = a.canvas();
        for n in a.g.visible() {
            let (u, v) = a.screen(n.x, n.y);
            let (l, b) = a.screen(n.x + WIDTH, n.y + HEIGHT);
            assert!(u >= x && v >= y && l <= x + w && b <= y + h);
        }
        let z = a.zoom;
        a.zoom_at(x + w / 2, y + h / 2, 1.12);
        assert!((a.zoom / z - 1.12).abs() < 0.001);
        a.zoom_at(x + w / 2, y + h / 2, 1. / 1.12);
        assert!((a.zoom / z - 1.).abs() < 0.001);
    }
    #[test]
    fn fit_clears_both_bottom_corners() {
        let mut a = app();
        a.g = Graph::new("测试".into());
        for (x, y) in [(0, 0), (650, 0), (0, 550), (650, 550)] {
            a.g.add("测试".into(), x, y, false, None);
        }
        for (width, height) in [(990, 630), (1400, 840), (1485, 901), (1900, 1000)] {
            a.w = width;
            a.h = height;
            a.fit();
            let R(x, y, w, h) = a.canvas();
            for n in a.g.visible() {
                let (l, t) = a.screen(n.x, n.y);
                let (r, b) = a.screen(n.x + WIDTH, n.y + HEIGHT);
                assert!(t >= y && b < y + h);
                assert!(l > x + 168 || b < y + h - 111);
                assert!(r < x + w - 206 || b < y + h - 51);
            }
        }
    }
    #[test]
    fn pinch_tracks_midpoint_then_continues_as_pan() {
        let mut a = app();
        let z = a.zoom;
        let original = ((400. - a.tx) / z, (300. - a.ty) / z);
        assert!(a.touch_begin(1, (300., 300.)));
        assert!(a.touch_begin(2, (500., 300.)));
        a.touch_move(1, (280., 340.));
        a.touch_move(2, (580., 340.));
        assert!((a.zoom - z * 1.5).abs() < 0.0001);
        assert!((a.tx + original.0 * a.zoom - 430.).abs() < 0.001);
        assert!((a.ty + original.1 * a.zoom - 340.).abs() < 0.001);
        a.touch_end(1, false);
        let x = a.tx;
        a.touch_move(2, (605., 340.));
        assert!((a.tx - x - 25.).abs() < 0.001);
        a.touch_end(2, false);
        assert!(!a.touch.active() && a.undo.is_empty());
    }
    #[test]
    fn touch_disambiguates_taps_drags_and_pinch() {
        let mut a = app();
        let before = a.g.clone();
        a.hits.push((R(250, 250, 140, 100), Action::Select(4)));
        a.touch_begin(1, (300., 300.));
        a.touch_move(1, (303., 301.));
        a.touch_end(1, false);
        assert_eq!(a.selected, 4);
        assert_eq!(a.g, before);
        a.touch_begin(1, (300., 300.));
        a.touch_move(1, (330., 320.));
        assert!(a.moved.is_some());
        a.touch_begin(2, (500., 300.));
        a.touch_move(2, (520., 300.));
        a.touch_end(2, false);
        a.touch_end(1, false);
        assert_eq!(a.g, before);
        assert!(a.moved.is_none() && a.undo.is_empty());
        a.touch_begin(3, (300., 300.));
        a.touch_move(3, (350., 300.));
        a.touch_end(3, true);
        assert_eq!(a.g, before);
        a.touch_begin(4, (300., 300.));
        a.touch_move(4, (350., 300.));
        a.touch_end(4, false);
        assert_ne!(a.g, before);
        assert_eq!(a.undo.len(), 1);
    }
    #[test]
    fn checklist_details_show_full_text_without_toggling() {
        let mut a = app();
        let long = "检查跨项目切换时是否保留画布位置。".repeat(100);
        let n = a.g.get_mut(a.selected).unwrap();
        n.description.clear();
        n.report.clear();
        n.set_checklist(&format!("[ ] {long}\n[x] 保存修改"));
        let before = a.g.clone();
        unsafe {
            a.hwnd = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                1400,
                840,
                null_mut(),
                null_mut(),
                null_mut(),
                std::ptr::null(),
            );
            assert!(!a.hwnd.is_null());
            let dc = CreateCompatibleDC(null_mut());
            a.draw(&mut Draw::new(dc, a.scale));
            DeleteDC(dc);
            let row = a
                .hits
                .iter()
                .find(|(_, action)| *action == Action::Toggle(0))
                .unwrap()
                .0;
            assert!(row.3 > 0);
            a.mouse = (row.0 + 12, row.1 + 10);
            assert!(a.hit() == Action::Toggle(0));
            a.mouse.0 += 50;
            a.down(false);
            assert_eq!(a.edit_text(), long);
            let child = a.editor.as_ref().unwrap().hwnd;
            assert_ne!(GetWindowLongW(child, GWL_STYLE) & ES_READONLY, 0);
            a.key(27, false, false);
            a.action(Action::Edit(Field::TaskDetails(None)));
            let all = a.edit_text();
            assert!(all.contains(&long) && all.contains("已完成  保存修改"));
            a.action(Action::Cancel);
            assert_eq!(a.g, before);
            assert!(a.undo.is_empty());
            DestroyWindow(a.hwnd);
        }
    }
    #[test]
    fn swiping_inspector_does_not_toggle_tasks() {
        let mut a = app();
        a.max_scroll = 140;
        a.hits.push((R(1100, 300, 200, 50), Action::Toggle(0)));
        a.touch_begin(1, (1150., 320.));
        a.touch_move(1, (1150., 155.));
        a.touch_end(1, false);
        assert_eq!(a.scroll, 140);
        assert!(a.undo.is_empty());
    }
    #[test]
    fn anchored_zoom() {
        let mut a = app();
        let point = a.world(330, 228);
        a.zoom_at(330, 228, 1.28);
        assert_eq!(point, a.world(330, 228));
        a.fit();
        for n in a.g.visible() {
            let (x, y) = a.screen(n.x, n.y);
            assert!(a.canvas().has(x, y));
            let (x, y) = a.screen(n.x + WIDTH, n.y + HEIGHT);
            assert!(a.canvas().has(x, y));
        }
    }
}
