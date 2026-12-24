"""Runs the app on an invisible desktop, silently, and drives its window.

Nothing appears on the screen and nothing is heard. Used by the test scripts.
"""
import ctypes
import os
import time
from ctypes import wintypes as w

u = ctypes.WinDLL("user32", use_last_error=True)
k = ctypes.WinDLL("kernel32", use_last_error=True)
g = ctypes.WinDLL("gdi32", use_last_error=True)
u.CreateDesktopW.restype = u.FindWindowW.restype = u.GetDlgItem.restype = w.HANDLE
u.FindWindowExW.restype = w.HANDLE
u.FindWindowExW.argtypes = [w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR]
u.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p]
u.SetThreadDesktop.argtypes = [w.HANDLE]
u.GetDlgItem.argtypes = [w.HWND, ctypes.c_int]
u.SendMessageW.argtypes = u.PostMessageW.argtypes = [w.HWND, w.UINT, ctypes.c_size_t, ctypes.c_void_p]
u.SendMessageW.restype = ctypes.c_ssize_t
u.GetWindowDC.restype = w.HDC
u.GetWindowDC.argtypes = u.IsWindow.argtypes = u.IsWindowEnabled.argtypes = u.IsWindowVisible.argtypes = [w.HWND]
u.ReleaseDC.argtypes = [w.HWND, w.HDC]
u.PrintWindow.argtypes = [w.HWND, w.HDC, w.UINT]
u.GetWindowRect.argtypes = [w.HWND, ctypes.c_void_p]
u.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.c_void_p]
u.SetWindowPos.argtypes = [w.HWND, w.HWND] + [ctypes.c_int] * 4 + [w.UINT]
g.CreateCompatibleDC.restype = g.CreateCompatibleBitmap.restype = g.SelectObject.restype = w.HANDLE
g.CreateCompatibleDC.argtypes = g.DeleteDC.argtypes = [w.HDC]
g.CreateCompatibleBitmap.argtypes = [w.HDC, ctypes.c_int, ctypes.c_int]
g.SelectObject.argtypes = [w.HDC, w.HANDLE]
g.DeleteObject.argtypes = [w.HANDLE]
g.GetDIBits.argtypes = [w.HDC, w.HANDLE, w.UINT, w.UINT, ctypes.c_void_p, ctypes.c_void_p, w.UINT]
k.OpenProcess.restype = w.HANDLE
k.WaitForSingleObject.argtypes = k.TerminateProcess.argtypes = [w.HANDLE, w.DWORD]

EDIT, VOICE, NORMAL, WHISPER, SLOWER, FASTER, READ, SAVE, OPTIONS, AUTO_UPDATE = range(100, 110)
SPEED_TEXT, STATUS, ABOUT, UPDATE_TEXT, INSERT_PAUSE = range(110, 115)
SENTENCE_LESS, SENTENCE_TEXT, SENTENCE_MORE = 116, 117, 118
PARAGRAPH_LESS, PARAGRAPH_TEXT, PARAGRAPH_MORE = 120, 121, 122
READ_FROM, ABOUT_BUTTON, UPDATE_NOW, HELP, ABOUT_TITLE, WEBSITE, YOUTUBE, GITHUB, EMAIL = range(123, 132)
FENRIR, BELLA, ADAM, MICHAEL, HEART = range(5)
WM_SETTEXT, WM_GETTEXT, WM_CLOSE, BM_CLICK, BM_GETCHECK = 0x0C, 0x0D, 0x10, 0xF5, 0xF0
EM_GETSEL, EM_SETSEL, EM_REPLACESEL = 0xB0, 0xB1, 0xC2
CB_GETCURSEL, CB_SHOWDROPDOWN, CB_GETDROPPEDSTATE = 0x147, 0x14F, 0x157
VK_DOWN, VK_UP, VK_RETURN = 0x28, 0x26, 0x0D
WM_KEYDOWN, VK_TAB, VK_ESCAPE = 0x100, 0x09, 0x1B


class StartupInfo(ctypes.Structure):
    _fields_ = (
        [("cb", w.DWORD), ("r", w.LPWSTR), ("desk", w.LPWSTR), ("title", w.LPWSTR)]
        + [(f"d{i}", w.DWORD) for i in range(8)]
        + [("show", w.WORD), ("cb2", w.WORD), ("r2", ctypes.c_void_p)]
        + [("i", w.HANDLE), ("o", w.HANDLE), ("e", w.HANDLE)]
    )


class ProcessInfo(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


class GuiThreadInfo(ctypes.Structure):
    _fields_ = [("cb", w.DWORD), ("flags", w.DWORD)] + [
        (n, w.HWND) for n in ("active", "focus", "capture", "menu", "move", "caret")
    ] + [("r", w.RECT)]


class App:
    """The app on its own desktop; `with App(exe, data) as app:` always ends it."""

    def __init__(self, exe, data, desktop=None):
        self.exe = os.path.abspath(exe)
        self.name = desktop or f"HummingbirdTest{os.getpid()}"
        self.desktop = u.CreateDesktopW(self.name, None, None, 0, 0x10000000, None)
        assert self.desktop, ctypes.get_last_error()
        assert u.SetThreadDesktop(self.desktop), ctypes.get_last_error()
        os.environ["HUMMINGBIRD_DATA"] = os.path.abspath(data)
        os.environ["HUMMINGBIRD_SILENT"] = "1"

    def start(self, wait=10.0):
        info = StartupInfo()
        info.cb = ctypes.sizeof(info)
        info.desk = self.name
        process = ProcessInfo()
        began = time.perf_counter()
        ok = k.CreateProcessW(self.exe, None, None, None, False, 0, None, None, ctypes.byref(info), ctypes.byref(process))
        assert ok, ctypes.get_last_error()
        self.process, self.pid = w.HANDLE(process.process), process.pid
        while time.perf_counter() - began < wait:
            self.window = u.FindWindowW("HummingbirdWindow", None)
            if self.window and u.IsWindowVisible(self.window):
                self.start_ms = (time.perf_counter() - began) * 1000
                return self
            if self.ended(0):
                break
            time.sleep(0.002)
        raise AssertionError("the window did not appear")

    __enter__ = start

    def __exit__(self, *_):
        if not self.ended(0):
            k.TerminateProcess(self.process, 1)
            self.ended(5)

    def ended(self, seconds):
        return k.WaitForSingleObject(self.process, int(seconds * 1000)) == 0

    def item(self, control):
        return u.GetDlgItem(self.window, control)

    def text(self, control):
        buffer = ctypes.create_unicode_buffer(4096)
        u.SendMessageW(self.item(control), WM_GETTEXT, 4096, ctypes.cast(buffer, ctypes.c_void_p))
        return buffer.value

    def type(self, text):
        buffer = ctypes.create_unicode_buffer(text)
        # Replaces everything the way typing does, so the app notices.
        u.SendMessageW(self.item(EDIT), EM_SETSEL, 0, ctypes.c_void_p(-1))
        u.SendMessageW(self.item(EDIT), EM_REPLACESEL, 0, ctypes.cast(buffer, ctypes.c_void_p))

    def click(self, control):
        u.SendMessageW(self.item(control), BM_CLICK, 0, None)

    def press(self, key):
        """A key for the control that has the focus."""
        u.PostMessageW(self.focus(), WM_KEYDOWN, key, None)
        time.sleep(0.15)

    def focus(self):
        info = GuiThreadInfo()
        info.cb = ctypes.sizeof(info)
        assert u.GetGUIThreadInfo(u.GetWindowThreadProcessId(self.window, None), ctypes.byref(info))
        return info.focus

    def select(self, start, end=None):
        u.SendMessageW(self.item(EDIT), EM_SETSEL, start, start if end is None else end)

    def selected(self):
        both = u.SendMessageW(self.item(EDIT), EM_GETSEL, 0, None)
        return both & 0xFFFF, both >> 16 & 0xFFFF

    def save(self, path, seconds):
        """Saves through the Windows dialog and waits until the file is there."""
        u.PostMessageW(self.item(SAVE), BM_CLICK, 0, None)
        dialog, end = None, time.time() + 10
        while not dialog and time.time() < end:
            dialog = u.FindWindowW("#32770", None)
            time.sleep(0.1)
        box, end = None, time.time() + 15
        while not box and time.time() < end:
            # The dialog fills itself bit by bit.
            time.sleep(0.5)
            box = dialog
            for name in ("DUIViewWndClassName", "DirectUIHWND", "FloatNotifySink", "ComboBox", "Edit"):
                box = box and u.FindWindowExW(box, None, name, None)
        assert box, "the save dialog has no place for the name"
        name = ctypes.create_unicode_buffer(str(path))
        u.SendMessageW(box, WM_SETTEXT, 0, ctypes.cast(name, ctypes.c_void_p))
        u.PostMessageW(u.GetDlgItem(dialog, 1), BM_CLICK, 0, None)
        if seconds:
            self.wait_text(STATUS, f"Saved {os.path.basename(path)}", seconds)

    def voice(self):
        return u.SendMessageW(self.item(VOICE), CB_GETCURSEL, 0, None)

    def choose_voice(self, voice):
        """With the arrow keys, as a person would."""
        while self.voice() != voice:
            before = self.voice()
            key = VK_DOWN if voice > before else VK_UP
            u.SendMessageW(self.item(VOICE), WM_KEYDOWN, key, None)
            assert self.voice() != before, "the arrow keys do nothing"

    def checked(self, control):
        return u.SendMessageW(self.item(control), BM_GETCHECK, 0, None) == 1

    def enabled(self, control):
        return bool(u.IsWindowEnabled(self.item(control)))

    def wait_text(self, control, part, seconds):
        end = time.time() + seconds
        while time.time() < end:
            if part in self.text(control):
                return True
            time.sleep(0.02)
        raise AssertionError(f"{part!r} did not appear, but {self.text(control)!r}")

    def lasted(self, start):
        """Seconds from `start()` to the end of the reading."""
        began = time.time()
        start()
        assert self.text(READ) == "Stop"
        self.wait_text(READ, "Read", 60)
        return time.time() - began

    def size(self):
        r = w.RECT()
        u.GetWindowRect(self.window, ctypes.byref(r))
        return r.right - r.left, r.bottom - r.top

    def shown(self, control):
        return bool(u.IsWindowVisible(self.item(control)))

    def follow(self, seconds=10):
        """Goes on with the program that took the place of this one."""
        assert self.ended(seconds), f"the old program did not close: {self.text(UPDATE_TEXT)}"
        end = time.time() + seconds
        while time.time() < end:
            self.window = u.FindWindowW("HummingbirdWindow", None)
            if self.window and u.IsWindowVisible(self.window):
                pid = w.DWORD()
                u.GetWindowThreadProcessId(self.window, ctypes.byref(pid))
                # Wait for it and, if need be, end it.
                self.process, self.pid = w.HANDLE(k.OpenProcess(0x100001, False, pid)), pid.value
                return
            time.sleep(0.05)
        raise AssertionError("no new window appeared")

    def close(self, seconds=10):
        u.PostMessageW(self.window, WM_CLOSE, 0, None)
        assert self.ended(seconds), "the app did not close"

    def picture(self, path):
        from PIL import Image

        r = w.RECT()
        u.GetWindowRect(self.window, ctypes.byref(r))
        width, height = r.right - r.left, r.bottom - r.top
        dc = u.GetWindowDC(self.window)
        memory = g.CreateCompatibleDC(dc)
        bitmap = g.CreateCompatibleBitmap(dc, width, height)
        before = g.SelectObject(memory, bitmap)
        u.PrintWindow(self.window, memory, 2)
        g.SelectObject(memory, before)
        header = (ctypes.c_uint32 * 10)(40, width, (-height) & 0xFFFFFFFF, 1 | 32 << 16)
        pixels = ctypes.create_string_buffer(width * height * 4)
        g.GetDIBits(memory, bitmap, 0, height, pixels, header, 0)
        g.DeleteObject(bitmap)
        g.DeleteDC(memory)
        u.ReleaseDC(self.window, dc)
        Image.frombuffer("RGB", (width, height), pixels, "raw", "BGRX", 0, 1).save(path)
