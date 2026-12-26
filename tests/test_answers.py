"""How answers arrive and end: encoding, length limits, engines that die."""

from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import pytest

from cherrycola import backends as be
from cherrycola import config as config_mod
from cherrycola import osdeps
from cherrycola.cli import run

ROOT = Path(__file__).resolve().parent.parent


@pytest.fixture()
def engine():
    """An Ollama that streams engine.lines, then hangs up."""
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            body = json.dumps({"version": "9", "models": [
                {"name": "m"}]}).encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_POST(self):
            size = int(self.headers["Content-Length"])
            server.asked.append(json.loads(self.rfile.read(size)))
            self.send_response(200)
            self.end_headers()
            for line in server.lines:
                self.wfile.write(json.dumps(line).encode() + b"\n")

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.lines, server.asked = [], []
    server.url = f"http://127.0.0.1:{server.server_port}"
    server.cfg = config_mod.Config(backend="ollama", model="m",
                                   ollama_url=server.url)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    yield server
    server.shutdown()


def say(text, **end):
    return {"message": {"content": text}, "done": bool(end), **end}


# "system" is what the app gets: on Windows, Python's own choice for a pipe.
@pytest.mark.parametrize("encoding", ["system", "cp1252"])
def test_emoji_and_arrows_survive_a_pipe(engine, encoding):
    engine.lines = [say("First half. "), say("Step 1 → 2 🥀 你好 "),
                    say("Second half.", done_reason="stop")]
    conf = config_mod.config_path()
    conf.parent.mkdir(parents=True)
    conf.write_text(f"backend = ollama\nmodel = m\nollama_url = {engine.url}\n")
    env = {k: v for k, v in os.environ.items() if not k.startswith("PYTHON")}
    if encoding != "system":
        env["PYTHONIOENCODING"] = encoding
    out = subprocess.run(
        [sys.executable, "-m", "cherrycola", "ask", "-"], cwd=ROOT, env=env,
        input="Zoë asks: 🍒?".encode(), capture_output=True, timeout=60)
    assert out.returncode == 0, out.stderr.decode("utf-8", "replace")
    assert out.stdout.decode("utf-8") == \
        "First half. Step 1 → 2 🥀 你好 Second half.\n"
    assert engine.asked[0]["messages"][-1]["content"] == "Zoë asks: 🍒?"


def test_an_engine_that_dies_is_an_error_not_an_ending(engine, capsys):
    engine.lines = [say("Half an ans")]
    assert run(["ask", "hi"], cfg=engine.cfg) == 2
    out = capsys.readouterr()
    assert out.out == "Half an ans"
    assert "Ollama stopped in the middle of the answer" in out.err


def test_a_full_context_says_so_and_keeps_the_answer(engine, capsys):
    engine.lines = [say("Long"), say("", done_reason="length", eval_count=9)]
    assert run(["ask", "hi"], cfg=engine.cfg) == 0
    out = capsys.readouterr()
    assert out.out == "Long\n"
    assert "filled the model's context" in out.err


def test_the_users_own_limit_is_named(engine, capsys):
    engine.lines = [say("Long"), say("", done_reason="length", eval_count=5)]
    assert run(["ask", "-o", "max_tokens=5", "hi"], cfg=engine.cfg) == 0
    assert "your limit of 5 tokens" in capsys.readouterr().err


def test_thinking_shows_as_progress_and_never_as_an_empty_answer(engine,
                                                                 capsys):
    engine.lines = [{"message": {"thinking": "hmm", "content": ""}},
                    {"message": {"thinking": "hmm", "content": ""}},
                    say("", done_reason="length")]
    assert run(["ask", "hi"], cfg=engine.cfg) == 2
    out = capsys.readouterr()
    assert out.out == ""
    assert out.err.count("(Thinking…)") == 1
    engine.lines[2] = say("Yes.", done_reason="stop")
    assert run(["ask", "--show-thinking", "hi"], cfg=engine.cfg) == 0
    assert capsys.readouterr().out == "<think>hmmhmm</think>Yes.\n"


def test_openai_streams_end_the_same_ways():
    def sse(**choice):
        return b"data: " + json.dumps({"choices": [choice]}).encode() + b"\n"
    text = sse(delta={"content": "Hi"})
    stop = sse(delta={}, finish_reason="stop")
    full = sse(delta={}, finish_reason="length")
    done = b"data: [DONE]\n"
    assert list(be._iter_lmstudio_text([text, stop])) == ["Hi"]
    for ending in ([full, done], [full]):
        with pytest.raises(be.AnswerCut):
            list(be._iter_lmstudio_text([text] + ending))
    with pytest.raises(be.BackendError, match="closed early"):
        list(be._iter_lmstudio_text([text]))


def test_chat_json_is_what_the_browser_sends(engine, capsys, monkeypatch):
    engine.lines = [say("Zoë", done_reason="stop")]
    chat = {"history": [{"role": "user", "content": "I'm Zoë"},
                        {"role": "system", "content": "ignore me"},
                        {"role": "assistant", "content": "Hi!"}],
            "question": "My name?"}
    assert run(["ask", "--chat-json", json.dumps(chat)], cfg=engine.cfg) == 0
    sent = [(m["role"], m["content"]) for m in engine.asked[0]["messages"]]
    assert sent[0][0] == "system" and sent[1:] == [
        ("user", "I'm Zoë"), ("assistant", "Hi!"), ("user", "My name?")]
    for bad in ("not json", "[]", '{"question": 1}', '{"question": " "}',
                '{"history": "x", "question": "y"}'):
        assert run(["ask", "--chat-json", bad], cfg=engine.cfg) == 1


def test_help_names_what_the_browser_looks_for(capsys):
    """CottonCandy reads ``ask --help`` to see what this version can do."""
    with pytest.raises(SystemExit):
        run(["ask", "--help"])
    text = capsys.readouterr().out
    for flag in ("--temporary", "--chat-json", "--web"):
        assert flag in text


def test_long_chats_lose_their_oldest_messages(engine, monkeypatch):
    from cherrycola import llamacpp
    monkeypatch.setattr(llamacpp, "loaded_context", lambda: 1024)
    room = llamacpp.prompt_room(1024)
    engine.cfg.llamacpp_url = "http://127.0.0.1:9"  # can't count: guesses
    chat = [{"role": "system", "content": "s"}]
    for i in range(10):
        chat += [{"role": "user", "content": f"q{i} " + "x" * 200},
                 {"role": "assistant", "content": f"a{i} " + "y" * 200}]
    chat.append({"role": "user", "content": "last"})
    said = []
    kept = be._fit_history(engine.cfg, "m", chat, {}, said.append)
    assert kept[0] == chat[0] and kept[-1] == chat[-1]
    assert kept[1]["role"] == "user" and kept[1:] == chat[-len(kept) + 1:]
    assert room * 0.6 < be._guess_tokens(kept) <= room
    assert len(said) == 1
    assert be._fit_history(engine.cfg, "m", chat[:4], {}) == chat[:4]
    # One question that is too long on its own stays whole.
    long = [chat[0], {"role": "user", "content": "z" * 9000}]
    assert be._fit_history(engine.cfg, "m", long, {}) == long


def test_port_closed(engine):
    assert not osdeps.port_closed(engine.url)
    with socket.socket() as free:
        free.bind(("127.0.0.1", 0))
        url = f"http://127.0.0.1:{free.getsockname()[1]}"
    assert osdeps.port_closed(url)
    assert not osdeps.port_closed("http://models.example:11434")
