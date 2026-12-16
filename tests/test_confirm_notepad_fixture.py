# Copyright (c) 2026 Freefall contributors
# SPDX-License-Identifier: MIT
"""The manual brain fixture has no general-purpose action path."""

import asyncio
import importlib.util
from pathlib import Path
from types import SimpleNamespace


def test_manual_fixture_only_confirms_the_fixed_notepad_step(monkeypatch):
    from freefall.server import dispatch

    path = Path(__file__).resolve().parents[1] / "clients/scripts/fake_brain.py"
    spec = importlib.util.spec_from_file_location("manual_fake_brain", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    monkeypatch.setattr(dispatch.WireGate, "assess", dispatch.WireGate.assess)
    monkeypatch.setattr(dispatch, "SCRIPTED_VENDORS", dispatch.SCRIPTED_VENDORS)
    monkeypatch.setenv("FREEFALL_FAKE_SCRIPT_FILE", "")
    args = SimpleNamespace(provider="fake:demo")
    module.configure_confirm_notepad(args)
    assert args.provider == "fake:scripted"
    assert (
        Path(module.os.environ["FREEFALL_FAKE_SCRIPT_FILE"]).read_text(encoding="utf-8").splitlines()[0]
        == 'type "FREEFALL CONFIRM TEST"'
    )

    async def verdict(target, mode, line):
        gate = SimpleNamespace(s=SimpleNamespace(target_app=target, mode=mode))
        return (await dispatch.WireGate.assess(gate, SimpleNamespace(raw=line))).action

    assert asyncio.run(verdict("notepad", "background", 'type "FREEFALL CONFIRM TEST"')) == "confirm"
    assert asyncio.run(verdict("other", "background", 'type "FREEFALL CONFIRM TEST"')) == "deny"
    assert asyncio.run(verdict("notepad", "drive", 'type "FREEFALL CONFIRM TEST"')) == "deny"
    assert asyncio.run(verdict("notepad", "background", "press delete")) == "deny"
