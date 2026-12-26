use super::*;
impl App {
    pub fn map_transform(&self) -> (R, f32, f32, f32) {
        let R(x, y, _, h) = self.canvas();
        let r = R(x + 16, y + h - 111, 152, 94);
        let R(a, b, w, d) = self.bounds();
        let z = (130. / w as f32).min(74. / d as f32);
        (
            r,
            z,
            (r.0 + 76) as f32 - (a + w / 2) as f32 * z,
            (r.1 + 47) as f32 - (b + d / 2) as f32 * z,
        )
    }
    pub fn map_pan(&mut self) {
        let (_, z, a, b) = self.map_transform();
        self.auto_fit = false;
        self.center((self.mouse.0 as f32 - a) / z, (self.mouse.1 as f32 - b) / z);
    }
    pub fn down(&mut self, double: bool) {
        let (x, y) = self.mouse;
        let action = self.hit();
        if self.editor.is_some() {
            if matches!(
                action,
                Action::Cancel
                    | Action::Apply
                    | Action::Ai(Command::Handoff | Command::Scope | Command::CopyBrief)
            ) {
                self.action(action)
            }
            return;
        }
        if self.ai.open && !matches!(action, Action::Ai(_)) {
            return;
        }
        match action {
            Action::Pan => self.drag = Some(Drag::Pan(x as f32 - self.tx, y as f32 - self.ty)),
            Action::Map => {
                self.map_pan();
                self.drag = Some(Drag::Map)
            }
            Action::Link(id) => self.drag = Some(Drag::Link(id)),
            Action::Select(id) if self.canvas().has(x, y) => {
                self.choose(id, false);
                if double {
                    self.start_editor(Field::Title);
                    return;
                }
                let (a, b) = self.world(x, y);
                if let Some(n) = self.active() {
                    self.drag = Some(Drag::Node(id, a - n.x, b - n.y))
                }
            }
            _ => self.action(action),
        }
        if self.drag.is_some() {
            unsafe {
                SetCapture(self.hwnd);
            }
        }
    }
    pub fn motion(&mut self) {
        let (x, y) = self.mouse;
        match self.drag {
            Some(Drag::Pan(a, b)) => {
                self.auto_fit = false;
                self.tx = x as f32 - a;
                self.ty = y as f32 - b
            }
            Some(Drag::Node(_, a, b)) => {
                let (i, j) = self.world(x, y);
                self.moved = Some((i - a, j - b))
            }
            Some(Drag::Map) => self.map_pan(),
            _ => {}
        }
    }
    pub fn up(&mut self) {
        match self.drag.take() {
            Some(Drag::Node(id, _, _)) => {
                if let Some((x, y)) = self.moved.take() {
                    if self.g.get(id).is_some_and(|n| n.x != x || n.y != y) {
                        self.auto_fit = false;
                        self.change(|n| {
                            n.x = x;
                            n.y = y
                        })
                    }
                }
            }
            Some(Drag::Link(a)) => {
                let (x, y) = self.world(self.mouse.0, self.mouse.1);
                let to = self
                    .g
                    .visible()
                    .filter(|n| R(n.x, n.y, WIDTH, HEIGHT).inset(-10).has(x, y))
                    .map(|n| n.id)
                    .last();
                if let Some(b) = to.filter(|_| self.canvas().has(self.mouse.0, self.mouse.1)) {
                    let mut g = self.g.clone();
                    match g.connect(a, b) {
                        Ok(()) => {
                            self.checkpoint();
                            self.g = g;
                            self.choose(b, false);
                            self.commit()
                        }
                        Err(e) => self.notify(&e),
                    }
                } else {
                    self.notify("从右侧端口拖到目标模块即可建立依赖")
                }
            }
            _ => {}
        }
        unsafe {
            ReleaseCapture();
        }
    }
    pub fn key(&mut self, key: u32, ctrl: bool, shift: bool) {
        use Action::*;
        if key == 27 {
            if self.ai.open && self.editor.is_none() {
                self.action(Ai(Command::Close));
                return;
            }
            self.cancel_edit();
            self.drag = None;
            self.moved = None;
            unsafe {
                ReleaseCapture();
            }
            return;
        }
        if self.drag.is_some() {
            return;
        }
        if let Some(e) = &self.editor {
            if key == 13 && (ctrl || !e.field.multi()) {
                self.apply()
            }
            return;
        }
        if self.ai.open {
            return;
        }
        let action = if ctrl {
            match key {
                78 => Edit(Field::New),
                79 => Open,
                83 if shift => SaveAs,
                83 => Save,
                70 => Edit(Field::Search),
                90 if shift => Redo,
                90 => Undo,
                89 => Redo,
                _ => Nothing,
            }
        } else {
            match key {
                46 if !self.archive => Delete,
                78 => Edit(Field::Add),
                70 => Fit,
                112 => Help,
                113 => Edit(Field::Title),
                116 => {
                    self.refresh_view(true);
                    return;
                }
                114 if !self.query.is_empty() => {
                    self.search();
                    return;
                }
                187 | 107 => Zoom(1),
                189 | 109 => Zoom(-1),
                _ => Nothing,
            }
        };
        self.action(action)
    }
}
