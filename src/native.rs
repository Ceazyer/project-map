use super::*;
use std::path::PathBuf;
use std::{cell::RefCell, mem::size_of, ptr::null};
use windows_sys::Win32::{
    Graphics::GdiPlus as gp,
    System::{Com::*, DataExchange::*, LibraryLoader::*, Memory::*},
    UI::{
        Controls::{Dialogs::*, EM_SETLIMITTEXT, EM_SETSEL},
        HiDpi::*,
        Input::Pointer::{GetPointerType, POINTER_FLAG_CANCELED},
        Shell::*,
    },
};

thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
const TITLE: &str = "Project Map  /  开发地图";
impl App {
    pub fn project_menu(&mut self) {
        let items = match self.recent.list() {
            Ok(items) => items,
            Err(e) => return self.alert(&format!("无法读取项目列表。{e}")),
        };
        let labels: Vec<_> = items
            .iter()
            .map(|item| {
                let state = if !item.available() {
                    "【失效】"
                } else if self.file.is_current(&item.path) {
                    "【当前】"
                } else {
                    ""
                };
                let label = format!("{state}{}    {}", item.name, item.path.display());
                (
                    state.is_empty(),
                    wide(
                        &label
                            .replace(['\r', '\n', '\t', '\0'], " ")
                            .replace('&', "&&"),
                    ),
                )
            })
            .collect();
        // 1 opens the file picker. Even IDs switch, odd IDs remove the same row.
        let id = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            AppendMenuW(menu, MF_STRING, 1, wide("打开其他项目…").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            if items.is_empty() {
                AppendMenuW(menu, MF_GRAYED, 0, wide("暂无最近项目").as_ptr());
            } else {
                let remove = CreatePopupMenu();
                for (i, (enabled, label)) in labels.iter().enumerate() {
                    let flags = if *enabled { MF_STRING } else { MF_GRAYED };
                    AppendMenuW(menu, flags, 2 * i + 2, label.as_ptr());
                    AppendMenuW(remove, MF_STRING, 2 * i + 3, label.as_ptr());
                }
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                if AppendMenuW(menu, MF_POPUP, remove as usize, wide("从列表移除").as_ptr()) == 0
                {
                    DestroyMenu(remove);
                }
            }
            let mut p = POINT {
                x: (281. * self.scale) as i32,
                y: (49. * self.scale) as i32,
            };
            ClientToScreen(self.hwnd, &mut p);
            let choice = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                p.x,
                p.y,
                0,
                self.hwnd,
                null(),
            );
            DestroyMenu(menu);
            choice as usize
        };
        match id {
            0 => (),
            1 => self.action(Action::Open),
            _ => {
                let path = &items[id / 2 - 1].path;
                if id % 2 == 1 {
                    match self.recent.remove(path) {
                        Ok(()) => self.notify("已从列表移除，项目文件保留"),
                        Err(e) => self.alert(&format!("移除失败。{e}")),
                    }
                } else if let Err(e) = self.switch_project(path.clone()) {
                    self.alert(&format!("无法切换项目，保留当前地图。{e}"));
                }
            }
        }
    }
    pub fn alert(&self, msg: &str) {
        unsafe {
            MessageBoxW(
                self.hwnd,
                wide(msg).as_ptr(),
                wide(TITLE).as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
    pub fn confirm(&self, msg: &str) -> bool {
        unsafe {
            MessageBoxW(
                self.hwnd,
                wide(msg).as_ptr(),
                wide(TITLE).as_ptr(),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            ) == IDYES
        }
    }
    pub fn pick(&self, save: bool, attachment: bool) -> Option<PathBuf> {
        unsafe {
            let mut buf = vec![0u16; 32768];
            let filter = wide(if attachment {
                "所有文件\0*.*\0"
            } else {
                "Project Map 项目 (*.pmap)\0*.pmap\0"
            });
            let ext = wide("pmap");
            let mut dlg = OPENFILENAMEW {
                lStructSize: size_of::<OPENFILENAMEW>() as _,
                hwndOwner: self.hwnd,
                lpstrFilter: filter.as_ptr(),
                lpstrFile: buf.as_mut_ptr(),
                nMaxFile: buf.len() as _,
                lpstrDefExt: if attachment { null() } else { ext.as_ptr() },
                Flags: OFN_EXPLORER
                    | OFN_NOCHANGEDIR
                    | OFN_PATHMUSTEXIST
                    | if save {
                        OFN_OVERWRITEPROMPT
                    } else {
                        OFN_FILEMUSTEXIST
                    },
                ..Default::default()
            };
            let ok = if save {
                GetSaveFileNameW(&mut dlg)
            } else {
                GetOpenFileNameW(&mut dlg)
            };
            if ok == 0 {
                return None;
            }
            let path = PathBuf::from(String::from_utf16_lossy(
                &buf[..buf.iter().position(|&c| c == 0)?],
            ));
            if save
                && !path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("pmap"))
            {
                self.alert("请使用 .pmap 扩展名。");
                return None;
            }
            Some(path)
        }
    }
    pub fn folder(&self) -> Option<PathBuf> {
        unsafe {
            let title = wide("选择要关联的文件夹");
            let mut name = [0u16; 260];
            let mut buf = [0u16; 260];
            let info = BROWSEINFOW {
                hwndOwner: self.hwnd,
                lpszTitle: title.as_ptr(),
                pszDisplayName: name.as_mut_ptr(),
                ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
                ..Default::default()
            };
            let id = SHBrowseForFolderW(&info);
            if id.is_null() {
                return None;
            }
            let ok = SHGetPathFromIDListW(id, buf.as_mut_ptr());
            CoTaskMemFree(id.cast());
            if ok == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0)?]).into())
        }
    }
    pub fn reveal(&self, p: PathBuf) {
        if !p.exists() || !p.is_absolute() {
            self.alert("找不到该本地路径。");
            return;
        }
        if std::process::Command::new("explorer.exe")
            .arg("/select,")
            .arg(p)
            .spawn()
            .is_err()
        {
            self.alert("无法定位文件。");
        }
    }
    pub fn clipboard(&self, text: &str) -> bool {
        unsafe {
            let bytes = wide(&text.replace('\n', "\r\n"));
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len() * 2);
            if h.is_null() {
                return false;
            }
            let ptr = GlobalLock(h) as *mut u16;
            if ptr.is_null() {
                GlobalFree(h);
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            GlobalUnlock(h);
            if OpenClipboard(self.hwnd) == 0 {
                GlobalFree(h);
                return false;
            }
            let ok = EmptyClipboard() != 0 && !SetClipboardData(13, h).is_null();
            CloseClipboard();
            if !ok {
                GlobalFree(h);
            }
            ok
        }
    }
    pub fn edit_box(&self, f: Field) -> R {
        if (self.ai.open && f.multi())
            || matches!(
                f,
                Field::Import
                    | Field::TaskDetails(None)
                    | Field::Corrections
                    | Field::GitInfo
                    | Field::Paths
                    | Field::Comparison
            )
        {
            let w = (self.w - 60).min(760);
            let h = (self.h - 60).min(if f == Field::Profile { 290 } else { 560 });
            return R((self.w - w) / 2, (self.h - h) / 2, w, h);
        }
        let h = if f.multi() { 376 } else { 208 };
        R((self.w - 550) / 2, (self.h - h) / 2, 550, h)
    }
    fn position_edit(&self) {
        if let Some(e) = &self.editor {
            let R(x, y, w, h) = self.edit_box(e.field);
            let px = |v: i32| (self.scale * v as f32).round() as i32;
            unsafe {
                MoveWindow(
                    e.hwnd,
                    px(x + 26),
                    px(y + if e.field.multi() { 91 } else { 100 }),
                    px(w - 52),
                    px(h - if e.field.multi() { 164 } else { 180 }),
                    1,
                );
            }
        }
    }
    pub fn start_editor(&mut self, f: Field) {
        if self.editor.is_some() {
            return;
        }
        let text = match f {
            Field::ScanPath => self
                .file
                .path
                .parent()
                .unwrap_or(std::path::Path::new(""))
                .display()
                .to_string(),
            Field::Rename => self.g.name.clone(),
            Field::RenameGroup => self.nav.path.last().cloned().unwrap_or_default(),
            Field::Snapshot | Field::Group | Field::New | Field::Add => String::new(),
            Field::Search => self.query.clone(),
            _ => {
                let Some(n) = self.active() else { return };
                match f {
                    Field::Corrections => n.corrections.join("\n"),
                    Field::Kind => n.category().into(),
                    Field::Date => n.date.clone(),
                    Field::Title => n.title.clone(),
                    Field::Description => n.description.clone(),
                    Field::Checklist => n.checklist(),
                    Field::TaskDetails(Some(i)) => {
                        let Some(task) = n.tasks.get(i) else { return };
                        task.text.clone()
                    }
                    Field::TaskDetails(None) => n
                        .tasks
                        .iter()
                        .enumerate()
                        .map(|(i, t)| {
                            format!(
                                "{}.  {}  {}",
                                i + 1,
                                if t.done { "已完成" } else { "未完成" },
                                t.text
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                    _ => String::new(),
                }
            }
        };
        self.start_text(f, text);
    }
    pub fn start_text(&mut self, f: Field, text: String) {
        unsafe {
            let hf = font((15. * self.scale).round() as _, 0);
            let style = if f.multi() {
                (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_VSCROLL
            } else {
                (ES_AUTOHSCROLL | if f == Field::Secret { ES_PASSWORD } else { 0 }) as u32
            };
            let child = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide(&text.replace('\n', "\r\n")).as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | style
                    | if matches!(
                        f,
                        Field::Scanning
                            | Field::Output
                            | Field::Proposal
                            | Field::TaskDetails(_)
                            | Field::GitInfo
                            | Field::Paths
                            | Field::Comparison
                    ) {
                        ES_READONLY as u32
                    } else {
                        0
                    },
                0,
                0,
                1,
                1,
                self.hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if child.is_null() {
                DeleteObject(hf);
                self.alert("无法启动文本编辑。");
                return;
            }
            SendMessageW(child, WM_SETFONT, hf as _, 1);
            SendMessageW(
                child,
                EM_SETLIMITTEXT,
                if f == Field::Secret {
                    2049
                } else if f == Field::ScanPath {
                    32767
                } else if matches!(f, Field::Import | Field::Brief) {
                    500_000
                } else if f.multi() {
                    100_000
                } else {
                    200
                },
                0,
            );
            self.editor = Some(Editor {
                hwnd: child,
                font: hf,
                field: f,
            });
            self.position_edit();
            SetFocus(child);
            let at_start = f == Field::Import
                || (self.ai.open && f.multi())
                || matches!(
                    f,
                    Field::TaskDetails(_) | Field::GitInfo | Field::Paths | Field::Comparison
                );
            SendMessageW(
                child,
                EM_SETSEL,
                if at_start {
                    0
                } else if f.multi() {
                    text.encode_utf16().count()
                } else {
                    0
                },
                if at_start { 0 } else { -1 },
            );
        }
    }
    pub fn edit_text(&self) -> String {
        let Some(e) = &self.editor else {
            return String::new();
        };
        unsafe {
            let mut buf = vec![0; GetWindowTextLengthW(e.hwnd) as usize + 1];
            let n = GetWindowTextW(e.hwnd, buf.as_mut_ptr(), buf.len() as _);
            String::from_utf16_lossy(&buf[..n as usize])
        }
    }
    pub fn close_editor(&mut self) {
        if let Some(e) = self.editor.take() {
            unsafe {
                DestroyWindow(e.hwnd);
                DeleteObject(e.font);
                SetFocus(self.hwnd);
            }
        }
    }
    unsafe fn size(&mut self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        if r.right == 0 || r.bottom == 0 {
            return;
        }
        let (w, h) = (self.w, self.h);
        self.scale = GetDpiForWindow(self.hwnd) as f32 / 96.;
        self.w = (r.right as f32 / self.scale).round() as i32;
        self.h = (r.bottom as f32 / self.scale).round() as i32;
        if w == 0 || self.auto_fit {
            self.fit()
        } else {
            self.tx += ((self.w - w) / 2) as f32;
            self.ty += ((self.h - h) / 2) as f32
        }
        self.position_edit();
        self.redraw();
    }
    unsafe fn paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        let hd = BeginPaint(self.hwnd, &mut ps);
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        let size = (r.right, r.bottom, self.scale);
        if let Some(mut buffer) = self
            .buffer
            .take()
            .filter(|b| b.size == size)
            .or_else(|| BackBuffer::new(hd, size, (self.w, self.h)))
        {
            self.draw(&mut buffer.draw);
            BitBlt(hd, 0, 0, r.right, r.bottom, buffer.draw.dc, 0, 0, SRCCOPY);
            self.buffer = Some(buffer);
        } else {
            self.draw(&mut Draw::new(hd, self.scale));
        }
        EndPaint(self.hwnd, &ps);
    }
    unsafe fn message(&mut self, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        let mut point = POINT {
            x: lp as i16 as i32,
            y: (lp >> 16) as i16 as i32,
        };
        if matches!(
            msg,
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED
        ) {
            let id = wp as u16 as u32;
            if msg == WM_POINTERCAPTURECHANGED {
                if !self.touch.tracks(id) {
                    return None;
                }
                self.touch_end(id, true);
            } else {
                ScreenToClient(self.hwnd, &mut point);
                let p = (point.x as f32 / self.scale, point.y as f32 / self.scale);
                if msg == WM_POINTERDOWN {
                    let mut kind = 0;
                    if GetPointerType(id, &mut kind) == 0
                        || kind != PT_TOUCH
                        || !self.touch_begin(id, p)
                    {
                        return None;
                    }
                } else if !self.touch.tracks(id) {
                    return None;
                } else if (wp >> 16) as u32 & POINTER_FLAG_CANCELED != 0 {
                    self.touch_end(id, true);
                } else {
                    self.touch_move(id, p);
                    if msg == WM_POINTERUP {
                        self.touch_end(id, false);
                    }
                }
            }
            self.redraw();
            return Some(0);
        }
        if self.touch.active()
            && matches!(
                msg,
                WM_LBUTTONDOWN
                    | WM_LBUTTONDBLCLK
                    | WM_LBUTTONUP
                    | WM_MOUSEMOVE
                    | WM_MOUSEWHEEL
                    | WM_MOUSEHWHEEL
                    | WM_CAPTURECHANGED
            )
        {
            return Some(0);
        }
        if matches!(msg, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
            ScreenToClient(self.hwnd, &mut point);
        }
        let pos = (
            (point.x as f32 / self.scale) as i32,
            (point.y as f32 / self.scale) as i32,
        );
        match msg {
            WM_SIZE => self.size(),
            WM_PAINT => self.paint(),
            WM_PRINTCLIENT if wp != 0 => self.draw(&mut Draw::new(wp as HDC, self.scale)),
            WM_TIMER if wp == 3 => self.ai_poll(),
            WM_TIMER if wp == 5 => self.poll_scan(),
            WM_TIMER if wp == 4 => self.poll_git(),
            WM_TIMER if wp == 2 => self.history_tick(),
            WM_TIMER if wp == 1 => {
                KillTimer(self.hwnd, 1);
                self.status.clear();
                self.redraw();
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                self.mouse = pos;
                self.down(msg == WM_LBUTTONDBLCLK);
                self.redraw();
            }
            WM_LBUTTONUP => {
                if self.drag.is_some() {
                    self.mouse = pos;
                    self.motion();
                    self.up();
                    ReleaseCapture();
                    self.redraw();
                }
            }
            WM_CAPTURECHANGED => {
                self.drag = None;
                self.moved = None;
                self.redraw();
            }
            WM_MOUSEMOVE => {
                let old = self.hit();
                self.mouse = pos;
                let hit = self.hit();
                let cursor = match (self.drag, hit) {
                    (Some(Drag::Link(_)), _) | (_, Action::Link(_)) => IDC_CROSS,
                    (Some(Drag::Node(..) | Drag::Pan(..)), _) => IDC_SIZEALL,
                    (_, Action::Pan | Action::Nothing) => IDC_ARROW,
                    _ => IDC_HAND,
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                if self.drag.is_some() || old != hit {
                    self.motion();
                    self.redraw();
                }
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                if self.timeline.replay.is_some()
                    || self.ai.open
                    || self.editor.is_some()
                    || self.drag.is_some()
                {
                    return Some(0);
                }
                let delta = (wp >> 16) as i16 as i32;
                if self.canvas().has(pos.0, pos.1) {
                    if self.nav.view != 0 {
                        self.nav.offset = (self.nav.offset - delta / 2).clamp(0, self.nav.limit);
                    } else if msg == WM_MOUSEHWHEEL {
                        self.auto_fit = false;
                        self.tx -= delta as f32 * 0.5;
                    } else {
                        self.zoom_at(pos.0, pos.1, 1.12_f32.powf(delta as f32 / 120.))
                    }
                } else if msg == WM_MOUSEWHEEL && self.panel && pos.0 >= self.w - 340 {
                    self.scroll = (self.scroll - delta / 2).clamp(0, self.max_scroll)
                }
                self.redraw()
            }
            WM_CLOSE => {
                if self.editor.is_some() {
                    self.cancel_edit();
                    self.redraw()
                } else if self.can_leave() && self.tabs.iter_mut().all(App::can_leave) {
                    DestroyWindow(self.hwnd);
                }
            }
            _ => return None,
        }
        Some(0)
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        WM_GETMINMAXINFO => {
            let s = GetDpiForWindow(hwnd).max(96) as i32;
            (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: 1000 * s / 96,
                y: 660 * s / 96,
            };
            return 0;
        }
        WM_DPICHANGED => {
            let r = *(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            return 0;
        }
        _ => {}
    }
    let result = APP.with(|a| a.try_borrow_mut().ok()?.as_mut()?.message(msg, w, l));
    result.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
}
pub unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(null(), COINIT_APARTMENTTHREADED as _);
    let mut token = 0;
    let input = gp::GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    gp::GdiplusStartup(&mut token, &input, null_mut());
    let h = GetModuleHandleW(null());
    let name = wide("ProjectMap.Native");
    let class = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(proc),
        hInstance: h,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: name.as_ptr(),
        hIcon: LoadIconW(h, 101 as *const u16),
        ..Default::default()
    };
    RegisterClassW(&class);
    let dpi = GetDpiForSystem() as i32;
    let w = (1500 * dpi / 96).min(GetSystemMetrics(SM_CXSCREEN) - 48);
    let height = (938 * dpi / 96).min(GetSystemMetrics(SM_CYSCREEN) - 92);
    let hwnd = CreateWindowExW(
        0,
        name.as_ptr(),
        wide(TITLE).as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        w,
        height,
        null_mut(),
        null_mut(),
        h,
        null(),
    );
    if hwnd.is_null() {
        return;
    }
    let (file, g) = storage::startup().unwrap_or_else(|e| {
        MessageBoxW(
            hwnd,
            wide(&format!(
                "无法读取项目，原文件未改动。已进入临时项目。\n{e}"
            ))
            .as_ptr(),
            name.as_ptr(),
            MB_ICONWARNING,
        );
        (File::default(), Graph::new("临时项目".into()))
    });
    let mut app = App::new(hwnd, dpi as f32 / 96., file, g);
    app.remember();
    app.size();
    APP.with(|a| *a.borrow_mut() = Some(app));
    SetTimer(hwnd, 2, 2000, None);
    ShowWindow(hwnd, SW_SHOWNORMAL);
    UpdateWindow(hwnd);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_KEYDOWN {
            let key = msg.wParam as u32;
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let handled = APP.with(|a| {
                let mut state = a.borrow_mut();
                let app = state.as_mut().unwrap();
                if let Some(e) = &app.editor {
                    if ctrl && key == 65 {
                        SendMessageW(e.hwnd, EM_SETSEL, 0, -1);
                        return true;
                    }
                    if key != 27 && (key != 13 || (!ctrl && e.field.multi())) {
                        return false;
                    }
                }
                app.key(key, ctrl, shift);
                app.redraw();
                true
            });
            if handled {
                continue;
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    gp::GdiplusShutdown(token);
    CoUninitialize();
}
