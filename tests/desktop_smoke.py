"""Smoke test the installed Rust window with a disposable profile and local study page."""
import ctypes
import json
import os
import socket
import subprocess
import sys
import uuid
import winreg
from contextlib import ExitStack, suppress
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


def profile_processes(profile):
    name = profile.name.lower() + ".exe"
    matches = []
    for process in psutil.process_iter(["name"]):
        if (process.info["name"] or "").lower() != name:
            continue
        with suppress(psutil.Error):
            args = process.cmdline()
            if any(flag.lower() in ("-profile", "--profile") and Path(value) == profile
                   for flag, value in zip(args, args[1:])):
                matches.append(process)
    return matches


def choose_fixture_executable(pid, owner, path):
    """Fill only the staged app's own Win32 Open dialog without global keyboard input."""
    user = ctypes.windll.user32
    user.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    user.GetWindow.restype = wintypes.HWND
    user.GetDlgItem.argtypes = [wintypes.HWND, ctypes.c_int]
    user.GetDlgItem.restype = wintypes.HWND
    callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def find_dialog():
        matches = []
        @callback
        def visit(hwnd, _):
            window_pid = wintypes.DWORD()
            user.GetWindowThreadProcessId(hwnd, ctypes.byref(window_pid))
            if window_pid.value == pid and user.GetWindow(hwnd, 4) == owner:
                cls = ctypes.create_unicode_buffer(64)
                user.GetClassNameW(hwnd, cls, len(cls))
                if cls.value == "#32770" and user.IsWindowVisible(hwnd):
                    matches.append(hwnd)
            return True
        user.EnumWindows(visit, 0)
        return matches[0] if len(matches) == 1 else None

    dialog = until(find_dialog)
    # The Explorer-style picker puts its filename edit in cmb13 or edt1.
    filename = user.GetDlgItem(dialog, 0x047C) or user.GetDlgItem(dialog, 0x0480)
    assert filename, "The study app's picker has no filename control"
    user.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
    value = ctypes.create_unicode_buffer(str(path))
    assert user.SendMessageW(filename, 0x000C, 0, ctypes.addressof(value)), "Cannot set picker filename"
    user.PostMessageW(dialog, 0x0111, 1, user.GetDlgItem(dialog, 1))  # WM_COMMAND, IDOK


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
    shortcut = "(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Desktop')) 'Academic Enhancement Wizard.lnk')).TargetPath"
    exe = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(subprocess.check_output(["powershell", "-NoProfile", "-Command", shortcut], text=True).strip())
    exe = exe.resolve(strict=True)
    if exe.name.lower() != "study-assistant.exe" or not exe.is_file() or not all(
        (exe.parent / name).is_file() for name in ("study-browser-link.exe", "WebView2Loader.dll", "browser/gecko/manifest.json")
    ):
        raise ValueError("Choose the executable in an extracted desktop release.")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp, ExitStack() as cleanup, ThreadingHTTPServer(("127.0.0.1", 0), StudyPage) as server:
        root = Path(tmp)/"StudyAssistantPrototype/Desktop"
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
        # Bind only this fixture to the staged native helper.
        name = "study_assistant.test_" + uuid.uuid4().hex
        host = release/"fixture-host.json"
        host.write_text(json.dumps({"name": name, "description": "Desktop smoke test", "type": "stdio",
                                    "path": str(release/"study-browser-link.exe"),
                                    "allowed_extensions": [manifest["browser_specific_settings"]["gecko"]["id"]]}))
        key = "Software\\Mozilla\\NativeMessagingHosts\\" + name
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, key) as h:
            winreg.SetValueEx(h, "", 0, winreg.REG_SZ, str(host))
        cleanup.callback(winreg.DeleteKey, winreg.HKEY_CURRENT_USER, key)
        background = extension/"background.js"
        background.write_text(background.read_text(encoding="utf-8").replace('"study_assistant.policy"', json.dumps(name)), encoding="utf-8")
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
            // Storage events can overlap during tab probes. Claim this event's transition
            // before awaiting any navigation, so an older probe cannot reopen a study tab.
            const transition = now !== active;
            active = now;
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
            if(now && changes.studyPolicy.newValue.allowed_pages?.includes('http://localhost:PORT/reading') && transition)
                await browser.tabs.create({url:'http://localhost:PORT/reading'});
            if(!now && changes.studyPolicy.newValue.sites?.includes('instagram.com')){
                const url='https://www.instagram.com/accounts/login/';
                const probe=await browser.tabs.create({url});
                try {
                    for(let i=0;i<80;i++){
                        if((await browser.tabs.get(probe.id)).url===browser.runtime.getURL('blocked.html')+'#'+url){
                            await fetch('http://127.0.0.1:PORT/'+(transition?'ended-blocked':'idle-blocked'));break;
                        }
                        await new Promise(r=>setTimeout(r,100));
                    }
                } finally {await browser.tabs.remove(probe.id);}
            }
            if(!transition)return;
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
        root.mkdir(parents=True, exist_ok=True)
        (root/"settings.json").write_text(json.dumps({"dedicated_browser": True, "developer_mode": True}), encoding="utf-8")
        proc = subprocess.Popen([exe], env=env)
        app = psutil.Process(proc.pid)
        owned = []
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
            ui = connect("Academic Enhancement Wizard")
            until(lambda: evaluate(ui, "document.querySelector('#browser-name').textContent === 'Firefox study profile'"))
            assert evaluate(ui, "!get('profile-wizard').open")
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
            assert e("get('developer-mode').checked")
            e("get('duration-unit').value='60';get('duration-unit').dispatchEvent(new Event('change'));get('minutes').value=99999;get('minutes').dispatchEvent(new Event('input'))")
            assert e("get('minutes').value==='720' && get('clock').textContent==='720:00:00' && get('clock').scrollWidth<=get('clock').clientWidth+1")
            e("get('duration-unit').value='1';get('duration-unit').dispatchEvent(new Event('change'));get('minutes').value=25;get('minutes').dispatchEvent(new Event('input'))")
            initial_width = e("innerWidth")
            border = e("getComputedStyle(get('session')).borderTopWidth")
            assert border == "1px"
            e("document.querySelector('[data-window=maximize]').click()")
            until(lambda: user.IsZoomed(hwnds[0]))
            until(lambda: e("innerWidth") > initial_width)
            assert e("getComputedStyle(get('session')).borderTopWidth") == border
            assert e("document.querySelector('.sheet').offsetWidth === document.querySelector('.dashboard-scroll').clientWidth")
            e("document.querySelector('[data-window=maximize]').click()")
            until(lambda: not user.IsZoomed(hwnds[0]))
            until(lambda: e("innerWidth") == initial_width)
            e("document.querySelector('[data-page=settings]').click()")
            assert e("!get('settings').hidden && get('theme').value === 'system'")
            e("document.querySelector('[data-page=about]').click()")
            assert e("!get('about').hidden && get('settings').hidden && document.querySelector('[data-page=about]').getAttribute('aria-current')==='page'")
            assert e(r"/^Version \d+\.\d+\.\d+/.test(document.querySelector('.about-version').textContent)")
            assert e("getComputedStyle(document.querySelector('.about-wordmark')).backgroundColor === 'rgba(0, 0, 0, 0)'")
            assert e("getComputedStyle(document.querySelector('.about-wordmark .fg5')).color === 'rgb(64, 84, 209)'")
            until(lambda: e("document.querySelector('#about img').naturalWidth === 320"))
            e("document.querySelector('[data-page=settings]').click()")
            assert e("get('about').hidden && !get('settings').hidden && !get('settings-overview').hidden")
            assert e("!get('noise-enabled').checked && get('noise-volume').value === '25'")
            e("get('noise-player').muted=true;get('noise-enabled').click()")
            assert e("get('noise-player').paused")
            assert e("document.documentElement.dataset.theme === (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')")
            assert e("getComputedStyle(document.querySelector('.contents')).display === 'flex'")
            e("get('theme').value='light';get('theme').dispatchEvent(new Event('change'))")
            assert e("document.documentElement.dataset.theme") == "light"
            assert not e("get('study-browser')")
            assert not (root/"Profiles/Firefox").exists()
            e("document.querySelector('[data-page=session]').click();document.querySelector('[data-study-browser=firefox]').click()")
            profile = root/"Profiles/Firefox"
            firefox = until(lambda: profile_processes(profile), 40)[0]
            browser_exe = firefox.exe()
            until(lambda: (profile/"places.sqlite").exists(), 40)
            until(lambda: "/idle-blocked" in server.seen, 40)
            if "--idle-filter-only" in sys.argv:
                e("document.querySelector('[data-page=session]').click();get('minutes').value='5';get('start').click()")
                until(lambda: "/attempted" in server.seen, 20)
                e("get('end').click()")
                until(lambda: e("get('quit-dialog').open && !get('dev-quit').hidden"))
                e("get('dev-quit').click()")
                until(lambda: "/ended-blocked" in server.seen, 30)
                print("PASS: The same Firefox study profile redirects Instagram sign-in before and after a timer.")
                return
            e("get('open').click()")
            assert firefox in profile_processes(profile)
            e("get('import-passwords').click()")
            assert e("get('wizard-detail').textContent.includes('CSV')")
            e("get('profile-wizard').querySelector('[value=cancel]').click()")
            assert json.loads((root/"settings.json").read_text())["browser"] == "firefox"
            # The test extension is unsigned. Load it only in this disposable Firefox process.
            def close_fixture_profile():
                # Firefox may hand off from its launcher to another parent PID. The
                # profile path is unique to this test. Never close personal Firefox.
                def closed():
                    owners = profile_processes(profile)
                    for parent in owners:
                        with suppress(psutil.Error):
                            children = parent.children(recursive=True)
                            parent.terminate()
                            for child in children:
                                with suppress(psutil.Error): child.terminate()
                    return not owners
                until(closed, 20)
            close_fixture_profile()
            # Simulate a missing study profile without deleting any data; only this fixture is moved.
            previous_profile = profile.with_name("PreviousFixture")
            until(lambda: profile.rename(previous_profile), 20)
            # The dashboard debounces duplicate launch requests for three seconds.
            try:
                until(lambda: not e("get('open').textContent.includes('Show study browser')"), 15)
            except AssertionError:
                print("Recovery diagnostics", profile.exists(), [p.pid for p in profile_processes(profile)], proc.poll(), e("[get('browser-status').textContent, get('notice').textContent, get('profile-wizard').open]"))
                raise
            e("get('open').click()")
            recovered = until(lambda: profile_processes(profile), 40)[0]
            until(lambda: (profile/"places.sqlite").exists(), 40)
            assert (previous_profile/"places.sqlite").is_file()
            close_fixture_profile()
            def launch_fixture_browser():
                until(lambda: not e("get('open').textContent.includes('Show study browser')"), 20)
                e("get('open').click()")
            launch_fixture_browser()
            # Observe only completion counts; keep the machine's installed app inventory private.
            e("""window.testScans = 0; let scanInFlight = false;
                const renderInventory = window.appInventory;
                window.appInventory = (catalog, installed, scanning, error, ...extra) => {
                    if (scanning) scanInFlight = true;
                    else if (scanInFlight) {
                        if (installed !== null && !error) { window.testScans++; window.suggestedCount=extra[0].length; }
                        scanInFlight = false;
                    }
                    renderInventory(catalog, installed, scanning, error, ...extra);
                };
                document.querySelector('[data-page=controls]').click()""")
            assert e("!get('controls').hidden && get('session').hidden")
            until(lambda: e("testScans > 0"), 90)
            def app_search(text):
                e("get('app-search').value=" + json.dumps(text) + ";get('app-search').dispatchEvent(new Event('input'))")
            def saved_apps():
                return json.loads((root/"settings.json").read_text(encoding="utf-8"))["apps"]
            # A classified but absent product must never appear, even in search.
            app_search("nonexistent-fixture-72917")
            assert e("!get('apps').children.length")
            app_search("")
            assert e("""[...get('apps').querySelectorAll('.app-choice')].every((b,i,items)=>
                i===0 || items[i-1].querySelector('strong').textContent.localeCompare(b.querySelector('strong').textContent)<=0)""")
            # Exercise filtering independently of the host's installed software.
            e("""window.fixtureApp=(name)=>({id:name,path:'C:/Fixtures/'+name+'.exe',name,category:'Custom'});
                const fixtureBackground={advanced:true,category:'Background tools and helpers'};
                window.appInventory([],['Claude','fixture-music'],false,'',[],['Claude','claude-ssh-askpass','fixture-console','fixture-unknown','fixture-music'].map(fixtureApp),{
                    'claude-ssh-askpass':fixtureBackground,'fixture-console':fixtureBackground,
                    'fixture-unknown':{advanced:true,category:'Unrecognized executable'},
                    'fixture-music':{name:'Fixture Music',category:'Media'}
                },{streaming:['fixture-music']})""")
            assert e("get('apps').textContent.includes('Claude') && !get('apps').textContent.includes('askpass') && !get('apps').textContent.includes('fixture-console') && !get('apps').textContent.includes('fixture-unknown')")
            e("get('app-helpers').click()")
            assert e("get('apps').textContent.includes('askpass') && get('apps').textContent.includes('fixture-console') && get('apps').textContent.includes('fixture-unknown')")
            e("get('app-helpers').click()")
            assert e("[...get('app-group').options].map(o=>o.value).join(',') === ',streaming'")
            assert e("get('app-group').options[1].textContent === 'Streaming (1)'")
            e("get('app-group').value='streaming';get('app-group').dispatchEvent(new Event('change'))")
            assert e("get('apps').children.length===1 && get('apps').textContent.includes('Fixture Music') && !get('recommend').disabled")
            assert e("get('app-filter').selectedOptions[0].textContent === 'Streaming (1)' && !get('app-show-all').hidden")
            e("get('app-show-all').click()")
            assert e("get('app-filter').value==='all' && get('apps').children.length===2 && get('app-show-all').hidden")
            e("""get('app-group').dispatchEvent(new Event('change'));
                window.appInventory([],['Claude'],false,'',[],[fixtureApp('Claude')],{},{});""")
            assert e("get('app-filter').value==='all' && get('app-group-actions').hidden && !get('app-groups-empty').hidden")
            before = set(saved_apps())
            assert not before, "Discovery should leave all apps allowed on a fresh setup"
            count = e("testScans")
            e("get('scan').click()")
            until(lambda: e("testScans") > count, 90)
            assert set(saved_apps()) == before
            # The default view shows actual local icons. Keep their identities off the test log.
            until(lambda: e("[...get('apps').querySelectorAll('.app-icon img')].some(i=>i.complete && i.naturalWidth>=32)"), 60)
            assert not e("get('app-save-status').textContent")
            # Disable all detected defaults in this disposable account before starting its timer.
            e("get('app-filter').value='minimize';get('app-filter').dispatchEvent(new Event('change'))")
            while e("!!get('apps').querySelector('[data-action=toggle]')"):
                e("get('apps').querySelector('[data-action=toggle]').click()")
            until(lambda: not saved_apps())
            count = e("testScans")
            e("get('scan').click()")
            until(lambda: e("testScans") > count, 90)
            assert not saved_apps(), "A refresh must preserve explicit Allow rules"
            e("get('recommend').click()")
            until(lambda: len(saved_apps()) == e("window.suggestedCount"))
            # No real host applications are targeted by the remainder of the test.
            while e("!!get('apps').querySelector('[data-action=toggle]')"):
                e("get('apps').querySelector('[data-action=toggle]').click()")
            until(lambda: not saved_apps())
            e("get('app-filter').value='all';get('app-filter').dispatchEvent(new Event('change'))")
            # Choose a real executable from the disposable directory. The fixture is never run.
            custom = Path(tmp)/"Focus Fixture.exe"
            shutil.copyfile(exe, custom)
            e("get('add-app').click()")
            choose_fixture_executable(proc.pid, hwnds[0], custom)
            custom_id = until(lambda: next((i for i in saved_apps() if "focus fixture.exe" in i.lower()), None))
            program = next(p for p in json.loads((root/"settings.json").read_text())["programs"] if p["id"] == custom_id)
            assert Path(program["path"]) == custom and program["category"] == "Custom"
            until(lambda: e("[...get('apps').querySelectorAll('[data-selected=true]')].some(box => box.value === " + json.dumps(custom_id) + ")"))
            until(lambda: e("get('apps').querySelector('.app-icon img')?.naturalWidth === 32"), 30)
            assert e("get('apps').querySelectorAll('button').length === 1")
            e("get('apps').querySelector('[data-action=toggle]').click()")
            until(lambda: custom_id not in saved_apps())
            assert any(p["id"] == custom_id for p in json.loads((root/"settings.json").read_text())["programs"])
            assert e("get('apps').querySelectorAll('button').length === 1 && get('apps').querySelector('.app-state').textContent === 'Allowed'")
            assert custom.is_file()
            e("document.querySelector('[data-page=filters]').click()")
            assert e("!get('filters').hidden && get('controls').hidden")
            assert e("get('filters').contains(get('site-settings'))")
            until(lambda: e("get('site-list').children.length === 10"))
            assert e("['youtube','reddit','discord'].every(site=>(get('cleanup-'+site).getAttribute('aria-pressed')==='true'))")
            assert e("get('site-list').querySelector('strong').textContent === 'youtube.com'")
            def search(value):
                e("get('site-query').value=" + json.dumps(value) + ";get('site-query').dispatchEvent(new Event('input'))")
            search("youtube.com")
            assert e("get('site-list').textContent.includes('Allowed')")
            search("tiktok.com")
            assert e("get('site-list').textContent.includes('Blocked')")
            search("localhost")
            e("get('site-block').click()")
            until(lambda: json.loads((root/"settings.json").read_text())["domain_rules"].get("localhost") is True)
            permanent = f"http://localhost:{server.server_port}/reading"
            search(permanent)
            e("get('site-allow').click();get('cleanup-reddit').click()")
            until(lambda: json.loads((root/"settings.json").read_text())["page_rules"].get(permanent) is False)
            until(lambda: json.loads((root/"settings.json").read_text())["reddit_cleanup"] is False)
            for site, other in [("discord", "youtube")]:
                e(f"get('cleanup-{site}').click()")
                until(lambda: json.loads((root/"settings.json").read_text())[site+"_cleanup"] is False)
                assert e(f"(get('cleanup-{other}').getAttribute('aria-pressed')==='true') && !(get('cleanup-reddit').getAttribute('aria-pressed')==='true') && (get('cleanup-youtube').getAttribute('aria-pressed')==='true')")
                e(f"get('cleanup-{site}').click()")
                until(lambda: json.loads((root/"settings.json").read_text())[site+"_cleanup"] is True)
            e("document.querySelector('[data-page=session]').click()")
            assert e("!get('session').hidden && get('filters').hidden")
            assert not e("get('remember-tabs').checked")
            assert e("get('blur-timer').checked && getComputedStyle(get('clock')).filter === 'none'")
            e("get('remember-tabs').click()")
            lesson = f"http://localhost:{server.server_port}/lesson?unit=1"
            assert e("get('link-input').getBoundingClientRect().height > 0")
            e("get('link-input').value='file:///notes'; get('add-links').click()")
            until(lambda: e("get('link-status').textContent.includes('full http')"))
            e("const dropData=new DataTransfer();dropData.setData('text/uri-list'," + json.dumps(lesson+"#chapter")
              + ");get('temporary-links').dispatchEvent(new DragEvent('drop',{dataTransfer:dropData,bubbles:true}))")
            until(lambda: e("get('link-list').textContent.includes('unit=1')"))
            e("get('link-input').value="+json.dumps(lesson)+";get('add-links').click()")
            until(lambda: e("get('link-status').textContent.includes('Already')"))
            assert not json.loads((root/"study-profile-policy.json").read_text())["temporary_links"]
            e("get('minutes').value='5';get('start').click()")
            until(lambda: e("!get('end').hidden"))
            user.PostMessageW(hwnds[0], 0x0010, 0, 0)  # native WM_CLOSE
            until(lambda:e("get('quit-dialog').open && !get('dev-quit').hidden"))
            e("send('confirmquit');get('stay').click()")
            until(lambda:e("!get('quit-dialog').open"))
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
            assert e("!get('study-browser')")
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
            assert "Firefox" in e("get('browser-name').textContent")
            until(lambda:e("get('browser-status').textContent.includes('Website blocking is ready')"),40)
            native = json.loads((root/"study-profile-ready-firefox.json").read_text())
            assert psutil.Process(native["pid"]).name().lower() == "firefox.exe"
            portfile = root/"Profiles/Firefox/MarionetteActivePort"
            with socket.socket() as probe:
                assert probe.connect_ex(("127.0.0.1",int(portfile.read_text()))) != 0, "setup listener stayed open"
            try:
                until(lambda:"/intact" in server.seen and "/attempted" in server.seen, 40)
            except AssertionError:
                policy = json.loads((root/"study-profile-policy.json").read_text())
                print("Fixture requests:", sorted(set(server.seen)), "session remaining:", policy["end"] - int(time.time()))
                raise
            until(lambda:"/custom-page" in server.seen)
            until(lambda:"/reading" in server.seen)
            assert len(json.loads((root/"study-profile-policy.json").read_text())["sites"]) > 8000
            until(lambda:"/lesson?unit=1" in server.seen)
            until(lambda:"/lesson-query-blocked" in server.seen)
            assert "/lesson?unit=2" not in server.seen
            until(lambda:"/canceled" in server.seen)
            assert "/blocked-check" not in server.seen
            tabs_file = root/"study-tabs-firefox.json"
            until(lambda: len(json.loads(tabs_file.read_text())) >= 3)
            server.start_hold = True
            started = time.monotonic()
            until(lambda:"/blocked-check" in server.seen, 45)
            assert time.monotonic() - started >= 30, "The requested URL loaded before the hold completed"
            until(lambda:"/query-still-blocked" in server.seen)
            e("get('link-list').querySelector('button').click()")
            until(lambda:"/page-revoked" in server.seen)
            assert server.seen.count("/lesson?unit=1")==1
            e("get('link-input').value="+json.dumps(lesson)+";get('add-links').click()")
            until(lambda:server.seen.count("/lesson?unit=1")==2)
            assert "/sibling" not in server.seen and "/blocked-check?different=1" not in server.seen
            hits = server.seen.count("/blocked-check")
            e("get('end').click()")
            until(lambda: e("get('quit-dialog').open && !get('dev-quit').hidden"))
            e("get('dev-quit').click()")
            until(lambda: json.loads((root/"study-profile-policy.json").read_text())["end"] == 0)
            assert e("get('link-list').children.length===0")
            assert "temporary_links" not in json.loads((root/"settings.json").read_text())
            assert not e("get('completion').open"), "Ending early must skip the break invitation"
            assert e("get('noise-player').paused && get('noise-player').currentTime === 0 && get('settings-sound').contains(get('sound-controls'))")
            until(lambda:"/ended-blocked" in server.seen)
            assert server.seen.count("/blocked-check") == hits
            previous = server.seen.count("/intact")
            until(lambda:server.seen.count("/intact")>previous)
            assert server.seen.count("/draft")==1, [url for url in server.seen if url.startswith("/draft")]
            expected = json.loads(tabs_file.read_text())
            server.close_browser = True
            until(lambda: not psutil.pid_exists(native["pid"]), 20)
            server.close_browser = False
            assert json.loads(tabs_file.read_text()) == expected
            launch_fixture_browser()
            until(lambda:server.seen.count("/draft") == 2, 40)
            until(lambda:json.loads(tabs_file.read_text()) == expected)
            def new_presence():
                current = json.loads((root/"study-profile-ready-firefox.json").read_text())
                if current["pid"] != native["pid"] and psutil.pid_exists(current["pid"]):
                    return current
            native = until(new_presence)
            e("get('remember-tabs').click()")
            until(lambda:not tabs_file.exists())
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
            owned = app.children(recursive=True)
            ui.send(json.dumps({"id": 1, "method": "Runtime.evaluate", "params": {
                "expression": "document.querySelector('[data-window=close]').click()"
            }}))
            assert proc.wait(timeout=8) == 0
        finally:
            try:
                with suppress(psutil.Error):
                    owned.extend(app.children(recursive=True))
                # A browser can outlive its launcher. Match only this run's explicit profile paths.
                for browser in ("Firefox", "LibreWolf"):
                    for process in profile_processes(root/"Profiles"/browser):
                        owned.append(process)
                        with suppress(psutil.Error):
                            owned.extend(process.children(recursive=True))
                for child in reversed(list(dict.fromkeys(owned))):
                    with suppress(psutil.Error):
                        child.terminate()
                if proc.poll() is None:
                    proc.terminate()
                proc.wait(timeout=8)
                _, remaining = psutil.wait_procs(owned, timeout=8)
                assert not remaining, "Disposable desktop or browser processes failed to exit"
            finally:
                server.shutdown()


if __name__ == "__main__":
    run()
