use super::*;
impl App {
    pub(crate) fn switch_project(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        if self.file.is_current(&path) {
            self.refresh(true)?;
            return Ok(());
        }
        if let Some(i) = self.tabs.iter().position(|t| t.file.is_current(&path)) {
            self.tabs[i].refresh(true)?;
            self.activate_tab(i);
            return Ok(());
        }
        if !self.dirty || self.file.path.as_os_str().is_empty() || self.saved() {
            let (file, graph) = File::load(path)?;
            self.replace(file, graph);
        }
        Ok(())
    }

    pub fn relink(&mut self, index: usize, path: &std::path::Path) {
        if !self.active().is_some_and(|n| index < n.files.len()) {
            return;
        }
        let value = self.file.attachment(path);
        self.change(|n| n.files[index] = value)
    }
    pub fn search(&mut self) {
        let matches: Vec<_> = self
            .g
            .visible()
            .filter(|n| {
                format!("M-{:03} {} {}", n.id, n.title, n.description)
                    .to_lowercase()
                    .contains(&self.query)
            })
            .map(|n| n.id)
            .collect();
        if matches.is_empty() {
            self.notify("未找到匹配的模块");
            return;
        }
        let i = matches
            .iter()
            .position(|&id| id == self.selected)
            .map_or(0, |i| (i + 1) % matches.len());
        self.choose(matches[i], true);
        self.notify(&format!(
            "匹配 {} / {}    F3 查找下一个",
            i + 1,
            matches.len()
        ));
    }
    pub fn apply(&mut self) {
        let Some(editor) = &self.editor else { return };
        let field = editor.field;
        if matches!(
            field,
            Field::TaskDetails(_) | Field::GitInfo | Field::Paths | Field::Comparison
        ) {
            self.close_editor();
            return;
        }
        if field == Field::Scanning {
            self.cancel_edit();
            return;
        }
        let value = self.edit_text().trim().replace("\r\n", "\n");
        if matches!(field, Field::Import | Field::ScanPath) {
            let result = if field == Field::Import {
                self.apply_import(&value)
            } else {
                self.start_scan(&value)
            };
            if let Err(e) = result {
                self.alert(&e)
            }
            return;
        }
        if self.ai.open {
            if let Err(e) = self.ai_apply(field, &value, false) {
                self.alert(&e)
            }
            return;
        }
        if field == Field::Date && !navigation::valid_date(&value) {
            self.alert("日期无效，请使用 YYYY-MM-DD");
            return;
        }
        if value.is_empty() && !field.multi() && field != Field::Date {
            self.alert("请输入内容。");
            return;
        }
        if field == Field::Corrections {
            match trace::correction(&self.file, &value) {
                Ok(rules) => {
                    self.close_editor();
                    self.change(|n| n.corrections = rules)
                }
                Err(e) => self.alert(&e),
            }
            return;
        }
        if field == Field::Snapshot {
            if self.g.snapshots.iter().any(|f| f.name == value) {
                self.alert("快照名称已使用");
                return;
            }
            self.close_editor();
            self.checkpoint();
            if let Err(e) = self.g.snapshot(value) {
                self.alert(&e);
                return;
            }
            self.commit();
            self.notify("已创建地图快照");
            return;
        }
        if field == Field::New {
            if self.dirty && !self.file.path.as_os_str().is_empty() && !self.saved() {
                return;
            }
            let Some(path) = self.pick(true, false) else {
                return;
            };
            if self.file.is_current(&path) || self.tabs.iter().any(|t| t.file.is_current(&path)) {
                self.alert("项目已打开");
                return;
            }
            let g = Graph::new(value);
            match File::create(path, &g) {
                Ok(file) => {
                    self.close_editor();
                    self.replace(file, g)
                }
                Err(e) => self.alert(&e),
            }
            return;
        }
        self.close_editor();
        match field {
            Field::Rename => {
                self.checkpoint();
                self.g.name = value;
                self.commit()
            }
            Field::Group | Field::RenameGroup => {
                self.name_group(value, field == Field::RenameGroup)
            }
            Field::Kind => self.change(|n| {
                n.experiment = value == "实验";
                if !n.experiment {
                    n.kind = value
                }
            }),
            Field::Date => self.change(|n| n.date = value),
            Field::Title => self.change(|n| n.title = value),
            Field::Description => self.change(|n| n.description = value),
            Field::Checklist => self.change(|n| {
                n.set_checklist(&value);
                n.reopen_if_pending();
            }),
            Field::Search => {
                self.query = value.to_lowercase();
                self.search()
            }
            Field::Add | Field::Branch | Field::Child => {
                let R(x, y, w, h) = self.canvas();
                let (cx, cy) = self.world(x + w / 2, y + h / 2);
                let (a, b, exp, parent) = if field != Field::Add {
                    let Some(p) = self.active() else { return };
                    (
                        p.x + 352,
                        p.y,
                        field == Field::Branch || p.experiment,
                        Some(p.id),
                    )
                } else {
                    (cx - WIDTH / 2, cy - HEIGHT / 2, false, None)
                };
                self.checkpoint();
                let id = self.g.add(value, a, b, exp, parent);
                self.g.get_mut(id).unwrap().group = self.nav.path.clone();
                self.nav.focus = None;
                self.choose(id, true);
                self.commit();
            }
            _ => {}
        }
    }
    pub fn action(&mut self, a: Action) {
        use Action::*;
        if self.timeline.replay.is_some()
            && !matches!(
                a,
                Step(_) | Play | Pin | Compare | ExitReplay | Cancel | Apply
            )
        {
            return;
        }
        match a {
            BrowseSource => {
                if let Some(path) = self.folder() {
                    self.close_editor();
                    self.start_text(Field::ScanPath, path.display().to_string())
                }
            }
            Git => self.open_git(),
            Impact => self.impact(),
            Replay | Step(_) | Play | Pin | Compare | ExitReplay => self.playback(a),
            Tab(i) => self.activate_tab(i),
            CloseTab => self.close_tab(),
            View(i) => {
                self.nav.view = i;
                self.nav.offset = 0;
                self.nav.box_mode = false
            }
            Row(id) => {
                self.panel = true;
                self.choose(id, false)
            }
            BoxMode => {
                self.nav.box_mode = !self.nav.box_mode;
                self.nav.view = 0;
            }
            Fold(id) => self.fold(id),
            Enter(id) => self.enter(id),
            Back(i) => self.back(i),
            Focus => self.focus_mode(),
            Relocate(i, dir) => {
                if let Some(p) = if dir {
                    self.folder()
                } else {
                    self.pick(false, true)
                } {
                    self.relink(i, &p)
                }
            }
            Ai(c) => {
                if let Err(e) = self.ai_command(c) {
                    self.alert(&e)
                }
            }
            Edit(f) => self.start_editor(f),
            Cancel => self.cancel_edit(),
            Apply => self.apply(),
            Projects => self.project_menu(),
            Open => {
                if let Some(path) = self.pick(false, false) {
                    if let Err(e) = self.switch_project(path) {
                        self.alert(&format!("无法打开项目，保留当前地图。{e}"));
                    }
                }
            }
            SaveAs => {
                self.save_as();
            }
            Save => {
                if self.saved() {
                    self.notify("项目已保存")
                }
            }
            Undo => {
                if let Some(g) = self.undo.pop_back() {
                    self.redo.push(serde_json::to_vec(&self.g).unwrap());
                    self.g = serde_json::from_slice(&g).unwrap();
                    self.commit();
                }
            }
            Redo => {
                if let Some(g) = self.redo.pop() {
                    self.undo.push_back(serde_json::to_vec(&self.g).unwrap());
                    self.g = serde_json::from_slice(&g).unwrap();
                    self.commit();
                }
            }
            Layout => {
                self.checkpoint();
                self.g.layout();
                self.fit();
                self.commit()
            }
            Fit => self.fit(),
            Zoom(d) => {
                let R(x, y, w, h) = self.canvas();
                self.zoom_at(x + w / 2, y + h / 2, 1.18f32.powi(d))
            }
            Panel => {
                self.panel = !self.panel;
                self.fit()
            }
            ArchiveList => {
                self.archive = !self.archive;
                self.panel = true;
                self.scroll = 0;
            }
            Select(id) => self.choose(id, true),
            Handoff => {
                if let Some(n) = self.active() {
                    if n.status == model::Status::Done {
                        self.notify("模块已完成，请先切换状态再交接");
                        return;
                    }
                    let cancel = self.g.handoff == Some(n.id);
                    if !cancel
                        && self.g.handoff.is_some()
                        && !self.confirm("已指定其他模块。要将 Codex 的当前任务改为此模块吗？")
                    {
                        return;
                    }
                    self.checkpoint();
                    self.g.handoff = if cancel { None } else { Some(self.selected) };
                    self.commit();
                    if !self.dirty {
                        self.notify(if cancel {
                            "已取消任务指定"
                        } else {
                            "已指定任务。在本项目的 Codex 中说“读取并处理交接任务”"
                        })
                    }
                }
            }
            Status(model::Status::Done) if self.active().is_some_and(Node::has_pending) => {
                self.notify("仍有未完成待办，请先核对清单再标记完成")
            }
            Status(model::Status::Done) => {
                if let Some(n) = self.active() {
                    let base = trace::baseline(&self.file, n);
                    self.change(|n| {
                        n.status = model::Status::Done;
                        n.baseline = Some(base)
                    });
                }
            }
            Status(s) => self.change(|n| n.status = s),
            Toggle(i) => self.change(|n| {
                if let Some(t) = n.tasks.get_mut(i) {
                    t.done = !t.done;
                    n.reopen_if_pending();
                }
            }),
            Attach(dir) => {
                if let Some(path) = if dir {
                    self.folder()
                } else {
                    self.pick(false, true)
                } {
                    if !self
                        .active()
                        .is_some_and(|n| n.files.iter().any(|s| self.file.resolve(s) == path))
                    {
                        let s = self.file.attachment(&path);
                        self.change(|n| n.files.push(s))
                    }
                }
            }
            Detach(i) => self.change(|n| {
                if i < n.files.len() {
                    n.files.remove(i);
                }
            }),
            Locate(i) => {
                if let Some(path) = self.active().and_then(|n| n.files.get(i)) {
                    self.reveal(self.file.resolve(path))
                }
            }
            Reveal => self.reveal(self.file.path.clone()),
            Unlink(a, b) => {
                self.checkpoint();
                self.g.links.retain(|&e| e != (a, b));
                self.commit()
            }
            Experiment => self.change(|n| n.experiment = !n.experiment),
            Archive => self.change(|n| n.archived = true),
            Restore(id) => {
                self.checkpoint();
                if let Some(n) = self.g.get_mut(id) {
                    n.archived = false
                }
                self.choose(id, true);
                self.commit()
            }
            Delete => {
                if self.active().is_some()
                    && self.confirm("删除选中模块和相关连线？不会删除关联的本地文件。")
                {
                    self.checkpoint();
                    self.g.remove(self.selected);
                    self.commit()
                }
            }
            Copy => {
                if let Some(n) = self.active() {
                    let mut prompt = self.g.prompt(n.id);
                    if let Some(base) = self.file.path.parent().filter(|_| {
                        n.files
                            .iter()
                            .any(|p| std::path::Path::new(p).is_relative())
                    }) {
                        prompt.push_str(&format!(
                            "\n\n相对路径基于项目地图目录 `{}`。",
                            base.display()
                        ));
                    }
                    if self.clipboard(&prompt) {
                        self.notify("开发任务已复制，可粘贴到 AI 编程工具")
                    } else {
                        self.alert("剪贴板当前不可用。")
                    }
                }
            }
            Help => self.alert(include_str!("help.txt")),
            _ => {}
        }
    }
}
