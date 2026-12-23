//! Colours, fonts and smooth shapes.

use crate::wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Controls::*;

const fn rgb(hex: u32) -> COLORREF {
    (hex >> 16) | (hex & 0xff00) | ((hex & 0xff) << 16)
}

pub const NAVY: COLORREF = rgb(0x1b2747);
pub const GOLD: COLORREF = rgb(0xd89b2b);
pub const BACKGROUND: COLORREF = rgb(0xf6f7fa);
pub const WHITE: COLORREF = rgb(0xffffff);
pub const BORDER: COLORREF = rgb(0xd5d9e3);
pub const GREY: COLORREF = rgb(0x5a6378);
const NAVY_LIGHT: COLORREF = rgb(0x2b3a63);
const GOLD_LIGHT: COLORREF = rgb(0xe5ac42);
const GOLD_DARK: COLORREF = rgb(0xc48a20);
const HOVER: COLORREF = rgb(0xeceff6);
const PRESSED: COLORREF = rgb(0xdfe4ef);
const FAINT: COLORREF = rgb(0xa0a7b8);

/// GDI has 0x00BBGGRR; GDI+ has 0xAARRGGBB.
fn argb(c: COLORREF) -> u32 {
    0xff00_0000 | ((c & 0xff) << 16) | (c & 0xff00) | ((c >> 16) & 0xff)
}

pub enum Look {
    Main,
    Chosen,
    Plain,
    Check(bool),
}

pub struct Painter {
    dpi: u32,
    pub title_font: HFONT,
    pub text_font: HFONT,
    pub button_font: HFONT,
    pub small_font: HFONT,
    pub text_line_height: i32,
    pub background: HBRUSH,
    pub white: HBRUSH,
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
                background: CreateSolidBrush(BACKGROUND),
                white: CreateSolidBrush(WHITE),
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
            font(20, FW_SEMIBOLD),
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

    /// The closed voice list: a box like the buttons, with an arrow.
    pub unsafe fn voice_box(&self, dc: HDC, area: &RECT, label: &str, focused: bool) {
        self.buffered(dc, area, |dc| {
            FillRect(dc, area, self.background);
            self.round(dc, area, 8, WHITE, if focused { GOLD } else { BORDER });
            let mut r = *area;
            r.left += self.px(12);
            r.right -= self.px(30);
            self.text(dc, &mut r, label, self.button_font, NAVY, DT_LEFT);
            let mut graphics = null_mut();
            let mut pen = null_mut();
            GdipCreateFromHDC(dc, &mut graphics);
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipCreatePen1(argb(NAVY), self.px(2) as f32 * 0.8, UnitPixel, &mut pen);
            let (x, y) = (area.right - self.px(18), (area.top + area.bottom) / 2);
            let (w, h) = (self.px(5), self.px(2));
            GdipDrawLineI(graphics, pen, x - w, y - h, x, y + w - h);
            GdipDrawLineI(graphics, pen, x, y + w - h, x + w, y - h);
            GdipDeletePen(pen);
            GdipDeleteGraphics(graphics);
        });
    }

    pub unsafe fn button(&self, draw: &NMCUSTOMDRAW, look: Look, label: &str) {
        let is = |state: u32| draw.uItemState & state != 0;
        let off = is(CDIS_DISABLED);
        let pressed = is(CDIS_SELECTED);
        let hot = is(CDIS_HOT);
        let keyboard_focus = is(CDIS_FOCUS) && is(CDIS_SHOWKEYBOARDCUES);
        let (fill, border, ink) = match look {
            Look::Main if pressed => (GOLD_DARK, GOLD_DARK, NAVY),
            Look::Main if hot => (GOLD_LIGHT, GOLD_LIGHT, NAVY),
            Look::Main => (GOLD, GOLD, NAVY),
            Look::Chosen if hot || pressed => (NAVY_LIGHT, NAVY_LIGHT, WHITE),
            Look::Chosen => (NAVY, NAVY, WHITE),
            _ if off => (BACKGROUND, BORDER, FAINT),
            _ if pressed => (PRESSED, BORDER, NAVY),
            _ if hot => (HOVER, BORDER, NAVY),
            _ => (WHITE, BORDER, NAVY),
        };
        self.buffered(draw.hdc, &draw.rc, |dc| {
            FillRect(dc, &draw.rc, self.background);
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
                    _ => (fill, border),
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
            self.round(dc, &r, 8, fill, border);
            if keyboard_focus {
                let gap = self.px(3);
                let inner = RECT {
                    left: r.left + gap,
                    top: r.top + gap,
                    right: r.right - gap,
                    bottom: r.bottom - gap,
                };
                let ring = if matches!(look, Look::Main) { NAVY } else { GOLD };
                self.round(dc, &inner, 6, fill, ring);
            }
            self.text(dc, &mut r, label, self.button_font, ink, DT_CENTER);
        });
    }
}
