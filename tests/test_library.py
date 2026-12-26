"""`models --json`: names, sizes and precision for the app."""

from __future__ import annotations

import json

import pytest

from cherrycola import backends as be
from cherrycola import config as config_mod
from cherrycola import library
from cherrycola.cli import run

GB = 1024**3


@pytest.mark.parametrize("name, quant, params", [
    ("Qwen3.5-9B-Uncensored-Distill-Q5_K_M", "Q5_K_M", "9B"),
    ("unsloth/Qwen3-30B-A3B-UD-IQ2_XXS", "IQ2_XXS", "30B"),
    ("hf.co/owner/Model-1.7b-GGUF:q8_0", "Q8_0", "1.7B"),
    ("mlx-community/gemma-3-12b-it-4bit", "4bit", "12B"),
    ("some-model.BF16", "BF16", ""),
    ("qwen3:8b", "", "8B"),
    ("Q-Star", "", ""),
])
def test_names_say_quant_and_size(name, quant, params):
    assert library.quant_of(name) == quant
    assert library.params_of(name) == params


def test_llamacpp_sizes_are_file_sizes(tmp_path, capsys):
    root = tmp_path / "models"
    root.mkdir()
    for name, size in [("One-4B-Q4_K_M.gguf", GB // 2),
                       ("Two-Q8_0-00001-of-00002.gguf", GB),
                       ("Two-Q8_0-00002-of-00002.gguf", GB)]:
        with open(root / name, "wb") as f:
            f.truncate(size)
    cfg = config_mod.Config(backend="llamacpp", models_dir=str(root))
    got = library.models("llamacpp", cfg)
    assert got == [
        {"name": "One-4B-Q4_K_M", "size_gb": 0.5, "quant": "Q4_K_M",
         "params": "4B"},
        {"name": "Two-Q8_0-00001-of-00002", "size_gb": 2.0, "quant": "Q8_0",
         "params": ""},
    ]


def test_ollama_details(ollama_cfg, capsys, monkeypatch):
    real = be.http_get_json

    def fake(url, timeout=5.0):
        if url.endswith("/api/tags"):
            return {"models": [
                {"name": "qwen3:4b", "size": int(2.5 * GB),
                 "details": {"parameter_size": "4.0B",
                             "quantization_level": "Q4_K_M"}},
                {"name": "old", "details": None}]}
        return real(url, timeout)

    monkeypatch.setattr(be, "http_get_json", fake)
    assert run(["models", "--json"], cfg=ollama_cfg) == 0
    assert json.loads(capsys.readouterr().out) == {
        "backend": "ollama",
        "models": [
            {"name": "qwen3:4b", "size_gb": 2.5, "quant": "Q4_K_M",
             "params": "4.0B"},
            {"name": "old", "size_gb": 0.0, "quant": "", "params": ""}],
    }


def test_lmstudio_without_its_own_api_still_lists(lmstudio_cfg, capsys):
    assert run(["models", "--json"], cfg=lmstudio_cfg) == 0
    got = json.loads(capsys.readouterr().out)
    assert got["backend"] == "lmstudio"
    assert "lm-model" in [m["name"] for m in got["models"]]


def test_plain_list_is_unchanged(ollama_cfg, capsys):
    assert run(["models"], cfg=ollama_cfg) == 0
    assert capsys.readouterr().out == "qwen3:4b\nqwen3:8b\n"
