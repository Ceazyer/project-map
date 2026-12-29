use super::*;
use project_map::{import::Draft, scan};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, TryRecvError},
        Arc,
    },
};

#[derive(Default)]
pub(super) struct Generation {
    pending: Option<Receiver<Result<Draft, String>>>,
    cancel: Arc<AtomicBool>,
    draft: Option<Draft>,
}
impl App {
    pub fn cancel_generation(&mut self) {
        if self.generation.pending.take().is_some() {
            self.generation.cancel.store(true, Ordering::Relaxed);
            unsafe {
                KillTimer(self.hwnd, 5);
            }
        }
        self.generation.draft = None;
    }
    pub fn start_scan(&mut self, value: &str) -> Result<(), String> {
        let root = PathBuf::from(value.trim_matches('"'));
        if !root.is_absolute() {
            return Err("请输入完整目录路径，或点击浏览目录。".into());
        }
        let path = self.file.path.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = cancel.clone();
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send(scan::scan(&root, &path, &worker));
            })
            .map_err(|_| "无法启动扫描线程")?;
        self.generation.cancel = cancel;
        self.generation.pending = Some(rx);
        self.close_editor();
        self.start_text(Field::Scanning, value.into());
        unsafe {
            SetTimer(self.hwnd, 5, 100, None);
        }
        Ok(())
    }
    pub fn poll_scan(&mut self) {
        let Some(rx) = &self.generation.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(r) => r,
            Err(_) => Err("扫描意外中止".into()),
        };
        let path = self.edit_text();
        self.cancel_generation();
        self.close_editor();
        if let Err(e) = result.and_then(|draft| self.preview_import(draft)) {
            self.alert(&e);
            self.start_text(Field::ScanPath, path)
        }
        self.redraw()
    }
    pub fn preview_import(&mut self, draft: Draft) -> Result<(), String> {
        let text = draft.preview(&self.g)?;
        self.ai.open = false;
        self.generation.draft = Some(draft);
        self.start_text(Field::Import, text);
        Ok(())
    }
    pub fn apply_import(&mut self, value: &str) -> Result<(), String> {
        let draft = self
            .generation
            .draft
            .as_ref()
            .ok_or("预览已过期，请重新生成")?;
        let next = draft.prepare(&self.g, value)?;
        if next == self.g {
            self.close_editor();
            self.cancel_generation();
            self.notify("地图已是最新，无需重复导入");
            return Ok(());
        }
        let added = next.nodes.len() - self.g.nodes.len();
        let updated = self
            .g
            .nodes
            .iter()
            .zip(&next.nodes)
            .filter(|(a, b)| a != b)
            .count();
        let links = next.links.len() - self.g.links.len();
        if !self.confirm(&format!("写入「{}」？\n新增 {added} 个模块，更新 {updated} 个模块，新增 {links} 条连线。\n保留已有节点的状态、待办和回执。取消可继续编辑预览。",self.g.name)){return Ok(())}
        if self.file.path.as_os_str().is_empty() {
            let Some(path) = self.pick(true, false) else {
                return Ok(());
            };
            if self.tabs.iter().any(|t| t.file.is_current(&path)) {
                return Err("项目已在其他标签打开".into());
            }
            self.file = File::create(path, &next)?;
            self.remember();
        } else {
            self.file
                .write(&next)
                .map_err(|e| format!("{e}\n预览已保留。外部修改后请重新读取项目再生成。"))?;
        }
        self.checkpoint();
        self.g = next;
        self.dirty = false;
        self.refresh_failed = false;
        self.invalidate_check();
        self.close_editor();
        self.cancel_generation();
        self.back(0);
        self.nav.view = 0;
        self.nav.offset = 0;
        if let Some(n) = self
            .g
            .nodes
            .iter()
            .rev()
            .find(|n| !n.archived && n.imported.is_some())
        {
            self.choose(n.id, false)
        }
        self.fit();
        self.notify(&format!(
            "已新增 {added} 个模块、{links} 条连线，更新 {updated} 个模块 · Ctrl + Z 撤销"
        ));
        Ok(())
    }
}
