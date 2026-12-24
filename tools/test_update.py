"""Checks updating for real: `python tools/test_update.py WORK_FOLDER [PROFILE]`.

Builds 1.0.0 and 1.0.1 with a throwaway key and a feed on this computer, then
runs the cases side by side on invisible desktops, silently. Each case waits for
the app's own first check, 10 seconds after its start.
"""
import http.server
import os
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

TEXT = "My own text stays, “quotes” 😀 too.\r\nSecond line."
ROOT = Path(__file__).resolve().parent.parent
PORT = 8765


def u_click(app, control):
    """Presses without waiting: the window goes away."""
    from hidden_window import BM_CLICK, u

    u.PostMessageW(app.item(control), BM_CLICK, 0, None)


def case(name, folder):
    """Runs in its own process, because a desktop belongs to a thread."""
    from hidden_window import AUTO_UPDATE, BELLA, EDIT, FASTER, OPTIONS, READ, SPEED_TEXT, UPDATE_NOW, UPDATE_TEXT, App, ABOUT_TITLE

    exe, data = folder / "Hummingbird.exe", folder / "data"
    old = exe.read_bytes()
    beside = lambda: sorted(p.name for p in folder.iterdir() if p.name != "data")
    if name == "off":
        data.mkdir()
        (data / "settings.txt").write_text("auto_update=0\n")
    with App(exe, data) as app:
        app.type(TEXT)
        app.choose_voice(BELLA)
        app.click(FASTER)
        assert "1.0.0" in app.text(ABOUT_TITLE)
        if name == "restart":
            # Asks by hand, with updating switched off, and changes at once.
            app.click(OPTIONS)
            app.click(AUTO_UPDATE)
            app.click(UPDATE_NOW)
            app.wait_text(UPDATE_NOW, "Restart now", 20)
            app.click(READ)
            u_click(app, UPDATE_NOW)
            app.follow()
            assert "1.0.1" in app.text(ABOUT_TITLE) and app.text(EDIT) == TEXT
            assert app.voice() == BELLA and not app.checked(AUTO_UPDATE)
            app.wait_text(READ, "Read", 1)
            end = time.time() + 10
            while beside() != ["Hummingbird.exe"] and time.time() < end:
                time.sleep(0.2)
            assert exe.read_bytes() != old and beside() == ["Hummingbird.exe"], beside()
            app.close()
            assert (data / "text.txt").read_bytes().decode("utf8") == TEXT
            return
        if name == "good":
            app.wait_text(UPDATE_TEXT, "Version 1.0.1 is ready", 20)
            assert exe.read_bytes() == old, "swapped before closing"
        elif name == "off":
            time.sleep(14)
            assert not app.checked(AUTO_UPDATE) and app.text(UPDATE_TEXT) == ""
        elif name == "older":
            app.wait_text(UPDATE_TEXT, "newest version", 20)
        elif name == "bad-signature":
            app.wait_text(UPDATE_TEXT, "signature is wrong", 20)
        elif name == "bad-file":
            app.wait_text(UPDATE_TEXT, "does not match", 20)
        app.close()
    if name != "good":
        assert exe.read_bytes() == old and beside() == ["Hummingbird.exe"], beside()
        return
    assert exe.read_bytes() != old and beside() == ["Hummingbird.exe", "Hummingbird.exe.old"], beside()
    kept = {name: (data / name).read_bytes() for name in ("settings.txt", "text.txt")}
    assert kept["text.txt"].decode("utf8") == TEXT
    with App(exe, data) as app:
        assert "1.0.1" in app.text(ABOUT_TITLE)
        assert app.text(EDIT) == TEXT
        assert app.voice() == BELLA and app.text(SPEED_TEXT) == "1.1×"
        assert beside() == ["Hummingbird.exe"], beside()
        app.close()
    # The new version changed nothing but its own number, and kept a copy.
    after = (data / "settings.txt").read_bytes()
    assert after == kept["settings.txt"].replace(b"version=1.0.0", b"version=1.0.1") != kept["settings.txt"]
    for file, content in kept.items():
        assert (data / "backup" / file).read_bytes() == content, file
    assert (data / "text.txt").read_bytes() == kept["text.txt"]


def main():
    work = Path(sys.argv[1]).resolve() / "update"
    profile = sys.argv[2] if len(sys.argv) > 2 else "quick"
    if work.exists():
        shutil.rmtree(work)
    site = work / "site"
    site.mkdir(parents=True)
    built = ROOT / "target" / profile

    def cargo(*args, **env):
        subprocess.run(["cargo", "build", "-q", "--profile", profile, *args], cwd=ROOT, check=True, env={**os.environ, **env})

    def tool(*args):
        run = subprocess.run([built / "examples" / "sign_update.exe", *args], capture_output=True, text=True, check=True)
        return run.stdout

    cargo("--example", "sign_update")
    public = tool("--new-key", work / "throwaway.key").strip()
    tool("--new-key", work / "stranger.key")
    cases = ["good", "restart", "off", "older", "bad-signature", "bad-file"]
    # The feed address is part of the exe, so the cases differ by port.
    new = site / "Hummingbird-1.0.1.exe"
    build = lambda version, port: cargo(
        "--bin", "Hummingbird", HUMMINGBIRD_VERSION=version, HUMMINGBIRD_PUBLIC_KEY=public,
        HUMMINGBIRD_FEED_URL=f"http://127.0.0.1:{port}/feed.txt",
    )
    build("1.0.1", PORT)
    shutil.copy(built / "Hummingbird.exe", new)
    build("1.0.0", PORT)
    base = (built / "Hummingbird.exe").read_bytes()
    address = f"127.0.0.1:{PORT}".encode()
    assert base.count(address) == 1
    changed = site / "changed.exe"
    changed.write_bytes(new.read_bytes()[:-1] + b"!")

    asked = {name: [] for name in cases}
    servers = []
    for i, name in enumerate(cases):
        port = PORT + i
        url = f"http://127.0.0.1:{port}/"
        key = work / ("stranger.key" if name == "bad-signature" else "throwaway.key")
        feed = tool(key, "0.9.0" if name == "older" else "1.0.1", new, url + new.name)
        if name == "bad-file":
            feed = feed.replace(new.name, changed.name)

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self, name=name, feed=feed):
                asked[name].append(self.path)
                body = feed.encode() if self.path == "/feed.txt" else (site / self.path[1:]).read_bytes()
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        servers.append(server)
        folder = work / name
        folder.mkdir()
        (folder / "Hummingbird.exe").write_bytes(base.replace(address, f"127.0.0.1:{port}".encode()))

    runs = [subprocess.Popen([sys.executable, __file__, "--case", name, work / name]) for name in cases]
    failed = [name for name, run in zip(cases, runs) if run.wait(60) != 0]
    for name in cases:
        print("FAILED" if name in failed else "ok:", name, "asked for", asked[name] or "nothing")
    assert not failed
    assert asked["off"] == [], "asked although updating is off"
    assert asked["older"] == asked["bad-signature"] == ["/feed.txt"], "fetched a file it must not trust"
    print("all passed")


if sys.argv[1] == "--case":
    case(sys.argv[2], Path(sys.argv[3]))
else:
    main()
