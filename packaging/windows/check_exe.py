"""Ask the built cherrycolallm.exe a question through pipes, the way the app
and the browser do, against a stand-in for Ollama:

    python packaging/windows/check_exe.py dist/cherrycolallm/cherrycolallm.exe

The answer has characters that Windows' old code page can't write: they used
to end the answer right there.
"""

import json
import os
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

PIECES = ["First half. ", "Step 1 → 2 🥀 你好. ", "Second half."]
QUESTION = "Zoë asks: 🍒?"


class Ollama(BaseHTTPRequestHandler):
    asked = []

    def log_message(self, *args):
        pass

    def do_GET(self):
        body = json.dumps({"version": "9", "models": [{"name": "m"}]}).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        size = int(self.headers["Content-Length"])
        self.asked.append(json.loads(self.rfile.read(size)))
        self.send_response(200)
        self.end_headers()
        for i, text in enumerate(PIECES, 1):
            line = {"message": {"content": text}, "done": i == len(PIECES)}
            self.wfile.write(json.dumps(line).encode() + b"\n")


def main(exe: str) -> int:
    server = ThreadingHTTPServer(("127.0.0.1", 0), Ollama)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as tmp:
        conf = Path(tmp) / "grace" / "cherrycola.conf"
        conf.parent.mkdir()
        conf.write_text("backend = ollama\nmodel = m\nollama_url = "
                        f"http://127.0.0.1:{server.server_port}\n")
        env = {k: v for k, v in os.environ.items()
               if not k.startswith("PYTHON")}
        for name in ("CONFIG", "DATA", "STATE"):
            env[f"XDG_{name}_HOME"] = tmp
        chat = json.dumps({"history": [], "question": QUESTION},
                          ensure_ascii=False).encode()
        times = []
        for _ in range(3):
            start = time.monotonic()
            out = subprocess.run(
                [str(Path(exe).resolve()), "ask", "--chat-json", "-"],
                env=env, input=chat, capture_output=True, timeout=120)
            times.append(time.monotonic() - start)
    got = out.stdout.decode("utf-8", "replace")
    asked = Ollama.asked[-1]["messages"][-1]["content"] if Ollama.asked else ""
    print("seconds:", " ".join(f"{t:.2f}" for t in times))
    if out.returncode or got != "".join(PIECES) + "\n" or asked != QUESTION:
        print(ascii((out.returncode, got, asked)))
        print(out.stderr.decode("utf-8", "replace").encode(
            "ascii", "backslashreplace").decode())
        return 1
    print("the answer came through whole")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1]))
