"""Checks the real window: `python tools/test_window.py EXE WORK_FOLDER [PICTURE.png [STOPPED.png]]`.

Runs on an invisible desktop and makes no sound (see hidden_window.py).
"""
import shutil
import subprocess
import sys
import time
import wave
from pathlib import Path

from hidden_window import *

exe, work = Path(sys.argv[1]), Path(sys.argv[2])
sys.stdout.reconfigure(encoding="utf8")
data = work / "window-data"
if data.exists():
    shutil.rmtree(data)
work.mkdir(parents=True, exist_ok=True)


def passed(what):
    print("ok:", what, flush=True)


with App(exe, data) as app:
    print(f"window after {app.start_ms:.0f} ms")
    assert app.voice() == FENRIR and app.checked(NORMAL) and app.text(SPEED_TEXT) == "1,0×"
    passed("first start has Fenrir, normal, 1.0")

    app.type("One. Two.")
    began = time.time()
    app.click(READ)
    assert app.text(READ) == "Dừng" and not app.enabled(SAVE)
    app.wait_text(STATUS, "Đã đọc xong", 15)
    assert app.text(READ) == "Đọc" and app.enabled(SAVE)
    took = time.time() - began
    assert took > 1, f"finished after {took:.2f} s, sooner than the sound lasts"
    passed(f"reads to the end in {took:.1f} s")

    app.type("The old man rowed his little boat to the middle of the river.\r\n" * 40)
    app.click(READ)
    time.sleep(1)
    app.click(READ)
    assert app.text(STATUS).startswith("Đã dừng.") and app.text(READ) == "Đọc"
    app.type("Again.")
    app.click(READ)
    app.wait_text(STATUS, "Đã đọc xong", 10)
    passed("stops at once and reads again")

    assert app.focus() == app.item(READ)
    order = [READ_FROM, SAVE, INSERT_PAUSE, OPTIONS, EDIT, VOICE, NORMAL, SLOWER, FASTER, READ, READ_FROM, SAVE, INSERT_PAUSE, OPTIONS, EDIT]
    for control in order:
        app.press(VK_TAB)
        assert app.focus() == app.item(control), control
    app.press(VK_ESCAPE)
    assert not app.ended(0.2), "Esc closed the window"
    u.SendMessageW(app.item(VOICE), CB_SHOWDROPDOWN, 1, None)
    u.PostMessageW(app.item(VOICE), WM_KEYDOWN, VK_ESCAPE, None)
    time.sleep(0.2)
    assert not u.SendMessageW(app.item(VOICE), CB_GETDROPPEDSTATE, 0, None), "Esc left the list open"
    app.type("This is a long sentence that Esc will stop in the middle. " * 5)
    app.click(READ)
    time.sleep(0.5)
    app.press(VK_ESCAPE)
    assert app.text(STATUS).startswith("Đã dừng.")
    passed("Tab visits every control and Esc stops, without closing the window")

    app.type(" ... ")
    app.click(READ)
    app.wait_text(STATUS, "Chưa có chữ", 5)
    passed("empty text is explained")

    for voice in (BELLA, ADAM, MICHAEL, HEART, FENRIR):
        app.choose_voice(voice)
        app.type("Hello.")
        app.click(READ)
        app.wait_text(STATUS, "Đã đọc xong", 10)
    app.choose_voice(HEART)
    app.click(WHISPER)
    for _ in range(3):
        app.click(FASTER)
    assert app.text(SPEED_TEXT) == "1,3×"
    for _ in range(12):
        app.click(FASTER)
    assert app.text(SPEED_TEXT) == "2,0×" and not app.enabled(FASTER)
    for _ in range(8):
        app.click(SLOWER)
    assert app.text(SPEED_TEXT) == "1,2×"
    passed("voice, style and speed change within their limits")

    target = work / "thử lưu.wav"
    target.unlink(missing_ok=True)
    app.type("Saved to a file. With two sentences.")
    app.save(target.resolve(), 10)
    with wave.open(str(target)) as sound:
        seconds = sound.getnframes() / sound.getframerate()
        assert (sound.getframerate(), sound.getnchannels(), sound.getsampwidth()) == (24000, 1, 2)
    assert 1.5 < seconds < 6, seconds
    passed(f"saves a WAV file of {seconds:.1f} s through the Windows dialog")

    app.type("Before.")
    u.PostMessageW(app.item(INSERT_PAUSE), BM_CLICK, 0, None)
    time.sleep(0.4)
    for key in (VK_DOWN, VK_DOWN, VK_RETURN):
        u.PostMessageW(app.window, WM_KEYDOWN, key, None)
        time.sleep(0.1)
    assert app.text(EDIT) == "Before. [nghỉ 0.5s] ", app.text(EDIT)
    app.click(OPTIONS)
    assert (app.text(SENTENCE_TEXT), app.text(PARAGRAPH_TEXT)) == ("0,2 giây", "0,5 giây")
    for _ in range(3):
        app.click(SENTENCE_LESS)
    assert app.text(SENTENCE_TEXT) == "0 giây" and not app.enabled(SENTENCE_LESS)
    for _ in range(5):
        app.click(PARAGRAPH_MORE)
    assert app.text(PARAGRAPH_TEXT) == "1 giây"
    app.click(OPTIONS)
    passed("pauses are inserted at the cursor and set in the options")

    first, second_one, third = "The first sentence is here.", "Then “two” 😀 comes.", "Now three."
    text = f"{first}\r\n\r\n{second_one} [nghỉ 4s] {third}"
    units = lambda t: len(t.encode("utf-16-le")) // 2
    second_at = units(first) + 4
    app.type(text)
    everything = app.lasted(lambda: app.click(READ))
    app.select(units(text) - 4)
    rest = app.lasted(lambda: app.click(READ_FROM))
    assert rest < everything - 4, (rest, everything)
    app.select(units(text))
    app.click(READ_FROM)
    app.wait_text(STATUS, "Sau con trỏ không còn", 5)
    passed(f"reads from the cursor: {rest:.1f} s in place of {everything:.1f} s")

    # Stops in the four seconds of silence, which are long enough to hit.
    app.select(0)
    app.click(READ)
    time.sleep(everything - rest - 1.5)
    app.click(READ)
    mark = text.index("[nghỉ")
    assert app.selected() == (units(text[:mark]), units(text[: mark + 9])), app.selected()
    app.select(second_at + 5)
    app.click(READ_FROM)
    time.sleep(0.5)
    if len(sys.argv) > 4:
        app.picture(sys.argv[4].replace(".png", "-reading.png"))
    app.click(READ)
    assert app.selected() == (second_at, second_at + units(second_one)), app.selected()
    if len(sys.argv) > 4:
        app.picture(sys.argv[4])
    passed("stopping puts the cursor at what was being heard")

    app.click(READ_FROM)
    time.sleep(0.4)
    app.select(3)
    app.click(READ)
    assert app.selected() == (3, 3) and app.text(STATUS) == "Đã dừng."
    app.click(READ)
    time.sleep(0.4)
    app.type("Changed meanwhile. And more.")
    app.select(8)
    app.click(READ)
    assert app.selected() == (8, 8)
    passed("a cursor or text changed while reading is left alone")

    # About eight minutes of sound: long enough to notice what does not scale.
    sentence = "The old man rowed his little boat to the middle of the river, and listened."
    app.type("\r\n".join([sentence + " [nghỉ 1s] " + sentence] * 45))
    target = work / "long.wav"
    target.unlink(missing_ok=True)
    began = time.time()
    app.save(target.resolve(), 90)
    with wave.open(str(target)) as sound:
        seconds = sound.getnframes() / sound.getframerate()
    assert target.stat().st_size == 44 + sound.getnframes() * 2
    assert not list(work.glob("*.part"))
    passed(f"saves {seconds / 60:.1f} minutes in {time.time() - began:.0f} s")
    app.click(READ)
    time.sleep(1)
    app.click(READ)
    assert app.text(STATUS).startswith("Đã dừng.")
    passed("long text starts and stops at once")

    app.type("Xin chào bạn.")
    app.click(READ)
    app.wait_text(STATUS, "chỉ đọc đúng tiếng Anh", 2)
    app.wait_text(STATUS, "Đã đọc xong", 15)
    passed("Vietnamese text gets a note")

    text = "Kept text, “with quotes”.\r\n" + "A second line that is long enough to need a scroll bar.\r\n" * 14
    app.type(text)
    app.click(OPTIONS)
    app.click(READ)
    time.sleep(0.4)
    if len(sys.argv) > 3:
        app.picture(sys.argv[3])

    second = App(exe, data, app.name)
    try:
        second.start()
    except AssertionError:
        pass
    assert second.ended(5) and not app.ended(0)
    passed("a second start only shows the first window")

    # Closes while still reading.
    app.close(5)
    passed("closes at once while reading")

with App(exe, data) as app:
    assert app.text(EDIT) == text and app.voice() == HEART and app.checked(WHISPER)
    assert app.text(SPEED_TEXT) == "1,2×"
    assert (app.text(SENTENCE_TEXT), app.text(PARAGRAPH_TEXT)) == ("0 giây", "1 giây")
    passed("text and settings are kept")
    app.close()

# A file from the first trial keeps its voice, although the default is another.
(data / "settings.txt").write_text("voice=michael\nwhisper=0\nspeed=1.0\nauto_update=1\n")
with App(exe, data) as app:
    assert app.voice() == MICHAEL
    passed("a voice chosen in an earlier version is kept")
    app.close()
print("all passed")
