use super::*;
use std::collections::HashMap;
use Action::*;

impl App {
    pub(crate) fn button(&mut self, d: &mut Draw, r: R, s: &str, a: Action, primary: bool) {
        let hover = r.has(self.mouse.0, self.mouse.1);
        let R(x, y, w, h) = r;
        let shifted = R(x + 2, y + 2, w, h);
        d.fill(shifted, PRESS);
        let b = if hover { shifted } else { r };
        d.fill(b, if primary { ACTION } else { SILVER });
        d.border(b, if primary { ACTION } else { FRAME });
        d.center(
            b,
            s,
            13,
            if primary { 1 } else { 0 },
            if primary { PAPER } else { INK },
        );
        self.hits.push((r, a));
    }
    fn flat(&mut self, d: &mut Draw, r: R, ico: char, s: &str, a: Action) {
        let hover = r.has(self.mouse.0, self.mouse.1);
        let R(x, y, w, h) = r;
        let c = if a == Nothing {
            METAL
        } else if hover {
            FOCUS
        } else {
            INK
        };
        if hover && a != Nothing {
            d.fill(R(x + 4, y + h - 1, w - 8, 1), ACTION)
        }
        let ix = if s.is_empty() { x + w / 2 } else { x + 15 };
        d.icon(ix, y + h / 2, ico, 15, c);
        if !s.is_empty() {
            d.label(R(x + 30, y, w - 30, h), s, 13, 0, c);
        }
        self.hits.push((r, a));
    }
    fn link_text(&mut self, d: &mut Draw, r: R, s: &str, a: Action) {
        let hot = r.has(self.mouse.0, self.mouse.1);
        d.center(
            r,
            s,
            13,
            0,
            if a == Delete {
                RED
            } else if hot {
                FOCUS
            } else {
                ACTION
            },
        );
        if hot {
            d.fill(R(r.0 + 4, r.1 + r.3 - 2, r.2 - 8, 1), ACTION)
        }
        self.hits.push((r, a))
    }
    pub fn draw(&mut self, d: &mut Draw) {
        self.hits.clear();
        let (w, h) = (self.w, self.h);
        d.surface(w, h);
        if self.timeline.replay.is_some() {
            self.draw_playback(d);
            if self.editor.is_none() {
                return;
            }
        } else {
            self.header(d);
            self.navigation_bar(d);
            if self.nav.view == 0 {
                self.graph(d, false)
            } else {
                self.rows(d)
            }
            if self.panel {
                self.inspector(d)
            }
            let y = h - 42;
            d.dot(
                31,
                y + 20,
                4,
                if self.dirty || self.refresh_failed {
                    0xd14b43
                } else {
                    GREEN
                },
            );
            let info = if self.status.is_empty() {
                if self.dirty {
                    "未保存 · 请另存为新文件"
                } else if self.refresh_failed {
                    "外部文件暂不可用，保留当前地图 · F5 重试"
                } else {
                    "已自动保存"
                }
            } else {
                self.status.as_str()
            };
            d.label(
                R(45, y, w / 2 - 60, 40),
                info,
                12,
                0,
                if self.dirty || self.refresh_failed {
                    RED
                } else {
                    MUTED
                },
            );
            if self.status.is_empty() && !self.dirty && !self.refresh_failed {
                d.label(
                    R(135, y, w / 2 - 150, 40),
                    &self.file.path.to_string_lossy(),
                    12,
                    2,
                    MUTED,
                );
                self.hits.push((R(130, y, w / 2 - 145, 40), Reveal));
            }
            d.text(
                R(w / 2, y, w / 2 - 24, 40),
                "拖动画布平移     /     滚轮缩放     /     从模块右侧圆点拖出连线",
                12,
                0,
                MUTED,
                DT_SINGLELINE | DT_VCENTER | DT_RIGHT,
            );
        }
        if self.ai.open && self.editor.is_none() {
            self.draw_ai(d);
        }
        if let Some(f) = self.editor.as_ref().map(|e| e.field) {
            self.hits.clear();
            d.veil(R(0, 0, w, h), 140);
            let r = self.edit_box(f);
            let R(x, y, w, h) = r;
            d.fill(R(x + 5, y + 5, w, h), PRESS);
            d.fill(r, SILVER);
            d.border(r, FRAME);
            d.frame(r, 18, ACTION);
            let (title, hint) = f.info();
            d.label(R(x + 22, y + 13, w - 44, 32), title, 19, 1, INK);
            let detail = match (f, self.active()) {
                (Field::TaskDetails(Some(i)), Some(n)) => n.tasks.get(i).map(|t| {
                    format!(
                        "第 {} / {} 项   ·   {}   ·   {}",
                        i + 1,
                        n.tasks.len(),
                        if t.done { "已完成" } else { "未完成" },
                        n.title
                    )
                }),
                (Field::TaskDetails(None), Some(n)) => {
                    let (done, total) = n.progress();
                    Some(format!("已完成 {done} / {total}   ·   {}", n.title))
                }
                _ => None,
            };
            d.label(
                R(x + 22, y + 44, w - 44, 28),
                detail.as_deref().unwrap_or(hint),
                13,
                0,
                MUTED,
            );
            let area = R(x + 20, y + 82, w - 40, h - 150);
            d.fill(area, 0xffffff);
            d.border(area, ACTION);
            if matches!(
                f,
                Field::TaskDetails(_) | Field::GitInfo | Field::Paths | Field::Comparison
            ) {
                self.button(d, R(x + w - 112, y + h - 51, 90, 32), "关闭", Cancel, true);
                return;
            }
            if f == Field::ScanPath {
                self.button(
                    d,
                    R(x + 22, y + h - 51, 116, 32),
                    "浏览目录…",
                    BrowseSource,
                    false,
                );
            }
            if f == Field::Scanning {
                self.button(
                    d,
                    R(x + w - 112, y + h - 51, 90, 32),
                    "取消扫描",
                    Cancel,
                    false,
                );
                return;
            }
            if matches!(f, Field::Brief | Field::Proposal) {
                self.button(
                    d,
                    R(x + 22, y + h - 51, 136, 32),
                    if f == Field::Brief {
                        "选择待办与反馈"
                    } else {
                        "反馈优化"
                    },
                    Ai(Command::Scope),
                    false,
                );
                if f == Field::Brief {
                    self.button(
                        d,
                        R(x + 174, y + h - 51, 108, 32),
                        "复制任务单",
                        Ai(Command::CopyBrief),
                        false,
                    );
                }
            }
            if f == Field::Draft {
                self.button(
                    d,
                    R(x + 22, y + h - 51, 166, 32),
                    "应用并交给 Codex",
                    Ai(Command::Handoff),
                    false,
                );
            }
            self.button(
                d,
                R(x + w - 218, y + h - 51, 88, 32),
                if matches!(f, Field::Output | Field::Proposal) {
                    "返回"
                } else {
                    "取消"
                },
                Cancel,
                false,
            );
            self.button(
                d,
                R(x + w - 112, y + h - 51, 90, 32),
                match f {
                    Field::ScanPath => "分析",
                    Field::Import => "确认写入",
                    Field::Idea => "发送",
                    Field::Search => "查找",
                    Field::New => "下一步",
                    Field::Plan | Field::Code | Field::Review | Field::Cross | Field::Brief => {
                        "发送"
                    }
                    Field::Scope => "生成预览",
                    Field::Draft => "确认应用",
                    Field::Output | Field::Proposal => "复制全部",
                    _ => "确定",
                },
                Apply,
                true,
            );
        }
    }
    fn header(&mut self, d: &mut Draw) {
        let w = self.w;
        d.label(R(23, 9, 250, 46), "P R O J E C T   M A P", 26, 3, INK);
        d.fill(R(275, 19, 1, 24), METAL);
        self.link_text(d, R(281, 14, 86, 34), "切换项目 ▾", Projects);
        if let Some(id) = self.g.handoff {
            self.link_text(
                d,
                R(369, 15, (w - 885).clamp(90, 156), 32),
                &format!("Codex · M-{id:03}"),
                Select(id),
            );
        }
        if w > 1190 {
            d.label(R(w - 659, 17, 104, 28), "LOCAL SYSTEM", 12, 2, MUTED);
            d.dot(w - 562, 31, 4, if self.dirty { 0xd14b43 } else { GREEN });
            d.fill(R(w - 538, 21, 1, 21), METAL);
        }
        let mut x = w - 516;
        for (ico, s, width, a) in [
            ('\u{e8a5}', "新建项目", 106, Edit(Field::New)),
            ('\u{e8e5}', "打开", 78, Open),
            ('\u{e74e}', "保存", 78, Save),
            ('\u{e792}', "另存为", 92, SaveAs),
            ('\u{e721}', "查找", 77, Edit(Field::Search)),
            ('\u{e897}', "帮助", 69, Help),
        ] {
            self.flat(d, R(x, 14, width, 34), ico, s, a);
            x += width
        }
        d.fill(R(23, 61, w - 46, 1), RULE);
        let main = self.g.visible().filter(|n| !n.experiment).count();
        let done = self
            .g
            .visible()
            .filter(|n| !n.experiment && n.status == model::Status::Done)
            .count();
        let branch = self.g.visible().count() - main;
        let width = (w - 780).clamp(215, 410);
        d.label(R(23, 68, width - 30, 45), &self.g.name, 20, 1, INK);
        self.hits
            .push((R(23, 68, width - 30, 45), Edit(Field::Rename)));
        self.flat(
            d,
            R(23 + width - 30, 75, 30, 32),
            '\u{e70f}',
            "",
            Edit(Field::Rename),
        );
        if w > 1020 {
            d.fill(R(width + 42, 80, 1, 22), METAL);
            d.label(
                R(width + 60, 72, 200, 38),
                &format!("主线  {done} / {main}     实验  {branch}"),
                13,
                0,
                MUTED,
            );
        }
        let x = w - 544;
        self.flat(
            d,
            R(x, 75, 38, 32),
            '\u{e7a7}',
            "",
            if self.undo.is_empty() { Nothing } else { Undo },
        );
        self.flat(
            d,
            R(x + 40, 75, 38, 32),
            '\u{e7a6}',
            "",
            if self.redo.is_empty() { Nothing } else { Redo },
        );
        d.fill(R(x + 88, 81, 1, 19), METAL);
        self.flat(d, R(x + 100, 75, 108, 32), '\u{e80a}', "自动排版", Layout);
        self.flat(
            d,
            R(x + 212, 75, 101, 32),
            '\u{e7b8}',
            &format!("归档  {}", self.g.nodes.len() - self.g.visible().count()),
            ArchiveList,
        );
        self.flat(d, R(x + 315, 75, 78, 32), '\u{e8a3}', "详情", Panel);
        self.button(
            d,
            R(w - 140, 74, 115, 34),
            "＋  新建模块",
            Edit(Field::Add),
            true,
        );
    }
    fn graph(&mut self, d: &mut Draw, read_only: bool) {
        let r = self.canvas();
        let R(x, y, w, h) = r;
        self.hits.push((r, Pan));
        d.clip(r);
        let step = (24. * self.zoom).max(13.);
        let mut i = x as f32 + (self.tx - x as f32).rem_euclid(step);
        while i < (x + w) as f32 {
            let mut j = y as f32 + (self.ty - y as f32).rem_euclid(step);
            while j < (y + h) as f32 {
                d.fill(R(i.round() as i32, j.round() as i32, 1, 1), 0xb2b8be);
                j += step
            }
            i += step
        }
        let z = self.zoom;
        let mut positions = HashMap::new();
        let impact = self
            .nav
            .impact
            .map(|root| history::downstream(&self.g, root))
            .unwrap_or_default();
        let experiment_focus =
            self.nav.impact.is_none() && self.active().is_some_and(|n| n.experiment);
        let projection = self.nav.project(&self.g);
        let mut nodes = projection.nodes;
        nodes.sort_by_key(|n| n.id == self.selected);
        let node_w = ((WIDTH as f32 * z).round() as i32).max(1);
        let node_h = ((HEIGHT as f32 * z).round() as i32).max(1);
        let first_card_hit = self.hits.len();
        for n in &nodes {
            let (a, b) = if matches!(self.drag, Some(Drag::Node(id,..)) if n.id == id) {
                self.moved.unwrap_or((n.x, n.y))
            } else {
                (n.x, n.y)
            };
            let (u, v) = self.screen(a, b);
            positions.insert(n.id, (u, v, n.experiment));
        }
        for front in 0..=usize::from(experiment_focus) {
            if front == 1 {
                d.veil(r, 150);
            }
            for &(a, b) in &projection.links {
                if let (Some(&(l, t, _)), Some(&(p, q, exp))) =
                    (positions.get(&a), positions.get(&b))
                {
                    if experiment_focus && (exp || positions[&a].2) != (front == 1) {
                        continue;
                    }
                    if (t.max(q) + node_h < y) || (t.min(q) > y + h) {
                        continue;
                    }
                    if l + node_w <= p && (p < x || l + node_w > x + w) {
                        continue;
                    }
                    let affected = impact.contains_key(&b)
                        && (self.nav.impact == Some(a) || impact.contains_key(&a));
                    let active = affected || a == self.selected || b == self.selected;
                    let color = if affected {
                        0xc55b18
                    } else if active {
                        ACTION
                    } else if exp {
                        0xaa8161
                    } else {
                        0x9099a2
                    };
                    d.curve(
                        (l + node_w, t + node_h / 2),
                        (p, q + node_h / 2),
                        color,
                        exp,
                        active,
                    );
                }
            }
            if front == usize::from(experiment_focus) {
                if let Some(Drag::Link(id)) = self.drag {
                    if let Some(&(l, t, _)) = positions.get(&id) {
                        d.curve((l + node_w, t + node_h / 2), self.mouse, ACTION, true, true)
                    }
                }
            }
            for n in &nodes {
                if experiment_focus && n.experiment != (front == 1) {
                    continue;
                }
                let (a, b, _) = positions[&n.id];
                if a + node_w < x - 10 || a > x + w + 10 || b + node_h < y - 10 || b > y + h + 10 {
                    continue;
                }
                let rect = R(a, b, node_w, node_h);
                let over = rect.has(self.mouse.0, self.mouse.1);

                let group = n
                    .group
                    .get(self.nav.path.len())
                    .filter(|_| self.nav.focus.is_none() && self.nav.impact.is_none());
                let folded = projection.folded.get(&n.id);
                if let Some(count) = folded {
                    d.fill(rect, 0xe5e0dd);
                    d.border(rect, ACTION);
                    d.center(
                        R(a, b, node_w, node_h / 2),
                        group.unwrap(),
                        (17. * z) as i32,
                        1,
                        INK,
                    );
                    d.center(
                        R(a, b + node_h / 2, node_w, node_h / 2),
                        &format!("{count} 项 · 双击进入"),
                        (13. * z) as i32,
                        0,
                        MUTED,
                    );
                    self.hits.push((rect, Enter(n.id)));
                } else {
                    card(d, n, rect, z, n.id == self.selected, over);
                    if impact.contains_key(&n.id) {
                        d.border(rect.inset(-2), 0xc55b18);
                        d.border(rect.inset(-3), 0xc55b18);
                    }
                }

                if let Some(name) = group {
                    let h = (node_h / 4).clamp(10, 24);
                    let tag = R(a, b - h - 2, node_w, h);
                    d.fill(tag, ACTION);
                    d.label(
                        tag.inset(1),
                        &format!(
                            " {} {}",
                            if folded.is_some() {
                                "＋ 展开"
                            } else {
                                "− 折叠"
                            },
                            name
                        ),
                        h.min(14) - 1,
                        1,
                        PAPER,
                    );
                    self.hits.push((tag, Fold(n.id)));
                }
                if folded.is_some() {
                    continue;
                }
                self.hits.push((rect, Select(n.id)));
                if z >= 0.36 {
                    self.hits
                        .push((R(a + node_w - 11, b + node_h / 2 - 11, 22, 22), Link(n.id)));
                }
            }
        }
        if let Some(Drag::Box(a, b)) = self.drag {
            let (u, v) = self.mouse;
            d.border(R(a.min(u), b.min(v), (u - a).abs(), (v - b).abs()), ACTION);
        }
        if read_only {
            if positions.is_empty() {
                d.center(r, "此快照没有可见节点", 16, 1, MUTED)
            }
            d.unclip();
            d.frame(r, 20, FRAME);
            return;
        }
        if positions.is_empty() {
            d.center(R(x, y + h / 2 - 63, w, 36), "从第一个模块开始", 22, 1, INK);
            self.button(
                d,
                R(x + w / 2 - 68, y + h / 2, 136, 36),
                "＋  新建模块",
                Edit(Field::Add),
                true,
            );
        }
        // Only clip cards and ports added here. Header links also use Select.
        for (hit, action) in &mut self.hits[first_card_hit..] {
            if matches!(action, Select(_) | Link(_) | Enter(_) | Fold(_)) {
                let R(l, t, b, c) = *hit;
                *hit = R(
                    l.max(x),
                    t.max(y),
                    (l + b).min(x + w) - l.max(x),
                    (t + c).min(y + h) - t.max(y),
                );
            }
        }
        if !positions.is_empty() {
            let (mini, m, a, b) = self.map_transform();
            d.fill(mini, 0xe9e9e9);
            d.border(mini, METAL);
            d.clip(mini.inset(1));
            let (left, top) = self.world(x, y);
            let view = R(
                (left as f32 * m + a) as _,
                (top as f32 * m + b) as _,
                (w as f32 * m / z) as _,
                (h as f32 * m / z) as _,
            );
            d.fill(view, 0xf6f4f3);
            d.border(view, 0xac999a);
            for n in self.nav.project(&self.g).nodes {
                let rect = R(
                    (n.x as f32 * m + a) as _,
                    (n.y as f32 * m + b) as _,
                    (WIDTH as f32 * m).max(2.) as _,
                    (HEIGHT as f32 * m).max(2.) as _,
                );
                d.fill(
                    rect,
                    if n.id == self.selected {
                        ACTION
                    } else {
                        blend(stripe(n.status), SILVER, 65)
                    },
                );
            }
            d.unclip();
            self.hits.push((mini, Map))
        }
        let zx = x + w - 206;
        let zy = y + h - 51;
        d.fill(R(zx, zy, 190, 34), SILVER);
        d.border(R(zx, zy, 190, 34), METAL);
        self.hits.push((R(zx, zy, 190, 34), Nothing));
        self.flat(d, R(zx + 1, zy, 33, 33), '\u{e738}', "", Zoom(-1));
        d.center(
            R(zx + 33, zy, 51, 34),
            &if z < 0.01 {
                format!("{:.3}%", 100. * z)
            } else {
                format!("{:.0}%", 100. * z)
            },
            if z < 0.01 { 11 } else { 14 },
            2,
            INK,
        );
        self.flat(d, R(zx + 84, zy, 33, 33), '\u{e710}', "", Zoom(1));
        d.fill(R(zx + 118, zy + 7, 1, 20), METAL);
        self.flat(d, R(zx + 121, zy, 68, 33), '\u{e740}', "适应", Fit);
        d.unclip();
        d.frame(r, 20, FRAME);
    }
}
fn card(d: &mut Draw, n: &Node, r: R, z: f32, selected: bool, hover: bool) {
    let R(x, y, w, h) = r;
    let px = |v: i32| (v as f32 * z).round() as i32;
    let rel = |a, b, c, f| R(x + px(a), y + px(b), px(c), px(f));
    if z < 0.36 {
        d.fill(r, if selected { ACTION } else { stripe(n.status) });
        return;
    }
    let edge = if selected {
        FOCUS
    } else if hover {
        ACTION
    } else {
        METAL
    };
    d.fill(
        R(x + 2, y + 3, w, h),
        if selected { 0xaa9898 } else { 0xc1c5c8 },
    );
    d.fill(r, if selected { 0xfbf8f5 } else { 0xf3f3f2 });
    d.border(r, edge);
    if selected {
        d.frame(r.inset(-4), 14, ACTION);
    }
    d.dot(x + px(19), y + px(22), px(4).max(2), lamp(n.status));
    d.label(rel(31, 9, 58, 25), n.status.label(), px(12), 0, MUTED);
    {
        d.label(rel(88, 9, 97, 25), n.category(), px(12), 0, FOCUS);
    }
    d.text(
        rel(183, 9, 68, 25),
        &format!("M-{:03}", n.id),
        px(13),
        2,
        if selected { ACTION } else { MUTED },
        DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
    );
    d.label(rel(16, 36, 236, 28), &n.title, px(18), 1, INK);
    d.text(
        rel(16, 68, 236, 36),
        &n.description.replace('\n', " "),
        px(13),
        0,
        MUTED,
        DT_WORDBREAK | DT_END_ELLIPSIS | DT_EDITCONTROL,
    );
    let (done, count) = n.progress();
    d.fill(rel(16, 110, 236, 3), 0xd9dcde);
    let val = if count == 0 {
        if n.status == model::Status::Done {
            236
        } else {
            0
        }
    } else {
        236 * done / count
    };
    d.fill(rel(16, 110, val as i32, 3), stripe(n.status));
    d.icon(x + px(23), y + px(129), '\u{e73a}', px(13), MUTED);
    d.label(
        rel(37, 118, 84, 22),
        &format!("{done} / {count}"),
        px(13),
        2,
        MUTED,
    );
    d.icon(x + px(215), y + px(129), '\u{e723}', px(14), MUTED);
    d.label(
        rel(229, 118, 33, 22),
        &n.files.len().to_string(),
        px(13),
        2,
        MUTED,
    );
    for a in [x, x + w] {
        d.dot(
            a,
            y + h / 2,
            px(6).max(3),
            if selected || hover { ACTION } else { FRAME },
        );
        d.dot(a, y + h / 2, px(4).max(2), PAPER)
    }
}
impl App {
    fn inspector(&mut self, d: &mut Draw) {
        let x = self.w - 327;
        let top = 123;
        let bottom = self.h - 47;
        let w = 305;
        d.frame(R(x, top, w, bottom - top), 18, FRAME);
        let l = x + 15;
        let a = w - 30;
        d.label(
            R(l, top + 10, 128, 32),
            if self.archive {
                "归档模块"
            } else {
                "模块详情"
            },
            16,
            1,
            INK,
        );
        let code = if self.archive {
            "ARCHIVE".into()
        } else {
            format!("M-{:03}", self.selected)
        };
        d.text(
            R(l + 130, top + 10, 100, 32),
            &code,
            13,
            2,
            ACTION,
            DT_RIGHT | DT_SINGLELINE | DT_VCENTER,
        );
        self.flat(
            d,
            R(l + a - 29, top + 10, 30, 32),
            '\u{e711}',
            "",
            if self.archive { ArchiveList } else { Panel },
        );
        d.fill(R(l, top + 48, a, 1), RULE);
        let start = top + 56;
        let end = bottom - if self.archive { 14 } else { 66 };
        d.clip(R(x, start, w, end - start));
        let index = self.hits.len();
        let mut y = start - self.scroll;
        if self.archive {
            let items: Vec<_> = self
                .g
                .nodes
                .iter()
                .filter(|n| n.archived)
                .map(|n| (n.id, n.title.clone()))
                .collect();
            if items.is_empty() {
                d.label(R(l, y, a, 45), "暂无归档模块", 14, 0, MUTED)
            }
            for (id, title) in items {
                d.label(R(l, y, a - 70, 42), &title, 14, 0, INK);
                self.link_text(d, R(l + a - 56, y + 6, 56, 30), "恢复", Restore(id));
                y += 44
            }
        } else if let Some(n) = self.active().cloned() {
            d.label(R(l, y, a - 32, 40), &n.title, 20, 1, INK);
            self.hits.push((R(l, y, a - 32, 40), Edit(Field::Title)));
            self.flat(
                d,
                R(l + a - 31, y + 3, 31, 31),
                '\u{e70f}',
                "",
                Edit(Field::Title),
            );
            y += 47;
            for (i, s) in model::Status::ALL.into_iter().enumerate() {
                let r = R(l + i as i32 * 69, y, 68, 33);
                d.fill(r, if n.status == s { 0xf8f6f5 } else { 0xd6d9dc });
                if n.status == s {
                    d.border(r, ACTION);
                    d.fill(R(r.0, y + 31, 68, 2), ACTION)
                }
                d.dot(r.0 + 10, y + 17, 3, lamp(s));
                d.center(
                    R(r.0 + 14, y, 50, 33),
                    s.label(),
                    12,
                    if n.status == s { 1 } else { 0 },
                    INK,
                );
                self.hits.push((r, Status(s)));
            }
            y += 38;
            self.link_text(
                d,
                R(l, y, 125, 28),
                &format!("类型 · {}", n.category()),
                Edit(Field::Kind),
            );
            self.link_text(
                d,
                R(l + 128, y, 148, 28),
                if n.date.is_empty() {
                    "＋ 计划日期"
                } else {
                    &n.date
                },
                Edit(Field::Date),
            );
            y += 30;
            self.link_text(d, R(l, y, 92, 28), "Git 记录", Git);
            self.link_text(
                d,
                R(l + 92, y, 90, 28),
                "纠正关联",
                Edit(Field::Corrections),
            );
            self.link_text(
                d,
                R(l + 182, y, 93, 28),
                if self.nav.impact.is_some() {
                    "退出高亮"
                } else {
                    "下游影响"
                },
                Impact,
            );
            y += 30;
            if let Some(base) = &n.baseline {
                let stale = self.timeline.stale == Some(n.id);
                let text = if stale {
                    "文件已变化 · 请重新验证".to_string()
                } else {
                    format!(
                        "验收基线  {} · {} 项",
                        base.head.get(..10).unwrap_or("本地"),
                        base.files.len()
                    )
                };
                d.label(
                    R(l, y, a, 26),
                    &text,
                    13,
                    1,
                    if stale { RED } else { MUTED },
                );
                y += 27;
            }
            d.label(R(l, y, 124, 28), "需求说明", 14, 1, INK);
            self.link_text(d, R(l + a - 143, y, 90, 28), "AI 工作台", Ai(Command::Open));
            self.link_text(
                d,
                R(l + a - 40, y, 44, 28),
                "编辑",
                Edit(Field::Description),
            );
            y += 34;
            let desc = if n.description.is_empty() {
                "点击添加需求说明…"
            } else {
                &n.description
            };
            let line_h = d
                .text(
                    R(l, y, a, 0),
                    desc,
                    14,
                    0,
                    MUTED,
                    DT_WORDBREAK | DT_CALCRECT,
                )
                .max(24);
            d.text(R(l, y, a, line_h + 3), desc, 14, 0, MUTED, DT_WORDBREAK);
            self.hits
                .push((R(l, y, a, line_h + 6), Edit(Field::Description)));
            y += line_h + 18;
            if !n.report.is_empty() {
                d.fill(R(l, y, a, 1), RULE);
                y += 10;
                d.label(R(l, y, a, 26), "开发回执  /  MCP", 14, 1, ACTION);
                y += 31;
                let height = d
                    .text(
                        R(l, y, a, 0),
                        &n.report,
                        13,
                        0,
                        MUTED,
                        DT_WORDBREAK | DT_CALCRECT,
                    )
                    .max(24);
                d.text(
                    R(l, y, a, height + 3),
                    &n.report,
                    13,
                    0,
                    MUTED,
                    DT_WORDBREAK,
                );
                y += height + 16;
            }
            d.fill(R(l, y, a, 1), RULE);
            y += 10;
            let (done, total) = n.progress();
            d.label(R(l, y, 80, 28), "待办清单", 14, 1, INK);
            d.label(
                R(l + 78, y, 100, 28),
                &format!("{done} / {total}"),
                13,
                2,
                MUTED,
            );
            if total > 0 {
                self.link_text(
                    d,
                    R(l + a - 115, y, 70, 28),
                    "查看全部",
                    Edit(Field::TaskDetails(None)),
                );
            }
            self.link_text(d, R(l + a - 40, y, 44, 28), "编辑", Edit(Field::Checklist));
            y += 33;
            for (i, t) in n.tasks.iter().enumerate() {
                let r = R(l, y, a, 28);
                if r.has(self.mouse.0, self.mouse.1) {
                    d.fill(r, SILVER)
                }
                d.icon(
                    l + 9,
                    y + 14,
                    if t.done { '\u{e73d}' } else { '\u{e739}' },
                    15,
                    if t.done { 0x41775c } else { MUTED },
                );
                d.label(
                    R(l + 28, y, a - 30, 28),
                    &t.text,
                    13,
                    0,
                    if t.done { MUTED } else { INK },
                );
                self.hits.push((R(l - 4, y, 30, 28), Toggle(i)));
                self.hits
                    .push((R(l + 26, y, a - 26, 28), Edit(Field::TaskDetails(Some(i)))));
                y += 29
            }
            if total == 0 {
                self.link_text(d, R(l, y, 98, 30), "＋ 添加待办", Edit(Field::Checklist));
                y += 33
            }
            y += 12;
            d.fill(R(l, y, a, 1), RULE);
            y += 9;
            d.label(R(l, y, 100, 30), "关联资源", 14, 1, INK);
            self.link_text(d, R(l + 126, y, 70, 30), "＋ 文件", Attach(false));
            self.link_text(d, R(l + 196, y, 82, 30), "＋ 文件夹", Attach(true));
            y += 34;
            for (i, path) in n.files.iter().enumerate() {
                d.text(
                    R(l, y, a - 33, 28),
                    path,
                    12,
                    0,
                    MUTED,
                    DT_SINGLELINE | DT_VCENTER | DT_PATH_ELLIPSIS,
                );
                self.hits.push((R(l, y, a - 33, 28), Locate(i)));
                self.link_text(d, R(l + a - 27, y, 28, 28), "×", Detach(i));
                y += 29;
                let p = self.file.resolve(path);
                if !p.exists() {
                    d.label(R(l, y, 68, 28), "已失效", 12, 1, RED);
                    self.link_text(d, R(l + 72, y, 98, 28), "重新定位文件", Relocate(i, false));
                    self.link_text(d, R(l + 172, y, 100, 28), "定位文件夹", Relocate(i, true));
                    y += 30;
                } else if p.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    matches!(
                        s.to_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tiff" | "tif"
                    )
                }) {
                    let r = R(l, y, a, 148);
                    if y + 148 >= top && y < bottom {
                        d.fill(r, SILVER);
                        if !d.preview(&p, r) {
                            d.center(r, "无法预览图片", 12, 0, MUTED)
                        }
                    }
                    self.hits.push((r, Locate(i)));
                    y += 156;
                }
            }
            if n.files.is_empty() {
                d.label(R(l, y, a, 24), "尚未关联本地文件", 12, 0, MUTED);
                y += 24
            }
            y += 12;
            d.fill(R(l, y, a, 1), RULE);
            y += 10;
            d.label(R(l, y, 112, 28), "模块连接", 14, 1, INK);
            self.link_text(d, R(l + 123, y, 70, 28), "＋ 下游", Edit(Field::Child));
            self.link_text(d, R(l + 199, y, 78, 28), "＋ 实验", Edit(Field::Branch));
            y += 32;
            let links: Vec<_> = self
                .g
                .links
                .iter()
                .filter_map(|&(from, to)| {
                    let (lab, related) = if from == n.id {
                        ("下游", to)
                    } else if to == n.id {
                        ("上游", from)
                    } else {
                        return None;
                    };
                    self.g
                        .get(related)
                        .filter(|m| !m.archived)
                        .map(|m| (from, to, related, format!("{lab}   /   {}", m.title)))
                })
                .collect();
            for (from, to, id, name) in links {
                d.label(R(l, y, a - 35, 27), &name, 13, 0, MUTED);
                self.hits.push((R(l, y, a - 35, 27), Select(id)));
                self.link_text(d, R(l + a - 27, y, 28, 28), "×", Unlink(from, to));
                y += 28
            }
            y += 18;
            self.button(
                d,
                R(l, y, 117, 31),
                if n.experiment {
                    "转为主线"
                } else {
                    "转为实验"
                },
                Experiment,
                false,
            );
            self.link_text(d, R(l + 137, y, 65, 31), "归档", Archive);
            self.link_text(d, R(l + 211, y, 64, 31), "删除", Delete);
            y += 48;
        } else {
            d.label(R(l, y, a, 50), "选择或新建模块以查看详情", 14, 0, MUTED);
        }
        d.unclip();
        for (r, _) in &mut self.hits[index..] {
            let max_y = (r.1 + r.3).min(end);
            r.1 = r.1.max(start);
            r.3 = max_y - r.1;
        }
        self.max_scroll = (y + self.scroll - end).max(0);
        if self.scroll > self.max_scroll {
            self.scroll = self.max_scroll;
            self.redraw()
        }
        if self.max_scroll > 0 {
            let length = end - start;
            let bar = (length * length / (length + self.max_scroll)).max(26);
            d.fill(R(x + w - 5, start, length.min(3), length), RULE);
            d.fill(
                R(
                    x + w - 5,
                    start + (length - bar) * self.scroll / self.max_scroll,
                    3,
                    bar,
                ),
                FRAME,
            );
        }
        if !self.archive && self.active().is_some() {
            d.fill(R(l, bottom - 63, a, 1), RULE);
            if self
                .active()
                .is_some_and(|n| n.status == model::Status::Done)
            {
                self.button(
                    d,
                    R(l, bottom - 51, a - 2, 36),
                    "复制给 AI 开发",
                    Copy,
                    true,
                );
            } else {
                self.button(d, R(l, bottom - 51, 111, 36), "复制给 AI", Copy, false);
                self.button(
                    d,
                    R(l + 123, bottom - 51, a - 125, 36),
                    if self.g.handoff == Some(self.selected) {
                        "取消交接"
                    } else {
                        "交给 Codex"
                    },
                    Handoff,
                    true,
                );
            }
        }
    }
}
impl App {
    fn navigation_bar(&mut self, d: &mut Draw) {
        let R(x, _, w, _) = self.canvas();
        let right = x + w;
        let available = w - 425;
        self.link_text(
            d,
            R(right - 390, 123, 92, 28),
            "导入源码",
            Edit(Field::ScanPath),
        );
        self.link_text(
            d,
            R(right - 296, 123, 100, 28),
            "一句话建图",
            Ai(Command::Idea),
        );
        self.link_text(
            d,
            R(right - 196, 123, 97, 28),
            "＋ 快照",
            Edit(Field::Snapshot),
        );
        self.link_text(
            d,
            R(right - 98, 123, 98, 28),
            &format!("回放 · {}", self.g.snapshots.len()),
            Replay,
        );
        let count = self.tabs.len() + 1;
        let width = (available / count as i32).min(175);
        for i in 0..count {
            let current = i == self.tab_pos;
            let slot = if i > self.tab_pos { i - 1 } else { i };
            let tab = if current { &*self } else { &self.tabs[slot] };
            let r = R(x + i as i32 * width, 123, width - 2, 28);
            d.fill(r, if current { ACTION } else { SILVER });
            d.label(
                R(r.0 + 6, 123, width - 10, 28),
                &tab.g.name,
                13,
                1,
                if current { PAPER } else { INK },
            );
            if !current {
                self.hits.push((r, Tab(slot)))
            }
        }
        if count > 1 {
            self.link_text(d, R(right - 423, 123, 30, 28), "×", CloseTab)
        }
        for (i, label) in ["地图", "看板", "列表", "时间线"].into_iter().enumerate() {
            let r = R(x + i as i32 * 53, 157, 52, 28);
            d.center(
                r,
                label,
                13,
                1,
                if self.nav.view == i { ACTION } else { INK },
            );
            if self.nav.view == i {
                d.fill(R(r.0, 184, 52, 2), ACTION)
            }
            self.hits.push((r, View(i)));
        }
        self.link_text(
            d,
            R(x + 218, 157, 75, 28),
            if self.nav.focus.is_some() {
                "恢复全图"
            } else {
                "专注"
            },
            Focus,
        );
        if self.nav.focus.is_some() {
            return;
        }
        self.button(
            d,
            R(x + 297, 157, 78, 26),
            if self.nav.box_mode {
                "拖框选取"
            } else {
                "框选分组"
            },
            BoxMode,
            self.nav.box_mode,
        );
        let mut left = x + 385;
        self.link_text(d, R(left, 157, 44, 28), "全图", Back(0));
        left += 45;
        let depth = self.nav.path.len();
        if depth > 0 {
            self.link_text(
                d,
                R(right - 52, 157, 52, 28),
                "改名",
                Edit(Field::RenameGroup),
            );
            let space = right - left - 55;
            let visible = depth.min((space / 76).max(1) as usize);
            for i in depth - visible..depth {
                let label = format!("› {}", self.nav.path[i]);
                let width = (space / visible as i32).min(140);
                self.link_text(d, R(left, 157, width, 28), &label, Back(i + 1));
                left += width;
            }
        }
    }
    fn rows(&mut self, d: &mut Draw) {
        let r @ R(x, y, w, h) = self.canvas();
        let mut nodes = self.nav.project(&self.g).nodes;
        let board = self.nav.view == 1;
        let time = self.nav.view == 3;
        if time {
            nodes.sort_by_key(|n| (n.date.is_empty(), &n.date, n.id))
        }
        let mut counts = [0; 4];
        for n in &nodes {
            counts[if board { n.status as usize } else { 0 }] += 1
        }
        let step = if board { 73 } else { 46 };
        self.nav.limit = (counts.into_iter().max().unwrap() * step + 40 - h).max(0);
        self.nav.offset = self.nav.offset.min(self.nav.limit);
        d.fill(r, 0xe3e5e6);
        if board {
            for (i, s) in model::Status::ALL.into_iter().enumerate() {
                let l = x + i as i32 * (w / 4);
                d.fill(R(l, y, w / 4 - 4, 3), stripe(s));
                d.center(
                    R(l, y + 4, w / 4 - 4, 32),
                    &format!("{}   {}", s.label(), counts[i]),
                    13,
                    1,
                    INK,
                )
            }
        } else {
            d.label(
                R(x + 12, y, 116, 36),
                if time { "计划日期" } else { "模块编号" },
                13,
                1,
                MUTED,
            );
            d.label(R(x + 136, y, w - 240, 36), "类型  /  模块", 13, 1, MUTED);
            d.label(R(x + w - 87, y, 78, 36), "状态", 13, 1, MUTED)
        }
        let mut rows = [0; 4];
        d.clip(R(x, y + 36, w, h - 36));
        for n in nodes {
            let col = if board { n.status as usize } else { 0 };
            let top = y + 36 + rows[col] * step - self.nav.offset;
            rows[col] += 1;
            if top + step <= y + 36 || top >= y + h {
                continue;
            }
            let width = if board { w / 4 } else { w };
            let left = x + col as i32 * width;
            let rect = R(left, top, width - 5, step - 5);
            d.fill(
                rect,
                if self.selected == n.id {
                    0xfff8f1
                } else {
                    0xf8f8f7
                },
            );
            if self.selected == n.id {
                d.border(rect, ACTION)
            }
            d.fill(R(left, top, 3, step - 5), stripe(n.status));
            if board {
                d.label(
                    R(left + 9, top + 4, width - 18, 26),
                    &format!("M-{:03} · {}", n.id, n.category()),
                    12,
                    0,
                    MUTED,
                );
                d.label(R(left + 9, top + 29, width - 18, 30), &n.title, 14, 1, INK);
            } else {
                let key = if time {
                    if n.date.is_empty() {
                        "未排期".into()
                    } else {
                        n.date.clone()
                    }
                } else {
                    format!("M-{:03}", n.id)
                };
                if time {
                    d.fill(R(x + 12, top, 1, step), METAL);
                    d.dot(x + 12, top + 20, 4, stripe(n.status))
                }
                d.label(R(x + 22, top, 110, 41), &key, 13, 0, MUTED);
                d.label(
                    R(x + 136, top, w - 235, 41),
                    &format!("{}  /  {}", n.category(), n.title),
                    14,
                    1,
                    INK,
                );
                d.label(R(x + w - 87, top, 78, 41), n.status.label(), 13, 1, INK)
            }
            let start = top.max(y + 36);
            self.hits.push((
                R(left, start, width - 5, (top + step - 5).min(y + h) - start),
                Row(n.id),
            ))
        }
        d.unclip()
    }
}
impl App {
    fn draw_playback(&mut self, d: &mut Draw) {
        let p = self.timeline.replay.as_ref().unwrap();
        let frame = &self.g.snapshots[p.index];
        let (index, playing, pin) = (p.index, p.playing, p.pin);
        let mut preview = App::new(self.hwnd, self.scale, File::default(), frame.map.clone());
        preview.w = self.w;
        preview.h = self.h;
        preview.panel = false;
        preview.selected = 0;
        preview.fit();
        preview.graph(d, true);
        let date = history_time(frame.at);
        d.label(
            R(24, 20, self.w - 190, 40),
            &format!(
                "历史回放    {} / {}     {}",
                index + 1,
                self.g.snapshots.len(),
                frame.name
            ),
            21,
            1,
            INK,
        );
        d.label(
            R(24, 65, self.w - 60, 32),
            &format!(
                "{}    ·    {} 个模块    ·    {} 条连线    ·    只读",
                date,
                frame.map.nodes.len(),
                frame.map.links.len()
            ),
            14,
            0,
            MUTED,
        );
        let hint = pin
            .map(|i| {
                format!(
                    "对比起点  {}   ·   切换到另一帧后点击对比",
                    self.g.snapshots[i].name
                )
            })
            .unwrap_or_else(|| "默认与当前地图对比，设为起点可比较两帧。".into());
        d.label(R(24, 145, self.w - 48, 34), &hint, 13, 0, MUTED);
        self.button(
            d,
            R(self.w - 160, 24, 134, 34),
            "退出回放",
            ExitReplay,
            true,
        );
        for (i, (title, act)) in [
            ("上一帧", Step(-1)),
            (if playing { "暂停" } else { "播放" }, Play),
            ("下一帧", Step(1)),
            (
                if pin == Some(index) {
                    "取消起点"
                } else {
                    "设为起点"
                },
                Pin,
            ),
            ("对比", Compare),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                d,
                R(24 + i as i32 * 118, 104, 108, 32),
                title,
                act,
                act == Play,
            )
        }
        d.label(
            R(24, self.h - 42, self.w - 48, 34),
            "← / → 切换快照      空格 播放或暂停      Esc 返回当前地图",
            13,
            0,
            MUTED,
        )
    }
}
fn history_time(seconds: u64) -> String {
    let t = seconds.saturating_add(11644473600).saturating_mul(10000000);
    let ft = FILETIME {
        dwLowDateTime: t as _,
        dwHighDateTime: (t >> 32) as _,
    };
    let mut st = SYSTEMTIME::default();
    unsafe {
        windows_sys::Win32::System::Time::FileTimeToSystemTime(&ft, &mut st);
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}
