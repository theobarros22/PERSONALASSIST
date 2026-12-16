# Copyright (c) 2026 Freefall contributors
# Licensed under the MIT License (see LICENSE).
"""Offline tests for the Windows UIA recorder and real UI tree benchmark dataset."""

from __future__ import annotations

import importlib.util
import json
import re
import unicodedata
from pathlib import Path

import jsonschema
import pytest

from freefall.commands import element_name, element_role
from freefall.elements import parse_table

ROOT = Path(__file__).resolve().parent.parent
RECORDER_PATH = ROOT / "benchmarks" / "record_ui_tree.py"
# Under fixtures/: benchmarks/*.json are the raw runs BENCHMARKS.md renders.
DATASET_PATH = ROOT / "benchmarks" / "fixtures" / "real_ui_trees.json"
PROTOCOL_PATH = ROOT / "protocol" / "freefall-protocol.v1.json"

LABEL_CLICK_RE = re.compile(
    r"^(?:click(?:\s+on)?|clique\s+em|clique\s+no|clique\s+na|"
    r"aperte\s+o\s+bot[a\u00e3]o|press\s+the\s+button)\s+(.+)$",
    re.I,
)
LABEL_TASK_RE = re.compile(r"\b(?:and|then|e|ent\u00e3o|entao|depois)\b|[,;:!?\n\r]", re.I)
CLICK_ROLES = frozenset(
    {
        "button",
        "checkbox",
        "radiobutton",
        "menuitem",
        "menubutton",
        "popupbutton",
        "link",
        "disclosuretriangle",
        "tab",
    }
)
LEAK_PATH_RE = re.compile(r"/Users/(?!Shared\b)[A-Za-z0-9._-]+|/home/[a-z][a-z0-9._-]+|[A-Z]:\\{1,2}[^\s\"']+")
LEAK_URL_RE = re.compile(r"(?:https?|ftp|file)://|127\.0\.0\.1|localhost:\d+", re.I)
LEAK_EMAIL_RE = re.compile(r"[\w.+-]+@[\w-]+\.[A-Za-z][\w.-]*")


@pytest.fixture(scope="module")
def recorder():
    spec = importlib.util.spec_from_file_location("record_ui_tree", RECORDER_PATH)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


@pytest.fixture(scope="module")
def dataset():
    return json.loads(DATASET_PATH.read_text(encoding="utf-8"))


def _label_key(value: str) -> str:
    return "".join(c for c in unicodedata.normalize("NFD", value.strip().casefold()) if unicodedata.category(c) != "Mn")


def test_uia_role_mapping_matches_windows_client(recorder):
    expected = {
        50000: "button",
        50031: "button",
        50004: "field",
        50030: "document",
        50005: "link",
        50019: "tab",
        50011: "menuitem",
        50029: "cell",
        50007: "row",
        50024: "row",
        50002: "checkbox",
        50013: "radio",
        50003: "combobox",
        50015: "slider",
        50016: "slider",
        50020: "text",
        50006: "image",
        50032: "window",
        50033: "group",
        99999: "group",
    }
    for control_type, role in expected.items():
        assert recorder.uia_role(control_type) == role


def test_build_ax_elements_filters_privacy_orders_and_deduplicates_runtime_ids(recorder):
    root = {
        "control_type": 50032,
        "name": "App",
        "is_enabled": True,
        "is_password": False,
        "process_id": 42,
        "runtime_id": "1.1",
        "rect": [100, 50, 800, 600],
        "children": [
            # Content text: must land after enabled & disabled controls (group 2).
            {
                "control_type": 50020,
                "name": "Status",
                "is_enabled": True,
                "is_password": False,
                "process_id": 42,
                "runtime_id": "1.2",
                "rect": [110, 60, 100, 20],
                "children": [],
            },
            # Disabled button: group 1, enabled=False kept.
            {
                "control_type": 50000,
                "name": "Submit",
                "is_enabled": False,
                "is_password": False,
                "process_id": 42,
                "runtime_id": "1.3",
                "rect": [120, 100, 80, 30],
                "children": [],
            },
            # Enabled button: group 0, enabled omitted.
            {
                "control_type": 50000,
                "name": "Save",
                "automation_id": "btnSave",
                "value": "ignored-on-button",
                "is_enabled": True,
                "is_password": False,
                "process_id": 42,
                "runtime_id": "1.4",
                "rect": [200, 100, 80, 30],
                "children": [],
            },
            # Same RuntimeId (WinUI3 popup re-walk): must be skipped.
            {
                "control_type": 50000,
                "name": "Save",
                "is_enabled": True,
                "is_password": False,
                "process_id": 42,
                "runtime_id": "1.4",
                "rect": [200, 100, 80, 30],
                "children": [],
            },
            # Different RuntimeId with same title: genuine duplicate, must stay!
            {
                "control_type": 50000,
                "name": "Save",
                "is_enabled": True,
                "is_password": False,
                "process_id": 42,
                "runtime_id": "1.5",
                "rect": [300, 100, 80, 30],
                "children": [],
            },
            # Password field + child: entire subtree dropped.
            {
                "control_type": 50004,
                "name": "Password",
                "value": "s3cr3t",
                "is_enabled": True,
                "is_password": True,
                "process_id": 42,
                "runtime_id": "1.6",
                "rect": [120, 150, 200, 24],
                "children": [
                    {
                        "control_type": 50000,
                        "name": "Reveal",
                        "is_enabled": True,
                        "is_password": False,
                        "process_id": 42,
                        "runtime_id": "1.7",
                        "rect": [300, 150, 20, 24],
                        "children": [],
                    }
                ],
            },
            # Another process's node: dropped.
            {
                "control_type": 50000,
                "name": "Foreign",
                "is_enabled": True,
                "is_password": False,
                "process_id": 999,
                "runtime_id": "9.1",
                "rect": [120, 200, 80, 30],
                "children": [],
            },
            # Plain Edit field: value preserved.
            {
                "control_type": 50004,
                "name": "File name",
                "value": "notes.txt",
                "is_enabled": True,
                "is_password": False,
                "process_id": 42,
                "runtime_id": "1.8",
                "rect": [120, 250, 200, 24],
                "children": [],
            },
        ],
    }

    payload = recorder.build_ax_elements(
        [root],
        target_pid=42,
        region=[100.0, 50.0, 800.0, 600.0],
        frame=[800, 600],
    )
    assert "truncated" not in payload
    els = payload["elements"]
    assert [(e["n"], e["role"], e.get("title"), e.get("enabled")) for e in els] == [
        (1, "button", "Save", None),
        (2, "button", "Save", None),
        (3, "field", "File name", None),
        (4, "button", "Submit", False),
        (5, "text", "Status", None),
    ]
    assert "value" not in els[0]
    assert els[2]["value"] == "notes.txt"
    parsed = parse_table(payload)
    assert len(parsed) == 5 and not parsed.truncated


def test_build_ax_elements_caps_at_150_and_marks_truncated(recorder):
    children = [
        {
            "control_type": 50000,
            "name": f"Btn {i}",
            "is_enabled": True,
            "is_password": False,
            "process_id": 1,
            "runtime_id": f"1.{i}",
            "rect": [10, i * 2, 40, 10],
            "children": [],
        }
        for i in range(160)
    ]
    root = {
        "control_type": 50032,
        "name": "Big",
        "is_enabled": True,
        "is_password": False,
        "process_id": 1,
        "rect": [0, 0, 800, 600],
        "children": children,
    }
    payload = recorder.build_ax_elements([root], target_pid=1, region=[0.0, 0.0, 800.0, 600.0], frame=[800, 600])
    assert len(payload["elements"]) == 150
    assert payload["truncated"] is True
    assert parse_table(payload).truncated is True


def test_sanitizer_redacts_paths_urls_emails_drives_and_usernames(recorder):
    # Built by concatenation so scripts/ci/gate.py leaks does not flag the test literal itself.
    win_path = "C:" + "\\Users\\" + "alice\\Documents\\secret.txt"
    posix_path = "/" + "home/" + "alice/work"
    mail = "alice" + "@" + "corp.invalid"
    payload = {
        "table": "t1",
        "frame_seq": 1,
        "frame": [800, 600],
        "elements": [
            {
                "n": 1,
                "role": "field",
                "title": "Address",
                "value": "https://private.example.org/docs?tok=1",
                "x": 10,
                "y": 10,
                "w": 200,
                "h": 24,
            },
            {
                "n": 2,
                "role": "row",
                "title": win_path,
                "x": 10,
                "y": 40,
                "w": 200,
                "h": 24,
            },
            {
                "n": 3,
                "role": "text",
                "title": f"Mail {mail} from {posix_path} on MYDRIVE (H:)",
                "x": 10,
                "y": 70,
                "w": 200,
                "h": 24,
            },
            {
                "n": 4,
                "role": "field",
                "title": "Local",
                "value": "127.0.0.1:8765/page.html",
                "x": 10,
                "y": 100,
                "w": 200,
                "h": 24,
            },
        ],
    }
    clean = recorder.sanitize_ax_elements(payload, private_tokens=["alice"])
    assert clean["elements"][0]["value"] == "<url>"
    assert clean["elements"][1]["title"] == "<path>"
    assert "alice" not in clean["elements"][2]["title"]
    assert "(H:)" not in clean["elements"][2]["title"]
    assert "<email>" in clean["elements"][2]["title"]
    assert "<path>" in clean["elements"][2]["title"]
    assert "<drive>" in clean["elements"][2]["title"]
    assert clean["elements"][3]["value"] == "<url>"


def test_real_ui_trees_coverage_and_protocol_schema(dataset):
    screens = dataset["screens"]
    assert len(screens) >= 30
    ids = [s["id"] for s in screens]
    assert len(ids) == len(set(ids))

    apps = {s["app"] for s in screens}
    assert {"notepad", "explorer", "chrome"} <= apps
    categories = {s["category"] for s in screens}
    assert {"save-dialog", "menu", "repeated-labels"} <= categories

    proto = json.loads(PROTOCOL_PATH.read_text(encoding="utf-8"))
    ax_schema = {"$schema": proto["$schema"], "$defs": proto["$defs"], "$ref": "#/$defs/AXElements"}
    validator = jsonschema.Draft202012Validator(ax_schema)

    for screen in screens:
        ax = screen["ax_elements"]
        errors = list(validator.iter_errors(ax))
        assert not errors, f"{screen['id']}: {errors[0].message}"
        table = parse_table(ax)
        assert len(table) == len(ax["elements"]) > 0, screen["id"]


def test_real_ui_trees_requests_match_ground_truth(dataset):
    langs: set[str] = set()
    ambiguous_count = 0
    for screen in dataset["screens"]:
        ax = screen["ax_elements"]
        els = ax["elements"]
        reqs = screen["requests"]
        assert 2 <= len(reqs) <= 3, screen["id"]

        for req in reqs:
            langs.add(req["lang"])
            text = req["text"]
            expected = req["expected"]
            reason = req["reason"]

            m = LABEL_CLICK_RE.fullmatch(text.strip())
            if reason == "compound":
                assert expected is None
                assert not m or LABEL_TASK_RE.search(m[1]), (screen["id"], text)
                ambiguous_count += 1
                continue

            assert m is not None and not LABEL_TASK_RE.search(m[1]), (screen["id"], text)
            key = _label_key(m[1])
            enabled_matches = [
                e["n"]
                for e in els
                if e.get("enabled") is not False
                and element_role(e) in CLICK_ROLES
                and _label_key(element_name(e)) == key
            ]
            disabled_matches = [
                e["n"]
                for e in els
                if e.get("enabled") is False and element_role(e) in CLICK_ROLES and _label_key(element_name(e)) == key
            ]
            any_matches = [e["n"] for e in els if _label_key(element_name(e)) == key]

            if reason == "exact_unique":
                assert not ax.get("truncated")
                assert enabled_matches == [expected], (screen["id"], text, enabled_matches, expected)
            elif reason == "ambiguous":
                assert expected is None
                assert len(enabled_matches) >= 2, (screen["id"], text, enabled_matches)
                ambiguous_count += 1
            elif reason == "disabled":
                assert expected is None
                assert not enabled_matches and disabled_matches, (screen["id"], text)
            elif reason == "non_clickable":
                assert expected is None
                assert not enabled_matches and not disabled_matches and any_matches, (screen["id"], text)
            elif reason == "missing":
                assert expected is None
                assert not any_matches, (screen["id"], text, any_matches)
            elif reason == "truncated":
                assert expected is None
                assert ax.get("truncated") is True, (screen["id"], text)
            else:
                pytest.fail(f"Unknown reason {reason!r} in {screen['id']}")

    assert langs == {"pt", "en"}
    assert ambiguous_count >= 15


def test_real_ui_trees_contains_no_private_data(dataset):
    raw_text = DATASET_PATH.read_text(encoding="utf-8")
    assert not LEAK_PATH_RE.search(raw_text), "machine path leaked into real_ui_trees.json"
    assert not LEAK_URL_RE.search(raw_text), "URL leaked into real_ui_trees.json"
    assert not LEAK_EMAIL_RE.search(raw_text), "email leaked into real_ui_trees.json"
    for screen in dataset["screens"]:
        for el in screen["ax_elements"]["elements"]:
            assert not el.get("secure"), f"password field leaked in {screen['id']}"
