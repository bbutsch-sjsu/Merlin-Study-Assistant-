"""Exercise a real one-minute pointer hold in a disposable Windows WebView2 profile."""
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
import websocket
from desktop_smoke import until

def main(exe):
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        with socket.socket() as port_picker:
            port_picker.bind(("127.0.0.1", 0))
            port = port_picker.getsockname()[1]
        env = dict(os.environ, LOCALAPPDATA=tmp, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port}")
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
            until(lambda:js("typeof prefs!=='undefined' && prefs.developer_mode===true"))
            js("document.querySelector('[data-page=settings]').click();get('developer-mode').click()")
            until(lambda: json.loads((Path(tmp)/'StudyAssistantPrototype/Desktop/settings.json').read_text())['developer_mode'] is False)
            js("document.querySelector('[data-window=close]').click()")
            until(lambda: js("get('quit-dialog').open && get('dev-quit').hidden"))
            js("send('developerquit');send('confirmquit')")
            def mouse(pressed):
                x,y=js("(()=>{const r=get('hold-quit').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]})()")
                rpc("Input.dispatchMouseEvent",dict(type="mousePressed" if pressed else "mouseReleased",x=x,y=y,button="left",buttons=int(pressed),clickCount=1))
            rpc("Page.bringToFront", {})
            js("get('hold-quit').focus()")
            mouse(True)
            until(lambda:js("get('quit-progress').value>=1"))
            mouse(False)
            until(lambda:js("get('quit-progress').value===0"))
            assert proc.poll() is None
            began=time.monotonic()
            mouse(True)
            assert proc.wait(timeout=75)==0
            assert time.monotonic()-began>=60
            print("PASS developer bypass disabled, early release resets, full 60-second pointer hold exits.")
        finally:
            if ws: ws.close()
            if proc.poll() is None: proc.terminate()
            proc.wait(timeout=8)

if __name__=="__main__":
    main(Path(sys.argv[1]).resolve())
