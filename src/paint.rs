use crate::{model::Status, wide};
use std::{collections::HashMap, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus as gp},
};

pub const INK: u32 = 0x292b31;
pub const MUTED: u32 = 0x555d65;
pub const METAL: u32 = 0xaeb3b9;
pub const RULE: u32 = 0xbfc3c7;
pub const FRAME: u32 = 0x848890;
pub const PRESS: u32 = 0x697079;
pub const SILVER: u32 = 0xeeecec;
pub const PAPER: u32 = 0xf2eeec;
pub const ACTION: u32 = 0x895b5b;
pub const FOCUS: u32 = 0x874441;
pub const RED: u32 = 0x973e36;
pub const GREEN: u32 = 0x2fae60;
pub fn lamp(s: Status) -> u32 {
    [0x9299a3, 0xdca52b, GREEN, 0xd14b43][s as usize]
}
pub fn stripe(s: Status) -> u32 {
    [0x9299a3, 0xb47c26, 0x448568, 0xb74940][s as usize]
}
fn bgr(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
pub fn blend(a: u32, b: u32, v: i32) -> u32 {
    let mut c = 0;
    for i in [0, 8, 16] {
        c |= ((((a >> i) & 255) * (256 - v) as u32 + ((b >> i) & 255) * v as u32) >> 8) << i;
    }
    c
}
#[derive(Clone, Copy, Default, Debug)]
pub struct R(pub i32, pub i32, pub i32, pub i32);
impl R {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    pub fn inset(self, d: i32) -> Self {
        Self(self.0 + d, self.1 + d, self.2 - 2 * d, self.3 - 2 * d)
    }
}
pub fn font(height: i32, style: i32) -> HFONT {
    let face = match style {
        2 => "Consolas",
        3 => "Bahnschrift",
        4 => "Segoe MDL2 Assets",
        _ => "Microsoft YaHei UI",
    };
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            if style == 1 { 700 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            0,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            wide(face).as_ptr(),
        )
    }
}
// Keep the compatible bitmap selected for its lifetime. Deleting the memory
// DC first releases its selection so the bitmap can then be deleted.
struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
}
impl Bitmap {
    unsafe fn new(source: HDC, w: i32, h: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(source);
        if dc.is_null() {
            return None;
        }
        let bitmap = CreateCompatibleBitmap(source, w, h);
        let result = Self { dc, bitmap };
        if bitmap.is_null() || SelectObject(dc, bitmap).is_null() {
            return None;
        }
        Some(result)
    }
}
impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}
pub struct BackBuffer {
    pub size: (i32, i32, f32),
    pub draw: Draw,
    _frame: Bitmap,
}
impl BackBuffer {
    pub unsafe fn new(source: HDC, size: (i32, i32, f32), logical: (i32, i32)) -> Option<Self> {
        let (w, h, scale) = size;
        let frame = Bitmap::new(source, w, h)?;
        let mut draw = Draw::new(frame.dc, scale);
        if let Some(bg) = Bitmap::new(source, w, h) {
            Draw::new(bg.dc, scale).surface(logical.0, logical.1);
            draw.background = Some((bg, w, h));
        }
        Some(Self {
            size,
            draw,
            _frame: frame,
        })
    }
}
struct Thumbnail {
    stamp: std::time::SystemTime,
    bitmap: Bitmap,
    size: (i32, i32),
}
pub struct Draw {
    previews: HashMap<std::path::PathBuf, Thumbnail>,
    pub dc: HDC,
    background: Option<(Bitmap, i32, i32)>,
    scale: f32,
    fonts: HashMap<(i32, i32), HFONT>,
}
impl Drop for Draw {
    fn drop(&mut self) {
        for f in self.fonts.values() {
            unsafe {
                DeleteObject(*f);
            }
        }
    }
}
impl Draw {
    pub fn new(dc: HDC, scale: f32) -> Self {
        unsafe {
            SetBkMode(dc, TRANSPARENT as _);
        }
        Self {
            dc,
            previews: HashMap::new(),
            background: None,
            scale,
            fonts: HashMap::new(),
        }
    }
    pub fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn rect(&self, R(x, y, w, h): R) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    pub fn fill(&self, r: R, c: u32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(c));
            FillRect(self.dc, &self.rect(r), GetStockObject(DC_BRUSH));
        }
    }
    pub fn border(&self, r: R, c: u32) {
        unsafe {
            SetDCBrushColor(self.dc, bgr(c));
            FrameRect(self.dc, &self.rect(r), GetStockObject(DC_BRUSH));
        }
    }
    pub fn clip(&self, r: R) {
        let a = self.rect(r);
        unsafe {
            SaveDC(self.dc);
            IntersectClipRect(self.dc, a.left, a.top, a.right, a.bottom);
        }
    }
    pub fn unclip(&self) {
        unsafe {
            RestoreDC(self.dc, -1);
        }
    }
    pub fn frame(&self, R(x, y, w, h): R, len: i32, c: u32) {
        for i in [x, x + w - 1] {
            for j in [y, y + h - 1] {
                self.fill(R(i, if j == y { j } else { j + 1 - len }, 1, len), c);
                self.fill(R(if i == x { i } else { i + 1 - len }, j, len, 1), c);
            }
        }
    }
    pub fn dot(&self, x: i32, y: i32, r: i32, c: u32) {
        unsafe {
            let brush = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(self.dc, bgr(c));
            Ellipse(
                self.dc,
                self.px(x - r),
                self.px(y - r),
                self.px(x + r) + 1,
                self.px(y + r) + 1,
            );
            SelectObject(self.dc, pen);
            SelectObject(self.dc, brush);
        }
    }
    pub fn text(&mut self, r: R, s: &str, size: i32, style: i32, c: u32, flags: u32) -> i32 {
        let h = self.px(size).max(6);
        let f = self
            .fonts
            .entry((h, style))
            .or_insert_with(|| font(h, style));
        let s = wide(s);
        unsafe {
            let old = SelectObject(self.dc, *f);
            SetTextColor(self.dc, bgr(c));
            let height = DrawTextW(
                self.dc,
                s.as_ptr(),
                -1,
                &mut self.rect(r),
                flags | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
            (height as f32 / self.scale).ceil() as i32
        }
    }
    pub fn label(&mut self, r: R, s: &str, size: i32, style: i32, c: u32) {
        self.text(
            r,
            s,
            size,
            style,
            c,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
    pub fn center(&mut self, r: R, s: &str, size: i32, style: i32, c: u32) {
        self.text(r, s, size, style, c, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
    }
    pub fn icon(&mut self, x: i32, y: i32, s: char, size: i32, c: u32) {
        self.center(
            R(x - size, y - size, size * 2, size * 2),
            &s.to_string(),
            size,
            4,
            c,
        );
    }
    pub fn curve(&self, from: (i32, i32), to: (i32, i32), c: u32, dashed: bool, active: bool) {
        // Auto-layout produces long runs of straight links. Avoid creating a GDI+
        // graphics object and pen per edge for these, especially in overview mode.
        if !dashed && from.1 == to.1 && from.0 < to.0 {
            let height = if active { 2 } else { 1 };
            self.fill(R(from.0, from.1 - height / 2, to.0 - from.0, height), c);
            return;
        }
        unsafe {
            let mut g = null_mut();
            let mut pen = null_mut();
            gp::GdipCreateFromHDC(self.dc, &mut g);
            gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
            gp::GdipCreatePen1(
                0xff000000 | c,
                if active { 2.25 } else { 1.45 } * self.scale,
                gp::UnitPixel,
                &mut pen,
            );
            if dashed {
                gp::GdipSetPenDashStyle(pen, gp::DashStyleDash);
            }
            let (x, y) = (self.px(from.0) as f32, self.px(from.1) as f32);
            let (a, b) = (self.px(to.0) as f32, self.px(to.1) as f32);
            let dx = if a > x {
                (a - x) * 0.5
            } else {
                ((x - a) * 0.5).max(40. * self.scale)
            };
            gp::GdipDrawBezier(g, pen, x, y, x + dx, y, a - dx, b, a, b);
            gp::GdipDeletePen(pen);
            gp::GdipDeleteGraphics(g);
        }
    }
}
impl Draw {
    // Approximate the ZIP LAB silver gradient with a small, fixed-size mesh.
    pub fn surface(&self, w: i32, h: i32) {
        if let Some((bg, width, height)) = &self.background {
            unsafe {
                BitBlt(self.dc, 0, 0, *width, *height, bg.dc, 0, 0, SRCCOPY);
            }
            return;
        }
        const N: u32 = 16;
        let mut v = Vec::with_capacity(289);
        let mut t = Vec::with_capacity(512);
        for row in 0..=N {
            for col in 0..=N {
                let (x, y) = (col as f32 / N as f32, row as f32 / N as f32);
                let light = |cx: f32, cy: f32, rx: f32, ry: f32| {
                    let r = ((x - cx) / rx).hypot((y - cy) / ry);
                    ((1. - r).clamp(0., 1.) * 256.) as i32
                };
                let b = (x * 0.35 + y * 0.65) * 256.;
                let base = if b < 128. {
                    blend(0xe0e2e4, 0xe9e8e8, (b * 2.) as _)
                } else {
                    blend(0xe9e8e8, 0xd2d5d9, ((b - 128.) * 2.) as _)
                };
                let c = blend(
                    blend(base, 0xc6cdd1, light(0.9, 0.13, 0.57, 0.27)),
                    0xf2eeec,
                    light(0., 0.02, 0.55, 0.3),
                );
                v.push(TRIVERTEX {
                    x: (self.px(w + 1) as f32 * x) as _,
                    y: (self.px(h + 1) as f32 * y) as _,
                    Red: ((c >> 16) * 256) as _,
                    Green: (((c >> 8) & 255) * 256) as _,
                    Blue: ((c & 255) * 256) as _,
                    Alpha: 0,
                });
                if row > 0 && col > 0 {
                    let i = row * (N + 1) + col;
                    t.push(GRADIENT_TRIANGLE {
                        Vertex1: i,
                        Vertex2: i - 1,
                        Vertex3: i - N - 1,
                    });
                    t.push(GRADIENT_TRIANGLE {
                        Vertex1: i - 1,
                        Vertex2: i - N - 2,
                        Vertex3: i - N - 1,
                    });
                }
            }
        }
        unsafe {
            GdiGradientFill(
                self.dc,
                v.as_ptr(),
                v.len() as _,
                t.as_ptr().cast(),
                t.len() as _,
                GRADIENT_FILL_TRIANGLE,
            );
        }
    }
    pub fn veil(&self, r: R, alpha: u32) {
        unsafe {
            let mut g = null_mut();
            let mut brush = null_mut();
            gp::GdipCreateFromHDC(self.dc, &mut g);
            gp::GdipCreateSolidFill((alpha << 24) | 0xe4e5e6, &mut brush);
            let a = self.rect(r);
            gp::GdipFillRectangleI(
                g,
                brush.cast(),
                a.left,
                a.top,
                a.right - a.left,
                a.bottom - a.top,
            );
            gp::GdipDeleteBrush(brush.cast());
            gp::GdipDeleteGraphics(g);
        }
    }
}
impl Draw {
    pub fn preview(&mut self, path: &std::path::Path, r: R) -> bool {
        let Ok(stamp) = std::fs::metadata(path).and_then(|m| m.modified()) else {
            return false;
        };
        let size = (self.px(r.2), self.px(r.3));
        if !self
            .previews
            .get(path)
            .is_some_and(|t| t.stamp == stamp && t.size == size)
        {
            let Some(bitmap) = (unsafe { Bitmap::new(self.dc, size.0, size.1) }) else {
                return false;
            };
            let target = Draw::new(bitmap.dc, self.scale);
            let area = R(0, 0, r.2, r.3);
            target.fill(area, SILVER);
            if !target.decode_image(path, area) {
                return false;
            }
            // Cache only the scaled pixels, releasing GDI+ file handles before returning.
            if self.previews.len() >= 12 {
                self.previews.clear()
            }
            self.previews.insert(
                path.into(),
                Thumbnail {
                    stamp,
                    bitmap,
                    size,
                },
            );
        }
        unsafe {
            BitBlt(
                self.dc,
                self.px(r.0),
                self.px(r.1),
                size.0,
                size.1,
                self.previews[path].bitmap.dc,
                0,
                0,
                SRCCOPY,
            ) != 0
        }
    }
    fn decode_image(&self, path: &std::path::Path, r: R) -> bool {
        unsafe {
            let mut img = null_mut();
            if gp::GdipLoadImageFromFile(wide(&path.to_string_lossy()).as_ptr(), &mut img) != 0 {
                return false;
            }
            let (mut w, mut h) = (0, 0);
            gp::GdipGetImageWidth(img, &mut w);
            gp::GdipGetImageHeight(img, &mut h);
            let mut g = null_mut();
            let mut ok = false;
            if w > 0 && h > 0 && gp::GdipCreateFromHDC(self.dc, &mut g) == 0 {
                let z = (r.2 as f32 / w as f32).min(r.3 as f32 / h as f32);
                let (a, b) = ((w as f32 * z) as i32, (h as f32 * z) as i32);
                ok = gp::GdipDrawImageRectI(
                    g,
                    img,
                    self.px(r.0 + (r.2 - a) / 2),
                    self.px(r.1 + (r.3 - b) / 2),
                    self.px(a),
                    self.px(b),
                ) == 0;
                gp::GdipDeleteGraphics(g);
            }
            gp::GdipDisposeImage(img);
            ok
        }
    }
}
