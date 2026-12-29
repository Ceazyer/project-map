use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Navigation {
    pub path: Vec<String>,
    history: Vec<Camera>,
    pub focus: Option<Id>,
    pub impact: Option<Id>,
    pub view: usize,
    pub offset: i32,
    pub limit: i32,
    pub box_mode: bool,
    pending: HashSet<Id>,
}
struct Camera {
    tx: f32,
    ty: f32,
    zoom: f32,
    min: f32,
    auto: bool,
    selected: Id,
    offset: i32,
}
pub(super) struct Projection<'a> {
    pub nodes: Vec<&'a Node>,
    pub links: Vec<(Id, Id)>,
    pub folded: HashMap<Id, usize>,
}
pub fn valid_date(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    if s.len() != 10
        || !s.bytes().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let y = s[..4].parse::<u32>().unwrap();
    let m = s[5..7].parse::<usize>().unwrap();
    let d = s[8..].parse::<usize>().unwrap();
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    y > 0
        && m <= 12
        && d > 0
        && d <= [
            0,
            31,
            28 + leap as usize,
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ][m]
}

impl Navigation {
    pub fn project<'a>(&self, g: &'a Graph) -> Projection<'a> {
        if self.focus.is_none()
            && self.path.is_empty()
            && (g.collapsed.is_empty() || self.view != 0)
            && !g.nodes.iter().any(|n| n.archived)
        {
            return Projection {
                nodes: g.nodes.iter().collect(),
                links: g.links.clone(),
                folded: HashMap::new(),
            };
        }
        let mut near = HashSet::new();
        if let Some(id) = self.focus {
            near.insert(id);
            for &(a, b) in &g.links {
                if a == id || b == id {
                    near.extend([a, b]);
                }
            }
        }
        let depth = self.path.len();
        let hidden: HashSet<_> = g
            .collapsed
            .iter()
            .filter(|p| p.len() == depth + 1 && p.starts_with(&self.path))
            .map(|p| &p[depth])
            .collect();
        let mut groups = HashMap::new();
        let mut ids = HashMap::new();
        let mut folded = HashMap::new();
        let mut nodes = vec![];
        for n in g.visible() {
            if self.focus.is_some() {
                if !near.contains(&n.id) {
                    continue;
                }
            } else {
                if !n.group.starts_with(&self.path) {
                    continue;
                }
                if self.view == 0 && self.impact.is_none() {
                    if let Some(name) = n.group.get(depth).filter(|s| hidden.contains(s)) {
                        let proxy = *groups.entry(name).or_insert(n.id);
                        *folded.entry(proxy).or_insert(0) += 1;
                        ids.insert(n.id, proxy);
                        if proxy != n.id {
                            continue;
                        }
                    }
                }
            }
            ids.insert(n.id, n.id);
            nodes.push(n)
        }
        let mut seen = HashSet::new();
        let links = g
            .links
            .iter()
            .filter_map(|(a, b)| {
                let edge = (*ids.get(a)?, *ids.get(b)?);
                (edge.0 != edge.1 && seen.insert(edge)).then_some(edge)
            })
            .collect();
        Projection {
            nodes,
            links,
            folded,
        }
    }
}
impl App {
    pub fn projection(&self) -> Projection<'_> {
        self.nav.project(&self.g)
    }
    pub fn activate_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let mut tabs = std::mem::take(&mut self.tabs);
        let mut next = tabs.remove(i);
        let old = self.tab_pos;
        let target = if i < old { i } else { i + 1 };
        let resized = (next.w, next.h) != (self.w, self.h);
        if resized && !next.auto_fit {
            next.tx += ((self.w - next.w) / 2) as f32;
            next.ty += ((self.h - next.h) / 2) as f32
        }
        next.w = self.w;
        next.h = self.h;
        next.scale = self.scale;
        next.mouse = self.mouse;
        next.buffer = self.buffer.take();
        std::mem::swap(&mut self.recent, &mut next.recent);
        std::mem::swap(self, &mut next);
        next.hits.clear();
        next.touch = Default::default();
        tabs.insert(if target < old { old - 1 } else { old }, next);
        self.tab_pos = target;
        if resized && self.auto_fit {
            self.fit()
        }
        self.tabs = tabs;
        self.refresh_view(false);
        self.remember()
    }
    pub fn close_tab(&mut self) {
        if !self.tabs.is_empty() && self.can_leave() {
            let pos = self.tab_pos.min(self.tabs.len() - 1);
            self.activate_tab(pos);
            self.tabs.remove(pos);
            self.tab_pos = pos;
        }
    }
    pub fn reconcile(&mut self) {
        if self
            .nav
            .impact
            .is_some_and(|id| !self.g.get(id).is_some_and(|n| !n.archived))
        {
            self.nav.impact = None
        }
        if self
            .nav
            .focus
            .is_some_and(|id| !self.g.get(id).is_some_and(|n| !n.archived))
        {
            self.nav.focus = None;
        }
        while !self.nav.path.is_empty()
            && !self
                .g
                .visible()
                .any(|n| n.group.starts_with(&self.nav.path))
        {
            self.back(self.nav.path.len() - 1)
        }
        if self.nav.focus.is_none()
            && !self.nav.path.is_empty()
            && !self
                .active()
                .is_some_and(|n| n.group.starts_with(&self.nav.path))
        {
            self.selected = self
                .g
                .visible()
                .find(|n| n.group.starts_with(&self.nav.path))
                .map_or(0, |n| n.id);
            self.scroll = 0;
        }
    }
    pub fn focus_mode(&mut self) {
        self.nav.impact = None;
        if self.nav.focus.take().is_some() {
            self.back(0)
        } else if self.active().is_some() {
            self.nav.focus = Some(self.selected);
        }
        self.nav.offset = 0;
        self.nav.box_mode = false;
        self.fit()
    }
    pub fn fold(&mut self, id: Id) {
        let depth = self.nav.path.len();
        let Some(p) = self
            .g
            .get(id)
            .and_then(|n| n.group.get(..=depth))
            .map(|p| p.to_vec())
        else {
            return;
        };
        self.checkpoint();
        if self.g.collapsed.contains(&p) {
            self.g.collapsed.retain(|q| q != &p)
        } else {
            self.g.collapsed.push(p)
        }
        self.commit();
        self.fit()
    }
    pub fn double_card(&mut self, id: Id) {
        if self.nav.focus.is_none()
            && self
                .g
                .get(id)
                .is_some_and(|n| n.group.len() > self.nav.path.len())
        {
            self.enter(id)
        } else {
            self.start_editor(Field::Title)
        }
    }
    pub fn enter(&mut self, id: Id) {
        let Some(name) = self
            .g
            .get(id)
            .and_then(|n| n.group.get(self.nav.path.len()))
            .cloned()
        else {
            return;
        };
        self.nav.history.push(Camera {
            tx: self.tx,
            ty: self.ty,
            zoom: self.zoom,
            min: self.min_zoom,
            auto: self.auto_fit,
            selected: self.selected,
            offset: self.nav.offset,
        });
        self.nav.path.push(name);
        self.nav.offset = 0;
        self.choose(id, false);
        self.fit()
    }
    pub fn back(&mut self, depth: usize) {
        self.nav.impact = None;
        self.nav.focus = None;
        self.nav.box_mode = false;
        while self.nav.path.len() > depth {
            self.nav.path.pop();
            let c = self.nav.history.pop().unwrap();
            self.tx = c.tx;
            self.ty = c.ty;
            self.zoom = c.zoom;
            self.min_zoom = c.min;
            self.auto_fit = c.auto;
            self.nav.offset = c.offset;
            if self.g.get(c.selected).is_some_and(|n| !n.archived) {
                self.choose(c.selected, false);
            }
        }
    }
    pub fn box_select(&mut self, x: i32, y: i32) {
        self.nav.box_mode = false;
        let (u, v) = self.mouse;
        let r = R(x.min(u), y.min(v), (x - u).abs(), (y - v).abs());
        self.nav.pending = self
            .projection()
            .nodes
            .into_iter()
            .filter(|n| {
                let (a, b) = self.screen(n.x + WIDTH / 2, n.y + HEIGHT / 2);
                self.canvas().has(a, b) && r.has(a, b)
            })
            .map(|n| n.id)
            .collect();
        if self.nav.pending.is_empty() {
            self.notify("请框住卡片中心")
        } else {
            self.start_editor(Field::Group)
        }
    }
    pub fn name_group(&mut self, name: String, rename: bool) {
        let mut parent = self.nav.path.clone();
        if rename && parent.pop().is_none() {
            return;
        }
        let d = parent.len();
        if self
            .g
            .nodes
            .iter()
            .any(|n| n.group.starts_with(&parent) && n.group.get(d) == Some(&name))
        {
            self.notify("同层已存在该组名");
            return;
        }
        // Wrap selected sibling groups as units, preserving their subtrees.
        let units: HashSet<_> = self
            .g
            .nodes
            .iter()
            .filter(|n| self.nav.pending.contains(&n.id))
            .filter_map(|n| n.group.get(d).cloned())
            .collect();
        self.checkpoint();
        let applies = |p: &[String]| {
            p.starts_with(&self.nav.path) && (rename || p.get(d).is_some_and(|s| units.contains(s)))
        };
        let update = |p: &mut Vec<String>| {
            if rename {
                p[d] = name.clone()
            } else {
                p.insert(d, name.clone())
            }
        };
        for n in &mut self.g.nodes {
            if applies(&n.group) || (!rename && self.nav.pending.contains(&n.id)) {
                update(&mut n.group)
            }
        }
        for p in &mut self.g.collapsed {
            if applies(p) {
                update(p)
            }
        }
        if rename {
            self.nav.path[d] = name
        }
        self.nav.pending.clear();
        self.commit()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> App {
        let mut g = Graph::new("导航".into());
        for i in 0..5 {
            g.add(format!("节点{i}"), i * 345, 0, false, None);
        }
        g.links = vec![(1, 2), (2, 3), (3, 4), (2, 4), (4, 5)];
        let mut a = App::new(null_mut(), 1., File::default(), g);
        a.w = 1400;
        a.h = 860;
        a.fit();
        a
    }
    fn draw(a: &mut App) {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            a.draw(&mut Draw::new(dc, 1.));
            DeleteDC(dc);
        }
    }
    #[test]
    fn group_navigation_edges_focus_and_restart() {
        let mut a = sample();
        let dir = std::env::temp_dir().join(format!("nav-map-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("v1.pmap");
        let old = serde_json::to_string(&a.g).unwrap();
        assert!(!old.contains("group") && !old.contains("collapsed"));
        std::fs::write(&path, old).unwrap();
        (a.file, a.g) = File::load(path.clone()).unwrap();
        let mut second = App::new(
            null_mut(),
            1.,
            File::load(path.clone()).unwrap().0,
            a.g.clone(),
        );
        second.w = a.w;
        second.h = a.h;
        a.nav.pending.extend([2, 3]);
        a.name_group("核心".into(), false);
        a.zoom_at(300, 300, 1.3);
        let original = (a.tx, a.ty, a.zoom);
        a.double_card(2);
        assert_eq!(a.projection().nodes.len(), 2);
        a.nav.pending.insert(3);
        a.name_group("内层".into(), false);
        a.zoom_at(400, 300, 1.6);
        let middle = (a.tx, a.ty, a.zoom);
        a.double_card(3);
        a.name_group("子图".into(), true);
        a.change(|n| {
            n.files.push("设计图.png".into());
            n.kind = "验收".into();
            n.date = "2028-02-29".into()
        });
        a.back(1);
        assert_eq!(middle, (a.tx, a.ty, a.zoom));
        a.fold(3);
        a.back(0);
        assert_eq!(original, (a.tx, a.ty, a.zoom));
        a.fold(2);
        let p = a.projection();
        assert_eq!(p.folded[&2], 2);
        assert_eq!(p.links, vec![(1, 2), (2, 4), (4, 5)]);
        assert_eq!(a.g.links.len(), 5);
        a.choose(3, true);
        assert_eq!(a.nav.path, ["核心", "子图"]);
        a.focus_mode();
        assert_eq!(
            a.projection()
                .nodes
                .iter()
                .map(|n| n.id)
                .collect::<Vec<_>>(),
            [2, 3, 4]
        );
        a.focus_mode();
        assert!(a.nav.path.is_empty());
        second.action(Action::View(1));
        assert!(second.refresh(true).unwrap());
        assert_eq!(second.nav.view, 1);
        assert_eq!(second.g, a.g);
        second.choose(3, false);
        second.action(Action::Status(Status::Blocked));
        assert!(a.refresh(true).unwrap());
        assert_eq!(a.g.get(3).unwrap().status, Status::Blocked);
        let (f, reopened) = File::load(path).unwrap();
        assert_eq!(a.g, reopened);
        let n = reopened.get(3).unwrap();
        assert_eq!(n.group, ["核心", "子图"]);
        assert_eq!(n.category(), "验收");
        assert_eq!(f.resolve(&n.files[0]), dir.join("设计图.png"));
        assert_eq!(reopened.collapsed.len(), 2);
        let moved = dir.join("新版.png");
        std::fs::write(&moved, b"fixture").unwrap();
        a.choose(3, true);
        a.relink(0, &moved);
        let (file, updated) = File::load(a.file.path.clone()).unwrap();
        assert_eq!(file.resolve(&updated.get(3).unwrap().files[0]), moved);
        a.action(Action::Undo);
        assert_eq!(a.g, reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn separate_tab_histories_and_cameras() {
        let mut a = sample();
        let dir = std::env::temp_dir().join(format!("nav-tabs-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        a.recent = storage::RecentProjects(dir.clone());
        a.file = File::create(dir.join("a.pmap"), &a.g).unwrap();
        a.dirty = false;
        a.choose(3, true);
        a.zoom_at(400, 400, 1.45);
        let camera = (a.tx, a.ty, a.zoom);
        a.action(Action::Status(Status::Active));
        for key in ["b", "c"] {
            let g = Graph::sample();
            let p = dir.join(format!("{key}.pmap"));
            File::create(p.clone(), &g).unwrap();
            a.switch_project(p).unwrap()
        }
        a.action(Action::View(2));
        a.choose(5, false);
        a.action(Action::Tab(0));
        assert_eq!(a.selected, 3);
        assert_eq!(camera, (a.tx, a.ty, a.zoom));
        assert_eq!(a.undo.len(), 1);
        a.action(Action::Undo);
        assert_eq!(a.g.get(3).unwrap().status, Status::Planned);
        a.action(Action::Tab(1));
        assert_eq!((a.selected, a.nav.view), (5, 2));
        assert!(a.undo.is_empty());
        a.action(Action::CloseTab);
        assert_eq!(a.tabs.len(), 1);
        a.action(Action::Tab(0));
        assert_eq!(a.redo.len(), 1);
        a.action(Action::Redo);
        assert_eq!(a.g.get(3).unwrap().status, Status::Active);
        std::fs::remove_dir_all(dir).unwrap()
    }
    #[test]
    fn four_views_share_status_dates_and_missing_resource_controls() {
        let mut a = sample();
        assert!(valid_date("2028-02-29") && !valid_date("2027-02-29") && !valid_date("2026-04-31"));
        a.g.get_mut(2).unwrap().date = "2028-02-29".into();
        for view in [1, 2, 3, 0] {
            a.action(Action::View(view));
            draw(&mut a);
            if view == 3 {
                assert!(
                    a.hits
                        .iter()
                        .find(|(_, b)| matches!(b, Action::Row(_)))
                        .unwrap()
                        .1
                        == Action::Row(2)
                )
            }
            if view != 0 {
                assert!(a.hits.iter().any(|(_, b)| *b == Action::Row(2)));
                a.action(Action::Row(2))
            } else {
                assert!(a.hits.iter().any(|(_, b)| *b == Action::Select(2)))
            }
            let status = Status::ALL[view];
            a.action(Action::Status(status));
            assert_eq!(a.g.get(2).unwrap().status, status)
        }
        a.change(|n| n.files.push("missing-nav-image.png".into()));
        draw(&mut a);
        assert!(a.hits.iter().any(|(_, b)| *b == Action::Relocate(0, false)));
    }
}
