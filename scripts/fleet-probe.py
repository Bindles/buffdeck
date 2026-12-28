"""Windows fleet smoke test with pywin32. No prompts or account access.
The ordinary queue requires an existing Freebuff process. Never launch one here.
Run py scripts/fleet-probe.py after cargo build --bin buffdeck.
"""
import ctypes as c
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time
import uuid
import win32process
import win32event
import win32api

EXE = Path(__file__).resolve().parents[1] / "target/debug/buffdeck.exe"
user = c.WinDLL("user32", use_last_error=True)
user.CreateDesktopW.restype = w.HANDLE
user.CreateDesktopW.argtypes = (w.LPCWSTR, w.LPCWSTR, w.LPVOID, w.DWORD, w.DWORD, w.LPVOID)
user.EnumDesktopWindows.argtypes = (w.HANDLE, c.c_void_p, w.LPARAM)
user.CloseDesktop.argtypes = (w.HANDLE,)
CALLBACK = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def wait_for(check, timeout=60):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = check()
        if value:
            return value
        time.sleep(.1)
    raise TimeoutError(check.__name__)


def window(desktop, pid):
    found = []
    @CALLBACK
    def examine(hwnd, _):
        owner = w.DWORD()
        user.GetWindowThreadProcessId(hwnd, c.byref(owner))
        rect = w.RECT()
        if owner.value == pid and user.IsWindowVisible(hwnd) and user.GetWindowRect(hwnd, c.byref(rect)) and rect.right-rect.left > 400:
            found.append(hwnd)
        return True
    user.EnumDesktopWindows(desktop, examine, 0)
    return next(iter(found), None)


def probe(root, theme, capture=None):
    env = os.environ.copy()
    for name in ("HOME", "APPDATA", "LOCALAPPDATA", "BUFFDECK_HOME",
                 "BUFFDECK_DESKTOP_HOME", "BUFFDECK_LOOP_DIR", "FREECODE_HOME",
                 "BUFFY_VOICE_DIR", "BUFFDECK_PROJECTS_ROOT"):
        folder = root / name
        folder.mkdir()
        env[name] = str(folder)
    env.update(USERPROFILE=env["HOME"], BUFFDECK_DEV_START="none",
               FREEBUFF_DESKTOP_STATE_PATH=str(root / "BUFFDECK_DESKTOP_HOME/state.json"))
    home = Path(env["BUFFDECK_HOME"])
    loop = Path(env["BUFFDECK_LOOP_DIR"])
    inbox = home / "fleet-inbox"
    inbox.mkdir()
    project = root / "Workshop"
    (project / "docs/tickets").mkdir(parents=True)
    settings = dict(machine_name="Studio", share_fleet=False, auto_pair=False, notify_autonomy=False,
                    one_ui=True, theme=theme, last_cwd=str(project),
                    known_dirs=[dict(root=str(project))])
    (home / "settings.json").write_text(json.dumps(settings))
    (home / "fleet-core.json").write_text(json.dumps({"projects":{"workshop":{"owner":"studio"}}}))
    name = "FleetTest" + uuid.uuid4().hex
    desktop = user.CreateDesktopW(name, None, None, 0, 0x01ff, None)
    if not desktop:
        raise c.WinError(c.get_last_error())
    startup = win32process.STARTUPINFO()
    startup.lpDesktop = name
    job = uuid.uuid4().hex
    item = "fleet-" + job
    def ctl(*args):
        return subprocess.run([EXE, "ctl", *args], cwd=root, env=env, creationflags=subprocess.CREATE_NO_WINDOW,
                              capture_output=True, timeout=15, check=True)
    def pending():
        path = loop / "needs.json"
        if path.is_file():
            return any(row["id"] == item for row in json.loads(path.read_text(encoding="utf8"))["items"])
        return False
    def run():
        handle, thread, pid, _ = win32process.CreateProcess(str(EXE), f'"{EXE}"', None, None,
            False, subprocess.CREATE_NO_WINDOW, env, str(root), startup)
        thread.Close()
        return handle, pid
    def stop(proc):
        handle, pid = proc
        if not handle:
            return
        hwnd = window(desktop, pid)
        if hwnd:
            user.PostMessageW(hwnd, 0x10, 0, 0)
        if win32event.WaitForSingleObject(handle, 6000) == 258:
            win32api.TerminateProcess(handle, 1)
            win32event.WaitForSingleObject(handle, 5000)
        handle.Close()
    proc = run()
    try:
        hwnd = wait_for(lambda: window(desktop, proc[1]), 20)
        user.MoveWindow(hwnd, 20, 20, 1440, 940, True)
        wait_for(lambda: (home / "fleet.sqlite3").exists(), 15)
        time.sleep(1)
        if capture:
            capture(hwnd, "home")
        path = inbox / (job+".json")
        tmp = path.with_suffix(".tmp")
        tmp.write_text(json.dumps(dict(project="Workshop", request="Work on Workshop")))
        start = time.monotonic()
        tmp.replace(path)
        accepted = wait_for(lambda: next(inbox.glob("*.accepted"), None))
        assert accepted.stem == job
        request = json.loads(accepted.read_text())
        assert request == {"project":"Workshop", "request":"Work on Workshop"}
        picked = time.monotonic()-start
        wait_for(pending)
        print(f"{job} accepted {picked:.3f}s, needs {time.monotonic()-start:.3f}s", flush=True)
        if capture:
            time.sleep(8)
            capture(hwnd, "toast")
            ctl("show needs")
            time.sleep(.6)
            capture(hwnd, "needs")
        ctl("answer", "fleet-" + accepted.stem, "Done")
        def answers():
            from contextlib import closing
            with closing(sqlite3.connect(home/"fleet.sqlite3")) as db:
                return db.execute("SELECT text FROM events WHERE id=? AND reply=1", (job,)).fetchall()
        assert wait_for(answers) == [("Done",)]
        duration = time.monotonic()-start
        assert duration < 60
        print(f"{job} answer Done {duration:.3f}s", flush=True)
        stop(proc)
        path.with_suffix(".accepted").replace(path)
        proc = run()
        hwnd = wait_for(lambda: window(desktop, proc[1]), 20)
        wait_for(lambda: path.with_suffix(".accepted").exists(), 15)
        assert answers() == [("Done",)] and not pending()
        if capture:
            user.MoveWindow(hwnd, 20, 20, 1440, 940, True)
            ctl("board")
            time.sleep(1)
            capture(hwnd, "board")
        print("Restart and replay passed", flush=True)

        def talk(*args):
            return json.loads(ctl("talk", *args).stdout)

        for tag in ([], ["#workshop"]):
            saved = talk("ask", "blue", "red", *tag, "Is the sample ready?")
            received = talk("inbox", "red", *tag)
            assert len(received) == 1 and received[0]["id"] == saved["id"]
            assert talk("inbox", "red", "#another-project") == []
            talk("reply", "red", received[0]["id"], "The sample is ready.")
            assert talk("inbox", "red") == []
            assert talk("inbox", "blue")[0]["id"] == saved["id"]
            assert talk("read", "blue", saved["id"])["answer"] == "The sample is ready."
            assert talk("inbox", "blue") == []
        print("General and project mail passed", flush=True)
    finally:
        stop(proc)
        user.CloseDesktop(desktop)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="fleet-probe-") as folder:
        probe(Path(folder), "daylight")
