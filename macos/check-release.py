"""Exercise the actual app bundle, dashboard IPC, extension resources and native host."""
import json
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

contents = Path(sys.argv[1]).resolve() / "Contents"
for family in ("gecko", "chromium"):
    base = contents / "Resources" / "browser" / family
    manifest = json.loads((base / "manifest.json").read_text())
    for entry in manifest["content_scripts"]:
        for name in entry["js"] + entry["css"]:
            assert (base / name).is_file(), name
with tempfile.TemporaryDirectory() as temp:
    subprocess.run([contents / "MacOS/study-assistant", "--smoke-test"], check=True, timeout=45,
                   env={**os.environ, "TMPDIR": temp})
with tempfile.TemporaryDirectory() as data:
    with subprocess.Popen([contents / "MacOS/study-browser-link"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, env={**os.environ, "STUDY_ASSISTANT_DATA": data}) as proc:
        msg = b'"hello"'
        output, _ = proc.communicate(struct.pack("<I", len(msg)) + msg, timeout=10)
        length, = struct.unpack("<I", output[:4])
        policy = json.loads(output[4:4 + length])
        assert proc.returncode == 0 and policy["end"] == 0 and policy["sites"] == []
