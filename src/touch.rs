use super::*;
use std::time::Instant;

type Point = (f32, f32);

#[derive(Default)]
pub(super) struct Touch {
    fingers: Vec<(u32, Point)>,
    start: Point,
    target: Option<Action>,
    panel: bool,
    scroll: i32,
    last_tap: Option<(Id, Point, Instant)>,
}

fn distance(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn pixel(p: Point) -> (i32, i32) {
    (p.0.round() as i32, p.1.round() as i32)
}

impl Touch {
    pub fn active(&self) -> bool {
        !self.fingers.is_empty()
    }
    pub fn tracks(&self, id: u32) -> bool {
        self.fingers.iter().any(|f| f.0 == id)
    }
    fn pair(&self) -> (Point, f32) {
        let a = self.fingers[0].1;
        let b = self.fingers[1].1;
        (
            ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5),
            distance(a, b).max(12.),
        )
    }
}

impl App {
    pub fn touch_begin(&mut self, id: u32, p: Point) -> bool {
        if self.timeline.replay.is_some() {
            return false;
        }
        if self.touch.tracks(id) {
            return true;
        }
        if !self.touch.active() {
            let (x, y) = pixel(p);
            let panel = self.panel && x >= self.w - 340 && y >= 123 && y < self.h - 47;
            if self.editor.is_some()
                || self.ai.open
                || self.drag.is_some()
                || !(panel || self.canvas().has(x, y))
            {
                return false;
            }
            self.mouse = (x, y);
            self.touch.panel = panel;
            self.touch.scroll = self.scroll;
            self.touch.start = p;
            self.touch.target = Some(self.hit());
        } else {
            // A second contact cancels any uncommitted card or link preview.
            self.drag = None;
            self.moved = None;
            self.touch.target = None;
            self.touch.last_tap = None;
        }
        self.touch.fingers.push((id, p));
        true
    }

    pub fn touch_move(&mut self, id: u32, p: Point) {
        let Some(i) = self.touch.fingers.iter().position(|f| f.0 == id) else {
            return;
        };
        let old = self.touch.fingers[i].1;
        if old == p {
            return;
        }
        if self.touch.fingers.len() >= 2 {
            let (from, span) = self.touch.pair();
            self.touch.fingers[i].1 = p;
            if !self.touch.panel && self.nav.view == 0 && i < 2 {
                let (to, next) = self.touch.pair();
                self.transform(from, to, next / span);
            }
            return;
        }
        self.touch.fingers[i].1 = p;
        let start = self.touch.start;
        if !self.touch.panel && self.nav.view != 0 {
            if distance(start, p) >= 7. || self.touch.target.is_none() {
                self.touch.target = None;
                self.nav.offset =
                    (self.nav.offset + (old.1 - p.1).round() as i32).clamp(0, self.nav.limit);
            }
            return;
        }
        if let Some(action) = self.touch.target {
            if distance(start, p) < 7. {
                return;
            }
            self.touch.target = None;
            self.touch.last_tap = None;
            if !self.touch.panel {
                let (x, y) = pixel(start);
                self.drag = match action {
                    _ if self.nav.box_mode => Some(Drag::Box(x, y)),
                    Action::Select(id) => Some(Drag::Node(id, x, y)),
                    Action::Link(id) => Some(Drag::Link(id)),
                    Action::Map => Some(Drag::Map),
                    _ => None,
                };
                if self.drag.is_none() {
                    self.transform(start, p, 1.);
                    return;
                }
            }
        }
        self.mouse = pixel(p);
        if self.touch.panel {
            self.scroll =
                (self.touch.scroll + (start.1 - p.1).round() as i32).clamp(0, self.max_scroll);
        } else if self.drag.is_some() {
            self.motion();
        } else {
            self.transform(old, p, 1.);
        }
    }

    pub fn touch_end(&mut self, id: u32, cancelled: bool) {
        let Some(i) = self.touch.fingers.iter().position(|f| f.0 == id) else {
            return;
        };
        self.touch.fingers.remove(i);
        if cancelled {
            self.drag = None;
            self.moved = None;
            self.touch.target = None;
            self.touch.last_tap = None;
        }
        if let Some(&(_, p)) = self.touch.fingers.first() {
            self.touch.start = p;
            self.touch.scroll = self.scroll;
            return;
        }
        if let Some(target) = self.touch.target.take() {
            let start = self.touch.start;
            self.mouse = pixel(start);
            let last = self.touch.last_tap.take();
            match target {
                Action::Select(node) | Action::Enter(node) if !self.touch.panel => {
                    self.choose(node, false);
                    if last.is_some_and(|(n, p, t)| {
                        n == node && distance(p, start) < 20. && t.elapsed().as_millis() < 400
                    }) {
                        self.double_card(node);
                    } else {
                        self.touch.last_tap = Some((node, start, Instant::now()));
                    }
                }
                Action::Map => self.map_pan(),
                Action::Link(_) | Action::Pan => (),
                other => self.action(other),
            }
        } else if self.drag.is_some() {
            if let Some(Drag::Node(node, ..)) = self.drag {
                self.choose(node, false);
            }
            self.up();
        }
    }
}
