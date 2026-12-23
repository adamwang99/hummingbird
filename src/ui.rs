//! The window: plain Win32 with native controls, drawn in the app's colours.

mod paint;
mod worker;

use crate::engine::{Style, Voice, MAX_SPEED, MIN_SPEED};
use crate::settings::{self, Settings, MAX_USUAL_PAUSE};
use crate::text::{parts, pieces, Part, Pauses, Piece};
use crate::update::{self, Ready};
use crate::{wide, VERSION};
use paint::{Look, Painter};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_ENDELLIPSIS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use worker::{Event, Job, Worker};

const CLASS: &str = "HummingbirdWindow";
const TITLE: &str = "Hummingbird";
/// Identifies the icon in the exe (see `hummingbird.rc`).
const ICON: usize = 1;

const EDIT: usize = 100;
const VOICE: usize = 101;
const NORMAL: usize = 102;
const WHISPER: usize = 103;
const SLOWER: usize = 104;
const FASTER: usize = 105;
const READ: usize = 106;
const SAVE: usize = 107;
const OPTIONS: usize = 108;
const AUTO_UPDATE: usize = 109;
const SPEED_TEXT: usize = 110;
const STATUS: usize = 111;
const ABOUT: usize = 112;
const UPDATE_TEXT: usize = 113;
const INSERT_PAUSE: usize = 114;
const SENTENCE_LABEL: usize = 115;
const SENTENCE_LESS: usize = 116;
const SENTENCE_TEXT: usize = 117;
const SENTENCE_MORE: usize = 118;
const PARAGRAPH_LABEL: usize = 119;
const PARAGRAPH_LESS: usize = 120;
const PARAGRAPH_TEXT: usize = 121;
const PARAGRAPH_MORE: usize = 122;
const READ_FROM: usize = 123;
const LAST: usize = READ_FROM;

/// Everything that is only seen after pressing the options button.
const IN_OPTIONS: [usize; 11] = [
    SENTENCE_LABEL,
    SENTENCE_LESS,
    SENTENCE_TEXT,
    SENTENCE_MORE,
    PARAGRAPH_LABEL,
    PARAGRAPH_LESS,
    PARAGRAPH_TEXT,
    PARAGRAPH_MORE,
    AUTO_UPDATE,
    UPDATE_TEXT,
    ABOUT,
];
const OPTIONS_HEIGHT: i32 = 158;
/// The pauses in the menu, in tenths of a second.
const PAUSE_MENU: [u32; 7] = [3, 5, 10, 20, 30, 50, 100];
const PAUSE_STEP: u32 = 100;

const UPDATE_TIMER: usize = 1;
const FIRST_CHECK_MS: u32 = 10_000;
const NEXT_CHECK_MS: u32 = 6 * 60 * 60 * 1000;

/// Sent by the worker thread; `lparam` is a `Box<Event>`.
const WM_WORKER: u32 = WM_APP + 1;
/// Sent by the update thread; `lparam` is a `Box<UpdateResult>`.
const WM_UPDATE: u32 = WM_APP + 2;
type UpdateResult = Result<Option<Ready>, String>;

const MIN_WIDTH: i32 = 580;
const MIN_HEIGHT: i32 = 424;

struct App {
    window: HWND,
    folder: PathBuf,
    settings: RefCell<Settings>,
    painter: RefCell<Painter>,
    worker: Worker,
    busy: Cell<bool>,
    /// Reading began at the cursor and not at the start.
    from_cursor: Cell<bool>,
    /// What was selected when reading began; none once the text was changed.
    selection_before: Cell<Option<(usize, usize)>>,
    options_open: Cell<bool>,
    edit_focused: Cell<bool>,
    last_focus: Cell<HWND>,
    checking: Cell<bool>,
    ready: RefCell<Option<Ready>>,
    closed: Cell<bool>,
}

/// Opens the window and runs until it closes.
pub fn run() -> Result<(), String> {
    let folder = settings::folder();
    // SAFETY: plain window calls on this thread; `app` outlives the window.
    unsafe {
        // One window for each data folder. The mutex closes with the program.
        let key: String = folder
            .to_string_lossy()
            .to_lowercase()
            .replace(['\\', '/'], "|");
        CreateMutexW(null(), 0, wide(&format!("Local\\Hummingbird:{key}")).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            show_running_window();
            return Ok(());
        }
        update::clean_up();
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        });
        let instance = GetModuleHandleW(null());
        let class = wide(CLASS);
        let painter = Painter::new(GetDpiForSystem())?;
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, ICON as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        });
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            wide(TITLE).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let (settings, text) = settings::load(&folder);
        let app = App {
            window,
            folder,
            worker: Worker::start(window, settings.style),
            settings: RefCell::new(settings),
            painter: RefCell::new(painter),
            busy: Cell::new(false),
            from_cursor: Cell::new(false),
            selection_before: Cell::new(None),
            options_open: Cell::new(false),
            edit_focused: Cell::new(false),
            last_focus: Cell::new(null_mut()),
            checking: Cell::new(false),
            ready: RefCell::new(None),
            closed: Cell::new(false),
        };
        app.create_controls(&text);
        SetWindowLongPtrW(window, GWLP_USERDATA, &app as *const App as isize);
        let data = &app as *const App as usize;
        SetWindowSubclass(app.control(VOICE), Some(voice_list_proc), 1, data);
        SetWindowSubclass(app.control(EDIT), Some(edit_proc), 1, 0);
        app.painter.borrow_mut().set_dpi(first_dpi(window));
        app.apply_fonts();
        app.size_window(620, 484);
        app.layout();
        if update::is_available() {
            SetTimer(window, UPDATE_TIMER, FIRST_CHECK_MS, None);
        }
        ShowWindow(window, SW_SHOWDEFAULT);
        SetFocus(app.control(EDIT));

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if !app.shortcut(&message) && IsDialogMessageW(window, &message) == 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    }
}

/// The scale of the window's screen. `HUMMINGBIRD_DPI` overrides it for tests.
unsafe fn first_dpi(window: HWND) -> u32 {
    std::env::var("HUMMINGBIRD_DPI")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| GetDpiForWindow(window))
}

unsafe fn show_running_window() {
    let window = FindWindowW(wide(CLASS).as_ptr(), null());
    if !window.is_null() {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let app = GetWindowLongPtrW(window, GWLP_USERDATA) as *const App;
    match app.as_ref().and_then(|a| a.handle(message, wparam, lparam)) {
        Some(result) => result,
        None => DefWindowProcW(window, message, wparam, lparam),
    }
}

/// The text box, except that Tab does not select everything: the cursor has a
/// meaning here, and typing would replace the whole text.
unsafe extern "system" fn edit_proc(
    edit: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let result = DefSubclassProc(edit, message, wparam, lparam);
    if message == WM_GETDLGCODE {
        return result & !(DLGC_HASSETSEL as LRESULT);
    }
    result
}

/// The voice list works as Windows made it; only its closed box is drawn here.
unsafe extern "system" fn voice_list_proc(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    app: usize,
) -> LRESULT {
    let app = &*(app as *const App);
    match message {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(list, &mut ps);
            app.draw_voice_box(list, dc);
            EndPaint(list, &ps);
            0
        }
        WM_PRINTCLIENT => {
            app.draw_voice_box(list, wparam as HDC);
            0
        }
        WM_ERASEBKGND => 1,
        _ => {
            let result = DefSubclassProc(list, message, wparam, lparam);
            // The list sometimes draws itself outside WM_PAINT: draw over it.
            if matches!(
                message,
                WM_SETFOCUS
                    | WM_KILLFOCUS
                    | WM_KEYDOWN
                    | WM_LBUTTONDOWN
                    | WM_LBUTTONUP
                    | WM_MOUSEWHEEL
                    | WM_MOUSELEAVE
                    | WM_COMMAND
                    | CB_SETCURSEL
                    | CB_SHOWDROPDOWN
            ) {
                InvalidateRect(list, null(), 0);
            }
            result
        }
    }
}

impl App {
    unsafe fn control(&self, id: usize) -> HWND {
        GetDlgItem(self.window, id as i32)
    }

    unsafe fn create_controls(&self, text: &str) {
        let add = |id: usize, class: &str, text: &str, style: u32| {
            CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                self.window,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        };
        let multiline = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32;
        let edit = add(EDIT, "EDIT", "", WS_TABSTOP | WS_VSCROLL | multiline);
        SendMessageW(edit, EM_SETLIMITTEXT, 0, 0);
        let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
        SetWindowTextW(edit, wide(&text).as_ptr());
        let list = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
        let voices = add(VOICE, "COMBOBOX", "", list);
        for voice in Voice::ALL {
            let label = wide(voice_label(voice));
            SendMessageW(voices, CB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        // Real radio buttons: arrow keys work and screen readers say which is on.
        let first = WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON as u32;
        let other = BS_AUTORADIOBUTTON as u32;
        add(NORMAL, "BUTTON", "Bình thường", first);
        add(WHISPER, "BUTTON", "Thì thầm", other);
        let push = WS_TABSTOP | WS_GROUP | BS_PUSHBUTTON as u32;
        add(SLOWER, "BUTTON", "Đọc chậm hơn", push);
        add(SPEED_TEXT, "STATIC", "", SS_CENTER | SS_CENTERIMAGE);
        add(FASTER, "BUTTON", "Đọc nhanh hơn", push);
        add(READ, "BUTTON", "Đọc", push);
        add(READ_FROM, "BUTTON", "Đọc từ con trỏ", push);
        add(SAVE, "BUTTON", "Lưu WAV", push);
        add(STATUS, "STATIC", "", SS_CENTERIMAGE | SS_ENDELLIPSIS);
        add(INSERT_PAUSE, "BUTTON", "Chèn nghỉ", push);
        add(OPTIONS, "BUTTON", "Tuỳ chọn", push);
        for (label, text, less, value, more) in [
            (SENTENCE_LABEL, "Nghỉ giữa câu", SENTENCE_LESS, SENTENCE_TEXT, SENTENCE_MORE),
            (PARAGRAPH_LABEL, "Nghỉ giữa đoạn", PARAGRAPH_LESS, PARAGRAPH_TEXT, PARAGRAPH_MORE),
        ] {
            add(label, "STATIC", text, SS_CENTERIMAGE);
            add(less, "BUTTON", &format!("{text}: ngắn hơn"), push);
            add(value, "STATIC", "", SS_CENTER | SS_CENTERIMAGE);
            add(more, "BUTTON", &format!("{text}: dài hơn"), push);
        }
        let check = WS_TABSTOP | WS_GROUP | BS_AUTOCHECKBOX as u32;
        add(AUTO_UPDATE, "BUTTON", "Tự cập nhật khi có bản mới", check);
        add(UPDATE_TEXT, "STATIC", "", SS_ENDELLIPSIS);
        let about = format!(
            "Hummingbird {VERSION}, miễn phí. Ctrl+Enter: đọc, thêm Shift: đọc từ con trỏ, Esc: dừng.\n\
             Viết [nghỉ 2s] trong văn bản để nghỉ đúng 2 giây, tối đa 60 giây.\n\
             Giọng đọc: Chotu TTS và Kokoro-82M. Phát âm: uccharan."
        );
        add(ABOUT, "STATIC", &about, 0);

        let s = self.settings.borrow();
        let voice = Voice::ALL.iter().position(|v| *v == s.voice);
        SendMessageW(voices, CB_SETCURSEL, voice.unwrap_or(0), 0);
        let style = if s.style.whisper { WHISPER } else { NORMAL };
        CheckRadioButton(self.window, NORMAL as i32, WHISPER as i32, style as i32);
        CheckDlgButton(self.window, AUTO_UPDATE as i32, s.auto_update as u32);
        if !update::is_available() {
            EnableWindow(self.control(AUTO_UPDATE), 0);
            self.set_text(UPDATE_TEXT, "Bản thử này chưa nối kênh cập nhật.");
        }
        self.show_speed(s.style.speed);
        self.show_pauses(s.pauses);
    }

    unsafe fn show_pauses(&self, pauses: Pauses) {
        for (ms, less, value, more) in [
            (pauses.sentence, SENTENCE_LESS, SENTENCE_TEXT, SENTENCE_MORE),
            (pauses.paragraph, PARAGRAPH_LESS, PARAGRAPH_TEXT, PARAGRAPH_MORE),
        ] {
            self.set_text(value, &format!("{} giây", tenths(ms / 100, ',')));
            EnableWindow(self.control(less), (ms > 0) as i32);
            EnableWindow(self.control(more), (ms < MAX_USUAL_PAUSE) as i32);
        }
    }

    unsafe fn set_text(&self, id: usize, text: &str) {
        SetWindowTextW(self.control(id), wide(text).as_ptr());
    }

    unsafe fn show_speed(&self, speed: f32) {
        self.set_text(SPEED_TEXT, &format!("{speed:.1}×").replace('.', ","));
        EnableWindow(self.control(SLOWER), (speed > MIN_SPEED) as i32);
        EnableWindow(self.control(FASTER), (speed < MAX_SPEED) as i32);
    }

    unsafe fn text(&self) -> String {
        let edit = self.control(EDIT);
        let mut buffer = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
        let length = GetWindowTextW(edit, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..length as usize])
    }

    unsafe fn apply_fonts(&self) {
        let painter = self.painter.borrow();
        for id in EDIT..=LAST {
            let font = match id {
                EDIT => painter.text_font,
                STATUS | ABOUT | UPDATE_TEXT | SENTENCE_LABEL | SENTENCE_TEXT | PARAGRAPH_LABEL
                | PARAGRAPH_TEXT => painter.small_font,
                _ => painter.button_font,
            };
            SendMessageW(self.control(id), WM_SETFONT, font as usize, 1);
        }
    }

    /// Sets the size of the window's inside, in units of 1/96 inch.
    unsafe fn size_window(&self, width: i32, height: i32) {
        let (width, height) = self.outer_size(width, height);
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(self.window, null_mut(), 0, 0, width, height, flags);
    }

    unsafe fn outer_size(&self, width: i32, height: i32) -> (i32, i32) {
        let painter = self.painter.borrow();
        let mut r = RECT {
            left: 0,
            top: 0,
            right: painter.px(width),
            bottom: painter.px(height),
        };
        let style = WS_OVERLAPPEDWINDOW;
        AdjustWindowRectExForDpi(&mut r, style, 0, WS_EX_CONTROLPARENT, painter.dpi());
        (r.right - r.left, r.bottom - r.top)
    }

    /// The white card around the text, in pixels.
    unsafe fn card(&self) -> RECT {
        let painter = self.painter.borrow();
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(self.window, &mut r);
        let options = if self.options_open.get() { OPTIONS_HEIGHT } else { 0 };
        RECT {
            left: painter.px(24),
            top: painter.px(76),
            right: r.right - painter.px(24),
            bottom: r.bottom - painter.px(160 + options),
        }
    }

    unsafe fn layout(&self) {
        let card = self.card();
        let open = self.options_open.get();
        let painter = self.painter.borrow();
        let px = |v| painter.px(v);
        let place = |id, x, y, w, h| {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(self.control(id), null_mut(), x, y, w, h, flags);
        };
        place(OPTIONS, card.right - px(92), px(24), px(92), px(32));
        place(INSERT_PAUSE, card.right - px(92 + 8 + 98), px(24), px(98), px(32));
        let (pad_x, pad_y) = (px(14), px(12));
        // Whole lines only: no half line at the bottom.
        let line = painter.text_line_height;
        let lines = (card.bottom - card.top - 2 * pad_y) / line;
        place(
            EDIT,
            card.left + pad_x,
            card.top + pad_y,
            card.right - card.left - pad_x - px(6),
            lines * line,
        );
        let mut x = card.left;
        let mut y = card.bottom + px(16);
        for (id, width, gap) in [
            (VOICE, 154, 20),
            (NORMAL, 102, 6),
            (WHISPER, 86, 20),
            (SLOWER, 34, 0),
            (SPEED_TEXT, 46, 0),
            (FASTER, 34, 0),
        ] {
            if id == VOICE {
                // The list sets its own height from the height of its text line.
                let frame = 2 * GetSystemMetricsForDpi(SM_CYFIXEDFRAME, painter.dpi());
                let line = (px(34) - frame) as isize;
                SendMessageW(self.control(id), CB_SETITEMHEIGHT, usize::MAX, line);
                SendMessageW(self.control(id), CB_SETITEMHEIGHT, 0, px(28) as isize);
            }
            place(id, x, y, px(width), px(34));
            x += px(width + gap);
        }
        y += px(34 + 14);
        place(READ, card.left, y, px(130), px(44));
        place(READ_FROM, card.left + px(140), y, px(136), px(44));
        place(SAVE, card.left + px(286), y, px(100), px(44));
        y += px(44 + 6);
        place(STATUS, card.left, y, card.right - card.left, px(24));
        y += px(24 + 14);
        let mut x = card.left;
        for (id, width) in [
            (SENTENCE_LABEL, 98),
            (SENTENCE_LESS, 30),
            (SENTENCE_TEXT, 62),
            (SENTENCE_MORE, 30 + 28),
            (PARAGRAPH_LABEL, 106),
            (PARAGRAPH_LESS, 30),
            (PARAGRAPH_TEXT, 62),
            (PARAGRAPH_MORE, 30),
        ] {
            let gap = if id == SENTENCE_MORE { 28 } else { 0 };
            place(id, x, y, px(width - gap), px(30));
            x += px(width);
        }
        y += px(30 + 16);
        place(AUTO_UPDATE, card.left, y, px(220), px(24));
        let note = card.left + px(230);
        place(UPDATE_TEXT, note, y + px(4), card.right - note, px(20));
        place(ABOUT, card.left, y + px(34), card.right - card.left, px(56));
        for id in IN_OPTIONS {
            ShowWindow(self.control(id), if open { SW_SHOWNA } else { SW_HIDE });
        }
        drop(painter);
        self.update_scroll_bar();
        InvalidateRect(self.window, null(), 0);
    }

    /// Shows the scroll bar only when the text does not fit.
    unsafe fn update_scroll_bar(&self) {
        let edit = self.control(EDIT);
        let mut r: RECT = std::mem::zeroed();
        SendMessageW(edit, EM_GETRECT, 0, &mut r as *mut RECT as isize);
        let line = self.painter.borrow().text_line_height;
        let lines = SendMessageW(edit, EM_GETLINECOUNT, 0, 0) as i32;
        ShowScrollBar(edit, SB_VERT, (lines * line > r.bottom - r.top) as i32);
    }

    unsafe fn shortcut(&self, message: &MSG) -> bool {
        if message.message != WM_KEYDOWN || GetActiveWindow() != self.window {
            return false;
        }
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        match message.wParam as VIRTUAL_KEY {
            VK_RETURN if ctrl => {
                if !self.busy.get() {
                    self.read(GetKeyState(VK_SHIFT as i32) < 0);
                }
            }
            // An open list closes itself.
            VK_ESCAPE if SendMessageW(self.control(VOICE), CB_GETDROPPEDSTATE, 0, 0) != 0 => {
                return false;
            }
            VK_ESCAPE => {
                if self.busy.get() {
                    self.stop();
                }
            }
            VK_A if ctrl && GetFocus() == self.control(EDIT) => {
                SendMessageW(self.control(EDIT), EM_SETSEL, 0, -1);
            }
            VK_TAB if !ctrl && GetFocus() == self.control(EDIT) => {
                // A text box with several lines keeps Tab for itself.
                let back = GetKeyState(VK_SHIFT as i32) < 0;
                let show = (UIS_CLEAR | (UISF_HIDEFOCUS << 16)) as usize;
                SendMessageW(self.window, WM_CHANGEUISTATE, show, 0);
                SetFocus(GetNextDlgTabItem(
                    self.window,
                    self.control(EDIT),
                    back as i32,
                ));
            }
            _ => return false,
        }
        true
    }

    unsafe fn handle(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            WM_COMMAND => {
                self.command(wparam & 0xffff, (wparam >> 16) as u32);
                Some(0)
            }
            WM_NOTIFY => {
                let header = &*(lparam as *const NMHDR);
                if header.code != NM_CUSTOMDRAW {
                    return None;
                }
                let draw = &*(lparam as *const NMCUSTOMDRAW);
                self.draw_button(header.idFrom, draw);
                Some(CDRF_SKIPDEFAULT as LRESULT)
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(self.window, &mut ps);
                self.paint(dc);
                EndPaint(self.window, &ps);
                Some(0)
            }
            WM_ERASEBKGND => Some(1),
            WM_CTLCOLORSTATIC => {
                let painter = self.painter.borrow();
                let dc = wparam as HDC;
                let id = GetDlgCtrlID(lparam as HWND) as usize;
                let strong = !matches!(id, ABOUT | UPDATE_TEXT);
                SetTextColor(dc, if strong { paint::NAVY } else { paint::GREY });
                SetBkColor(dc, paint::BACKGROUND);
                Some(painter.background as LRESULT)
            }
            WM_CTLCOLOREDIT => {
                let painter = self.painter.borrow();
                SetTextColor(wparam as HDC, paint::NAVY);
                SetBkColor(wparam as HDC, paint::WHITE);
                Some(painter.white as LRESULT)
            }
            WM_SIZE => {
                if wparam as u32 != SIZE_MINIMIZED {
                    self.layout();
                }
                Some(0)
            }
            WM_GETMINMAXINFO => {
                let extra = if self.options_open.get() { OPTIONS_HEIGHT } else { 0 };
                let (x, y) = self.outer_size(MIN_WIDTH, MIN_HEIGHT + extra);
                (*(lparam as *mut MINMAXINFO)).ptMinTrackSize = POINT { x, y };
                Some(0)
            }
            WM_DPICHANGED => {
                self.painter.borrow_mut().set_dpi((wparam & 0xffff) as u32);
                self.apply_fonts();
                let r = &*(lparam as *const RECT);
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(self.window, null_mut(), r.left, r.top, w, h, flags);
                self.layout();
                Some(0)
            }
            WM_ACTIVATE => {
                if (wparam & 0xffff) as u32 == WA_INACTIVE {
                    self.last_focus.set(GetFocus());
                }
                None
            }
            WM_SETFOCUS => {
                let last = self.last_focus.get();
                let known = !last.is_null() && IsChild(self.window, last) != 0;
                SetFocus(if known { last } else { self.control(EDIT) });
                Some(0)
            }
            WM_TIMER if wparam == UPDATE_TIMER => {
                SetTimer(self.window, UPDATE_TIMER, NEXT_CHECK_MS, None);
                self.look_for_update();
                Some(0)
            }
            WM_WORKER => {
                self.worker_event(*Box::from_raw(lparam as *mut Event));
                Some(0)
            }
            WM_UPDATE => {
                self.update_result(*Box::from_raw(lparam as *mut UpdateResult));
                Some(0)
            }
            WM_ENDSESSION => {
                if wparam != 0 {
                    self.close();
                }
                Some(0)
            }
            WM_CLOSE => {
                ShowWindow(self.window, SW_HIDE);
                self.close();
                DestroyWindow(self.window);
                Some(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                Some(0)
            }
            _ => None,
        }
    }

    unsafe fn command(&self, id: usize, code: u32) {
        if id == EDIT {
            match code {
                EN_CHANGE => {
                    self.selection_before.set(None);
                    self.update_scroll_bar();
                }
                EN_SETFOCUS | EN_KILLFOCUS => {
                    self.edit_focused.set(code == EN_SETFOCUS);
                    InvalidateRect(self.window, &self.card(), 0);
                }
                _ => {}
            }
            return;
        }
        if id == VOICE && code == CBN_SELCHANGE {
            let chosen = SendMessageW(self.control(VOICE), CB_GETCURSEL, 0, 0);
            if let Some(voice) = Voice::ALL.get(chosen as usize) {
                self.change(|s| s.voice = *voice);
            }
            return;
        }
        if id == VOICE || code != BN_CLICKED {
            return;
        }
        match id {
            NORMAL => self.change(|s| s.style.whisper = false),
            WHISPER => self.change(|s| s.style.whisper = true),
            SLOWER | FASTER => {
                let step = if id == FASTER { 1.0 } else { -1.0 };
                self.change(|s| {
                    let speed = ((s.style.speed * 10.0).round() + step) / 10.0;
                    s.style.speed = speed.clamp(MIN_SPEED, MAX_SPEED);
                });
                self.show_speed(self.settings.borrow().style.speed);
                // A button that was just switched off must not keep the focus.
                if IsWindowEnabled(self.control(id)) == 0 {
                    SetFocus(self.control(SLOWER + FASTER - id));
                }
            }
            READ if self.busy.get() => self.stop(),
            READ => self.read(false),
            READ_FROM => self.read(true),
            SAVE => self.save_wav(),
            INSERT_PAUSE => self.insert_pause(),
            SENTENCE_LESS | SENTENCE_MORE | PARAGRAPH_LESS | PARAGRAPH_MORE => {
                self.change(|s| {
                    let ms = match id {
                        SENTENCE_LESS | SENTENCE_MORE => &mut s.pauses.sentence,
                        _ => &mut s.pauses.paragraph,
                    };
                    *ms = match id {
                        SENTENCE_MORE | PARAGRAPH_MORE => (*ms + PAUSE_STEP).min(MAX_USUAL_PAUSE),
                        _ => ms.saturating_sub(PAUSE_STEP),
                    };
                });
                self.show_pauses(self.settings.borrow().pauses);
                if IsWindowEnabled(self.control(id)) == 0 {
                    let less = matches!(id, SENTENCE_LESS | PARAGRAPH_LESS);
                    SetFocus(self.control(if less { id + 2 } else { id - 2 }));
                }
            }
            OPTIONS => {
                let open = !self.options_open.get();
                self.options_open.set(open);
                self.make_room_for_options(open);
                self.layout();
            }
            AUTO_UPDATE => {
                let on = IsDlgButtonChecked(self.window, AUTO_UPDATE as i32) != 0;
                self.change(|s| s.auto_update = on);
                if on {
                    self.look_for_update();
                } else {
                    if let Some(ready) = self.ready.take() {
                        ready.discard();
                    }
                    self.set_text(UPDATE_TEXT, "");
                }
            }
            _ => {}
        }
    }

    /// Offers some lengths and puts a mark at the place of the cursor.
    unsafe fn insert_pause(&self) {
        let menu = CreatePopupMenu();
        for (i, length) in PAUSE_MENU.iter().enumerate() {
            let label = wide(&format!("Nghỉ {} giây", tenths(*length, ',')));
            AppendMenuW(menu, MF_STRING, i + 1, label.as_ptr());
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(self.control(INSERT_PAUSE), &mut r);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN;
        let chosen = TrackPopupMenu(menu, flags, r.left, r.bottom, 0, self.window, null());
        DestroyMenu(menu);
        if let Some(length) = (chosen as usize).checked_sub(1).map(|i| PAUSE_MENU[i]) {
            let mark = wide(&format!(" [nghỉ {}s] ", tenths(length, '.')));
            let edit = self.control(EDIT);
            // 1: Ctrl+Z takes it out again.
            SendMessageW(edit, EM_REPLACESEL, 1, mark.as_ptr() as isize);
            SetFocus(edit);
        }
    }

    unsafe fn change(&self, edit: impl FnOnce(&mut Settings)) {
        edit(&mut self.settings.borrow_mut());
        self.store();
    }

    /// Makes the window taller or shorter by the height of the options.
    unsafe fn make_room_for_options(&self, open: bool) {
        if IsZoomed(self.window) != 0 {
            return;
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(self.window, &mut r);
        let extra = self.painter.borrow().px(OPTIONS_HEIGHT) * if open { 1 } else { -1 };
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        let (width, height) = (r.right - r.left, r.bottom - r.top + extra);
        SetWindowPos(self.window, null_mut(), 0, 0, width, height, flags);
    }

    unsafe fn store(&self) {
        // Losing settings is not worth stopping the reader for.
        let _ = settings::save(&self.folder, &self.settings.borrow(), &self.text());
    }

    unsafe fn set_busy(&self, busy: bool) {
        self.busy.set(busy);
        for id in [READ_FROM, SAVE] {
            if busy && GetFocus() == self.control(id) {
                SetFocus(self.control(READ));
            }
            EnableWindow(self.control(id), !busy as i32);
        }
        self.set_text(READ, if busy { "Dừng" } else { "Đọc" });
        InvalidateRect(self.control(READ), null(), 0);
    }

    fn manner(&self) -> (Voice, Style, Pauses) {
        let s = self.settings.borrow();
        (s.voice, s.style, s.pauses)
    }

    /// The selected part of the text, in the units of the text box (UTF-16).
    unsafe fn selection(&self) -> (usize, usize) {
        let (mut start, mut end) = (0u32, 0u32);
        let start_pointer = &raw mut start as usize;
        let end_pointer = &raw mut end as isize;
        SendMessageW(self.control(EDIT), EM_GETSEL, start_pointer, end_pointer);
        (start as usize, end as usize)
    }

    unsafe fn read(&self, from_cursor: bool) {
        self.store();
        let (voice, style, pauses) = self.manner();
        let text = self.text();
        let note = if looks_vietnamese(&text) {
            "Đang đọc. Bản này chỉ đọc đúng tiếng Anh."
        } else {
            "Đang đọc…"
        };
        let selection = self.selection();
        let from = if from_cursor {
            characters_before(&text, selection.0)
        } else {
            0
        };
        self.from_cursor.set(from_cursor);
        self.selection_before.set(Some(selection));
        self.set_text(STATUS, note);
        self.set_busy(true);
        self.worker.send(Job::Speak {
            text,
            voice,
            style,
            pauses,
            from,
        });
    }

    unsafe fn save_wav(&self) {
        let Some(path) = self.ask_wav_path() else {
            return;
        };
        let (voice, style, pauses) = self.manner();
        self.from_cursor.set(false);
        self.selection_before.set(None);
        self.set_text(STATUS, "Đang tạo tệp WAV…");
        self.set_busy(true);
        self.worker.send(Job::Save {
            text: self.text(),
            voice,
            style,
            pauses,
            path,
        });
    }

    unsafe fn ask_wav_path(&self) -> Option<PathBuf> {
        let mut buffer = vec![0u16; 32 * 1024];
        let name = wide("Hummingbird.wav");
        buffer[..name.len()].copy_from_slice(&name);
        let filter = wide("Tệp WAV\0*.wav\0");
        let extension = wide("wav");
        let mut dialog: OPENFILENAMEW = std::mem::zeroed();
        dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = self.window;
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = buffer.as_mut_ptr();
        dialog.nMaxFile = buffer.len() as u32;
        dialog.lpstrDefExt = extension.as_ptr();
        dialog.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        if GetSaveFileNameW(&mut dialog) == 0 {
            return None;
        }
        let length = buffer.iter().position(|c| *c == 0)?;
        use std::os::windows::ffi::OsStringExt;
        Some(std::ffi::OsString::from_wide(&buffer[..length]).into())
    }

    unsafe fn stop(&self) {
        let heard = self.worker.heard();
        self.worker.stop();
        let moved = heard.is_some_and(|place| self.move_cursor_to(place));
        self.set_text(
            STATUS,
            if moved {
                "Đã dừng. Bấm “Đọc từ con trỏ” để đọc tiếp câu này."
            } else {
                "Đã dừng."
            },
        );
        self.set_busy(false);
    }

    /// Shows the sentence that was being heard and puts the cursor there. Does
    /// nothing when the text or the cursor was changed since reading began.
    unsafe fn move_cursor_to(&self, place: usize) -> bool {
        if self.selection_before.take() != Some(self.selection()) {
            return false;
        }
        let text = self.text();
        let all = parts(&text, self.settings.borrow().pauses);
        // In a usual pause, which takes no place, the next sentence is up.
        let up = |p: &&Part| p.start >= place && p.end > p.start;
        let Some(part) = all.iter().find(up) else {
            return false;
        };
        let edit = self.control(EDIT);
        let start = units_before(&text, part.start);
        // Without the focus the cursor cannot be seen, but a selection can. With
        // it, a selection would be replaced by the next key.
        let end = if GetFocus() == edit {
            start
        } else {
            units_before(&text, part.end)
        };
        SendMessageW(edit, EM_SETSEL, start, end as isize);
        SendMessageW(edit, EM_SCROLLCARET, 0, 0);
        true
    }

    unsafe fn worker_event(&self, event: Event) {
        // Something from a job that was stopped in the meantime.
        if !self.worker.is_current(event.job) || !self.busy.get() {
            return;
        }
        use worker::News;
        let (text, finished) = match event.news {
            News::Progress(seconds) => (format!("Đang tạo tệp: {}", duration(seconds)), false),
            News::Spoken => ("Đã đọc xong.".to_string(), true),
            News::Saved(path, seconds) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                (format!("Đã lưu {name} ({})", duration(seconds)), true)
            }
            News::Nothing if self.from_cursor.get() => {
                ("Sau con trỏ không còn chữ nào để đọc.".to_string(), true)
            }
            News::Nothing => ("Chưa có chữ nào để đọc.".to_string(), true),
            News::Failed(e) => (format!("Không làm được: {e}"), true),
        };
        self.set_text(STATUS, &text);
        if finished {
            self.set_busy(false);
        }
    }

    unsafe fn look_for_update(&self) {
        let wanted = self.settings.borrow().auto_update && update::is_available();
        if !wanted || self.checking.get() || self.ready.borrow().is_some() {
            return;
        }
        self.checking.set(true);
        self.set_text(UPDATE_TEXT, "Đang xem có bản mới không…");
        let window = self.window as isize;
        std::thread::spawn(move || {
            post(window, WM_UPDATE, update::check_and_download());
        });
    }

    unsafe fn update_result(&self, result: UpdateResult) {
        self.checking.set(false);
        let text = match result {
            Ok(Some(ready)) if !self.settings.borrow().auto_update => {
                ready.discard();
                String::new()
            }
            Ok(Some(ready)) => {
                let text = format!("Đã tải bản {}, dùng từ lần mở sau.", ready.version);
                *self.ready.borrow_mut() = Some(ready);
                text
            }
            Ok(None) => "Đang dùng bản mới nhất.".to_string(),
            Err(e) => format!("Chưa cập nhật được: {e}"),
        };
        self.set_text(UPDATE_TEXT, &text);
    }

    /// Everything that must happen before the program ends.
    unsafe fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        self.worker.stop();
        self.store();
        if let Some(ready) = self.ready.take() {
            // The present version keeps working; the next check tries again.
            let _ = ready.install();
        }
    }

    unsafe fn paint(&self, dc: HDC) {
        let painter = self.painter.borrow();
        let mut client: RECT = std::mem::zeroed();
        GetClientRect(self.window, &mut client);
        painter.buffered(dc, &client, |dc| {
            FillRect(dc, &client, painter.background);
            let size = painter.px(40);
            let icon = LoadImageW(
                GetModuleHandleW(null()),
                ICON as *const u16,
                IMAGE_ICON,
                size,
                size,
                0,
            );
            let (x, y) = (painter.px(24), painter.px(20));
            DrawIconEx(dc, x, y, icon, size, size, 0, null_mut(), DI_NORMAL);
            DestroyIcon(icon);
            let line = |top, height, font, colour, text| {
                let mut r = RECT {
                    left: painter.px(76),
                    top: painter.px(top),
                    right: client.right - painter.px(24 + 198 + 8),
                    bottom: painter.px(top + height),
                };
                painter.text(dc, &mut r, text, font, colour, DT_LEFT);
            };
            line(13, 32, painter.title_font, paint::NAVY, TITLE);
            let about = "Đọc tiếng Anh thành tiếng, không cần mạng";
            line(43, 20, painter.small_font, paint::GREY, about);
            let border = if self.edit_focused.get() {
                paint::GOLD
            } else {
                paint::BORDER
            };
            painter.round(dc, &self.card(), 12, paint::WHITE, border);
        });
    }

    unsafe fn draw_voice_box(&self, list: HWND, dc: HDC) {
        let mut area: RECT = std::mem::zeroed();
        GetClientRect(list, &mut area);
        let chosen = SendMessageW(list, CB_GETCURSEL, 0, 0);
        let label = Voice::ALL.get(chosen as usize).map_or("", |v| voice_label(*v));
        let focused = GetFocus() == list;
        self.painter.borrow().voice_box(dc, &area, label, focused);
    }

    unsafe fn draw_button(&self, id: usize, draw: &NMCUSTOMDRAW) {
        let button = draw.hdr.hwndFrom;
        let on = SendMessageW(button, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
        let mut buffer = [0u16; 64];
        let length = GetWindowTextW(button, buffer.as_mut_ptr(), 64) as usize;
        let name = String::from_utf16_lossy(&buffer[..length]);
        let (look, label) = match id {
            READ => (Look::Main, name.as_str()),
            NORMAL | WHISPER if on => (Look::Chosen, name.as_str()),
            SLOWER | SENTENCE_LESS | PARAGRAPH_LESS => (Look::Plain, "−"),
            FASTER | SENTENCE_MORE | PARAGRAPH_MORE => (Look::Plain, "+"),
            AUTO_UPDATE => (Look::Check(on), name.as_str()),
            _ => (Look::Plain, name.as_str()),
        };
        self.painter.borrow().button(draw, look, label);
    }
}

/// Hands `value` to the window as a boxed message.
fn post<T: Send>(window: isize, message: u32, value: T) {
    let pointer = Box::into_raw(Box::new(value));
    // SAFETY: the window takes the box over; if it is gone, it is freed here.
    unsafe {
        if PostMessageW(window as HWND, message, 0, pointer as isize) == 0 {
            drop(Box::from_raw(pointer));
        }
    }
}

fn voice_label(voice: Voice) -> &'static str {
    match voice {
        Voice::Fenrir => "Fenrir (nam)",
        Voice::Bella => "Bella (nữ)",
        Voice::Adam => "Adam (nam)",
        Voice::Michael => "Michael (nam)",
        Voice::Heart => "Heart (nữ)",
    }
}

/// The text box counts in UTF-16 units, the reader in characters.
fn characters_before(text: &str, units: usize) -> usize {
    let mut passed = 0;
    text.chars()
        .take_while(|c| {
            passed += c.len_utf16();
            passed <= units
        })
        .count()
}

fn units_before(text: &str, characters: usize) -> usize {
    text.chars().take(characters).map(char::len_utf16).sum()
}

/// Tenths as people write them: 5 is "0,5" and 20 is "2".
fn tenths(value: u32, comma: char) -> String {
    match value % 10 {
        0 => format!("{}", value / 10),
        rest => format!("{}{comma}{rest}", value / 10),
    }
}

fn duration(seconds: f32) -> String {
    let all = seconds.round() as u32;
    match (all / 3600, all / 60 % 60, all % 60) {
        (0, 0, s) => format!("{s} giây"),
        (0, m, s) => format!("{m} phút {s} giây"),
        (h, m, _) => format!("{h} giờ {m} phút"),
    }
}

/// Letters that Vietnamese has and English text practically never does. Pause
/// marks do not count.
fn looks_vietnamese(text: &str) -> bool {
    let vietnamese = |c| matches!(c, 'ă' | 'Ă' | 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư' | '\u{1ea0}'..='\u{1ef9}');
    pieces(text, Pauses::default())
        .iter()
        .any(|p| matches!(p, Piece::Speech(s) if s.chars().any(vietnamese)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_is_noticed_and_english_is_not() {
        assert!(looks_vietnamese("Xin chào bạn"));
        assert!(!looks_vietnamese("Wait. [nghỉ 2s] Go on."));
        assert!(!looks_vietnamese("A café, naïve “quotes” and 5 °C"));
    }

    #[test]
    fn places_convert_both_ways() {
        let text = "a😀é\r\nb";
        for (characters, units) in [(0, 0), (1, 1), (2, 3), (3, 4), (5, 6), (6, 7)] {
            assert_eq!(units_before(text, characters), units);
            assert_eq!(characters_before(text, units), characters);
        }
        assert_eq!(characters_before(text, 99), 6);
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(2.6), "3 giây");
        assert_eq!(duration(80.0), "1 phút 20 giây");
        assert_eq!(duration(7500.0), "2 giờ 5 phút");
        assert_eq!((tenths(5, ','), tenths(20, '.')), ("0,5".into(), "2".into()));
    }
}
