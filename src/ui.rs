//! The window: plain Win32 with native controls, drawn in the app's colours.

mod paint;
mod worker;

use crate::engine::{Style, Voice, MAX_SPEED, MIN_SPEED};
use crate::settings::{self, Settings, MAX_USUAL_PAUSE};
use crate::text::{parts, pieces, Part, Pauses, Piece};
use crate::update::{self, Ready};
use crate::{wide, VERSION};
use paint::{Look, Painter, Under, SKY_HEIGHT};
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
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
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
const ABOUT_BUTTON: usize = 124;
const UPDATE_NOW: usize = 125;
const HELP: usize = 126;
const ABOUT_TITLE: usize = 127;
const WEBSITE: usize = 128;
const YOUTUBE: usize = 129;
const GITHUB: usize = 130;
const EMAIL: usize = 131;
const LAST: usize = EMAIL;

const IN_SETTINGS: [usize; 12] = [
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
    UPDATE_NOW,
    HELP,
];
const IN_ABOUT: [usize; 6] = [ABOUT_TITLE, ABOUT, WEBSITE, YOUTUBE, GITHUB, EMAIL];
const LINKS: [(usize, &str, &str); 4] = [
    (WEBSITE, "Website", "https://adamusesai.com"),
    (YOUTUBE, "YouTube", "https://www.youtube.com/@adamdungai"),
    (GITHUB, "GitHub", "https://github.com/adamwang99/hummingbird"),
    (EMAIL, "Email", "mailto:hello@adamusesai.com"),
];

/// What is open below the buttons.
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Closed,
    Settings,
    About,
}

/// The room an open panel takes, and the box itself.
const PANEL_HEIGHT: i32 = 170;
const PANEL_BOX: i32 = 156;
/// The room for the controls below the text.
const CONTROLS_HEIGHT: i32 = 154;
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

const MIN_WIDTH: i32 = 624;
const MIN_HEIGHT: i32 = 440;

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
    panel: Cell<Panel>,
    /// How much taller the window became for the panel, in pixels.
    grown: Cell<i32>,
    edit_focused: Cell<bool>,
    last_focus: Cell<HWND>,
    checking: Cell<bool>,
    /// "Check now" was pressed: the answer counts even with updating off.
    asked: Cell<bool>,
    ready: RefCell<Option<Ready>>,
    closed: Cell<bool>,
    /// Held while this window is the only one for its data.
    only_one: HANDLE,
}

/// Tells why the program cannot start.
pub fn show_error(problem: &str) {
    let text = wide(&format!("Hummingbird could not start: {problem}"));
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), wide(TITLE).as_ptr(), MB_ICONERROR) };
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
        let only_one = CreateMutexW(null(), 0, wide(&format!("Local\\Hummingbird:{key}")).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            show_running_window();
            return Ok(());
        }
        update::clean_up();
        let (settings, text) = settings::load(&folder)
            .map_err(|e| format!("your settings and text cannot be read now ({e})"))?;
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
        let app = App {
            window,
            folder,
            worker: Worker::start(window, settings.style),
            settings: RefCell::new(settings),
            painter: RefCell::new(painter),
            busy: Cell::new(false),
            from_cursor: Cell::new(false),
            selection_before: Cell::new(None),
            panel: Cell::new(Panel::Closed),
            grown: Cell::new(0),
            edit_focused: Cell::new(false),
            last_focus: Cell::new(null_mut()),
            checking: Cell::new(false),
            asked: Cell::new(false),
            ready: RefCell::new(None),
            closed: Cell::new(false),
            only_one,
        };
        app.create_controls(&text);
        SetWindowLongPtrW(window, GWLP_USERDATA, &app as *const App as isize);
        let data = &app as *const App as usize;
        SetWindowSubclass(app.control(VOICE), Some(voice_list_proc), 1, data);
        SetWindowSubclass(app.control(EDIT), Some(edit_proc), 1, 0);
        app.painter.borrow_mut().set_dpi(first_dpi(window));
        app.apply_fonts();
        app.size_window(640, 540);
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
        add(NORMAL, "BUTTON", "Normal", first);
        add(WHISPER, "BUTTON", "Whisper", other);
        let push = WS_TABSTOP | WS_GROUP | BS_PUSHBUTTON as u32;
        add(SLOWER, "BUTTON", "Slower", push);
        add(SPEED_TEXT, "STATIC", "", SS_CENTER | SS_CENTERIMAGE);
        add(FASTER, "BUTTON", "Faster", push);
        add(INSERT_PAUSE, "BUTTON", "Add pause", push);
        add(READ, "BUTTON", "Read", push);
        add(READ_FROM, "BUTTON", "Read from cursor", push);
        add(SAVE, "BUTTON", "Save WAV", push);
        add(OPTIONS, "BUTTON", "Settings", push);
        add(ABOUT_BUTTON, "BUTTON", "About", push);
        add(STATUS, "STATIC", "", SS_CENTERIMAGE | SS_ENDELLIPSIS);
        for (label, text, less, value, more) in [
            (SENTENCE_LABEL, "Sentence pause", SENTENCE_LESS, SENTENCE_TEXT, SENTENCE_MORE),
            (PARAGRAPH_LABEL, "Paragraph pause", PARAGRAPH_LESS, PARAGRAPH_TEXT, PARAGRAPH_MORE),
        ] {
            add(label, "STATIC", text, SS_CENTERIMAGE);
            add(less, "BUTTON", &format!("{text}: shorter"), push);
            add(value, "STATIC", "", SS_CENTER | SS_CENTERIMAGE);
            add(more, "BUTTON", &format!("{text}: longer"), push);
        }
        let check = WS_TABSTOP | WS_GROUP | BS_AUTOCHECKBOX as u32;
        add(AUTO_UPDATE, "BUTTON", "Update automatically", check);
        add(UPDATE_TEXT, "STATIC", "", SS_CENTERIMAGE | SS_ENDELLIPSIS);
        add(UPDATE_NOW, "BUTTON", "Check now", push);
        let help = "Ctrl+Enter reads, Ctrl+Shift+Enter reads from the cursor, Esc stops.\n\
                    Write [pause 2s] in your text for exactly two seconds of silence, up to 60.";
        add(HELP, "STATIC", help, 0);
        let title = format!("Hummingbird {VERSION}, free forever");
        add(ABOUT_TITLE, "STATIC", &title, SS_CENTERIMAGE);
        let about = "Natural English speech in one tiny file, made for modest PCs too.\n\
                     Your text never leaves this PC. The internet is only used to look for updates.\n\
                     Made by Adam Wang (Adam Uses AI). Learn with discernment, work with purpose.\n\
                     With thanks to Chotu TTS, Kokoro-82M, uccharan and rten.";
        add(ABOUT, "STATIC", about, 0);
        for (id, name, _) in LINKS {
            add(id, "BUTTON", name, push);
        }

        let s = self.settings.borrow();
        let voice = Voice::ALL.iter().position(|v| *v == s.voice);
        SendMessageW(voices, CB_SETCURSEL, voice.unwrap_or(0), 0);
        let style = if s.style.whisper { WHISPER } else { NORMAL };
        CheckRadioButton(self.window, NORMAL as i32, WHISPER as i32, style as i32);
        CheckDlgButton(self.window, AUTO_UPDATE as i32, s.auto_update as u32);
        if !update::is_available() {
            EnableWindow(self.control(AUTO_UPDATE), 0);
            EnableWindow(self.control(UPDATE_NOW), 0);
            self.set_text(UPDATE_TEXT, "Updates start with the first public release.");
        }
        self.show_speed(s.style.speed);
        self.show_pauses(s.pauses);
    }

    unsafe fn show_pauses(&self, pauses: Pauses) {
        for (ms, less, value, more) in [
            (pauses.sentence, SENTENCE_LESS, SENTENCE_TEXT, SENTENCE_MORE),
            (pauses.paragraph, PARAGRAPH_LESS, PARAGRAPH_TEXT, PARAGRAPH_MORE),
        ] {
            self.set_text(value, &format!("{} s", tenths(ms / 100)));
            EnableWindow(self.control(less), (ms > 0) as i32);
            EnableWindow(self.control(more), (ms < MAX_USUAL_PAUSE) as i32);
        }
    }

    unsafe fn set_text(&self, id: usize, text: &str) {
        SetWindowTextW(self.control(id), wide(text).as_ptr());
    }

    unsafe fn show_speed(&self, speed: f32) {
        self.set_text(SPEED_TEXT, &format!("{speed:.1}×"));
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
                | PARAGRAPH_TEXT | HELP => painter.small_font,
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

    fn panel_height(&self) -> i32 {
        if self.panel.get() == Panel::Closed {
            0
        } else {
            PANEL_HEIGHT
        }
    }

    /// The white card around the text, in pixels.
    unsafe fn card(&self) -> RECT {
        let painter = self.painter.borrow();
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(self.window, &mut r);
        let below = CONTROLS_HEIGHT + self.panel_height();
        RECT {
            left: painter.px(24),
            top: painter.px(SKY_HEIGHT + 16),
            right: r.right - painter.px(24),
            bottom: r.bottom - painter.px(below),
        }
    }

    unsafe fn layout(&self) {
        let card = self.card();
        let panel = self.panel.get();
        let painter = self.painter.borrow();
        let px = |v| painter.px(v);
        // Control, left, top, width and height in pixels.
        let mut places: Vec<(usize, i32, i32, i32, i32)> = Vec::new();
        let mut under = Vec::new();
        let (pad_x, pad_y) = (px(14), px(12));
        // Whole lines only: no half line at the bottom.
        let line = painter.text_line_height;
        let lines = (card.bottom - card.top - 2 * pad_y) / line;
        let width = card.right - card.left - pad_x - px(6);
        places.push((EDIT, card.left + pad_x, card.top + pad_y, width, lines * line));

        // Controls that belong together share a track. Returns its right end.
        let mut track = |x: i32, y: i32, height: i32, parts: &[(usize, i32)]| {
            let gap = px(3);
            let mut at = x + gap;
            for (id, width) in parts {
                places.push((*id, at, y + gap, px(*width), px(height) - 2 * gap));
                at += px(*width);
            }
            under.push(Under::Track([x, y, at + gap, y + px(height)]));
            at + gap
        };
        let voice_row = card.bottom + px(16);
        let x = card.left + px(150 + 12);
        let x = track(x, voice_row, 36, &[(NORMAL, 78), (WHISPER, 80)]) + px(12);
        track(x, voice_row, 36, &[(SLOWER, 32), (SPEED_TEXT, 46), (FASTER, 32)]);
        let inside = card.left + px(16);
        let top = card.bottom + px(CONTROLS_HEIGHT);
        if panel == Panel::Settings {
            let (label, y) = (px(104), top + px(12));
            let parts = [(SENTENCE_LESS, 30), (SENTENCE_TEXT, 50), (SENTENCE_MORE, 30)];
            let x = track(inside + label, y, 34, &parts) + px(28);
            let parts = [(PARAGRAPH_LESS, 30), (PARAGRAPH_TEXT, 50), (PARAGRAPH_MORE, 30)];
            track(x + label + px(6), y, 34, &parts);
            places.push((SENTENCE_LABEL, inside, y, label, px(34)));
            places.push((PARAGRAPH_LABEL, x, y, label + px(6), px(34)));
        }

        places.push((VOICE, card.left, voice_row + px(1), px(150), px(34)));
        places.push((INSERT_PAUSE, card.right - px(118), voice_row, px(118), px(36)));
        let y = voice_row + px(36 + 14);
        places.push((READ, card.left, y, px(122), px(44)));
        places.push((READ_FROM, card.left + px(130), y, px(150), px(44)));
        places.push((SAVE, card.left + px(288), y, px(98), px(44)));
        places.push((ABOUT_BUTTON, card.right - px(66), y + px(4), px(66), px(36)));
        places.push((OPTIONS, card.right - px(66 + 4 + 82), y + px(4), px(82), px(36)));
        let y = y + px(44 + 8);
        places.push((STATUS, card.left, y, card.right - card.left, px(22)));

        let right = card.right - px(16);
        let width = right - inside;
        match panel {
            Panel::Closed => {}
            Panel::Settings => {
                let y = top + px(12 + 34 + 12);
                places.push((AUTO_UPDATE, inside, y, px(156), px(32)));
                let note = inside + px(168);
                places.push((UPDATE_TEXT, note, y, right - px(112) - note, px(32)));
                places.push((UPDATE_NOW, right - px(104), y, px(104), px(32)));
                places.push((HELP, inside, y + px(32 + 12), width, px(40)));
            }
            Panel::About => {
                places.push((ABOUT_TITLE, inside, top + px(10), width, px(22)));
                places.push((ABOUT, inside, top + px(35), width, px(74)));
                for (i, (id, _, _)) in LINKS.iter().enumerate() {
                    // The first word lines up with the text above.
                    let x = inside - px(8) + px(82) * i as i32;
                    places.push((*id, x, top + px(114), px(78), px(32)));
                }
            }
        }
        if panel != Panel::Closed {
            // First, so that the tracks lie on it.
            let whole = [card.left, top, card.right, top + px(PANEL_BOX)];
            under.insert(0, Under::Panel(whole));
        }
        // The list sets its own height from the height of its text line.
        let frame = 2 * GetSystemMetricsForDpi(SM_CYFIXEDFRAME, painter.dpi());
        let line = (px(34) - frame) as isize;
        let row = px(28) as isize;
        drop(painter);

        let mut client: RECT = std::mem::zeroed();
        GetClientRect(self.window, &mut client);
        let (width, height) = (client.right, client.bottom);
        self.painter.borrow_mut().set_scene(width, height, top, under);
        SendMessageW(self.control(VOICE), CB_SETITEMHEIGHT, usize::MAX, line);
        SendMessageW(self.control(VOICE), CB_SETITEMHEIGHT, 0, row);
        for (id, x, y, w, h) in places {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
            SetWindowPos(self.control(id), null_mut(), x, y, w, h, flags);
        }
        let shown = |open| if open { SW_SHOWNA } else { SW_HIDE };
        for id in IN_SETTINGS {
            ShowWindow(self.control(id), shown(panel == Panel::Settings));
        }
        for id in IN_ABOUT {
            ShowWindow(self.control(id), shown(panel == Panel::About));
        }
        self.update_scroll_bar();
        RedrawWindow(self.window, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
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
                let strong = !matches!(id, ABOUT | UPDATE_TEXT | HELP);
                SetTextColor(dc, if strong { paint::NAVY } else { paint::GREY });
                Some(painter.see_through(dc, lparam as HWND) as LRESULT)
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
                let (x, y) = self.outer_size(MIN_WIDTH, MIN_HEIGHT + self.panel_height());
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
            OPTIONS => self.toggle(Panel::Settings),
            ABOUT_BUTTON => self.toggle(Panel::About),
            WEBSITE..=EMAIL => self.open_link(LINKS[id - WEBSITE].2),
            UPDATE_NOW if self.ready.borrow().is_some() => self.restart(),
            UPDATE_NOW => {
                self.asked.set(true);
                self.look_for_update();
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
                    self.set_text(UPDATE_NOW, "Check now");
                }
            }
            _ => {}
        }
    }

    /// Offers some lengths and puts a mark at the place of the cursor.
    unsafe fn insert_pause(&self) {
        let menu = CreatePopupMenu();
        for (i, length) in PAUSE_MENU.iter().enumerate() {
            let label = wide(&format!("{} s", tenths(*length)));
            AppendMenuW(menu, MF_STRING, i + 1, label.as_ptr());
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(self.control(INSERT_PAUSE), &mut r);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN;
        let chosen = TrackPopupMenu(menu, flags, r.left, r.bottom, 0, self.window, null());
        DestroyMenu(menu);
        if let Some(length) = (chosen as usize).checked_sub(1).map(|i| PAUSE_MENU[i]) {
            let mark = wide(&format!(" [pause {}s] ", tenths(length)));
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

    /// Opens a panel in place of any other, or closes it.
    unsafe fn toggle(&self, panel: Panel) {
        let before = self.panel.get();
        let now = if before == panel { Panel::Closed } else { panel };
        self.panel.set(now);
        if (before == Panel::Closed) != (now == Panel::Closed) && IsZoomed(self.window) == 0 {
            self.make_room_for_panel(now != Panel::Closed);
        }
        self.layout();
    }

    /// Makes the window taller for the panel, as far as the screen allows, or as
    /// it was before.
    unsafe fn make_room_for_panel(&self, open: bool) {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(self.window, &mut r);
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromWindow(self.window, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        );
        let screen = monitor.rcWork;
        let before = r.bottom - r.top;
        let height = if open {
            let wanted = before + self.painter.borrow().px(PANEL_HEIGHT);
            wanted.min(screen.bottom - screen.top).max(before)
        } else {
            before - self.grown.get()
        };
        self.grown.set(if open { height - before } else { 0 });
        let top = if open {
            r.top.min(screen.bottom - height).max(screen.top.min(r.top))
        } else {
            r.top
        };
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(self.window, null_mut(), r.left, top, r.right - r.left, height, flags);
    }

    unsafe fn open_link(&self, address: &str) {
        // Tests must not open a browser.
        if std::env::var_os("HUMMINGBIRD_SILENT").is_some() {
            self.set_text(STATUS, address);
            return;
        }
        let (open, address) = (wide("open"), wide(address));
        ShellExecuteW(
            self.window,
            open.as_ptr(),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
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
        self.set_text(READ, if busy { "Stop" } else { "Read" });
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
        let note = if looks_foreign(&text) {
            "Reading. Hummingbird only speaks English well."
        } else {
            "Reading…"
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
        self.set_text(STATUS, "Making the WAV file…");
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
        let filter = wide("WAV file\0*.wav\0");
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
                "Stopped. Press “Read from cursor” to go on with this sentence."
            } else {
                "Stopped."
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
            News::Progress(seconds) => (format!("Making the file: {}", duration(seconds)), false),
            News::Spoken => ("Finished.".to_string(), true),
            News::Saved(path, seconds) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                (format!("Saved {name} ({})", duration(seconds)), true)
            }
            News::Nothing if self.from_cursor.get() => {
                ("There is nothing to read after the cursor.".to_string(), true)
            }
            News::Nothing => ("There is nothing to read yet.".to_string(), true),
            News::Failed(e) => (format!("That did not work: {e}"), true),
        };
        self.set_text(STATUS, &text);
        if finished {
            self.set_busy(false);
        }
    }

    unsafe fn look_for_update(&self) {
        let wanted = self.settings.borrow().auto_update || self.asked.get();
        if !wanted
            || !update::is_available()
            || self.checking.get()
            || self.ready.borrow().is_some()
        {
            return;
        }
        self.checking.set(true);
        self.set_text(UPDATE_TEXT, "Looking for a new version…");
        let window = self.window as isize;
        std::thread::spawn(move || {
            post(window, WM_UPDATE, update::check_and_download());
        });
    }

    unsafe fn update_result(&self, result: UpdateResult) {
        self.checking.set(false);
        let wanted = self.settings.borrow().auto_update || self.asked.get();
        self.asked.set(false);
        let text = match result {
            Ok(Some(ready)) if !wanted => {
                ready.discard();
                String::new()
            }
            Ok(Some(ready)) => {
                if !self.busy.get() {
                    let news = format!(
                        "Version {} is ready and starts the next time you open Hummingbird.",
                        ready.version
                    );
                    self.set_text(STATUS, &news);
                }
                let text = format!("Version {} is ready.", ready.version);
                *self.ready.borrow_mut() = Some(ready);
                self.set_text(UPDATE_NOW, "Restart now");
                text
            }
            Ok(None) => "You have the newest version.".to_string(),
            Err(e) => format!("Could not update: {e}"),
        };
        self.set_text(UPDATE_TEXT, &text);
    }

    /// Changes to the downloaded version at once.
    unsafe fn restart(&self) {
        let Some(ready) = self.ready.take() else {
            return;
        };
        let started = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| ready.install().map(|()| exe));
        let exe = match started {
            Ok(exe) => exe,
            Err(e) => {
                self.set_text(UPDATE_TEXT, &format!("Could not update: {e}"));
                self.set_text(UPDATE_NOW, "Check now");
                return;
            }
        };
        ShowWindow(self.window, SW_HIDE);
        self.close();
        // The new one must not take this one for a second window.
        CloseHandle(self.only_one);
        let _ = std::process::Command::new(exe).spawn();
        DestroyWindow(self.window);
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
            painter.draw_scene(dc, &client);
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
        self.painter.borrow().voice_box(list, dc, &area, label, focused);
    }

    unsafe fn draw_button(&self, id: usize, draw: &NMCUSTOMDRAW) {
        let button = draw.hdr.hwndFrom;
        let on = SendMessageW(button, BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
        let mut buffer = [0u16; 64];
        let length = GetWindowTextW(button, buffer.as_mut_ptr(), 64) as usize;
        let name = String::from_utf16_lossy(&buffer[..length]);
        let (look, label) = match id {
            READ => (Look::Main(self.busy.get()), name.as_str()),
            NORMAL | WHISPER => (Look::Segment(on), name.as_str()),
            SLOWER | SENTENCE_LESS | PARAGRAPH_LESS => (Look::Segment(false), "−"),
            FASTER | SENTENCE_MORE | PARAGRAPH_MORE => (Look::Segment(false), "+"),
            INSERT_PAUSE => (Look::Menu, name.as_str()),
            OPTIONS => (Look::Quiet(self.panel.get() == Panel::Settings), name.as_str()),
            ABOUT_BUTTON => (Look::Quiet(self.panel.get() == Panel::About), name.as_str()),
            WEBSITE..=EMAIL => (Look::Quiet(false), name.as_str()),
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
        Voice::Fenrir => "Fenrir (male)",
        Voice::Bella => "Bella (female)",
        Voice::Adam => "Adam (male)",
        Voice::Michael => "Michael (male)",
        Voice::Heart => "Heart (female)",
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

/// Tenths as people write them: 5 is "0.5" and 20 is "2".
fn tenths(value: u32) -> String {
    match value % 10 {
        0 => format!("{}", value / 10),
        rest => format!("{}.{rest}", value / 10),
    }
}

fn duration(seconds: f32) -> String {
    let all = seconds.round() as u32;
    match (all / 3600, all / 60 % 60, all % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// Letters that English text practically never has: the Vietnamese ones and all
/// other alphabets, but not signs such as ™. Pause marks do not count.
fn looks_foreign(text: &str) -> bool {
    let foreign = |c: char| {
        matches!(c, 'ă' | 'Ă' | 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư')
            || c >= '\u{400}'
                && c.is_alphabetic()
                && !matches!(c, '\u{2000}'..='\u{2fff}' | '\u{fb00}'..='\u{fb06}')
    };
    pieces(text, Pauses::default())
        .iter()
        .any(|p| matches!(p, Piece::Speech(s) if s.chars().any(foreign)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_languages_are_noticed_and_english_is_not() {
        assert!(looks_foreign("Xin chào bạn"));
        assert!(looks_foreign("Привет"));
        assert!(!looks_foreign("Eﬃcient ﬁles™ at 300 K"));
        assert!(!looks_foreign("Wait. [nghỉ 2s] Go on."));
        assert!(!looks_foreign("A café, naïve “quotes” and 5 °C"));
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
        assert_eq!(duration(2.6), "3 s");
        assert_eq!(duration(80.0), "1 min 20 s");
        assert_eq!(duration(7500.0), "2 h 5 min");
        assert_eq!((tenths(5), tenths(20)), ("0.5".into(), "2".into()));
    }
}
