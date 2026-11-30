"""Smoke test the installed Rust window with a disposable profile and local study page."""
import ctypes
import json
import os
import socket
import subprocess
import tempfile
import threading
import time
import shutil
import urllib.request
from ctypes import wintypes
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import psutil
import websocket


def until(get, timeout=15):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            value = get()
            if value:
                return value
        except (OSError, ValueError, StopIteration):
            pass
        time.sleep(0.1)
    raise AssertionError(f"Timed out waiting for {get}")


class StudyPage(BaseHTTPRequestHandler):
    def handle(self):
        try:
            super().handle()
        except ConnectionResetError:
            pass

    def do_GET(self):
        self.server.seen.append(self.path)
        data = b"""<title>Study notes</title><textarea id="draft"></textarea><script>
        draft.value='unfinished paragraph';
        setInterval(()=>{if(draft.value==='unfinished paragraph')fetch('/intact')},250);
        </script>""" if self.path=="/draft" else b"ok"
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


def run():
    shortcut = "(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Desktop')) 'Study Assistant - Rust Prototype.lnk')).TargetPath"
    exe = Path(subprocess.check_output(["powershell", "-NoProfile", "-Command", shortcut], text=True).strip())
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp, ThreadingHTTPServer(("127.0.0.1", 0), StudyPage) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        server.seen = []
        release = Path(tmp)/"build"
        shutil.copytree(exe.parent, release)
        exe = release/exe.name
        # Disposable observer uses real tabs and a local HTTP fixture. Shipping files are untouched.
        extension = release/"browser/gecko"
        manifest = json.loads((extension/"manifest.json").read_text())
        manifest["permissions"].append("tabs")
        manifest["background"]["scripts"].append("fixture.js")
        (extension/"manifest.json").write_text(json.dumps(manifest))
        (extension/"fixture.js").write_text("""
        let active=false;
        browser.storage.onChanged.addListener(async changes=>{
            if(!changes.studyPolicy)return;
            const now=changes.studyPolicy.newValue.end>Date.now()/1000;
            if(now===active)return;
            active=now;
            if(now)await browser.tabs.create({url:'http://127.0.0.1:PORT/draft'});
            const target=await browser.tabs.create({url:'http://localhost:PORT/blocked-check'});
            if(now){for(let i=0;i<50;i++){const tab=await browser.tabs.get(target.id);if(tab.url===browser.runtime.getURL('blocked.html')+'#localhost'){await fetch('http://127.0.0.1:PORT/custom-page');break}await new Promise(r=>setTimeout(r,100));}}
            await fetch('http://127.0.0.1:PORT/attempted');
        });""".replace("PORT",str(server.server_port)))
        env = dict(os.environ, LOCALAPPDATA=tmp, MOZ_HEADLESS="1", WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}")
        proc = subprocess.Popen([exe], env=env)
        def pages():
            with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=1) as r:
                return json.load(r)
        def connect(title):
            target = until(lambda: next((p for p in pages() if p["title"] == title), None))
            return websocket.create_connection(target["webSocketDebuggerUrl"], suppress_origin=True, timeout=5)
        def evaluate(ws, expression):
            ws.send(json.dumps({"id": 1, "method": "Runtime.evaluate", "params": {"expression": expression, "returnByValue": True}}))
            while True:
                r = json.loads(ws.recv())
                if r.get("id") == 1:
                    if "exceptionDetails" in r["result"]:
                        raise AssertionError(r["result"]["exceptionDetails"])
                    return r["result"]["result"].get("value")
        try:
            ui = connect("Study Assistant")
            until(lambda: evaluate(ui, "document.querySelectorAll('#apps input').length===8"))
            assert not any(p.name().lower() in ("firefox.exe", "node.exe", "msedge.exe") for p in psutil.Process(proc.pid).children(recursive=True))
            # Native window ownership distinguishes the desktop app from a browser tab.
            user = ctypes.windll.user32
            hwnds = []
            visit = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
            @visit
            def find(hwnd, _):
                pid = wintypes.DWORD()
                user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
                if pid.value == proc.pid and user.IsWindowVisible(hwnd):
                    hwnds.append(hwnd)
                return True
            user.EnumWindows(find, 0)
            assert hwnds, "Rust process must own the visible top-level window"
            e = lambda js: evaluate(ui, js)
            e("document.querySelector('[data-page=settings]').click()")
            assert e("!get('settings').hidden && get('theme').value === 'system'")
            assert e("document.documentElement.dataset.theme === (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')")
            assert e("getComputedStyle(document.querySelector('.contents')).display === 'flex'")
            e("get('theme').value='light';get('theme').dispatchEvent(new Event('change'))")
            assert e("document.documentElement.dataset.theme") == "light"
            choices = e("[...get('study-browser').options].map(option => option.value)")
            assert "librewolf" in choices
            if "firefox" in choices:
                e("get('study-browser').value='firefox';get('study-browser').dispatchEvent(new Event('change'))")
                until(lambda: e("get('browser-name').textContent === 'Firefox study profile'"))
            e("get('study-browser').value='librewolf';get('study-browser').dispatchEvent(new Event('change'))")
            until(lambda: e("get('browser-name').textContent === 'LibreWolf study profile'"))
            root = Path(tmp)/"StudyAssistantPrototype/Desktop"
            settings = json.loads((root/"settings.json").read_text())
            assert (settings["theme"], settings["browser"]) == ("light", "librewolf")
            e("document.querySelector('[data-page=controls]').click()")
            assert e("!get('controls').hidden && get('session').hidden")
            e("get('scan').click()")
            assert e("get('review').open && !get('allow').hidden")
            e("""reviewApps([{id:'steam.exe',name:'Steam',path:'Steam.exe',category:'Games'},
                {id:'origin.exe',name:'Origin',path:'Origin.exe',category:'Game launcher'}],null)""")
            assert e("get('results').querySelector('[value=\"steam.exe\"]').checked")
            assert e("get('results').querySelector('[value=\"origin.exe\"]').checked")
            e("get('cancel').click()")
            assert not e("get('apps').querySelector(':checked')")
            assert not e("get('review').open")
            e("document.querySelector('[data-page=filters]').click()")
            assert e("!get('filters').hidden && get('controls').hidden")
            e("get('sites').value='localhost';get('save-sites').click()")
            e("document.querySelector('[data-page=session]').click()")
            assert e("!get('session').hidden && get('filters').hidden")
            e("get('minutes').value='1';get('start').click()")
            until(lambda: e("!get('end').hidden"))
            assert e("get('study-browser').disabled")
            assert "LibreWolf" in e("get('browser-name').textContent")
            until(lambda:e("get('browser-status').textContent.includes('filters connected')"),40)
            native = json.loads((root/"study-profile-ready-librewolf.json").read_text())
            assert psutil.Process(native["pid"]).name().lower() == "librewolf.exe"
            portfile = root/"Profiles/LibreWolf/MarionetteActivePort"
            with socket.socket() as probe:
                assert probe.connect_ex(("127.0.0.1",int(portfile.read_text()))) != 0, "setup listener stayed open"
            until(lambda:"/intact" in server.seen and "/attempted" in server.seen)
            until(lambda:"/custom-page" in server.seen)
            assert "/blocked-check" not in server.seen
            e("get('end').click()")
            until(lambda: json.loads((root/"study-profile-policy.json").read_text())["end"] == 0)
            until(lambda: e("!get('study-browser').disabled"))
            until(lambda:"/blocked-check" in server.seen)
            previous = server.seen.count("/intact")
            until(lambda:server.seen.count("/intact")>previous)
            assert server.seen.count("/draft")==1
            if "firefox" in choices:
                e("document.querySelector('[data-page=settings]').click()")
                e("get('study-browser').value='firefox';get('study-browser').dispatchEvent(new Event('change'))")
                until(lambda: e("get('browser-name').textContent === 'Firefox study profile'"))
                e("document.querySelector('[data-page=session]').click();get('open').click()")
                firefox_ready = root/"study-profile-ready-firefox.json"
                until(firefox_ready.exists, 40)
                firefox_pid = json.loads(firefox_ready.read_text())["pid"]
                assert psutil.Process(firefox_pid).name().lower() == "firefox.exe"
                assert psutil.pid_exists(native["pid"]), "Switching should preserve the LibreWolf window"
            print("PASS: System appearance, saved settings, browser selection, consent/cancel, standalone timer, real LibreWolf, automatic filters, closed setup port, allowed navigation, blocked site, restored access and intact draft.")
            user.PostMessageW.argtypes = [wintypes.HWND,wintypes.UINT,wintypes.WPARAM,wintypes.LPARAM]
            owned = psutil.Process(proc.pid).children(recursive=True)
            user.PostMessageW(hwnds[0], 0x10, 0, 0)
            proc.wait(timeout=8)
        finally:
            if proc.poll() is None:
                owned = psutil.Process(proc.pid).children(recursive=True)
            for child in reversed(locals().get("owned", [])):
                try: child.terminate()
                except psutil.Error: pass
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=8)
            server.shutdown()


if __name__ == "__main__":
    run()
