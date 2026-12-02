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
        if self.path in ("/close-request", "/hold-request"):
            self.send_response(200)
            self.end_headers()
            if self.path == "/hold-request":
                self.wfile.write(b"hold" if self.server.start_hold else b"wait")
            else:
                self.wfile.write(b"close" if self.server.close_browser else b"wait")
            return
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
        server.close_browser = False
        server.start_hold = False
        release = Path(tmp)/"build"
        shutil.copytree(exe.parent, release)
        exe = release/exe.name
        # Disposable observer uses real tabs and a local HTTP fixture. Shipping files are untouched.
        extension = release/"browser/gecko"
        manifest = json.loads((extension/"manifest.json").read_text())
        manifest["background"]["scripts"].append("fixture.js")
        (extension/"manifest.json").write_text(json.dumps(manifest))
        (extension/"fixture.js").write_text("""
        let active=false, closing=false;
        setInterval(async()=>{
            if(closing || (await(await fetch('http://127.0.0.1:PORT/close-request')).text())!=='close')return;
            closing=true;
            for(const win of await browser.windows.getAll())await browser.windows.remove(win.id);
        },250);
        browser.storage.onChanged.addListener(async changes=>{
            if(!changes.studyPolicy)return;
            const now=changes.studyPolicy.newValue.end>Date.now()/1000;
            const page='http://localhost:PORT/lesson?unit=1';
            const allowsPage=changes.studyPolicy.newValue.exceptions?.includes(page);
            const previouslyAllowed=changes.studyPolicy.oldValue?.exceptions?.includes(page);
            if(now && allowsPage && !previouslyAllowed) {
                await browser.tabs.create({url:page});
                const other=page.replace('unit=1','unit=2');
                const probe=await browser.tabs.create({url:other});
                for(let i=0;i<60;i++){
                    if((await browser.tabs.get(probe.id)).url===browser.runtime.getURL('blocked.html')+'#'+other){
                        await fetch('http://127.0.0.1:PORT/lesson-query-blocked');break;
                    }
                    await new Promise(r=>setTimeout(r,100));
                }
            }
            if(now && previouslyAllowed && !allowsPage) {
                const probe=await browser.tabs.create({url:page});
                for(let i=0;i<60;i++){
                    if((await browser.tabs.get(probe.id)).url===browser.runtime.getURL('blocked.html')+'#'+page){
                        await fetch('http://127.0.0.1:PORT/page-revoked');break;
                    }
                    await new Promise(r=>setTimeout(r,100));
                }
            }
            if (now && changes.studyPolicy.newValue.exceptions?.includes('http://localhost:PORT/blocked-check')
                    && !changes.studyPolicy.oldValue?.exceptions?.includes('http://localhost:PORT/blocked-check')) {
                const tab=await browser.tabs.create({url:'http://localhost:PORT/blocked-check?different=1'});
                for(let i=0;i<50;i++) {
                    if((await browser.tabs.get(tab.id)).url.endsWith('/blocked.html#http://localhost:PORT/blocked-check?different=1')){
                        await fetch('http://127.0.0.1:PORT/query-still-blocked');break;
                    }
                    await new Promise(r=>setTimeout(r,100));
                }
            }
            if(now===active)return;
            active=now;
            if(now)await browser.tabs.create({url:'http://127.0.0.1:PORT/draft'});
            if(now)await browser.tabs.create({url:'http://localhost:PORT/sibling'});
            const target=await browser.tabs.create({url:'http://localhost:PORT/blocked-check'});
            if(now){for(let i=0;i<50;i++){const tab=await browser.tabs.get(target.id);if(tab.url===browser.runtime.getURL('blocked.html')+'#http://localhost:PORT/blocked-check'){await fetch('http://127.0.0.1:PORT/custom-page');break}await new Promise(r=>setTimeout(r,100));}}
            await fetch('http://127.0.0.1:PORT/attempted');
        });""".replace("PORT",str(server.server_port)))
        with (extension/"blocked.js").open("a",encoding="utf-8") as fixture:
            fixture.write("""
            if (location.hash.endsWith('/blocked-check')) (async () => {
                const sleep = ms => new Promise(r=>setTimeout(r,ms));
                const report = path => fetch('http://127.0.0.1:PORT/'+path);
                while (document.getElementById('school').hidden) await sleep(50);
                if (!el('why').textContent.includes('localhost') || !el('target').textContent.endsWith('/blocked-check')) return;
                el('school').open=true;
                const press=()=>hold.dispatchEvent(new KeyboardEvent('keydown',{key:' '}));
                press(); await sleep(500);
                hold.dispatchEvent(new KeyboardEvent('keyup',{key:' '}));
                if (el('feedback').textContent.includes('Canceled')) await report('canceled');
                while (await (await report('hold-request')).text() !== 'hold') await sleep(100);
                press();
            })();""".replace("PORT",str(server.server_port)))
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
            user.IsZoomed.argtypes = [wintypes.HWND]
            initial_width = e("innerWidth")
            e("document.querySelector('[data-window=maximize]').click()")
            until(lambda: user.IsZoomed(hwnds[0]))
            until(lambda: e("innerWidth") > initial_width)
            assert e("document.querySelector('.sheet').offsetWidth === document.querySelector('.dashboard-scroll').clientWidth")
            e("document.querySelector('[data-window=maximize]').click()")
            until(lambda: not user.IsZoomed(hwnds[0]))
            until(lambda: e("innerWidth") == initial_width)
            e("document.querySelector('[data-page=settings]').click()")
            assert e("!get('settings').hidden && get('theme').value === 'system'")
            e("get('about-open').click()")
            assert e("!get('about').hidden && get('settings-overview').hidden && document.activeElement === get('about-back')")
            assert e(r"/^Version \d+\.\d+\.\d+/.test(document.querySelector('.about-version').textContent)")
            assert e("getComputedStyle(document.querySelector('.about-wordmark')).backgroundColor === 'rgba(0, 0, 0, 0)'")
            assert e("getComputedStyle(document.querySelector('.about-wordmark .fg5')).color === 'rgb(0, 0, 170)'")
            until(lambda: e("document.querySelector('#about img').naturalWidth === 320"))
            e("get('about-back').click()")
            assert e("get('about').hidden && !get('settings-overview').hidden && document.activeElement === get('about-open')")
            assert e("!get('noise-enabled').checked && get('noise-volume').value === '25'")
            e("get('noise-player').muted=true;get('noise-enabled').click()")
            assert e("get('noise-player').paused")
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
            snapshot = Path(__file__).resolve().parents[1]/"catalog/web/sources/hagezi-social.txt"
            large_list = [line for line in snapshot.read_text().splitlines() if line and not line.startswith("#")]
            assert len(large_list) == 8327
            e("get('sites').value="+json.dumps("\n".join([*large_list, "localhost"]))+";get('save-sites').click()")
            until(lambda:len(json.loads((root/"settings.json").read_text())["sites"]) == len(large_list)+1)
            e("document.querySelector('[data-page=session]').click()")
            assert e("!get('session').hidden && get('filters').hidden")
            assert not e("get('remember-tabs').checked")
            assert e("get('blur-timer').checked && getComputedStyle(get('clock')).filter === 'none'")
            e("get('remember-tabs').click()")
            lesson = f"http://localhost:{server.server_port}/lesson?unit=1"
            e("get('temporary-links').open=true; get('link-input').value='file:///notes'; get('add-links').click()")
            until(lambda: e("get('link-status').textContent.includes('full http')"))
            e("const dropData=new DataTransfer();dropData.setData('text/uri-list'," + json.dumps(lesson+"#chapter")
              + ");get('temporary-links').dispatchEvent(new DragEvent('drop',{dataTransfer:dropData,bubbles:true}))")
            until(lambda: e("get('link-list').textContent.includes('unit=1')"))
            e("get('link-input').value="+json.dumps(lesson)+";get('add-links').click()")
            until(lambda: e("get('link-status').textContent.includes('Already')"))
            assert not json.loads((root/"study-profile-policy.json").read_text())["temporary_links"]
            e("get('temporary-links').open=false")
            e("get('minutes').value='2';get('start').click()")
            until(lambda: e("!get('end').hidden"))
            def dispatch(method, params):
                ui.send(json.dumps({"id": 2, "method": method, "params": params}))
                while True:
                    reply = json.loads(ui.recv())
                    if reply.get("id") == 2:
                        assert "error" not in reply, reply
                        return

            def move(x, y):
                dispatch("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": x, "y": y})

            def tab():
                for kind in ("keyDown", "keyUp"):
                    dispatch("Input.dispatchKeyEvent", {"type":kind, "key":"Tab", "code":"Tab", "windowsVirtualKeyCode":9})

            timer_filter = lambda: e("getComputedStyle(get('clock')).filter")
            move(1, 1)
            assert timer_filter().startswith("blur(")
            move(*e("(()=>{const r=get('clock').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()"))
            assert timer_filter() == "none"
            move(1, 1)
            assert timer_filter().startswith("blur(")
            e("document.querySelector('[data-page=settings]').focus()")
            tab()
            assert e("document.activeElement === get('clock')") and timer_filter() == "none"
            tab()
            assert timer_filter().startswith("blur(")
            e("document.querySelector('[data-page=settings]').click();get('blur-timer').click()")
            assert not e("get('blur-timer').checked")
            # Wait for native IPC before opening settings.json on Windows.
            e("send('ready')")
            until(lambda: e("prefs.blur_timer === false"))
            assert json.loads((root/"settings.json").read_text())["blur_timer"] is False, e("get('notice').textContent")
            e("document.querySelector('[data-page=session]').click()")
            assert timer_filter() == "none"
            assert e("get('study-browser').disabled")
            assert e("get('settings').contains(get('sound-controls')) && !get('sound-controls').getClientRects().length")
            until(lambda: e("get('noise-player').currentTime > 0.1"))
            e("document.querySelector('[data-page=settings]').click()")
            e("get('noise-enabled').click()")
            assert e("get('noise-player').paused")
            e("get('noise-volume').value='38';get('noise-volume').dispatchEvent(new Event('input'));get('noise-volume').dispatchEvent(new Event('change'))")
            assert e("get('noise-level').textContent === '38%' && get('noise-player').volume === 0.38")
            e("get('noise-enabled').click();send('ready')")
            until(lambda: e("prefs.brown_noise && prefs.noise_volume === 38 && !get('noise-player').paused"))
            length = e("get('noise-player').duration")
            assert length > 1
            e("get('noise-player').currentTime=get('noise-player').duration-0.3")
            until(lambda: e("get('noise-player').currentTime < 1 && !get('noise-player').paused"))
            e("document.querySelector('[data-page=session]').click()")
            assert "LibreWolf" in e("get('browser-name').textContent")
            until(lambda:e("get('browser-status').textContent.includes('filters connected')"),40)
            native = json.loads((root/"study-profile-ready-librewolf.json").read_text())
            assert psutil.Process(native["pid"]).name().lower() == "librewolf.exe"
            portfile = root/"Profiles/LibreWolf/MarionetteActivePort"
            with socket.socket() as probe:
                assert probe.connect_ex(("127.0.0.1",int(portfile.read_text()))) != 0, "setup listener stayed open"
            until(lambda:"/intact" in server.seen and "/attempted" in server.seen)
            until(lambda:"/custom-page" in server.seen)
            until(lambda:"/lesson?unit=1" in server.seen)
            until(lambda:"/lesson-query-blocked" in server.seen)
            assert "/lesson?unit=2" not in server.seen
            until(lambda:"/canceled" in server.seen)
            assert "/blocked-check" not in server.seen
            tabs_file = root/"study-tabs-librewolf.json"
            until(lambda: len(json.loads(tabs_file.read_text())) >= 3)
            server.start_hold = True
            started = time.monotonic()
            until(lambda:"/blocked-check" in server.seen, 45)
            assert time.monotonic() - started >= 30, "The requested URL loaded before the hold completed"
            until(lambda:"/query-still-blocked" in server.seen)
            e("get('temporary-links').open=true;get('link-list').querySelector('button').click()")
            until(lambda:"/page-revoked" in server.seen)
            assert server.seen.count("/lesson?unit=1")==1
            e("get('link-input').value="+json.dumps(lesson)+";get('add-links').click()")
            until(lambda:server.seen.count("/lesson?unit=1")==2)
            assert "/sibling" not in server.seen and "/blocked-check?different=1" not in server.seen
            hits = server.seen.count("/blocked-check")
            e("get('end').click()")
            until(lambda: json.loads((root/"study-profile-policy.json").read_text())["end"] == 0)
            assert e("get('link-list').children.length===0")
            assert "temporary_links" not in json.loads((root/"settings.json").read_text())
            until(lambda: e("!get('study-browser').disabled"))
            assert not e("get('completion').open"), "Ending early must skip the break invitation"
            assert e("get('noise-player').paused && get('noise-player').currentTime === 0 && get('settings-sound').contains(get('sound-controls'))")
            until(lambda:server.seen.count("/blocked-check") > hits)
            previous = server.seen.count("/intact")
            until(lambda:server.seen.count("/intact")>previous)
            assert server.seen.count("/draft")==1
            expected = json.loads(tabs_file.read_text())
            server.close_browser = True
            until(lambda: not psutil.pid_exists(native["pid"]), 20)
            server.close_browser = False
            assert json.loads(tabs_file.read_text()) == expected
            e("get('open').click()")
            until(lambda:server.seen.count("/draft") == 2, 40)
            until(lambda:json.loads(tabs_file.read_text()) == expected)
            native = json.loads((root/"study-profile-ready-librewolf.json").read_text())
            e("get('remember-tabs').click()")
            until(lambda:not tabs_file.exists())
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
            e("get('minutes').value='1';get('start').click()")
            until(lambda: e("!get('end').hidden"))
            e("get('link-input').value='https://example.org/course';get('add-links').click()")
            until(lambda:e("get('link-list').children.length===1"))
            try:
                until(lambda: e("get('completion').open"), 75)
            except AssertionError:
                policy = json.loads((root/"study-profile-policy.json").read_text())
                print("Completion state:", e("[get('clock').textContent,get('minutes').value,get('phase').textContent,get('end').hidden,get('completion').open]"),
                      "native seconds remaining:", policy["end"] - int(time.time()))
                raise
            assert e("get('link-list').children.length===0")
            assert e("get('study-finished').textContent.includes('1-minute study session')")
            assert e("get('break-length').textContent.includes('1-minute break')")
            assert e("document.querySelector('.break-art').naturalWidth > 0")
            assert e("get('noise-player').paused")
            until(lambda: json.loads((root/"study-profile-policy.json").read_text())["end"] == 0)
            e("get('dismiss-completion').click()")
            until(lambda: e("!get('completion').open && !get('start').hidden"))
            print("PASS: Desktop controls, browser rules and tab memory, natural completion, outdoor break suggestion and dismissal.")
            owned = psutil.Process(proc.pid).children(recursive=True)
            ui.send(json.dumps({"id": 1, "method": "Runtime.evaluate", "params": {
                "expression": "document.querySelector('[data-window=close]').click()"
            }}))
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
