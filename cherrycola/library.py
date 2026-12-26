"""The models an engine has, with their size and precision.

``cherrycolallm models --json`` prints this for the app, which shows how
much of this PC's memory each model takes.
"""

from __future__ import annotations

import re
from pathlib import Path

from . import backends as be
from . import config as config_mod

_GB = 1024**3
# Q4_K_M, IQ3_XXS, UD-Q5_K_XL, BF16, MXFP4 ... at the end of a word
_QUANT = re.compile(
    r"(?<![A-Za-z0-9])((?:I?Q|TQ)\d+(?:_[0-9A-Z]+)*|BF16|F16|F32|MXFP4(?:_MOE)?"
    r"|\d{1,2}bit)(?![A-Za-z0-9])", re.IGNORECASE)
_PARAMS = re.compile(r"(?<![A-Za-z0-9.])(\d+(?:\.\d+)?)B(?![A-Za-z0-9])",
                     re.IGNORECASE)


def quant_of(name: str) -> str:
    """The precision in a model's name ("" when it doesn't say)."""
    found = _QUANT.findall(name)
    if not found:
        return ""
    last = found[-1]
    return last if last.lower().endswith("bit") else last.upper()


def params_of(name: str) -> str:
    """How many parameters its name says it has, like "9B"."""
    found = _PARAMS.search(name.replace("_", "-"))
    return f"{found.group(1)}B" if found else ""


def _entry(name: str, size: int = 0, quant: str = "",
           params: str = "") -> dict:
    return {"name": name, "size_gb": round(size / _GB, 2),
            "quant": quant or quant_of(name),
            "params": params or params_of(name)}


def _folder_size(path: Path) -> int:
    root = path if path.is_dir() else path.parent
    return sum(f.stat().st_size for f in root.glob("*.safetensors"))


def _sizes_from_api(backend: str, cfg: config_mod.Config) -> dict[str, dict]:
    """What the server says about its models, by name."""
    if backend == "ollama":
        payload = be.http_get_json(be._url(cfg.ollama_url, "/api/tags"))
        out = {}
        for m in payload["models"]:  # type: ignore[index]
            d = m.get("details") or {}
            quant = d.get("quantization_level") or ""
            out[m["name"]] = _entry(
                m["name"], int(m.get("size") or 0),
                "" if quant == "unknown" else quant,
                d.get("parameter_size") or "")
        return out
    # LM Studio: only its own API has the precision, and none has the size
    payload = be.http_get_json(be._url(cfg.lmstudio_url, "/api/v0/models"))
    return {m["id"]: _entry(m["id"], 0, m.get("quantization") or "")
            for m in payload["data"]}  # type: ignore[index]


def models(backend: str, cfg: config_mod.Config) -> list[dict]:
    """Every model of ``backend`` in the order ``list_models`` has them.

    Raises BackendError when the engine doesn't answer. A size nobody knows
    is 0.
    """
    if backend in ("llamacpp", "airllm"):
        if backend == "llamacpp":
            from . import llamacpp
            local, measure = llamacpp.list_local(cfg), llamacpp.total_size
        else:
            from . import airllm
            local, measure = airllm.list_local(cfg), _folder_size
        out = []
        for name, path in local.items():
            try:
                size = measure(Path(path))
            except OSError:  # gone, or a broken link
                size = 0
            out.append(_entry(name, size))
        return out
    names = be.list_models(backend, cfg)
    try:
        known = _sizes_from_api(backend, cfg)
    except (be.BackendError, KeyError, TypeError, ValueError, AttributeError):
        known = {}
    return [known.get(n) or _entry(n) for n in names]
