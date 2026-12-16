from types import SimpleNamespace

import pytest
from freefall import instant
from freefall.config import Config, load_config
from freefall.elements import ElementTable

FRAME = SimpleNamespace(seq=1, width=100, height=100)


def table(*names, truncated=False):
    return ElementTable(
        "a",
        1,
        100,
        100,
        {i: {"role": "AXButton", "title": name, "x": 1, "y": 1, "w": 10, "h": 10} for i, name in enumerate(names, 1)},
        truncated=truncated,
    )


@pytest.mark.parametrize(
    "phrase,names,expected",
    [
        ("clique em Salvar", ("Salvar",), "click #1"),
        ("click Save", ("Other",), None),
        ("click Save", ("Save", "Save"), None),
        ("aperte o botão Enviar", (" ENVIAR ",), "click #1"),
        ("clique em ACAO", ("Ação",), "click #1"),
        ("click Save and close", ("Save and close",), None),
        ("clique em Salvar e fechar", ("Salvar e fechar",), None),
    ],
)
def test_exact_label(phrase, names, expected):
    intent = instant.exact_label_click(phrase, table(*names), FRAME, enabled=True)
    assert (instant.plan(intent, 100, 100)[0] if intent else None) == expected


def test_disabled_and_incomplete():
    assert Config().instant["exact_label_click"] is False
    assert instant.exact_label_click("click Save", table("Save"), FRAME) is None
    assert instant.exact_label_click("click Save", table("Save", truncated=True), FRAME, enabled=True) is None
    assert (
        instant.exact_label_click(
            "click Save", table("Save"), SimpleNamespace(seq=2, width=100, height=100), enabled=True
        )
        is None
    )


def test_config(tmp_path):
    path = tmp_path / "config.toml"
    path.write_text("[instant]\nexact_label_click = true\n", encoding="utf-8")
    assert load_config(path).instant["exact_label_click"] is True
