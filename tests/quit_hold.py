"""Exercise a real one-minute hover countdown in a disposable Windows WebView2 profile."""
from contextlib import suppress
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
import psutil
import websocket
from desktop_smoke import profile_processes, until

def main(exe, ending=False):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        with socket.socket() as port_picker:
            port_picker.bind(("127.0.0.1", 0))
            port = port_picker.getsockname()[1]
        root = Path(tmp)/'StudyAssistantPrototype/Desktop'
        root.mkdir(parents=True)
        (root/'settings.json').write_text(json.dumps({'dedicated_browser': True}))
        env = dict(os.environ, LOCALAPPDATA=tmp, MOZ_HEADLESS="1", WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}")
        proc = subprocess.Popen([exe], env=env)
        ws = None
        try:
            def page():
                with urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=1) as res:
                    return next(p["webSocketDebuggerUrl"] for p in json.load(res) if p["title"] == "Academic Enhancement Wizard")
            ws = websocket.create_connection(until(page), suppress_origin=True, timeout=5)
            def rpc(method, params):
                ws.send(json.dumps(dict(id=1, method=method, params=params)))
                while True:
                    reply=json.loads(ws.recv())
                    if reply.get("id")==1:
                        assert "error" not in reply,reply
                        return reply["result"]
            def js(code):
                r=rpc("Runtime.evaluate",dict(expression=code,returnByValue=True))
                assert "exceptionDetails" not in r,r
                return r["result"].get("value")
            until(lambda:js("typeof prefs!=='undefined' && prefs.developer_mode===false"))
            assert js("!get('developer-mode').checked")
            js("send('start',{minutes:3})")
            until(lambda: js("!get('end').hidden"))
            trigger = "get('end').click()" if ending else "document.querySelector('[data-window=close]').click()"
            js(trigger)
            until(lambda: js("get('quit-dialog').open && get('dev-quit').hidden"))
            js("send('developerquit');send('confirmquit')")
            if ending:
                assert js("get('hold-quit').textContent==='Hover to end session' && isActive")
            def move_to(element):
                event = "pointerenter" if element == "hold-quit" else "pointerleave"
                js(f"get('hold-quit').dispatchEvent(new PointerEvent('{event}', {{pointerType:'mouse'}}))")

            def resume_hover():
                rpc("Page.bringToFront", {})
                move_to("hold-quit")

            def reach(seconds):
                def reached():
                    if js(f"get('quit-progress').value>={seconds}"):
                        return True
                    if js("heldAt===null"):
                        resume_hover()
                until(reached, 20)

            rpc("Emulation.setFocusEmulationEnabled", {"enabled": True})
            resume_hover()
            reach(1)
            move_to("stay")
            paused = js("get('quit-progress').value")
            time.sleep(1.2)
            assert paused >= 1 and js("get('quit-progress').value") == paused
            js("get('stay').click()")
            until(lambda: js("!get('quit-dialog').open && get('quit-progress').value===0"))
            js(trigger)
            until(lambda: js("get('quit-dialog').open"))
            began = time.monotonic()
            resume_hover()
            reach(2)
            move_to("stay")
            paused = js("get('quit-progress').value")
            time.sleep(2)
            assert paused >= 2 and js("get('quit-progress').value") == paused
            resume_hover()
            reach(paused + 0.2)
            # Another desktop window can take focus during the minute. Resume
            # with a real pointer move and keep the test's earlier pause assertion.
            deadline = time.monotonic() + 90
            while proc.poll() is None and time.monotonic() < deadline:
                try:
                    if ending and js("!isActive && !get('quit-dialog').open"):
                        break
                    if js("heldAt===null"):
                        resume_hover()
                except (websocket.WebSocketConnectionClosedException, ConnectionError):
                    break
                time.sleep(0.3)
            if ending:
                assert proc.poll() is None and js("!isActive && !get('completion').open && !get('start').hidden")
                assert json.loads((root/'study-profile-policy.json').read_text())['end']==0
                js("document.querySelector('[data-window=close]').click()")
            assert proc.wait(timeout=5) == 0
            assert time.monotonic() - began >= 62
            print("PASS hover pauses, resumes from the same value, resets on dismissal, and completes the requested action after 60 seconds over the button.")
        finally:
            if ws: ws.close()
            if proc.poll() is None: proc.terminate()
            proc.wait(timeout=8)
            for browser in profile_processes(root/'Profiles/Firefox'):
                with suppress(psutil.Error):
                    for child in browser.children(recursive=True):
                        with suppress(psutil.Error):
                            child.terminate()
                    browser.terminate()

if __name__=="__main__":
    main(Path(sys.argv[1]).resolve(), "--end-session" in sys.argv[2:])
