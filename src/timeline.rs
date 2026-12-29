use super::*;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

#[derive(Default)]
pub(super) struct Timeline {
    pub replay: Option<Playback>,
    pub stale: Option<Id>,
    check: Option<Receiver<(Id, bool)>>,
    last_check: Option<(Id, Vec<Option<(std::time::SystemTime, u64)>>)>,
    query: Option<Receiver<(Id, Result<String, String>)>>,
}
pub(super) struct Playback {
    pub index: usize,
    pub pin: Option<usize>,
    pub playing: bool,
}
impl App {
    pub fn open_git(&mut self) {
        if self.timeline.query.is_some() {
            self.notify("正在读取 Git 记录");
            return;
        }
        let Some(n) = self.active().cloned() else {
            return;
        };
        let file = reader(self.file.path.clone());
        let (tx, rx) = channel();
        if std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send((n.id, trace::inspect(&file, &n)));
            })
            .is_err()
        {
            self.alert("无法启动 Git 查询");
            return;
        }
        self.timeline.query = Some(rx);
        self.notify("正在读取 Git 记录…");
        unsafe {
            SetTimer(self.hwnd, 4, 120, None);
        }
    }
    pub fn poll_git(&mut self) {
        let Some(rx) = &self.timeline.query else {
            unsafe {
                KillTimer(self.hwnd, 4);
            }
            return;
        };
        if self.editor.is_some()
            || self.drag.is_some()
            || self.ai.open
            || self.touch.active()
            || self.timeline.replay.is_some()
        {
            return;
        }
        let result = rx.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return;
        }
        self.timeline.query = None;
        unsafe {
            KillTimer(self.hwnd, 4);
        }
        self.status.clear();
        match result {
            Ok((id, res)) if self.selected == id => {
                let text =
                    res.unwrap_or_else(|e| format!("无法读取 Git 记录。地图仍可正常编辑。\n\n{e}"));
                self.start_text(Field::GitInfo, text)
            }
            _ => self.notify("请在目标节点重新打开 Git 记录"),
        }
        self.redraw();
    }
    pub fn invalidate_check(&mut self) {
        self.timeline.check = None;
        self.timeline.last_check = None;
        self.timeline.stale = None;
    }
    pub fn history_tick(&mut self) {
        if let Some(p) = &self.timeline.replay {
            if p.playing && self.editor.is_none() {
                self.playback(Action::Step(1));
                self.redraw()
            }
            return;
        }
        if self.timeline.query.is_some() {
            self.poll_git()
        }
        self.refresh_view(false);
        if let Some(rx) = &self.timeline.check {
            match rx.try_recv() {
                Ok((id, stale)) => {
                    self.timeline.stale = stale.then_some(id);
                    self.redraw()
                }
                Err(TryRecvError::Empty) => return,
                Err(_) => {}
            }
            self.timeline.check = None;
        }
        let Some(n) = self
            .active()
            .filter(|n| {
                n.baseline.is_some()
                    && (!n.files.is_empty()
                        || n.baseline.as_ref().is_some_and(|b| !b.files.is_empty()))
            })
            .cloned()
        else {
            self.invalidate_check();
            return;
        };
        let stamps = n
            .files
            .iter()
            .map(|s| {
                std::fs::metadata(self.file.resolve(s))
                    .ok()
                    .and_then(|m| Some((m.modified().ok()?, m.len())))
            })
            .collect::<Vec<_>>();
        if self
            .timeline
            .last_check
            .as_ref()
            .is_some_and(|(id, last)| *id == n.id && *last == stamps)
        {
            return;
        }
        let id = n.id;
        let file = reader(self.file.path.clone());
        let (tx, rx) = channel();
        if std::thread::Builder::new()
            .spawn(move || {
                let _ = tx.send((n.id, trace::stale(&file, &n)));
            })
            .is_ok()
        {
            self.timeline.last_check = Some((id, stamps));
            self.timeline.check = Some(rx)
        }
    }
    pub fn impact(&mut self) {
        if self.nav.impact.take().is_some() {
            self.fit();
            return;
        }
        let root = self.selected;
        self.back(0);
        self.nav.view = 0;
        self.choose(root, false);
        self.nav.impact = Some(root);
        self.fit();
        self.start_text(Field::Paths, history::paths(&self.g, root))
    }
    pub fn playback(&mut self, a: Action) {
        use Action::*;
        let frames = &self.g.snapshots;
        if a == Replay {
            if frames.is_empty() {
                self.notify("请先创建命名快照");
                return;
            }
            self.timeline.replay = Some(Playback {
                index: 0,
                pin: None,
                playing: false,
            });
            self.hits.clear();
            return;
        }
        let Some(p) = &mut self.timeline.replay else {
            return;
        };
        match a {
            ExitReplay => {
                self.timeline.replay = None;
                self.hits.clear();
            }
            Step(delta) => {
                p.index = p
                    .index
                    .saturating_add_signed(delta as isize)
                    .min(frames.len() - 1);
                if p.index + 1 == frames.len() {
                    p.playing = false
                }
            }
            Play => {
                if p.index + 1 == frames.len() {
                    p.index = 0
                }
                p.playing = !p.playing
            }
            Pin => {
                p.playing = false;
                p.pin = if p.pin == Some(p.index) {
                    None
                } else {
                    Some(p.index)
                }
            }
            Compare => {
                p.playing = false;
                let current = &frames[p.index];
                let (first, last, title) = if let Some(i) = p.pin.filter(|&i| i != p.index) {
                    (
                        &frames[i].map,
                        &current.map,
                        format!("{} → {}", frames[i].name, current.name),
                    )
                } else {
                    (
                        &current.map,
                        &self.g,
                        format!("{} → 当前地图", current.name),
                    )
                };
                let text = format!("{title}\n\n{}", history::compare(first, last));
                self.start_text(Field::Comparison, text);
            }
            _ => {}
        }
    }
}
// A detached reader has no write token and never loads or saves a project.
fn reader(path: PathBuf) -> File {
    let mut file = File::default();
    file.path = path;
    file
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_never_mutates_live_graph_camera_or_disk() {
        let mut g = Graph::new("回放".into());
        let id = g.add("原始".into(), 0, 0, false, None);
        g.snapshot("初始".into()).unwrap();
        g.get_mut(id).unwrap().title = "第二版".into();
        g.snapshot("迭代".into()).unwrap();
        g.get_mut(id).unwrap().title = "当前".into();
        let path = std::env::temp_dir().join(format!("timeline-{}.pmap", std::process::id()));
        let f = File::create(path.clone(), &g).unwrap();
        let original = std::fs::read(&path).unwrap();
        let mut a = App::new(null_mut(), 1., f, g.clone());
        a.w = 1300;
        a.h = 800;
        a.fit();
        a.zoom_at(400, 300, 1.5);
        let camera = (a.tx, a.ty, a.zoom, a.selected);
        a.checkpoint();
        a.action(Action::Replay);
        a.action(Action::Pin);
        a.key(32, false, false);
        a.history_tick();
        let replay = a.timeline.replay.as_ref().unwrap();
        assert_eq!(replay.index, 1);
        assert_eq!(replay.pin, Some(0));
        assert!(!replay.playing);
        a.key(37, false, false);
        assert_eq!(a.timeline.replay.as_ref().unwrap().index, 0);
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            a.draw(&mut Draw::new(dc, 1.));
            DeleteDC(dc);
        }
        assert!(a.hits.iter().all(|(_, act)| matches!(
            act,
            Action::ExitReplay | Action::Step(_) | Action::Play | Action::Pin | Action::Compare
        )));
        a.action(Action::Status(Status::Blocked));
        a.key(46, false, false);
        a.key(90, true, false);
        assert!(!a.refresh(true).unwrap());
        a.key(27, false, false);
        assert!(a.timeline.replay.is_none());
        assert_eq!((a.tx, a.ty, a.zoom, a.selected), camera);
        assert_eq!(a.g, g);
        assert_eq!(a.undo.len(), 1);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        std::fs::remove_file(path).unwrap()
    }
}
