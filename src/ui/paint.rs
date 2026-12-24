//! Colours, fonts and smooth shapes.

use crate::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;
use windows_sys::Win32::UI::WindowsAndMessaging::GetParent;

const fn rgb(hex: u32) -> COLORREF {
    (hex >> 16) | (hex & 0xff00) | ((hex & 0xff) << 16)
}

pub const NAVY: COLORREF = rgb(0x1b2747);
pub const GOLD: COLORREF = rgb(0xd89b2b);
const BACKGROUND: COLORREF = rgb(0xf6f7fa);
pub const WHITE: COLORREF = rgb(0xffffff);
pub const BORDER: COLORREF = rgb(0xd5d9e3);
pub const GREY: COLORREF = rgb(0x5a6378);
const NAVY_LIGHT: COLORREF = rgb(0x2b3a63);
const GOLD_LIGHT: COLORREF = rgb(0xe5ac42);
const GOLD_DARK: COLORREF = rgb(0xc48a20);
const HOVER: COLORREF = rgb(0xeceff6);
const PRESSED: COLORREF = rgb(0xdfe4ef);
const FAINT: COLORREF = rgb(0xa0a7b8);
const TRACK: COLORREF = rgb(0xe9ecf3);
const CREAM: COLORREF = rgb(0xf7dfc4);

/// The evening sky, from left to right.
const SKY: [(f32, u32); 4] = [
    (0.0, 0xff16_213f),
    (0.42, 0xff3e_3468),
    (0.72, 0xffc4_686e),
    (1.0, 0xfffa_be68),
];
/// The height of the sky at the top of the window.
pub const SKY_HEIGHT: i32 = 132;
const TAGLINE: &str = "Your words take flight.";
const PROMISE: &str = "Tiny, fast, free forever. 100% on this PC.";

/// GDI has 0x00BBGGRR; GDI+ has 0xAARRGGBB.
fn argb(c: COLORREF) -> u32 {
    0xff00_0000 | ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff)
}

pub enum Look {
    /// The gold button: stop or play.
    Main(bool),
    /// One of several in a row on a track; true for the chosen one.
    Segment(bool),
    Plain,
    /// Opens a menu.
    Menu,
    /// Only text; true while its panel is open.
    Quiet(bool),
    Check(bool),
}

/// Boxes under the controls, with left, top, right and bottom.
#[derive(Clone, PartialEq)]
pub enum Under {
    Track([i32; 4]),
    Panel([i32; 4]),
}

pub struct Painter {
    dpi: u32,
    pub title_font: HFONT,
    pub text_font: HFONT,
    pub button_font: HFONT,
    pub small_font: HFONT,
    pub text_line_height: i32,
    pub white: HBRUSH,
    bird: *mut GpBitmap,
    flowers: *mut GpBitmap,
    /// Everything behind the controls; they draw themselves over a copy.
    scene: HBITMAP,
    scene_brush: HBRUSH,
    /// What the scene was painted for: scale, width, height, ground and boxes.
    scene_of: (u32, [i32; 3], Vec<Under>),
}

/// Reads a PNG file that is part of the program.
unsafe fn picture(png: &'static [u8]) -> *mut GpBitmap {
    let mut bitmap = null_mut();
    // The picture goes on using the stream, so that is never released.
    let stream = SHCreateMemStream(png.as_ptr(), png.len() as u32);
    GdipCreateBitmapFromStream(stream, &mut bitmap);
    bitmap
}

impl Painter {
    pub fn new(dpi: u32) -> Result<Self, String> {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let mut token = 0;
        // SAFETY: GDI+ stays open until the program ends.
        let mut painter = unsafe {
            if GdiplusStartup(&mut token, &input, null_mut()) != Ok {
                return Err("GDI+ did not start".into());
            }
            Self {
                dpi,
                title_font: null_mut(),
                text_font: null_mut(),
                button_font: null_mut(),
                small_font: null_mut(),
                text_line_height: 0,
                white: CreateSolidBrush(WHITE),
                bird: picture(include_bytes!("../../assets/hummingbird.png")),
                flowers: picture(include_bytes!("../../assets/flowers.png")),
                scene: null_mut(),
                scene_brush: null_mut(),
                scene_of: (0, [0; 3], Vec::new()),
            }
        };
        painter.set_dpi(dpi);
        Result::Ok(painter)
    }

    pub fn dpi(&self) -> u32 {
        self.dpi
    }

    /// Units of 1/96 inch to pixels.
    pub fn px(&self, v: i32) -> i32 {
        (v * self.dpi as i32 + 48) / 96
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.dpi = dpi;
        let font = |size: i32, weight: u32| unsafe {
            CreateFontW(
                -self.px(size),
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            )
        };
        let new = [
            font(30, FW_SEMIBOLD),
            font(17, FW_NORMAL),
            font(14, FW_SEMIBOLD),
            font(13, FW_NORMAL),
        ];
        let old = [
            std::mem::replace(&mut self.title_font, new[0]),
            std::mem::replace(&mut self.text_font, new[1]),
            std::mem::replace(&mut self.button_font, new[2]),
            std::mem::replace(&mut self.small_font, new[3]),
        ];
        // SAFETY: the window gets the new fonts right after this call.
        unsafe {
            for f in old {
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
            let dc = GetDC(null_mut());
            let before = SelectObject(dc, self.text_font);
            let mut metrics: TEXTMETRICW = std::mem::zeroed();
            GetTextMetricsW(dc, &mut metrics);
            self.text_line_height = metrics.tmHeight;
            SelectObject(dc, before);
            ReleaseDC(null_mut(), dc);
        }
    }

    /// Paints everything behind the controls for a window of this size.
    /// The faint bird stands on `ground`, below the buttons.
    pub unsafe fn set_scene(&mut self, width: i32, height: i32, ground: i32, under: Vec<Under>) {
        let wanted = (self.dpi, [width, height, ground], under);
        if self.scene_of == wanted {
            return;
        }
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let scene = CreateCompatibleBitmap(screen, width.max(1), height.max(1));
        ReleaseDC(null_mut(), screen);
        let before = SelectObject(dc, scene);
        let all = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let light = CreateSolidBrush(BACKGROUND);
        FillRect(dc, &all, light);
        DeleteObject(light);

        let mut graphics = null_mut();
        GdipCreateFromHDC(dc, &mut graphics);
        GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
        let px = |v| self.px(v);
        // So faint that the quickest way is good enough.
        GdipSetInterpolationMode(graphics, InterpolationModeBilinear);
        self.image(graphics, self.bird, width - px(270), ground - px(290), px(310), 0.09);
        let sky = Rect {
            X: 0,
            Y: 0,
            Width: width.max(1),
            Height: px(SKY_HEIGHT),
        };
        let mut brush = null_mut();
        let (first, last) = (SKY[0].1, SKY[3].1);
        let mode = LinearGradientModeHorizontal;
        GdipCreateLineBrushFromRectI(&sky, first, last, mode, WrapModeTileFlipXY, &mut brush);
        let (places, colours) = (SKY.map(|s| s.0), SKY.map(|s| s.1));
        GdipSetLinePresetBlend(brush, colours.as_ptr(), places.as_ptr(), 4);
        GdipFillRectangleI(graphics, brush.cast(), 0, 0, width, px(SKY_HEIGHT));
        GdipDeleteBrush(brush.cast());
        GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
        let clip = CombineModeReplace;
        GdipSetClipRectI(graphics, 0, 0, width, px(SKY_HEIGHT), clip);
        self.image(graphics, self.flowers, width - px(150), -px(6), px(152), 1.0);
        self.image(graphics, self.bird, width - px(278), -px(8), px(150), 1.0);
        GdipDeleteGraphics(graphics);

        let line = |top, height, font, colour, text| {
            let mut r = RECT {
                left: px(24),
                top: px(top),
                right: width - px(270),
                bottom: px(top + height),
            };
            self.text(dc, &mut r, text, font, colour, DT_LEFT);
        };
        line(20, 42, self.title_font, WHITE, "Hummingbird");
        line(64, 22, self.button_font, CREAM, TAGLINE);
        line(86, 20, self.small_font, CREAM, PROMISE);
        for boxed in &wanted.2 {
            let (Under::Track(sides) | Under::Panel(sides)) = boxed;
            let [left, top, right, bottom] = *sides;
            let r = RECT {
                left,
                top,
                right,
                bottom,
            };
            match boxed {
                Under::Track(_) => self.round(dc, &r, 9, TRACK, TRACK),
                Under::Panel(_) => self.round(dc, &r, 12, WHITE, BORDER),
            }
        }
        self.scene_of = wanted;
        SelectObject(dc, before);
        DeleteDC(dc);
        for old in [self.scene, self.scene_brush] {
            if !old.is_null() {
                DeleteObject(old);
            }
        }
        self.scene = scene;
        self.scene_brush = CreatePatternBrush(scene);
    }

    /// Draws a picture `width` wide, more or less see-through.
    unsafe fn image(
        &self,
        graphics: *mut GpGraphics,
        picture: *mut GpBitmap,
        x: i32,
        y: i32,
        width: i32,
        strength: f32,
    ) {
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(picture.cast(), &mut w);
        GdipGetImageHeight(picture.cast(), &mut h);
        if w == 0 {
            return;
        }
        let (w, h) = (w as i32, h as i32);
        let mut matrix = ColorMatrix { m: [0.0; 25] };
        for i in 0..5 {
            matrix.m[i * 6] = 1.0;
        }
        matrix.m[18] = strength;
        let mut attributes = null_mut();
        GdipCreateImageAttributes(&mut attributes);
        let (kind, flags) = (ColorAdjustTypeDefault, ColorMatrixFlagsDefault);
        GdipSetImageAttributesColorMatrix(attributes, kind, 1, &matrix, null(), flags);
        let height = width * h / w;
        GdipDrawImageRectRectI(
            graphics,
            picture.cast(),
            x,
            y,
            width,
            height,
            0,
            0,
            w,
            h,
            UnitPixel,
            attributes,
            0,
            null_mut(),
        );
        GdipDisposeImageAttributes(attributes);
    }

    pub unsafe fn draw_scene(&self, dc: HDC, area: &RECT) {
        self.copy_scene(dc, area, POINT { x: 0, y: 0 });
    }

    unsafe fn copy_scene(&self, dc: HDC, area: &RECT, offset: POINT) {
        let from = CreateCompatibleDC(dc);
        let before = SelectObject(from, self.scene);
        let (x, y) = (area.left + offset.x, area.top + offset.y);
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        BitBlt(dc, area.left, area.top, w, h, from, x, y, SRCCOPY);
        SelectObject(from, before);
        DeleteDC(from);
    }

    /// Where a control lies in the window.
    unsafe fn place_of(control: HWND) -> POINT {
        let mut p = POINT { x: 0, y: 0 };
        MapWindowPoints(control, GetParent(control), &mut p, 1);
        p
    }

    /// Makes a label see-through: returns the brush for its background.
    pub unsafe fn see_through(&self, dc: HDC, control: HWND) -> HBRUSH {
        let p = Self::place_of(control);
        SetBkMode(dc, TRANSPARENT as i32);
        SetBrushOrgEx(dc, -p.x, -p.y, null_mut());
        self.scene_brush
    }

    /// Draws into memory first and shows the result in one step.
    pub unsafe fn buffered(&self, target: HDC, area: &RECT, draw: impl FnOnce(HDC)) {
        let (w, h) = (area.right - area.left, area.bottom - area.top);
        let dc = CreateCompatibleDC(target);
        let bitmap = CreateCompatibleBitmap(target, w, h);
        let before = SelectObject(dc, bitmap);
        SetViewportOrgEx(dc, -area.left, -area.top, null_mut());
        draw(dc);
        SetViewportOrgEx(dc, 0, 0, null_mut());
        BitBlt(target, area.left, area.top, w, h, dc, 0, 0, SRCCOPY);
        SelectObject(dc, before);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }

    pub unsafe fn text(
        &self,
        dc: HDC,
        area: &mut RECT,
        text: &str,
        font: HFONT,
        colour: COLORREF,
        align: u32,
    ) {
        let before = SelectObject(dc, font);
        SetTextColor(dc, colour);
        SetBkMode(dc, TRANSPARENT as i32);
        let flags = align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
        DrawTextW(dc, wide(text).as_ptr(), -1, area, flags);
        SelectObject(dc, before);
    }

    /// A rounded box with a border of one unit.
    pub unsafe fn round(&self, dc: HDC, r: &RECT, radius: i32, fill: COLORREF, border: COLORREF) {
        let line = self.px(1).max(1) as f32;
        let (x, y) = (r.left as f32 + line / 2.0, r.top as f32 + line / 2.0);
        let w = (r.right - r.left) as f32 - line;
        let h = (r.bottom - r.top) as f32 - line;
        let d = (2 * self.px(radius)) as f32;
        let mut graphics = null_mut();
        let mut path = null_mut();
        let mut brush = null_mut();
        let mut pen = null_mut();
        GdipCreateFromHDC(dc, &mut graphics);
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        GdipCreateSolidFill(argb(fill), &mut brush);
        GdipFillPath(graphics, brush.cast(), path);
        GdipCreatePen1(argb(border), line, UnitPixel, &mut pen);
        GdipDrawPath(graphics, pen, path);
        GdipDeletePen(pen);
        GdipDeleteBrush(brush.cast());
        GdipDeletePath(path);
        GdipDeleteGraphics(graphics);
    }

    unsafe fn tick(&self, dc: HDC, r: &RECT) {
        let mut graphics = null_mut();
        let mut pen = null_mut();
        GdipCreateFromHDC(dc, &mut graphics);
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        GdipCreatePen1(argb(WHITE), self.px(2) as f32, UnitPixel, &mut pen);
        let at = |x: i32, y: i32| (r.left + self.px(x), r.top + self.px(y));
        let (a, b, c) = (at(4, 9), at(8, 13), at(14, 6));
        GdipDrawLineI(graphics, pen, a.0, a.1, b.0, b.1);
        GdipDrawLineI(graphics, pen, b.0, b.1, c.0, c.1);
        GdipDeletePen(pen);
        GdipDeleteGraphics(graphics);
    }

    /// An arrow down at the right end of a box.
    unsafe fn arrow(&self, dc: HDC, area: &RECT, ink: COLORREF) {
        let mut graphics = null_mut();
        let mut pen = null_mut();
        GdipCreateFromHDC(dc, &mut graphics);
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        GdipCreatePen1(argb(ink), self.px(2) as f32 * 0.8, UnitPixel, &mut pen);
        let (x, y) = (area.right - self.px(18), (area.top + area.bottom) / 2);
        let (w, h) = (self.px(5), self.px(2));
        GdipDrawLineI(graphics, pen, x - w, y - h, x, y + w - h);
        GdipDrawLineI(graphics, pen, x, y + w - h, x + w, y - h);
        GdipDeletePen(pen);
        GdipDeleteGraphics(graphics);
    }

    /// A triangle for playing or a square for stopping, `size` wide at (x, y).
    unsafe fn play_or_stop(&self, dc: HDC, x: i32, y: i32, size: i32, stop: bool) {
        let mut graphics = null_mut();
        let mut brush = null_mut();
        GdipCreateFromHDC(dc, &mut graphics);
        GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
        GdipCreateSolidFill(argb(NAVY), &mut brush);
        let at = |x, y| Point { X: x, Y: y };
        let square = [at(x, y), at(x + size, y), at(x + size, y + size), at(x, y + size)];
        let triangle = [at(x, y), at(x + size, y + size / 2), at(x, y + size)];
        let shape: &[Point] = if stop { &square } else { &triangle };
        let count = shape.len() as i32;
        GdipFillPolygonI(graphics, brush.cast(), shape.as_ptr(), count, FillModeAlternate);
        GdipDeleteBrush(brush.cast());
        GdipDeleteGraphics(graphics);
    }

    /// The closed voice list: a box like the buttons, with an arrow.
    pub unsafe fn voice_box(
        &self,
        list: HWND,
        dc: HDC,
        area: &RECT,
        label: &str,
        focused: bool,
    ) {
        self.buffered(dc, area, |dc| {
            self.copy_scene(dc, area, Self::place_of(list));
            self.round(dc, area, 8, WHITE, if focused { GOLD } else { BORDER });
            let mut r = *area;
            r.left += self.px(12);
            r.right -= self.px(30);
            self.text(dc, &mut r, label, self.button_font, NAVY, DT_LEFT);
            self.arrow(dc, area, NAVY);
        });
    }

    pub unsafe fn button(&self, draw: &NMCUSTOMDRAW, look: Look, label: &str) {
        let is = |state: u32| draw.uItemState & state != 0;
        let off = is(CDIS_DISABLED);
        let pressed = is(CDIS_SELECTED);
        let hot = is(CDIS_HOT);
        let keyboard_focus = is(CDIS_FOCUS) && is(CDIS_SHOWKEYBOARDCUES);
        // Without a fill, what lies behind stays visible.
        let (fill, border, ink) = match look {
            Look::Main(_) if pressed => (Some(GOLD_DARK), GOLD_DARK, NAVY),
            Look::Main(_) if hot => (Some(GOLD_LIGHT), GOLD_LIGHT, NAVY),
            Look::Main(_) => (Some(GOLD), GOLD, NAVY),
            Look::Segment(true) if hot || pressed => (Some(NAVY_LIGHT), NAVY_LIGHT, WHITE),
            Look::Segment(true) => (Some(NAVY), NAVY, WHITE),
            Look::Segment(_) | Look::Quiet(_) if off => (None, BORDER, FAINT),
            Look::Segment(_) if hot || pressed => (Some(WHITE), WHITE, NAVY),
            Look::Quiet(on) if on || hot || pressed => (Some(PRESSED), PRESSED, NAVY),
            Look::Segment(_) | Look::Quiet(_) => (None, BORDER, NAVY),
            _ if off => (Some(BACKGROUND), BORDER, FAINT),
            _ if pressed => (Some(PRESSED), BORDER, NAVY),
            _ if hot => (Some(HOVER), BORDER, NAVY),
            _ => (Some(WHITE), BORDER, NAVY),
        };
        self.buffered(draw.hdc, &draw.rc, |dc| {
            let place = Self::place_of(draw.hdr.hwndFrom);
            self.copy_scene(dc, &draw.rc, place);
            let mut r = draw.rc;
            if let Look::Check(on) = look {
                let size = self.px(18);
                let top = r.top + (r.bottom - r.top - size) / 2;
                let square = RECT {
                    left: r.left,
                    top,
                    right: r.left + size,
                    bottom: top + size,
                };
                let (fill, border) = match (on, off) {
                    (true, false) => (NAVY, NAVY),
                    (true, true) => (FAINT, FAINT),
                    _ => (fill.unwrap_or(WHITE), border),
                };
                let border = if keyboard_focus { GOLD } else { border };
                self.round(dc, &square, 4, fill, border);
                if on {
                    self.tick(dc, &square);
                }
                r.left += size + self.px(8);
                self.text(dc, &mut r, label, self.small_font, ink, DT_LEFT);
                return;
            }
            if let Some(fill) = fill {
                self.round(dc, &r, 8, fill, border);
            }
            if keyboard_focus {
                let gap = self.px(3);
                let inner = RECT {
                    left: r.left + gap,
                    top: r.top + gap,
                    right: r.right - gap,
                    bottom: r.bottom - gap,
                };
                let ring = if matches!(look, Look::Main(_)) { NAVY } else { GOLD };
                self.round(dc, &inner, 6, fill.unwrap_or(WHITE), ring);
            }
            match look {
                Look::Main(stop) => {
                    let size = self.px(12);
                    let y = (r.top + r.bottom - size) / 2;
                    self.play_or_stop(dc, r.left + self.px(28), y, size, stop);
                    r.left += self.px(24);
                }
                Look::Menu => {
                    self.arrow(dc, &r, ink);
                    r.right -= self.px(18);
                }
                _ => {}
            }
            self.text(dc, &mut r, label, self.button_font, ink, DT_CENTER);
        });
    }
}
