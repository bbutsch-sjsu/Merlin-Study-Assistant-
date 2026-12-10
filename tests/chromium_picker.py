"""Click the Windows picker in a disposable dashboard. The fixture uses its own native-host key."""
import json, os, shutil, socket, subprocess, sys, tempfile, time, uuid, winreg, zipfile
from pathlib import Path
from contextlib import suppress
from urllib.request import urlopen
import psutil, websocket

def wait(fn, seconds=55):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        try:
            v=fn()
            if v: return v
        except (OSError, ValueError, StopIteration): pass
        time.sleep(.2)
    raise AssertionError(f"Timed out waiting for {fn}")
def main():
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        base=Path(tmp); package=base/"package"
        with zipfile.ZipFile(sys.argv[1]) as z: z.extractall(package)
        root=base/"StudyAssistantPrototype/Desktop"
        name="study_assistant.fixture_"+uuid.uuid4().hex
        key="Software\\Chromium\\NativeMessagingHosts\\"+name
        background=package/"browser/chromium/background.js"
        background.write_text(background.read_text(encoding="utf-8").replace('"study_assistant.policy"',json.dumps(name)),encoding="utf-8")
        manifest=package/"fixture-host.json"
        manifest.write_text(json.dumps(dict(name=name,description="test",path=str(package/"study-browser-link.exe"),type="stdio",allowed_origins=["chrome-extension://hgnjpfhffagonejlfojhpimoabjdppfe/"])),encoding="utf-8")
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER,key) as k: winreg.SetValueEx(k,None,0,winreg.REG_SZ,str(manifest))
        with socket.socket() as sock: sock.bind(("127.0.0.1",0));port=sock.getsockname()[1]
        env=dict(os.environ,LOCALAPPDATA=tmp,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}")
        if len(sys.argv)>2: env["ProgramW6432"]=str(Path(sys.argv[2]).resolve(strict=True))
        # Verify the installer helper's four choices using preinstalled fixture browsers only.
        if len(sys.argv)>2:
            helper=package/"study-browser-link.exe"
            for selection in [[],["firefox"],["chromium"],["firefox","chromium"],[]]:
                subprocess.run([helper,"--configure-browsers",*selection],env=env,check=True,timeout=45)
                assert json.loads((root/"study-browsers.json").read_text())==selection
        proc=subprocess.Popen([package/"study-assistant.exe"],env=env); ws=None
        def target():
            with urlopen(f"http://127.0.0.1:{port}/json/list",timeout=1) as r:return next(p for p in json.load(r) if p["title"]=="Academic Enhancement Wizard")
        def evaluate(code):
            ws.send(json.dumps({"id":1,"method":"Runtime.evaluate","params":{"expression":code,"returnByValue":True}}))
            while True:
                r=json.loads(ws.recv())
                if r.get("id")==1:
                    assert "exceptionDetails" not in r["result"],r
                    return r["result"]["result"].get("value")
        try:
            ws=websocket.create_connection(wait(target)["webSocketDebuggerUrl"],suppress_origin=True,timeout=5)
            wait(lambda:evaluate("typeof get !== 'undefined' && !get('browser-mode').hidden"))
            assert evaluate("!get('profile-wizard').open && !get('developer-mode').checked")
            evaluate("get('developer-mode').click()")
            wait(lambda:evaluate("prefs.developer_mode===true"))
            wait(lambda:evaluate("document.querySelector('[data-study-browser=chromium]').disabled"))
            assert evaluate("document.querySelector('[data-study-browser=firefox]').disabled")
            def manage(): evaluate("document.querySelector('[data-component=chromium] button').click()")
            def enabled(): return evaluate("!document.querySelector('[data-study-browser=chromium]').disabled")
            # Keeping a profile restores the same data on add. Deleting removes only this study profile.
            profile=root/"Profiles/Chromium";profile.mkdir(parents=True,exist_ok=True)
            cookie=profile/"fixture-cookie";cookie.write_text("keep")
            personal=base/"Personal/Default";personal.mkdir(parents=True);(personal/"Cookies").write_text("personal")
            manage();wait(enabled)
            manage()
            wait(lambda:not enabled());assert cookie.exists()
            manage();wait(enabled)
            evaluate("document.querySelector('[data-component=chromium] input').checked=true");manage()
            evaluate("get('remove-browser').close('remove')")
            wait(lambda:not enabled());assert not profile.exists() and (personal/"Cookies").exists()
            manage();wait(enabled)
            evaluate("document.querySelector('[data-study-browser=chromium]').click()")
            wait(lambda:evaluate("document.querySelector('[data-study-browser=chromium]').getAttribute('aria-pressed')==='true'"))
            assert not profile.exists(), "Selecting Chromium launched its profile"
            evaluate("document.querySelector('[data-study-browser=usual]').click()")
            wait(lambda:evaluate("document.querySelector('[data-study-browser=usual]').getAttribute('aria-pressed')==='true'"))
            evaluate("document.querySelector('[data-page=settings]').click()")
            assert evaluate("get('single-profile').hidden && !document.querySelector('[data-component=chromium] .open-component').hidden && document.querySelector('[data-component=firefox] .open-component').hidden")
            evaluate("document.querySelector('[data-component=chromium] .open-component').click()")
            def ready():
                p=json.loads((root/"study-profile-ready-chromium.json").read_text())
                return p if time.time()-p["at"]<8 else None
            wait(ready)
            assert json.loads((root/"settings.json").read_text())["dedicated_browser"] is False
            assert evaluate("!document.querySelector('[data-component=chromium] .component-folder').hidden")
            evaluate("document.querySelector('[data-page=session]').click(); document.querySelector('[data-study-browser=chromium]').click()")
            wait(lambda:evaluate("document.querySelector('[data-study-browser=chromium]').getAttribute('aria-pressed')==='true'"))
            assert json.loads((root/"settings.json").read_text())["browser"]=="chromium"
            assert not (root/"Profiles/Firefox").exists()
            evaluate("get('start').click()")
            wait(lambda:ready() and ready()["session_id"]>0)
            wait(lambda:evaluate("get('browser-status').textContent.includes('ready')"))
            policy=json.loads((root/"study-profile-policy.json").read_text())
            assert policy["debloat"] and policy["youtube_cleanup"]
            evaluate("get('end').click()")
            wait(lambda: evaluate("get('quit-dialog').open && !get('dev-quit').hidden"))
            evaluate("get('dev-quit').click()")
            wait(lambda:ready() and ready()["session_id"]==0)
            evaluate("document.querySelector('[data-study-browser=usual]').click()")
            wait(lambda:evaluate("document.querySelector('[data-study-browser=usual]').getAttribute('aria-pressed')==='true'"))
            evaluate("document.querySelector('[data-page=settings]').click(); document.querySelector('[data-component=firefox] button').click()")
            wait(lambda:evaluate("!document.querySelector('[data-component=firefox] .open-component').hidden"))
            assert evaluate("!document.querySelector('[data-component=chromium] .open-component').hidden")
            evaluate("document.querySelector('[data-component=firefox] .open-component').click()")
            wait(lambda:(root/"Profiles/Firefox/places.sqlite").exists())
            assert json.loads((root/"settings.json").read_text())["dedicated_browser"] is False
            print("PASS: Firefox and Chromium each open their own profile from Settings with My usual browser selected.")
            print("PASS: selection did not launch Chromium, Settings opened its profile independently, the unpacked extension acknowledged the active cleanup policy, and the session ended.")
        except Exception:
            if ws:print(evaluate("[get('browser-status').textContent,get('notice').textContent,get('browser-name').textContent]"))
            raise
        finally:
            if ws:ws.close()
            with suppress(psutil.Error):
                children=psutil.Process(proc.pid).children(recursive=True)
                for child in reversed(children):
                    with suppress(psutil.Error):child.kill()
            proc.kill();proc.wait()
            winreg.DeleteKey(winreg.HKEY_CURRENT_USER,key)
if __name__=="__main__":main()
