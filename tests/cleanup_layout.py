"""Render representative native site elements with the packaged cleanup code in headless Edge."""
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
guide = """<ytd-guide-renderer><ytd-guide-section-renderer id="hide"><div id="guide-section-title">Explore</div></ytd-guide-section-renderer>
<ytd-guide-entry-renderer id="subs"><a href="/feed/subscriptions">Subscriptions</a></ytd-guide-entry-renderer>
<ytd-guide-entry-renderer id="report"><a href="/reporthistory">Report history</a></ytd-guide-entry-renderer><div id="footer">About Press</div></ytd-guide-renderer>"""
cases = [
    ("www.youtube.com/", guide+'<ytd-browse page-subtype="home" id="keep">Home videos</ytd-browse>', ["hide","subs","report","footer"]),
    ("www.youtube.com/results?search_query=biology", guide+'<ytd-search id="keep">Results</ytd-search>', ["hide","subs","report","footer"]),
    ("www.reddit.com/r/study/", '<aside><section id="hide"><h3>Join the most real place on the internet</h3><button>Continue with Google</button></section></aside><shreddit-post id="keep">Discussion</shreddit-post>', ["hide"]),
    ("discord.com/channels/@me", '<nav><a id="hide" href="/shop">Shop</a><a id="quest" href="/discovery/quests">Quests</a><a id="keep" href="/channels/@me/123">Class chat</a></nav>', ["hide","quest"]),
]
scripts = "\n".join((ROOT/"browser"/f).read_text(encoding="utf8") for f in ("site-policy.js","debloat-rules.js","content.js"))
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
    page=Path(tmp)/"check.html"
    page.write_text("""<pre></pre><script>
(async()=>{const results=await Promise.all(CASES.map(async ([url,html,ids])=>{
 const f=document.createElement('iframe');document.body.append(f); const w=f.contentWindow,d=w.document;
 d.body.innerHTML=html; const local={get:async()=>({studyPolicy:{end:Date.now()/1000+90,debloat:true}})};
 let change;w.Function("location","chrome",CODE)(new URL("https://"+url),{storage:{local,onChanged:{addListener(fn){change=fn}}}});
 await new Promise(r=>setTimeout(r,500));
 const display=id=>w.getComputedStyle(d.getElementById(id)).display;
 const on=ids.every(id=>display(id)==="none") && display("keep")!=="none" && !d.querySelector("#study-assistant-landing");
 change({studyPolicy:{newValue:{end:0}}},"local");
 return {url,on,off:ids.every(id=>display(id)!=="none")};
}));document.querySelector('pre').textContent=JSON.stringify(results)})();</script>"""
    .replace("CASES",json.dumps(cases)).replace("CODE",json.dumps(scripts)),encoding="utf8")
    edge=Path(os.environ["ProgramFiles(x86)"])/"Microsoft/Edge/Application/msedge.exe"
    result=subprocess.run([str(edge),"--headless","--disable-gpu","--no-first-run","--user-data-dir="+tmp+"/profile",
                           "--virtual-time-budget=4000","--dump-dom",page.as_uri()],capture_output=True,check=True,timeout=45)
    data=json.loads(re.search(r"<pre>(.*?)</pre>",result.stdout.decode(errors="replace"),re.S)[1])
    assert len(data)==len(cases) and all(x["on"] and x["off"] for x in data),data
    print(f"PASS: {len(data)} native page fixtures with cleanup enabled and disabled.")
