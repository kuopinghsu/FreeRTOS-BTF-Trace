"""Portable Workspace (``.btfw``) — versioned, ZIP-compatible container.

Lockstep with ``web/src/utils/workspace.js``.

A ``.btfw`` is the one shareable BTFViewer package. It comes in two *kinds*,
told apart by ``manifest.json`` → ``"kind"``:

* ``"workspace"`` (default) — a saved investigation: the trace, the view
  state, the deterministic analysis (health + findings), the investigation
  notebook, an optional AI case, and optionally a rendered report.
* ``"demo"`` — a shareable guided tour: the trace, the demo script + voice
  packs, and (optionally) a pre-seeded AI investigation case that the viewer
  loads alongside the tour.

Either way it stays inspectable with any ZIP tool and depends on no installed
BTFViewer or online service.

Layout::

    manifest.json
    trace/source.btf              (only when the trace is embedded)
    investigation/ai_case.json    (AI investigation session — either kind)
    state/view.json               (workspace: cursors, marks, viewport…)
    analysis/health.json          (workspace: Trace Health Check result)
    analysis/findings.json        (workspace: Investigation Findings)
    investigation/bookmarks.json  (workspace: Investigation notebook)
    reports/report.html           (optional)
    demo/script.xml               (demo: the overlay-tour script)
    demo/voice/<lang>/*           (demo: pre-rendered narration + voice.json)
    attachments/<name>            (optional)

Security: extraction rejects absolute paths and ``..`` segments, caps entry
count and decompressed size, guards against compression bombs, never executes
workspace content, and never fetches remote resources. Unknown manifest and
member fields are preserved for forward compatibility; older schemas are
migrated, newer ones open read-only.
"""
from __future__ import annotations

import datetime
import hashlib
import json
import math
import os
import zipfile
from typing import Any, Dict, List, Optional, Tuple

from .investigation_notebook import load_investigation
from .zip_container import (
    CONTAINER_MAX_COMPRESSION_RATIO,
    CONTAINER_MAX_ENTRIES,
    CONTAINER_MAX_UNCOMPRESSED_BYTES,
    ZIP_DAMAGE_ERRORS,
    is_safe_member,
    read_zip_container,
    safe_extract_all,
)

WORKSPACE_SCHEMA_PREFIX = "btf-viewer-workspace/"
WORKSPACE_VERSION = 1
WORKSPACE_SCHEMA = f"{WORKSPACE_SCHEMA_PREFIX}{WORKSPACE_VERSION}"
WORKSPACE_EXT = ".btfw"

# manifest.json → "kind"
KIND_WORKSPACE = "workspace"
KIND_DEMO = "demo"

MANIFEST = "manifest.json"
TRACE_DIR = "trace/"
TRACE_MEMBER = "trace/source.btf"  # canonical; the reader also accepts trace/source.*
STATE_VIEW = "state/view.json"
ANALYSIS_HEALTH = "analysis/health.json"
ANALYSIS_FINDINGS = "analysis/findings.json"
INVESTIGATION_BOOKMARKS = "investigation/bookmarks.json"
INVESTIGATION_AI_CASE = "investigation/ai_case.json"
REPORT_HTML = "reports/report.html"
ATTACHMENTS_PREFIX = "attachments/"
DEMO_PREFIX = "demo/"
DEMO_SCRIPT = "demo/script.xml"
DEMO_VOICE_PREFIX = "demo/voice/"

_KNOWN_MEMBERS = (
    MANIFEST, TRACE_MEMBER, STATE_VIEW, ANALYSIS_HEALTH,
    ANALYSIS_FINDINGS, INVESTIGATION_BOOKMARKS, INVESTIGATION_AI_CASE, REPORT_HTML,
)

# Extraction limits — the archive-level caps come from the shared reader
# (:mod:`btf_viewer_pkg.zip_container`); only the manifest cap is workspace-only.
MAX_ENTRIES = CONTAINER_MAX_ENTRIES
MAX_UNCOMPRESSED_BYTES = CONTAINER_MAX_UNCOMPRESSED_BYTES
MAX_COMPRESSION_RATIO = CONTAINER_MAX_COMPRESSION_RATIO
MANIFEST_MAX_BYTES = 1 * 1024 * 1024

_CONTAINER_DESC = ".btfw / ZIP"


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------
def workspace_sha256(data: bytes) -> str:
    return hashlib.sha256(data or b"").hexdigest()


def now_iso(when: Optional[datetime.datetime] = None) -> str:
    dt = when or datetime.datetime.now(datetime.timezone.utc)
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=datetime.timezone.utc)
    # "Z" suffix, as web nowIso() writes.
    return (dt.astimezone(datetime.timezone.utc).isoformat(timespec="seconds")
            .replace("+00:00", "Z"))


def _dumps(obj: Any) -> bytes:
    return (json.dumps(obj, sort_keys=True, indent=2) + "\n").encode("utf-8")


def _sanitize_attachment_name(name: str) -> str:
    base = str(name or "").replace("\\", "/").rsplit("/", 1)[-1].strip()
    base = base.lstrip(".") or "attachment"
    return "".join(c for c in base if c.isalnum() or c in "-._ ()").strip() or "attachment"


# ---------------------------------------------------------------------------
# Manifest
# ---------------------------------------------------------------------------
def build_manifest(
    *,
    btfviewer_version: str = "",
    kind: str = KIND_WORKSPACE,
    trace_name: str = "",
    trace_size: int = 0,
    trace_sha256: str = "",
    trace_embedded: bool = True,
    trace_ref: str = "",
    analysis_settings: Optional[Dict[str, Any]] = None,
    rule_set_version: str = "",
    locale: str = "",
    report: Optional[Dict[str, Any]] = None,
    demo: Optional[Dict[str, Any]] = None,
    attachments: Optional[List[Dict[str, Any]]] = None,
    contents: Optional[List[str]] = None,
    created: Optional[str] = None,
    modified: Optional[str] = None,
) -> Dict[str, Any]:
    stamp = now_iso()
    return {
        "schema": WORKSPACE_SCHEMA,
        "kind": str(kind or KIND_WORKSPACE),
        "btfviewer_version": str(btfviewer_version or ""),
        "created": str(created or stamp),
        "modified": str(modified or stamp),
        "trace": {
            "name": str(trace_name or ""),
            "size": int(trace_size or 0),
            "sha256": str(trace_sha256 or ""),
            "embedded": bool(trace_embedded),
            "ref": "" if trace_embedded else str(trace_ref or ""),
        },
        "analysis": {
            "settings": dict(analysis_settings or {}),
            "rule_set_version": str(rule_set_version or ""),
        },
        "locale": str(locale or ""),
        "report": dict(report) if isinstance(report, dict) else None,
        "demo": dict(demo) if isinstance(demo, dict) else None,
        "attachments": list(attachments or []),
        "contents": sorted(set(contents or [])),
    }


# ---------------------------------------------------------------------------
# Migration
# ---------------------------------------------------------------------------
def _schema_version(schema: str) -> Optional[int]:
    s = str(schema or "")
    if not s.startswith(WORKSPACE_SCHEMA_PREFIX):
        return None
    try:
        return int(s[len(WORKSPACE_SCHEMA_PREFIX):])
    except ValueError:
        return None


# {from_version: fn(manifest) -> manifest}. Each step bumps by one.
_MIGRATIONS: Dict[int, Any] = {}


def migrate_manifest(manifest: Dict[str, Any]) -> Tuple[Dict[str, Any], bool]:
    """Return ``(manifest, changed)`` migrated up to ``WORKSPACE_VERSION``.

    Unknown/newer schemas are returned untouched (callers open them read-only).
    """
    out = dict(manifest or {})
    ver = _schema_version(out.get("schema"))
    if ver is None or ver >= WORKSPACE_VERSION:
        return out, False
    changed = False
    while ver < WORKSPACE_VERSION and ver in _MIGRATIONS:
        out = _MIGRATIONS[ver](dict(out))
        ver += 1
        out["schema"] = f"{WORKSPACE_SCHEMA_PREFIX}{ver}"
        changed = True
    if ver < WORKSPACE_VERSION:
        # No migration path; stamp current and let the caller validate.
        out["schema"] = WORKSPACE_SCHEMA
        changed = True
    return out, changed


# ---------------------------------------------------------------------------
# Save (atomic)
# ---------------------------------------------------------------------------
def save_workspace(
    path: str,
    *,
    kind: str = KIND_WORKSPACE,
    trace_bytes: Optional[bytes] = None,
    trace_ref: str = "",
    trace_name: str = "",
    trace_sha256: str = "",
    trace_size: Optional[int] = None,
    trace_member: str = TRACE_MEMBER,
    embed_trace: bool = True,
    view_state: Optional[Dict[str, Any]] = None,
    health: Optional[Dict[str, Any]] = None,
    findings: Optional[List[Dict[str, Any]]] = None,
    investigation: Optional[Dict[str, Any]] = None,
    ai_case: Optional[Dict[str, Any]] = None,
    report_html: Optional[str] = None,
    demo_xml: Optional[bytes] = None,
    demo_voices: Optional[Dict[str, Dict[str, bytes]]] = None,
    demo_default_language: str = "",
    attachments: Optional[Dict[str, bytes]] = None,
    analysis_settings: Optional[Dict[str, Any]] = None,
    rule_set_version: str = "",
    locale: str = "",
    btfviewer_version: str = "",
    created: Optional[str] = None,
    modified: Optional[str] = None,
) -> Dict[str, Any]:
    """Write a ``.btfw`` to *path* atomically. Returns the manifest written.

    Pass ``created`` (from an earlier manifest) to preserve the original
    creation time across re-saves.

    A ``kind="demo"`` package additionally carries ``demo_xml`` (the overlay
    tour script → ``demo/script.xml``) and ``demo_voices`` — a mapping
    ``{lang: {relname: bytes}}`` written under ``demo/voice/<lang>/``.

    ``trace_member`` names the embedded-trace member (default
    ``trace/source.btf``); pass e.g. ``trace/source.btf.gz`` to keep the real
    extension. ``attachments`` keys may contain ``/`` — a plain relative POSIX
    sub-path is preserved under ``attachments/`` (each segment traversal-checked);
    a bare name is sanitised as before.
    """
    embedded = bool(embed_trace and trace_bytes is not None)
    trace_member = str(trace_member or TRACE_MEMBER)
    if not (trace_member.startswith(TRACE_DIR) and is_safe_member(trace_member)):
        trace_member = TRACE_MEMBER
    if embedded:
        trace_size = len(trace_bytes)
        if not trace_sha256:
            trace_sha256 = workspace_sha256(trace_bytes)
    else:
        trace_size = int(trace_size or 0)

    att_items: List[Tuple[str, bytes]] = []
    att_manifest: List[Dict[str, Any]] = []
    seen_att: set = set()
    for raw_name, blob in (attachments or {}).items():
        raw = str(raw_name or "").replace("\\", "/").strip("/")
        if "/" in raw and is_safe_member(raw) and ".." not in raw.split("/"):
            nm = raw  # keep the relative sub-path
        else:
            nm = _sanitize_attachment_name(raw_name)
            while nm in seen_att:
                nm = "_" + nm
        seen_att.add(nm)
        data = blob if isinstance(blob, (bytes, bytearray)) else str(blob).encode("utf-8")
        att_items.append((ATTACHMENTS_PREFIX + nm, bytes(data)))
        att_manifest.append({"name": nm, "size": len(data),
                             "sha256": workspace_sha256(bytes(data))})

    # Demo tour members: demo/script.xml + demo/voice/<lang>/<relname>.
    demo_items: List[Tuple[str, bytes]] = []
    if demo_xml is not None:
        demo_items.append((DEMO_SCRIPT, bytes(demo_xml)))
    demo_langs: List[str] = []
    for lang, files in (demo_voices or {}).items():
        lid = str(lang or "").strip()
        if not lid or not isinstance(files, dict):
            continue
        demo_langs.append(lid)
        for relname, blob in files.items():
            rel = str(relname or "").replace("\\", "/").lstrip("/")
            if not rel:
                continue
            data = blob if isinstance(blob, (bytes, bytearray)) else str(blob).encode("utf-8")
            demo_items.append((f"{DEMO_VOICE_PREFIX}{lid}/{rel}", bytes(data)))
    demo_langs = sorted(set(demo_langs))

    contents = [STATE_VIEW] if view_state is not None else []
    if health is not None:
        contents.append(ANALYSIS_HEALTH)
    if findings is not None:
        contents.append(ANALYSIS_FINDINGS)
    if investigation is not None:
        contents.append(INVESTIGATION_BOOKMARKS)
    if ai_case is not None:
        contents.append(INVESTIGATION_AI_CASE)
    if report_html is not None:
        contents.append(REPORT_HTML)
    if embedded:
        contents.append(trace_member)
    contents.extend(nm for nm, _ in demo_items)
    contents.extend(nm for nm, _ in att_items)

    report_meta = None
    if report_html is not None:
        rb = report_html.encode("utf-8")
        report_meta = {"path": REPORT_HTML, "size": len(rb),
                       "sha256": workspace_sha256(rb)}

    demo_meta = None
    if demo_xml is not None or demo_langs:
        default_lang = str(demo_default_language or locale or "").strip()
        if default_lang not in demo_langs:
            default_lang = demo_langs[0] if demo_langs else default_lang
        demo_meta = {
            "script": DEMO_SCRIPT if demo_xml is not None else "",
            "languages": demo_langs,
            "default_language": default_lang,
        }

    manifest = build_manifest(
        btfviewer_version=btfviewer_version,
        kind=kind,
        trace_name=trace_name or (os.path.basename(trace_ref) if trace_ref else ""),
        trace_size=trace_size,
        trace_sha256=trace_sha256,
        trace_embedded=embedded,
        trace_ref=trace_ref,
        analysis_settings=analysis_settings,
        rule_set_version=rule_set_version,
        locale=locale,
        report=report_meta,
        demo=demo_meta,
        attachments=att_manifest,
        contents=contents,
        created=created,
        modified=modified,
    )

    members: List[Tuple[str, bytes]] = [(MANIFEST, _dumps(manifest))]
    if embedded:
        members.append((trace_member, bytes(trace_bytes)))
    if view_state is not None:
        members.append((STATE_VIEW, _dumps(view_state)))
    if health is not None:
        members.append((ANALYSIS_HEALTH, _dumps(health)))
    if findings is not None:
        members.append((ANALYSIS_FINDINGS, _dumps(list(findings))))
    if investigation is not None:
        members.append((INVESTIGATION_BOOKMARKS, _dumps(load_investigation(investigation))))
    if ai_case is not None:
        members.append((INVESTIGATION_AI_CASE, _dumps(ai_case)))
    if report_html is not None:
        members.append((REPORT_HTML, report_html.encode("utf-8")))
    members.extend(demo_items)
    members.extend(att_items)

    # open_workspace (of every app) refuses larger packages.
    total = sum(len(data) for _, data in members)
    if total > MAX_UNCOMPRESSED_BYTES:
        raise ValueError(
            f"The workspace would hold {math.ceil(total / 2 ** 20)} MB, and no more than "
            f"{MAX_UNCOMPRESSED_BYTES // 2 ** 20} MB can be opened again. "
            "Save it without the trace.")

    tmp = f"{path}.{os.getpid()}.tmp"
    try:
        with zipfile.ZipFile(tmp, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            # Fixed timestamp keeps saves reproducible.
            for name, data in members:
                zi = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
                zi.compress_type = zipfile.ZIP_DEFLATED
                zi.external_attr = 0o644 << 16
                zf.writestr(zi, data)
        os.replace(tmp, path)
    except BaseException:
        try:
            os.unlink(tmp)
        except OSError:
            pass
        raise
    return manifest


# ---------------------------------------------------------------------------
# Open (hardened, read-only, in-memory)
# ---------------------------------------------------------------------------
def _read_json_member(members: Dict[str, bytes], name: str) -> Any:
    blob = members.get(name)
    if blob is None:
        return None
    try:
        return json.loads(blob.decode("utf-8"))
    except (ValueError, KeyError):
        return None


def read_manifest(path: str) -> Dict[str, Any]:
    """Read + migrate just the manifest (fast inspection)."""
    if not zipfile.is_zipfile(path):
        raise ValueError("not a .btfw / ZIP container")
    try:
        with zipfile.ZipFile(path, "r") as zf:
            if MANIFEST not in zf.namelist():
                raise ValueError("workspace has no manifest.json")
            info = zf.getinfo(MANIFEST)
            if info.file_size > MANIFEST_MAX_BYTES:
                raise ValueError("manifest.json is implausibly large")
            raw = json.loads(zf.read(MANIFEST).decode("utf-8"))
    except ZIP_DAMAGE_ERRORS as exc:
        raise ValueError(f"archive is corrupt or cannot be read: {exc}") from exc
    manifest, _ = migrate_manifest(raw)
    return manifest


def open_workspace(
    path: str,
    *,
    max_entries: int = MAX_ENTRIES,
    max_uncompressed: int = MAX_UNCOMPRESSED_BYTES,
    load_report: bool = True,
) -> Dict[str, Any]:
    """Open a ``.btfw`` safely. Reads members into memory; never writes or execs.

    The archive is read through the shared hardened container reader
    (:func:`btf_viewer_pkg.zip_container.read_zip_container`); everything below is
    ``.btfw`` interpretation on top of the safe member map it returns.
    """
    container = read_zip_container(
        path, container_desc=_CONTAINER_DESC,
        max_entries=max_entries, max_uncompressed=max_uncompressed)
    return _interpret_workspace_members(
        container["members"], list(container["warnings"]), load_report=load_report)


def read_workspace_dir(dir_path: str, *, load_report: bool = True) -> Dict[str, Any]:
    """Open an *unpacked* ``.btfw`` — a directory laid out like the archive.

    Same interpretation as :func:`open_workspace`; the demo folder
    ``demos/demo_8cores/`` is itself a valid unpacked package.
    """
    root = os.path.realpath(os.path.expanduser(str(dir_path)))
    if not os.path.isdir(root):
        raise ValueError(f"not a directory: {dir_path}")
    members: Dict[str, bytes] = {}
    total = 0
    for dirpath, _dirs, files in os.walk(root):
        for name in files:
            full = os.path.join(dirpath, name)
            rel = os.path.relpath(full, root).replace(os.sep, "/")
            if not is_safe_member(rel):
                continue
            with open(full, "rb") as fh:
                blob = fh.read()
            total += len(blob)
            if total > MAX_UNCOMPRESSED_BYTES:
                raise ValueError("unpacked workspace exceeds the size limit")
            members[rel] = blob
    return _interpret_workspace_members(members, [], load_report=load_report)


def _interpret_workspace_members(
    members: Dict[str, bytes], warnings: List[str], *, load_report: bool = True,
) -> Dict[str, Any]:
    """Turn a safe ``{member: bytes}`` map (from a ``.btfw`` archive or an
    unpacked directory) into the ``open_workspace`` result dict."""
    if MANIFEST not in members:
        raise ValueError("workspace has no manifest.json")
    if len(members[MANIFEST]) > MANIFEST_MAX_BYTES:
        raise ValueError("manifest.json is implausibly large")
    raw_manifest = json.loads(members[MANIFEST].decode("utf-8"))

    raw_ver = _schema_version(raw_manifest.get("schema"))
    read_only = raw_ver is not None and raw_ver > WORKSPACE_VERSION
    manifest, migrated = migrate_manifest(raw_manifest)

    trace_bytes = None
    trace_meta = manifest.get("trace") or {}
    if bool(trace_meta.get("embedded")):
        # Canonical member first, else the first ``trace/*`` file (so a package
        # built by zipping a folder can keep ``trace/source.btf.gz``).
        tname = TRACE_MEMBER if TRACE_MEMBER in members else next(
            (n for n in sorted(members)
             if n.startswith(TRACE_DIR) and not n.endswith("/")), None)
        if tname is not None:
            trace_bytes = members[tname]
            if trace_meta.get("sha256") and workspace_sha256(trace_bytes) != trace_meta["sha256"]:
                warnings.append("embedded trace hash does not match the manifest")

    view_state = _read_json_member(members, STATE_VIEW)
    health = _read_json_member(members, ANALYSIS_HEALTH)
    findings = _read_json_member(members, ANALYSIS_FINDINGS)
    raw_inv = _read_json_member(members, INVESTIGATION_BOOKMARKS)
    investigation = load_investigation(raw_inv) if raw_inv is not None else None
    ai_case = _read_json_member(members, INVESTIGATION_AI_CASE)

    report_html = None
    if load_report and REPORT_HTML in members:
        report_html = members[REPORT_HTML].decode("utf-8", "replace")

    kind = str(manifest.get("kind") or KIND_WORKSPACE)

    # Demo tour subtree (``demo/*``) → a flat {relpath: bytes} map plus a
    # pointer at the entry script. Present for ``kind == "demo"`` packages.
    demo_files: Dict[str, bytes] = {}
    for n in sorted(members):
        if n.startswith(DEMO_PREFIX) and not n.endswith("/"):
            demo_files[n[len(DEMO_PREFIX):]] = members[n]
    demo = None
    if demo_files or kind == KIND_DEMO:
        script_rel = DEMO_SCRIPT[len(DEMO_PREFIX):]  # "script.xml"
        demo = {
            "script": demo_files.get(script_rel),
            "script_name": script_rel,
            "files": demo_files,
            "manifest": manifest.get("demo") or {},
        }
        if demo["script"] is None:
            warnings.append("demo package has no demo/script.xml")

    attachments: Dict[str, bytes] = {}
    for n in sorted(members):
        if n.startswith(ATTACHMENTS_PREFIX) and not n.endswith("/"):
            attachments[n[len(ATTACHMENTS_PREFIX):]] = members[n]

    extra_members = sorted(
        n for n in members
        if n not in _KNOWN_MEMBERS
        and not n.startswith(ATTACHMENTS_PREFIX)
        and not n.startswith(DEMO_PREFIX)
        and not n.startswith(TRACE_DIR)
    )

    return {
        "manifest": manifest,
        "schema": manifest.get("schema"),
        "kind": kind,
        "read_only": read_only,
        "migrated": migrated,
        "trace_bytes": trace_bytes,
        "trace_embedded": bool(trace_meta.get("embedded")),
        "trace_ref": str(trace_meta.get("ref") or ""),
        "view_state": view_state,
        "health": health,
        "findings": findings,
        "investigation": investigation,
        "ai_case": ai_case,
        "demo": demo,
        "report_html": report_html,
        "attachments": attachments,
        "extra_members": extra_members,
        "warnings": warnings,
    }


# ---------------------------------------------------------------------------
# Trace freshness
# ---------------------------------------------------------------------------
def workspace_trace_status(
    manifest: Dict[str, Any],
    *,
    current_sha256: str = "",
    current_size: Optional[int] = None,
) -> Dict[str, Any]:
    """Whether the workspace's cached analysis can still be trusted for a trace.

    ``matches`` is ``True``/``False`` when it can be decided, ``None`` when
    there is nothing to compare against (no stored hash, or no current trace).
    """
    trace = (manifest or {}).get("trace") or {}
    stored_hash = str(trace.get("sha256") or "")
    embedded = bool(trace.get("embedded"))
    ref = str(trace.get("ref") or "")

    if not current_sha256 and current_size is None:
        return {"embedded": embedded, "referenced": ref, "matches": None,
                "reason": "no current trace to compare"}
    if not stored_hash:
        return {"embedded": embedded, "referenced": ref, "matches": None,
                "reason": "workspace stored no trace hash"}
    if current_sha256:
        if current_sha256 == stored_hash:
            return {"embedded": embedded, "referenced": ref, "matches": True,
                    "reason": "trace hash matches"}
        return {"embedded": embedded, "referenced": ref, "matches": False,
                "reason": "trace content changed since the workspace was saved"}
    stored_size = trace.get("size")
    stored_size = -1 if stored_size is None else int(stored_size)
    if current_size is not None and int(current_size) != stored_size:
        return {"embedded": embedded, "referenced": ref, "matches": False,
                "reason": "trace size changed since the workspace was saved"}
    return {"embedded": embedded, "referenced": ref, "matches": None,
            "reason": "size matches but content not verified"}


# ---------------------------------------------------------------------------
# Safe extraction to disk (opt-in helper; the GUI/CLI can offer this)
# ---------------------------------------------------------------------------
def extract_workspace(path: str, dest_dir: str, *, max_entries: int = MAX_ENTRIES,
                      max_uncompressed: int = MAX_UNCOMPRESSED_BYTES) -> List[str]:
    """Extract every safe member under *dest_dir*. Returns the written paths.

    Thin wrapper over the shared :func:`btf_viewer_pkg.zip_container.safe_extract_all`.
    """
    return safe_extract_all(
        path, dest_dir, container_desc=_CONTAINER_DESC,
        max_entries=max_entries, max_uncompressed=max_uncompressed)
