#!/usr/bin/env python3
# Copyright (c) 2026 Freefall contributors
# Licensed under the MIT License (see LICENSE).
"""Record the focused Windows window's UI Automation tree in Freefall's wire format.

Produces the exact `ax.elements` payload that the Windows client (`clients/windows`)
sends to the brain (`src/freefall/elements.py:parse_table` and
`protocol/freefall-protocol.v1.json` `#/$defs/AXElements`):

    {
      "table": "t1",
      "frame_seq": 1,
      "frame": [width, height],
      "elements": [
        {"n": 1, "role": "button", "title": "Save", "x": 10, "y": 20, "w": 80, "h": 28}
      ]
    }

Sanitizes personal paths, usernames, URLs and email addresses by default so
recorded screens can be committed safely as benchmark fixtures.

Usage (Windows):
    python benchmarks/record_ui_tree.py --delay 3 --out screen.json
    python benchmarks/record_ui_tree.py --delay 3 --screen-id notepad-save --app notepad --category save-dialog
"""

from __future__ import annotations

import argparse
import getpass
import json
import os
import re
import socket
import subprocess
import sys
import time
import unicodedata
from pathlib import Path
from typing import Any

# Exact role mapping from clients/windows/src/uia.rs (UIA_*ControlTypeId -> normalized role).
UIA_CONTROL_ROLES: dict[int, str] = {
    50000: "button",  # Button
    50031: "button",  # SplitButton
    50004: "field",  # Edit
    50030: "document",  # Document
    50005: "link",  # Hyperlink
    50019: "tab",  # TabItem
    50011: "menuitem",  # MenuItem
    50029: "cell",  # DataItem
    50007: "row",  # ListItem
    50024: "row",  # TreeItem
    50002: "checkbox",  # CheckBox
    50013: "radio",  # RadioButton
    50003: "combobox",  # ComboBox
    50015: "slider",  # Slider
    50016: "slider",  # Spinner
    50020: "text",  # Text
    50006: "image",  # Image
    50032: "window",  # Window
}

# Exact grouping and bounds from clients/core/src/privacy.rs and clients/windows/src/uia.rs.
CONTROLS = frozenset(
    {
        "button",
        "field",
        "link",
        "tab",
        "menuitem",
        "cell",
        "row",
        "checkbox",
        "radio",
        "combobox",
        "slider",
        "document",
        "terminal",
    }
)
CONTENT = frozenset({"text", "image"})
VALUE_CONTROL_TYPES = frozenset({50003, 50004})  # ComboBox, Edit
MAX_ELEMENTS = 150
MAX_VALUE_CHARS = 200
MAX_FRAME_WIDTH = 1920
MAX_NODES = 3000
MAX_DEPTH = 40

# Privacy redaction patterns (aligned with scripts/ci/gate.py leaks + URLs/paths).
_WIN_PATH_RE = re.compile(r"(?:[A-Za-z]:\\|\\\\[^\s\\]+\\)[^\r\n\"'<>|*?\]]+")
_WIN_SLASH_PATH_RE = re.compile(r"\b[A-Za-z]:/[^\s\"'<>|*?\]]+")
_POSIX_HOME_RE = re.compile(r"/(?:Users|home)/[^\s\"'<>|*?\]]+")
_URL_RE = re.compile(
    r"(?:https?|ftp|file|chrome|edge|about)://[^\s\"'<>)]+"
    r"|\bwww\.[A-Za-z0-9.-]+\.[A-Za-z]{2,}(?:/[^\s\"'<>)]*)?"
    r"|\b(?:localhost|127\.0\.0\.1)(?::\d+)?(?:/[^\s\"'<>)]*)?",
    re.I,
)
_DOMAIN_PATH_RE = re.compile(r"\b[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+\.[A-Za-z]{2,}/[^\s\"'<>)]*")
_EMAIL_RE = re.compile(r"[\w.+-]+@[\w-]+\.[A-Za-z][\w.-]*")
_DRIVE_LABEL_RE = re.compile(r"(?:\b[A-Za-z0-9À-ÿ&_.-]+(?:\s+[A-Za-z0-9À-ÿ&_.-]+){0,3}\s+)?\([A-Z]:\)")

_PS_CAPTURE_SCRIPT = r"""
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Web.Extensions

Add-Type -ReferencedAssemblies System.Web.Extensions -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Web.Script.Serialization;

[ComImport, Guid("ff48dba4-60ef-4201-aa87-54103eef594e")]
public class FreefallCUIAutomation {}

[ComImport, Guid("30cbe57d-d9d0-452a-ab13-7ac5ac4825ee"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFreefallUIAutomation {
    void CompareElements();
    void CompareRuntimeIds();
    void GetRootElement(out IFreefallUIAutomationElement root);
    void ElementFromHandle(IntPtr hwnd, out IFreefallUIAutomationElement element);
    void ElementFromPoint();
    void GetFocusedElement(out IFreefallUIAutomationElement element);
    void GetRootElementBuildCache();
    void ElementFromHandleBuildCache(IntPtr hwnd, IFreefallCacheRequest cacheRequest, out IFreefallUIAutomationElement element);
    void ElementFromPointBuildCache();
    void GetFocusedElementBuildCache();
    void CreateTreeWalker();
    void get_ControlViewWalker(out IntPtr walker);
    void get_ContentViewWalker(out IntPtr walker);
    void get_RawViewWalker(out IntPtr walker);
    void get_RawViewCondition(out IntPtr cond);
    void get_ControlViewCondition(out IntPtr cond);
    void get_ContentViewCondition(out IntPtr cond);
    void CreateCacheRequest(out IFreefallCacheRequest cacheRequest);
}

[ComImport, Guid("b32a92b5-bc25-4078-9c08-d7ee95c48e03"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFreefallCacheRequest {
    void AddProperty(int propertyId);
    void AddPattern(int patternId);
    void Clone(out IFreefallCacheRequest clonedRequest);
    int get_TreeScope();
    void put_TreeScope(int scope);
    IntPtr get_TreeFilter();
    void put_TreeFilter(IntPtr filter);
}

[ComImport, Guid("14314595-b4bc-4055-95f2-58f2e42c9855"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFreefallElementArray {
    int get_Length();
    void GetElement(int index, out IFreefallUIAutomationElement element);
}

[ComImport, Guid("a94cd8b1-0844-4cd6-9d2d-640537ab39e9"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFreefallValuePattern {
    void SetValue([MarshalAs(UnmanagedType.BStr)] string val);
    [return: MarshalAs(UnmanagedType.BStr)] string get_CurrentValue();
}

[ComImport, Guid("d22108aa-8ac5-49a5-837b-37bbb3d7591e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IFreefallUIAutomationElement {
    void SetFocus();
    void GetRuntimeId([MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_I4)] out int[] runtimeId);
    void FindFirst();
    void FindAll();
    void FindFirstBuildCache();
    void FindAllBuildCache();
    void BuildUpdatedCache();
    void GetCurrentPropertyValue(int propertyId, out object retVal);
    void GetCurrentPropertyValueEx();
    void GetCachedPropertyValue(int propertyId, out object retVal);
    void GetCachedPropertyValueEx();
    void GetCurrentPatternAs();
    void GetCachedPatternAs();
    void GetCurrentPattern(int patternId, [MarshalAs(UnmanagedType.IUnknown)] out object patternObject);
    void GetCachedPattern();
    void GetCachedParent();
    void GetCachedChildren(out IFreefallElementArray children);
}

public static class FreefallUia3Recorder {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr hWnd, uint uCmd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder sb, int maxCount);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    private const int MAX_NODES = 3000;
    private const int MAX_DEPTH = 40;
    private const int MAX_VALUE_CHARS = 200;

    private static List<IntPtr> TargetWindows(IntPtr fg, uint fgPid) {
        var result = new List<IntPtr>();
        var seen = new HashSet<IntPtr>();

        var clsFg = new StringBuilder(128);
        GetClassName(fg, clsFg, clsFg.Capacity);
        string fgClass = clsFg.ToString();
        bool fgIsModalDialog = (fgClass == "#32770");

        // When a standalone modal dialog (#32770 Save As / Open / Properties) is targeted,
        // read only that dialog and any popups owned by it (not the disabled parent behind it).
        IntPtr rootOwner = fg;
        if (!fgIsModalDialog) {
            for (int i = 0; i < 8; i++) {
                IntPtr ow = GetWindow(rootOwner, 4); // GW_OWNER
                if (ow == IntPtr.Zero) break;
                rootOwner = ow;
            }
        }

        RECT fgRect;
        GetWindowRect(fg, out fgRect);

        var skipClasses = new HashSet<string>(StringComparer.OrdinalIgnoreCase) {
            "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW",
            "Windows.UI.Core.CoreWindow", "NotifyIconOverflowWindow"
        };

        EnumWindows((h, _) => {
            if (!IsWindowVisible(h)) return true;
            uint pid = 0;
            GetWindowThreadProcessId(h, out pid);
            if (pid != fgPid) return true;

            var clsSb = new StringBuilder(128);
            GetClassName(h, clsSb, clsSb.Capacity);
            string cls = clsSb.ToString();
            if (skipClasses.Contains(cls)) return true;

            RECT r;
            if (!GetWindowRect(h, out r)) return true;
            if (r.Right <= r.Left || r.Bottom <= r.Top) return true;

            bool keep = (h == fg || h == rootOwner);
            if (!keep) {
                IntPtr cur = h;
                for (int i = 0; i < 8; i++) {
                    IntPtr ow = GetWindow(cur, 4);
                    if (ow == IntPtr.Zero) break;
                    if (ow == fg || (!fgIsModalDialog && ow == rootOwner)) { keep = true; break; }
                    cur = ow;
                }
            }
            if (!keep && !fgIsModalDialog && (cls == "#32768" || cls.Contains("Popup") || cls.Contains("DropDown") || cls == "Chrome_WidgetWin_2")) {
                keep = true;
            }
            if (!keep && !fgIsModalDialog && cls == "Chrome_WidgetWin_1") {
                bool overlaps = r.Left < fgRect.Right && r.Right > fgRect.Left && r.Top < fgRect.Bottom && r.Bottom > fgRect.Top;
                if (overlaps && (r.Right - r.Left) < (fgRect.Right - fgRect.Left)) {
                    keep = true;
                }
            }
            if (keep && seen.Add(h)) {
                result.Add(h);
            }
            return true;
        }, IntPtr.Zero);

        if (seen.Add(fg)) {
            result.Insert(0, fg);
        }
        return result;
    }

    private static Dictionary<string, object> ReadNode(IFreefallUIAutomationElement el, bool underPassword, int depth, ref int count) {
        count++;
        int ct = 0;
        bool isPw = true;
        bool enabled = false;
        int pidVal = 0;
        string name = "";
        string aid = "";
        string help = "";
        string rid = "";
        double[] rect = new double[] { 0, 0, 0, 0 };

        try { object o; el.GetCachedPropertyValue(30003, out o); if (o is int) ct = (int)o; } catch {}
        try { object o; el.GetCachedPropertyValue(30019, out o); if (o is bool) isPw = (bool)o; } catch {}
        try { object o; el.GetCachedPropertyValue(30010, out o); if (o is bool) enabled = (bool)o; } catch {}
        try { object o; el.GetCachedPropertyValue(30002, out o); if (o is int) pidVal = (int)o; } catch {}
        try { object o; el.GetCachedPropertyValue(30005, out o); if (o is string) name = (string)o; } catch {}
        try { object o; el.GetCachedPropertyValue(30011, out o); if (o is string) aid = (string)o; } catch {}
        try { object o; el.GetCachedPropertyValue(30013, out o); if (o is string) help = (string)o; } catch {}
        try {
            object o;
            el.GetCachedPropertyValue(30000, out o);
            var arr = o as int[];
            if (arr != null && arr.Length > 0) rid = string.Join(".", arr);
        } catch {}
        try {
            object o;
            el.GetCachedPropertyValue(30001, out o);
            var rr = o as double[];
            if (rr != null && rr.Length == 4 && !double.IsNaN(rr[0]) && !double.IsInfinity(rr[0]) && !double.IsNaN(rr[2]) && !double.IsInfinity(rr[2])) {
                rect = new double[] { rr[0], rr[1], rr[2], rr[3] };
            }
        } catch {}

        string val = null;
        if (!isPw && !underPassword && (ct == 50004 || ct == 50003)) {
            try {
                object patObj;
                el.GetCurrentPattern(10002, out patObj);
                var vp = patObj as IFreefallValuePattern;
                if (vp != null) {
                    string rawVal = vp.get_CurrentValue();
                    if (!string.IsNullOrEmpty(rawVal)) {
                        val = rawVal.Length > MAX_VALUE_CHARS ? rawVal.Substring(0, MAX_VALUE_CHARS) : rawVal;
                    }
                }
            } catch {}
        }

        var children = new List<object>();
        if (!isPw && !underPassword && depth < MAX_DEPTH && count < MAX_NODES) {
            try {
                IFreefallElementArray kids;
                el.GetCachedChildren(out kids);
                if (kids != null) {
                    int n = kids.get_Length();
                    for (int i = 0; i < n && count < MAX_NODES; i++) {
                        IFreefallUIAutomationElement child;
                        kids.GetElement(i, out child);
                        if (child != null) {
                            children.Add(ReadNode(child, underPassword || isPw, depth + 1, ref count));
                        }
                    }
                }
            } catch {}
        }

        var d = new Dictionary<string, object>();
        d["control_type"] = ct;
        d["name"] = name;
        d["automation_id"] = aid;
        d["help_text"] = help;
        d["value"] = val;
        d["is_enabled"] = enabled;
        d["is_password"] = isPw;
        d["process_id"] = pidVal;
        d["runtime_id"] = rid;
        d["rect"] = rect;
        d["children"] = children;
        return d;
    }

    public static string CaptureJson(long explicitHwnd) {
        SetProcessDPIAware();
        IntPtr fg = explicitHwnd > 0 ? new IntPtr(explicitHwnd) : GetForegroundWindow();
        if (fg == IntPtr.Zero) throw new InvalidOperationException("No foreground window");

        uint fgPid = 0;
        GetWindowThreadProcessId(fg, out fgPid);
        var hwnds = TargetWindows(fg, fgPid);

        var uia = (IFreefallUIAutomation)new FreefallCUIAutomation();
        IFreefallCacheRequest cr;
        uia.CreateCacheRequest(out cr);
        int[] props = { 30000, 30001, 30002, 30003, 30005, 30010, 30011, 30013, 30019 };
        foreach (int p in props) cr.AddProperty(p);
        cr.put_TreeScope(7); // TreeScope_Subtree
        IntPtr cond;
        uia.get_ControlViewCondition(out cond);
        cr.put_TreeFilter(cond);

        var roots = new List<object>();
        var winRects = new List<object>();
        int count = 0;
        foreach (IntPtr h in hwnds) {
            RECT wr;
            if (GetWindowRect(h, out wr)) {
                winRects.Add(new double[] { wr.Left, wr.Top, wr.Right - wr.Left, wr.Bottom - wr.Top });
            }
            try {
                IFreefallUIAutomationElement root;
                uia.ElementFromHandleBuildCache(h, cr, out root);
                if (root != null) {
                    roots.Add(ReadNode(root, false, 0, ref count));
                }
            } catch {}
        }

        string procName = "";
        try { procName = Process.GetProcessById((int)fgPid).ProcessName; } catch {}

        var payload = new Dictionary<string, object>();
        payload["pid"] = (int)fgPid;
        payload["process_name"] = procName;
        payload["window_rects"] = winRects;
        payload["roots"] = roots;

        var ser = new JavaScriptSerializer();
        ser.MaxJsonLength = 32 * 1024 * 1024;
        return ser.Serialize(payload);
    }
}
"@

$targetHwndInt = [int64]$env:FREEFALL_RECORD_HWND
[FreefallUia3Recorder]::CaptureJson($targetHwndInt)
"""


def uia_role(control_type: int) -> str:
    """Map a UIA_*ControlTypeId to Freefall's normalized role (clients/windows/src/uia.rs)."""
    return UIA_CONTROL_ROLES.get(control_type, "group")


def _clean_text(value: Any, limit: int = MAX_VALUE_CHARS) -> str | None:
    """One line of printable text, matching src/freefall/elements.py:_clean_text."""
    if not isinstance(value, str):
        return None
    if not value.isprintable():
        chars = []
        for ch in value:
            if ch.isprintable():
                chars.append(ch)
            elif unicodedata.category(ch) != "Cf":
                chars.append(" ")
        value = "".join(chars)
    cleaned = " ".join(value.split())[:limit]
    return cleaned or None


def frame_rect(
    screen: tuple[float, float, float, float] | list[float],
    region: tuple[float, float, float, float] | list[float],
    frame: tuple[int, int] | list[int],
) -> list[int]:
    """Map screen bounding rect [x, y, w, h] into frame pixels (clients/windows/src/uia.rs)."""
    sx = frame[0] / region[2]
    sy = frame[1] / region[3]
    return [
        round((screen[0] - region[0]) * sx),
        round((screen[1] - region[1]) * sy),
        round(screen[2] * sx),
        round(screen[3] * sy),
    ]


def compute_region_and_frame(window_rects: list[list[float]]) -> tuple[list[float], list[int]]:
    """Compute union region [x, y, w, h] and frame [w, h] (capped at MAX_FRAME_WIDTH)."""
    valid = [r for r in window_rects if len(r) == 4 and r[2] > 0 and r[3] > 0]
    if not valid:
        return [0.0, 0.0, 1280.0, 720.0], [1280, 720]
    x1 = min(r[0] for r in valid)
    y1 = min(r[1] for r in valid)
    x2 = max(r[0] + r[2] for r in valid)
    y2 = max(r[1] + r[3] for r in valid)
    rw = max(1.0, x2 - x1)
    rh = max(1.0, y2 - y1)
    if rw > MAX_FRAME_WIDTH:
        scale = MAX_FRAME_WIDTH / rw
        fw = MAX_FRAME_WIDTH
        fh = max(1, round(rh * scale))
    else:
        fw = max(1, round(rw))
        fh = max(1, round(rh))
    return [x1, y1, rw, rh], [fw, fh]


def build_ax_elements(
    roots: list[dict[str, Any]],
    *,
    target_pid: int | None,
    region: list[float],
    frame: list[int],
    table_id: str = "t1",
    frame_seq: int = 1,
) -> dict[str, Any]:
    """Convert raw UIA nodes into Freefall's `ax.elements` wire payload.

    Mirrors `clients/windows/src/uia.rs:to_ax` and `clients/core/src/privacy.rs:element_table`:
    drops other processes, password fields and their subtrees, and off-frame nodes;
    orders enabled controls -> disabled controls -> text/image in reading order (y, x);
    caps at 150 elements and sets `truncated: true` only when capped.
    """
    found: list[tuple[int, dict[str, Any]]] = []
    seen_rids: set[str] = set()
    fw, fh = int(frame[0]), int(frame[1])

    def walk(node: dict[str, Any], under_password: bool) -> None:
        is_pw = bool(node.get("is_password", False))
        if is_pw or under_password:
            return  # skip password field and its entire subtree
        pid = node.get("process_id")
        if target_pid is not None and pid != target_pid:
            return  # never leak nodes from another process
        rid = node.get("runtime_id")
        if isinstance(rid, str) and rid:
            if rid in seen_rids:
                return  # same UIA element reached via both parent HWND and WinUI3 popup HWND
            seen_rids.add(rid)

        ct = int(node.get("control_type", 0))
        role = uia_role(ct)
        enabled = bool(node.get("is_enabled", False))
        raw_rect = node.get("rect") or [0, 0, 0, 0]
        x, y, w, h = frame_rect(raw_rect, region, [fw, fh])
        cx, cy = x + w // 2, y + h // 2
        inside = w > 0 and h > 0 and 0 <= cx < fw and 0 <= cy < fh

        group: int | None = None
        if role in CONTROLS:
            group = 0 if enabled else 1
        elif role in CONTENT:
            group = 2

        if group is not None and inside:
            el: dict[str, Any] = {"role": role, "x": x, "y": y, "w": w, "h": h}
            title = _clean_text(node.get("name"))
            if title:
                el["title"] = title
            label = _clean_text(node.get("help_text"))
            if label:
                el["label"] = label
            aid = _clean_text(node.get("automation_id"))
            if aid:
                el["id"] = aid
            if ct in VALUE_CONTROL_TYPES:
                val = _clean_text(node.get("value"), limit=MAX_VALUE_CHARS)
                if val:
                    el["value"] = val
            if not enabled:
                el["enabled"] = False
            found.append((group, el))

        for child in node.get("children") or ():
            walk(child, False)

    for root in roots:
        walk(root, False)

    found.sort(key=lambda item: (item[0], item[1]["y"], item[1]["x"]))
    truncated = len(found) > MAX_ELEMENTS
    elements: list[dict[str, Any]] = []
    for idx, (_, el) in enumerate(found[:MAX_ELEMENTS], start=1):
        ordered: dict[str, Any] = {"n": idx, "role": el["role"]}
        for k in ("title", "label", "placeholder", "id", "value"):
            if k in el:
                ordered[k] = el[k]
        if el.get("enabled") is False:
            ordered["enabled"] = False
        ordered["x"] = el["x"]
        ordered["y"] = el["y"]
        ordered["w"] = el["w"]
        ordered["h"] = el["h"]
        elements.append(ordered)

    payload: dict[str, Any] = {
        "table": table_id,
        "frame_seq": frame_seq,
        "frame": [fw, fh],
        "elements": elements,
    }
    if truncated:
        payload["truncated"] = True
    return payload


def _local_private_tokens(extra: list[str] | None = None) -> list[str]:
    tokens: list[str] = []
    for candidate in (
        os.environ.get("USERNAME"),
        os.environ.get("USER"),
        os.environ.get("COMPUTERNAME"),
        *(extra or ()),
    ):
        if candidate and len(candidate) >= 3:
            tokens.append(candidate)
    try:
        user = getpass.getuser()
        if user and len(user) >= 3:
            tokens.append(user)
    except Exception:
        pass
    try:
        host = socket.gethostname()
        if host and len(host) >= 3:
            tokens.append(host)
    except Exception:
        pass
    # Deduplicate longest first so full names replace before substrings.
    return sorted(set(tokens), key=len, reverse=True)


def sanitize_text(text: str, *, private_tokens: list[str] | None = None) -> str:
    """Remove personal paths, URLs, emails, drive labels, and local user/host identifiers."""
    out = _URL_RE.sub("<url>", text)
    out = _EMAIL_RE.sub("<email>", out)
    out = _WIN_PATH_RE.sub("<path>", out)
    out = _WIN_SLASH_PATH_RE.sub("<path>", out)
    out = _POSIX_HOME_RE.sub("<path>", out)
    out = _DOMAIN_PATH_RE.sub("<url>", out)
    out = _DRIVE_LABEL_RE.sub("<drive>", out)
    for tok in private_tokens or ():
        out = re.sub(re.escape(tok), "<user>", out, flags=re.I)
    return " ".join(out.split())


def sanitize_ax_elements(
    payload: dict[str, Any],
    *,
    private_tokens: list[str] | None = None,
    strip_field_values: bool = False,
) -> dict[str, Any]:
    """Return a privacy-sanitized copy of an `ax.elements` payload."""
    tokens = private_tokens if private_tokens is not None else _local_private_tokens()
    clean_els: list[dict[str, Any]] = []
    for el in payload.get("elements", []):
        copy = dict(el)
        for key in ("title", "label", "placeholder", "id", "value", "help", "ancestor", "dialog"):
            if key not in copy:
                continue
            if strip_field_values and key == "value":
                del copy[key]
                continue
            cleaned = sanitize_text(str(copy[key]), private_tokens=tokens)
            if cleaned:
                copy[key] = cleaned
            else:
                del copy[key]
        clean_els.append(copy)
    out: dict[str, Any] = {
        "table": payload["table"],
        "frame_seq": payload["frame_seq"],
        "frame": list(payload["frame"]),
        "elements": clean_els,
    }
    if payload.get("truncated") is True:
        out["truncated"] = True
    return out


def capture_focused_uia(*, hwnd: int | None = None, timeout: float = 30.0) -> dict[str, Any]:
    """Capture raw UI Automation roots of the focused Windows window."""
    if sys.platform != "win32":
        raise RuntimeError("UI Automation capture requires Windows")
    env = os.environ.copy()
    env["FREEFALL_RECORD_HWND"] = str(hwnd or 0)
    proc = subprocess.run(
        ["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", _PS_CAPTURE_SCRIPT],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=env,
        timeout=timeout,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"PowerShell UIA capture failed ({proc.returncode}): {proc.stderr.strip()}")
    stdout = proc.stdout.strip()
    if not stdout:
        raise RuntimeError("PowerShell UIA capture returned empty output")
    return json.loads(stdout)


def record_focused_screen(
    *,
    hwnd: int | None = None,
    table_id: str = "t1",
    frame_seq: int = 1,
    sanitize: bool = True,
    strip_field_values: bool = False,
    private_tokens: list[str] | None = None,
) -> tuple[dict[str, Any], dict[str, Any]]:
    """Capture the focused window and return `(ax_elements_payload, metadata)`."""
    raw = capture_focused_uia(hwnd=hwnd)
    region, frame = compute_region_and_frame(raw.get("window_rects") or [])
    payload = build_ax_elements(
        raw.get("roots") or [],
        target_pid=raw.get("pid"),
        region=region,
        frame=frame,
        table_id=table_id,
        frame_seq=frame_seq,
    )
    if sanitize:
        payload = sanitize_ax_elements(
            payload,
            private_tokens=private_tokens,
            strip_field_values=strip_field_values,
        )
    # Verify wire compatibility with the brain's parser when available.
    try:
        from freefall.elements import parse_table

        parse_table(payload)
    except ImportError:
        pass
    meta = {
        "process_name": raw.get("process_name", ""),
        "element_count": len(payload["elements"]),
        "truncated": payload.get("truncated", False),
    }
    return payload, meta


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--delay", type=float, default=0.0, help="Seconds to wait before reading the focused window")
    ap.add_argument("--hwnd", type=int, default=None, help="Explicit HWND to capture instead of foreground window")
    ap.add_argument("--table-id", default="t1", help="Wire table id (default: t1)")
    ap.add_argument("--frame-seq", type=int, default=1, help="Wire frame_seq (default: 1)")
    ap.add_argument("--screen-id", default="", help="Wrap payload in a benchmark screen object with this id")
    ap.add_argument("--app", default="", help="App label for wrapped screen object (notepad, explorer, chrome)")
    ap.add_argument("--category", default="", help="Category label (main, menu, save-dialog, repeated-labels, ...)")
    ap.add_argument("--description", default="", help="Short description of the captured screen")
    ap.add_argument("--no-sanitize", action="store_true", help="Do not redact personal paths/URLs/emails")
    ap.add_argument("--strip-values", action="store_true", help="Drop field value strings during sanitization")
    ap.add_argument("--out", type=Path, default=None, help="Write JSON output to this file instead of stdout")
    args = ap.parse_args(argv)

    if args.delay > 0:
        time.sleep(args.delay)

    payload, meta = record_focused_screen(
        hwnd=args.hwnd,
        table_id=args.table_id,
        frame_seq=args.frame_seq,
        sanitize=not args.no_sanitize,
        strip_field_values=args.strip_values,
    )
    if args.screen_id:
        out_obj: Any = {
            "id": args.screen_id,
            "app": args.app or meta["process_name"].lower(),
            "category": args.category or "general",
            "description": args.description or args.screen_id,
            "ax_elements": payload,
            "requests": [],
        }
    else:
        out_obj = payload

    text = json.dumps(out_obj, ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
        print(
            f"recorded {meta['element_count']} elements "
            f"(truncated={meta['truncated']}, process={meta['process_name']}) -> {args.out}",
            file=sys.stderr,
        )
    else:
        sys.stdout.write(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
