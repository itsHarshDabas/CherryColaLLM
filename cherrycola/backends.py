"""The engines: Ollama, LM Studio, llama.cpp and AirLLM, all spoken to over
HTTP on localhost (llama.cpp and AirLLM are started on demand). Stdlib only."""

from __future__ import annotations

import http.client
import json
import shutil
import socket
import urllib.error
import urllib.request
from dataclasses import dataclass

from . import config as config_mod
from . import osdeps
from . import profiles

__all__ = [
    "AnswerCut",
    "BackendError",
    "BackendResult",
    "ThinkStripper",
    "check_model_installed",
    "model_listed",
    "detect_backend",
    "http_get_json",
    "iter_chat_chunks",
    "list_models",
    "prepare",
    "pull_model",
    "resolve_backend",
    "resolve_model",
    "running_model",
    "server_reachable",
]

_TIMEOUT = 10

SYSTEM_PROMPT = (
    "You are CherryColaLLM, the local assistant built into GraceOS. "
    "Answer briefly and plainly."
)


class BackendError(Exception):
    """Expected backend failure (server down, HTTP error, bad payload)."""


class AnswerCut(BackendError):
    """The answer hit a length limit. What came before it is good to keep."""


@dataclass
class BackendResult:
    backend: str
    reachable: bool


class ThinkStripper:
    """Strip <think>...</think> from a stream, chunk by chunk.

    Tags may split across chunks, so hold a small tail buffer and only
    emit text once it cannot become part of a tag.
    """

    def __init__(self, keep: bool = False) -> None:
        self.keep = keep
        self._buf = ""
        self._in_think = False

    @property
    def thinking(self) -> bool:
        """Inside a <think> block right now, so nothing comes out."""
        return self._in_think

    def feed(self, chunk: str) -> str:
        if self.keep:
            return chunk
        self._buf += chunk
        out: list[str] = []
        while True:
            if self._in_think:
                end = self._buf.find("</think>")
                if end == -1:
                    tail = len("</think>") - 1
                    if len(self._buf) > tail:
                        self._buf = self._buf[-tail:]
                    break
                self._buf = self._buf[end + len("</think>"):]
                self._in_think = False
                continue
            start = self._buf.find("<think>")
            if start == -1:
                # Hold back any tail that could start a tag.
                held = ""
                for tag in ("<think>", "</think>"):
                    for n in range(min(len(self._buf), len(tag) - 1), 0, -1):
                        if tag.startswith(self._buf[-n:]):
                            if len(self._buf[-n:]) > len(held):
                                held = self._buf[-n:]
                if held:
                    cut = len(self._buf) - len(held)
                    out.append(self._buf[:cut])
                    self._buf = held
                    break
                # A lone trailing "<" could also start a tag.
                if self._buf.endswith("<"):
                    out.append(self._buf[:-1])
                    self._buf = "<"
                    break
                out.append(self._buf)
                self._buf = ""
                break
            # Found "<think>": emit text before it, enter thinking.
            head = self._buf[:start]
            # Keep a trailing "<" of head? No: "<think>" matched fully,
            # so head is safe to emit.
            out.append(head)
            self._buf = self._buf[start + len("<think>"):]
            self._in_think = True
        return "".join(out)

    def flush(self) -> str:
        if self.keep:
            rest, self._buf = self._buf, ""
            return rest
        if self._in_think:
            self._buf = ""
            self._in_think = False
            return ""
        rest, self._buf = self._buf, ""
        return rest


def _url(base: str, path: str) -> str:
    return base.rstrip("/") + path


def http_get_json(url: str, timeout: float = _TIMEOUT) -> object:
    req = urllib.request.Request(url, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except (urllib.error.URLError, socket.timeout, OSError,
            http.client.HTTPException, ValueError) as exc:
        raise BackendError(str(exc) or type(exc).__name__) from exc


def server_reachable(backend: str, cfg: config_mod.Config) -> bool:
    if backend == "airllm":
        # Started per model too: "reachable" means AirLLM is installed.
        from . import airllm
        return airllm.installed(cfg)
    if backend == "llamacpp":
        # llama-server starts per model, on demand: "reachable" means the
        # engine is installed.
        return osdeps.which(cfg.llama_server) is not None
    base = cfg.ollama_url if backend == "ollama" else cfg.lmstudio_url
    if osdeps.port_closed(base):
        return False
    probe = "/api/version" if backend == "ollama" else "/v1/models"
    try:
        http_get_json(_url(base, probe), timeout=3)
    except BackendError:
        return False
    return True


def detect_backend(cfg: config_mod.Config) -> str:
    """auto: Ollama if the CLI exists or its server answers, else LM Studio,
    else llama.cpp (bundled), else Ollama (so the error says to install it)."""
    if osdeps.which("ollama") is not None:
        return "ollama"
    if server_reachable("ollama", cfg):
        return "ollama"
    if server_reachable("lmstudio", cfg):
        return "lmstudio"
    # The llama.cpp that ships with CherryColaLLM, when nothing else is here.
    if server_reachable("llamacpp", cfg):
        return "llamacpp"
    return "ollama"


def resolve_backend(cfg: config_mod.Config) -> str:
    if cfg.backend == "auto":
        return detect_backend(cfg)
    return cfg.backend


def resolve_model(backend: str, cfg: config_mod.Config) -> str:
    if cfg.model:
        return cfg.model
    if backend in ("lmstudio", "llamacpp", "airllm"):
        try:
            models = list_models(backend, cfg)
        except BackendError:
            models = []
        if models:
            return models[0]
    return config_mod.default_model_for_ram(config_mod.total_ram_bytes())


def list_models(backend: str, cfg: config_mod.Config) -> list[str]:
    if backend == "airllm":
        from . import airllm
        return list(airllm.list_local(cfg))
    if backend == "llamacpp":
        from . import llamacpp
        return list(llamacpp.list_local(cfg))
    if backend == "ollama":
        try:
            payload = http_get_json(_url(cfg.ollama_url, "/api/tags"))
        except BackendError as exc:
            raise BackendError(f"ollama server not reachable: {exc}") from exc
        try:
            return [m["name"] for m in payload["models"]]  # type: ignore[index]
        except (KeyError, TypeError) as exc:
            raise BackendError(
                f"bad response from {cfg.ollama_url}/api/tags") from exc
    try:
        payload = http_get_json(_url(cfg.lmstudio_url, "/v1/models"))
    except BackendError as exc:
        raise BackendError(f"lm studio server not reachable: {exc}") from exc
    try:
        return [m["id"] for m in payload["data"]]  # type: ignore[index]
    except (KeyError, TypeError) as exc:
        raise BackendError(
            f"bad response from {cfg.lmstudio_url}/v1/models") from exc


def running_model(backend: str, cfg: config_mod.Config) -> str | None:
    if backend == "airllm":
        from . import airllm
        return airllm.loaded_model()
    if backend == "llamacpp":
        from . import llamacpp
        return llamacpp.loaded_model()
    if backend == "ollama":
        try:
            payload = http_get_json(_url(cfg.ollama_url, "/api/ps"))
        except BackendError:
            return None
        try:
            models = payload["models"]  # type: ignore[index]
            if models:
                return models[0]["name"]  # type: ignore[index]
        except (KeyError, TypeError, IndexError):
            return None
        return None
    try:
        models = list_models("lmstudio", cfg)
    except BackendError:
        return None
    return models[0] if models else None


def model_listed(backend: str, model: str, models: list[str]) -> bool:
    """Whether ``model`` is one of ``models``. Ollama lists an untagged pull
    (``ollama pull llama3.2``) as ``llama3.2:latest``, so the two match."""
    if model in models:
        return True
    if backend == "ollama" and model and ":" not in model.rsplit("/", 1)[-1]:
        return f"{model}:latest" in models
    return False


def check_model_installed(backend: str, model: str,
                          cfg: config_mod.Config) -> bool:
    try:
        return model_listed(backend, model, list_models(backend, cfg))
    except BackendError:
        return False


@dataclass
class ModelLimits:
    """What a model itself supports, read from its own metadata."""
    context_length: int = 0  # trained context window, 0 = unknown
    block_count: int = 0     # transformer layers
    expert_count: int = 0    # MoE experts, 0 = dense
    source: str = ""         # where the numbers came from

    @property
    def max_context(self) -> int:
        """The most context worth offering: trained length, or 4x with
        RoPE/YaRN scaling (beyond that quality falls apart)."""
        return self.context_length * 4


def _post_json(url: str, payload: dict, timeout: float) -> object:
    req = urllib.request.Request(
        url, data=json.dumps(payload).encode(), method="POST",
        headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except (urllib.error.URLError, socket.timeout, OSError,
            http.client.HTTPException, ValueError) as exc:
        raise BackendError(str(exc) or type(exc).__name__) from exc


def _from_gguf_keys(meta: dict) -> ModelLimits:
    arch = str(meta.get("general.architecture", ""))

    def num(name: str) -> int:
        value = meta.get(f"{arch}.{name}")
        return int(value) if isinstance(value, (int, float)) else 0
    return ModelLimits(num("context_length"), num("block_count"),
                       num("expert_count"))


def model_limits(backend: str, cfg: config_mod.Config, model: str,
                 timeout: float = 3) -> ModelLimits:
    """Read the model's trained context, layers and experts from whichever
    engine has it. Unknown numbers stay 0; this never raises."""
    if not model:
        return ModelLimits()
    if backend == "airllm":
        from . import airllm
        ctx, layers = airllm.limits(cfg, model)
        return ModelLimits(ctx, layers, source="config.json")
    from . import gguf, llamacpp
    path = llamacpp.find_model(cfg, model)
    if path is not None:
        try:
            info = gguf.read_info(path)
            return ModelLimits(info.context_length, info.block_count,
                               info.expert_count, "gguf")
        except gguf.GGUFError:
            pass
    if backend == "ollama":
        try:
            data = _post_json(_url(cfg.ollama_url, "/api/show"),
                              {"model": model}, timeout)
            meta = data.get("model_info") or {}  # type: ignore[union-attr]
        except (BackendError, AttributeError):
            return ModelLimits()
        limits = _from_gguf_keys(meta)
        limits.source = "ollama"
        return limits
    if backend == "lmstudio":
        # LM Studio's own REST API (0.3+) lists max_context_length.
        try:
            data = http_get_json(_url(cfg.lmstudio_url, "/api/v0/models"),
                                 timeout=timeout)
            rows = data.get("data") or []  # type: ignore[union-attr]
        except (BackendError, AttributeError):
            return ModelLimits()
        for row in rows:
            if isinstance(row, dict) and row.get("id") == model:
                ctx = row.get("max_context_length")
                return ModelLimits(int(ctx) if isinstance(ctx, int) else 0,
                                   source="lmstudio")
    return ModelLimits()


def with_system_prompt(messages: list[dict], settings: dict) -> list[dict]:
    """Swap in the model's own system prompt, when it has one."""
    prompt = settings.get("system_prompt")
    if not prompt:
        return messages
    if messages and messages[0].get("role") == "system" and \
            messages[0].get("content") == SYSTEM_PROMPT:
        return [{"role": "system", "content": prompt}] + messages[1:]
    if messages and messages[0].get("role") == "system":
        # Web answers carry sources in the system prompt; keep them.
        return [{"role": "system", "content": prompt + "\n\n"
                 + messages[0]["content"]}] + messages[1:]
    return [{"role": "system", "content": prompt}] + messages


def prepare(backend: str, cfg: config_mod.Config, model: str,
            settings: dict, on_status=None, need: int = 0) -> None:
    """Load the model with its settings where the engine needs that first.
    ``need``: about how many tokens the question takes."""
    if backend == "airllm":
        from . import airllm
        try:
            airllm.ensure_loaded(cfg, model, settings, on_status=on_status)
        except airllm.AirError as exc:
            raise BackendError(str(exc)) from exc
        return
    if backend != "llamacpp":
        return
    from . import llamacpp
    try:
        llamacpp.ensure_loaded(cfg, model, settings, on_status=on_status,
                               need=need)
    except llamacpp.LlamaError as exc:
        raise BackendError(str(exc)) from exc


def _openai_images(messages: list[dict]) -> list[dict]:
    """Ollama takes ``images`` on a message; llama.cpp and LM Studio want
    OpenAI-style content parts with data: URLs."""
    out = []
    for m in messages:
        images = m.get("images")
        if not images:
            out.append(m)
            continue
        parts = [{"type": "text", "text": m.get("content", "")}]
        parts += [{"type": "image_url",
                   "image_url": {"url": "data:image/jpeg;base64," + b}}
                  for b in images]
        out.append({"role": m["role"], "content": parts})
    return out


def _open_chat_stream(backend: str, cfg: config_mod.Config,
                      model: str, messages: list[dict[str, str]],
                      settings: dict):
    msgs = with_system_prompt(messages, settings)
    if backend != "ollama":
        msgs = _openai_images(msgs)
    body: dict = {"model": model, "stream": True, "messages": msgs}
    if backend == "ollama":
        url = _url(cfg.ollama_url, "/api/chat")
        body.update(profiles.ollama_request(settings)[0])
    elif backend == "llamacpp":
        url = _url(cfg.llamacpp_url, "/v1/chat/completions")
        body.update(profiles.llamacpp_request(settings))
    elif backend == "airllm":
        url = _url(cfg.airllm_url, "/v1/chat/completions")
        body.update(profiles.airllm_request(settings)[0])
    else:
        url = _url(cfg.lmstudio_url, "/v1/chat/completions")
        body.update(profiles.lmstudio_request(settings)[0])
    data = json.dumps(body).encode()
    req = urllib.request.Request(
        url, data=data, headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        # Loading a model on a slow CPU can take minutes before the first byte.
        return urllib.request.urlopen(req, timeout=600)
    except urllib.error.HTTPError as exc:
        detail = ""
        try:
            detail = json.loads(exc.read().decode("utf-8")).get("error", "")
            if isinstance(detail, dict):
                if detail.get("type") == "exceed_context_size_error":
                    raise _TooLong(detail.get("n_prompt_tokens"),
                                   detail.get("n_ctx")) from None
                detail = detail.get("message", "")
        except (ValueError, OSError, AttributeError):
            pass
        raise BackendError(str(detail or exc)) from exc
    except (urllib.error.URLError, socket.timeout, OSError,
            http.client.HTTPException) as exc:
        raise BackendError(str(exc) or type(exc).__name__) from exc


class _TooLong(BackendError):
    """llama.cpp: the prompt alone is longer than the context."""

    def __init__(self, tokens, context) -> None:
        super().__init__(
            f"That is too long for the model to read at once: {tokens} "
            f"tokens, and its context is {context}. Attach or paste less, or "
            f"raise Context length in the model's settings.")
        self.tokens = tokens if isinstance(tokens, int) else 0


class _NoEnd(BackendError):
    """The stream stopped without the engine saying it was done."""

    def __init__(self) -> None:
        super().__init__("the connection closed early")


class _Thinking:
    """Wraps separately streamed reasoning in <think> tags, so that
    ThinkStripper and --show-thinking treat every engine the same."""

    def __init__(self) -> None:
        self.on = False

    def join(self, reasoning: str, content: str) -> str:
        out = ""
        if reasoning:
            out += reasoning if self.on else "<think>" + reasoning
            self.on = True
        if content:
            out += "</think>" + content if self.on else content
            self.on = False
        return out


def _iter_ollama_text(resp):
    """Text from Ollama's NDJSON. Raises AnswerCut when it ran out of room
    and BackendError when the stream stops without saying it's done."""
    buf = b""
    thinking = _Thinking()

    def parse(line: bytes):
        """(text, the closing object or None)"""
        try:
            obj = json.loads(line.decode("utf-8"))
        except ValueError:
            return "", None
        if obj.get("error"):
            raise BackendError(str(obj["error"]))
        msg = obj.get("message") or {}
        return (thinking.join(msg.get("thinking") or "",
                              msg.get("content") or ""),
                obj if obj.get("done") else None)

    for raw in resp:
        buf += bytes(raw)
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            text, end = parse(line.strip())
            if text:
                yield text
            if end is not None:
                if end.get("done_reason") == "length":
                    raise AnswerCut(end.get("eval_count"))
                return
    text, end = parse(buf.strip())
    if text:
        yield text
    if end is None:
        raise _NoEnd()


def _iter_lmstudio_text(resp):
    """Text from an OpenAI-style event stream (llama.cpp, LM Studio, AirLLM).
    Raises like _iter_ollama_text."""
    buf = ""
    thinking = _Thinking()
    reason = tokens = None
    for raw in resp:
        buf += bytes(raw).decode("utf-8", errors="replace")
        while "\n" in buf:
            line, buf = buf.split("\n", 1)
            line = line.strip()
            if not line.startswith("data:"):
                continue
            data = line[len("data:"):].strip()
            if data == "[DONE]":
                if reason == "length":
                    raise AnswerCut(tokens)
                return
            try:
                obj = json.loads(data)
            except ValueError:
                continue
            if obj.get("error"):
                err = obj["error"]
                msg = err.get("message", err) if isinstance(err, dict) else err
                raise BackendError(str(msg))
            try:
                choice = obj["choices"][0]
                reason = choice.get("finish_reason") or reason
                tokens = (obj.get("timings") or {}).get("predicted_n", tokens)
                d = choice.get("delta") or {}
                text = thinking.join(d.get("reasoning_content") or "",
                                     d.get("content") or "")
            except (KeyError, TypeError, IndexError, AttributeError):
                continue
            if text:
                yield text
    if reason == "length":
        raise AnswerCut(tokens)
    if reason is None:
        raise _NoEnd()


def _guess_tokens(messages: list[dict]) -> int:
    """Roughly how many tokens these take, on the high side."""
    return sum(len(m.get("content", "").encode("utf-8", "replace")) // 3
               + 1500 * len(m.get("images") or []) for m in messages)


def _fit_history(cfg: config_mod.Config, model: str, messages: list[dict],
                 settings: dict, on_status=None) -> list[dict]:
    """llama.cpp refuses a chat that is longer than its context, and cuts the
    answer short when little is left: leave out the oldest messages."""
    from . import llamacpp
    room = llamacpp.prompt_room(llamacpp.loaded_context())
    head = 1 if messages and messages[0].get("role") == "system" else 0
    if room <= 0 or len(messages) - head < 3 or \
            _guess_tokens(messages) <= room:
        return messages
    try:
        count = _post_json(
            _url(cfg.llamacpp_url, "/v1/chat/completions/input_tokens"),
            {"model": model, "messages": _openai_images(
                with_system_prompt(messages, settings))}, timeout=30)
        tokens = int(count["input_tokens"])  # type: ignore[index]
    except (BackendError, KeyError, TypeError, ValueError):
        tokens = _guess_tokens(messages)  # an older llama-server
    share = tokens / max(1, _guess_tokens(messages))
    start = head
    while tokens > room and start < len(messages) - 1:
        tokens -= int(_guess_tokens(messages[start:start + 1]) * share) + 1
        start += 1
        while messages[start].get("role") != "user" and \
                start < len(messages) - 1:  # chats start with a question
            tokens -= int(_guess_tokens(messages[start:start + 1]) * share)
            start += 1
    if start > head and on_status:
        on_status("Leaving out the oldest messages, the chat is long…")
    return messages[:head] + messages[start:]


def _cut_message(settings: dict, tokens) -> str:
    """Why an answer stopped at a limit, and what to change."""
    limit = settings.get("max_tokens", -1)
    if limit >= 0 and (not isinstance(tokens, int) or tokens >= limit):
        return (f"The answer stopped at your limit of {limit} tokens. Raise "
                f"Max answer length in the model's settings for longer "
                f"answers.")
    return ("The answer stopped because the chat filled the model's context "
            "(its short-term memory). Start a new chat, or raise Context "
            "length in the model's settings.")


def _broken_message(backend: str, cfg: config_mod.Config, model: str,
                    detail: str) -> str:
    """An engine that went away in the middle of an answer."""
    if backend == "llamacpp":
        from . import llamacpp
        if llamacpp.crashed():
            tail = llamacpp.log_tail()
            return (f"llama.cpp crashed while {model} was answering, often "
                    f"because memory ran out. Try again; if it happens again, "
                    f"lower Context length or GPU layers in the model's "
                    f"settings." + (f"\n{tail}" if tail else ""))
    name = {"ollama": "Ollama", "lmstudio": "LM Studio",
            "llamacpp": "llama.cpp", "airllm": "AirLLM"}.get(backend, backend)
    return f"{name} stopped in the middle of the answer ({detail}). Try again."


def iter_chat_chunks(backend, cfg, model, messages, settings=None,
                     on_status=None):
    """Yield text chunks from a streaming chat request.

    ``settings`` are the model's effective settings (profiles.effective);
    None reads them from the profiles file.
    """
    if settings is None:
        settings = profiles.effective(model)
    # What can't be left out: the instructions (with web pages in them) and
    # the question.
    need = _guess_tokens([m for m in messages if m.get("role") == "system"]
                         + messages[-1:])
    prepare(backend, cfg, model, settings, on_status, need)
    if backend == "llamacpp":
        messages = _fit_history(cfg, model, messages, settings, on_status)
    if on_status:  # Ollama and LM Studio load the model in this step too
        on_status("Waiting for the model…" if backend in (
            "ollama", "lmstudio") else "Reading your message…")
    read = _iter_ollama_text if backend == "ollama" else _iter_lmstudio_text
    try:
        stream = _open_chat_stream(backend, cfg, model, messages, settings)
    except _TooLong as exc:  # guessed too low: now the exact number is known
        if "context_length" in settings or exc.tokens <= need:
            raise
        prepare(backend, cfg, model, settings, on_status, exc.tokens)
        stream = _open_chat_stream(backend, cfg, model, messages, settings)
    with stream as resp:
        try:
            yield from read(resp)
        except AnswerCut as exc:
            raise AnswerCut(_cut_message(settings, *exc.args)) from None
        except (_NoEnd, OSError, http.client.HTTPException) as exc:
            raise BackendError(_broken_message(
                backend, cfg, model, str(exc) or type(exc).__name__)) from exc


def remove_model(backend, cfg, model) -> None:
    """Ollama: DELETE /api/delete. llama.cpp: delete the GGUF file(s).
    AirLLM: delete a download, or forget an added folder."""
    if backend == "airllm":
        from . import airllm
        try:
            airllm.remove(cfg, model)
        except airllm.AirError as exc:
            raise BackendError(str(exc)) from exc
        return
    if backend == "llamacpp":
        from . import llamacpp
        try:
            llamacpp.remove(cfg, model)
        except llamacpp.LlamaError as exc:
            raise BackendError(str(exc)) from exc
        return
    if backend != "ollama":
        raise BackendError("models are removed in the LM Studio app")
    req = urllib.request.Request(
        _url(cfg.ollama_url, "/api/delete"),
        data=json.dumps({"model": model}).encode(),
        headers={"Content-Type": "application/json"}, method="DELETE",
    )
    try:
        urllib.request.urlopen(req, timeout=_TIMEOUT).close()
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            raise BackendError(f"no model named {model}") from exc
        raise BackendError(str(exc)) from exc
    except (urllib.error.URLError, socket.timeout, OSError,
            http.client.HTTPException) as exc:
        raise BackendError(str(exc) or type(exc).__name__) from exc


def pull_model(backend, cfg, model, on_progress=None) -> None:
    """Ollama's POST /api/pull, streaming progress objects. Other engines
    get models through routes.pull."""
    if backend != "ollama":
        raise BackendError("use cherrycolallm pull, which picks the way "
                           "for each engine")
    url = _url(cfg.ollama_url, "/api/pull")
    data = json.dumps({"model": model, "stream": True}).encode()
    req = urllib.request.Request(
        url, data=data, headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        resp = urllib.request.urlopen(req, timeout=3600)
    except (urllib.error.URLError, socket.timeout, OSError,
            http.client.HTTPException) as exc:
        raise BackendError(str(exc) or type(exc).__name__) from exc
    def handle(line: bytes) -> None:
        line = line.strip()
        if not line:
            return
        try:
            obj = json.loads(line.decode("utf-8"))
        except ValueError:
            return
        if obj.get("error"):
            raise BackendError(str(obj["error"]))
        if on_progress is not None:
            on_progress(obj)

    with resp:
        buf = b""
        for raw in resp:
            buf += bytes(raw)
            while b"\n" in buf:
                line, buf = buf.split(b"\n", 1)
                handle(line)
        handle(buf)  # a last line (or a lone error) without a newline



