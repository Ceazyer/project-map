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
        self.header(d);
        self.graph(d);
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
            d.label(R(x + 22, y + 44, w - 44, 28), hint, 13, 0, MUTED);
            let area = R(x + 20, y + 82, w - 40, h - 150);
            d.fill(area, 0xffffff);
            d.border(area, ACTION);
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
        d.label(R(294, 13, 150, 36), "开发地图", 15, 0, MUTED);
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
    fn graph(&mut self, d: &mut Draw) {
        let r = self.canvas();
        let R(x, y, w, h) = r;
        self.hits.push((r, Pan));
        d.clip(r);
        let step = (24. * self.zoom).round().max(13.) as i32;
        let mut i = x + (self.tx as i32 - x).rem_euclid(step);
        while i < x + w {
            let mut j = y + (self.ty as i32 - y).rem_euclid(step);
            while j < y + h {
                d.fill(R(i, j, 1, 1), 0xb2b8be);
                j += step
            }
            i += step
        }
        let z = self.zoom;
        let mut positions = HashMap::new();
        let experiment_focus = self.active().is_some_and(|n| n.experiment);
        let mut nodes: Vec<_> = self.g.visible().collect();
        nodes.sort_by_key(|n| n.id == self.selected);
        let node_w = ((WIDTH as f32 * z).round() as i32).max(1);
        let node_h = ((HEIGHT as f32 * z).round() as i32).max(1);
        let first_card_hit = self.hits.len();
        for n in &nodes {
            let (a, b) = if n.id == self.selected {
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
            for &(a, b) in &self.g.links {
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
                    let active = a == self.selected || b == self.selected;
                    let color = if active {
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
                card(d, n, rect, z, n.id == self.selected, over);
                self.hits.push((rect, Select(n.id)));
                if z >= 0.36 {
                    self.hits
                        .push((R(a + node_w - 11, b + node_h / 2 - 11, 22, 22), Link(n.id)));
                }
            }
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
            if matches!(action, Select(_) | Link(_)) {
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
            for n in self.g.visible() {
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
    if n.experiment {
        d.label(rel(88, 9, 97, 25), "实验分支", px(12), 0, FOCUS);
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
            y += 49;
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
                self.hits.push((r, Toggle(i)));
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
                y += 29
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
