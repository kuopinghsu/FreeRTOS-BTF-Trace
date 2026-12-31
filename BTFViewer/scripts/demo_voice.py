#!/usr/bin/env python3
"""Uniform demo voice packs, laid out to mirror the ``.btfw`` package.

Every language is packed the same way. The script keeps
``<audio file="${XML_DIR}/voice/01_title.mp3"/>``; the runner resolves
``voice/<lang>/<file>`` then flat ``voice/<file>`` then ``voice/<default>/``.

On-disk layout inside a demo folder (= unpacked ``.btfw``)::

    demo/script.xml
    attachments/text/<lang>/01_title.txt
    demo/voice/<lang>/01_title.mp3          <- the app plays only from here
    demo/voice/<lang>/voice.json
    demo/voice-male/<lang>/01_title.mp3     <- `render --gender male` output
    demo/voice-female/<lang>/01_title.mp3   <- `render --gender female` output

``render --gender`` writes into its own ``demo/voice-male/`` or
``demo/voice-female/`` tree rather than the live ``demo/voice/`` tree, so
rendering one gender never overwrites the other and both takes stay on disk.
Nothing reads ``demo/voice-male/``/``demo/voice-female/`` at demo-playback
time — run ``use-voice`` to copy one over ``demo/voice/`` once you've picked
a take, and ``demo_pack.py`` ships only ``demo/voice/``.

Shareable zip (install/export)::

    voice.json
    text/01_title.txt
    voice/01_title.mp3

Legacy flat clips directly under ``attachments/text/`` / ``demo/voice/`` are
treated as the default language (``en``) until ``normalize`` moves them.

Examples::

    python3 scripts/demo_voice.py status demos/demo_8cores
    python3 scripts/demo_voice.py normalize demos/demo_8cores
    python3 scripts/demo_voice.py export demos/demo_8cores --lang en -o en.zip
    python3 scripts/demo_voice.py install demos/demo_8cores zh-tw.zip
    python3 scripts/demo_voice.py render demos/demo_8cores --lang zh-tw
    python3 scripts/demo_voice.py render demos/demo_8cores --lang en --gender male
    python3 scripts/demo_voice.py render demos/demo_8cores --lang en --gender female
    python3 scripts/demo_voice.py use-voice demos/demo_8cores --gender male
    python3 scripts/demo_voice.py sync-xml demos/demo_8cores
"""
from __future__ import annotations

import argparse
import filecmp
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from typing import Any, Dict, List, Optional, Sequence, Tuple

SCHEMA = "btf-demo-voice"
SCHEMA_VERSION = 1
MANIFEST_NAME = "voice.json"

# The demo folder mirrors the .btfw package layout: narration scripts live
# under attachments/text/<lang>/ and rendered clips under demo/voice/<lang>/
# (alternate takes: demo/voice-<gender>/<lang>/).
TEXT_ROOT = "attachments/text"
VOICE_ROOT = "demo/voice"


def gender_root(gender: str) -> str:
    """``demo/voice`` (no gender) or ``demo/voice-<gender>``."""
    g = str(gender or "").strip().lower()
    return f"{VOICE_ROOT}-{g}" if g else VOICE_ROOT


def kind_root(kind: str) -> str:
    """Folder for a pack ``kind`` (``"text"`` → attachments/text, else demo/voice)."""
    return TEXT_ROOT if kind == "text" else VOICE_ROOT
AUDIO_EXTS = {".mp3", ".aac", ".wav", ".m4a", ".aiff", ".aif", ".ogg", ".flac"}
TEXT_EXTS = {".txt"}
LANG_RE = re.compile(r"^[a-z]{2}(?:-[a-z0-9]+)?$", re.I)
LABELS = {
    "en": "English",
    "zh": "简体中文",
    "zh-tw": "中文",
    "ja": "日本語",
    "ko": "한국어",
    "de": "Deutsch",
    "fr": "Français",
    "es": "Español",
}
DEFAULT_SAY_VOICES = {
    "en": "Samantha",
    "zh-tw": "Meijia",
    "zh": "Tingting",
    "ja": "Kyoko",
    "ko": "Yuna",
    "de": "Anna",
    "fr": "Thomas",
    "es": "Monica",
}
# Used only when --gender is passed (default voice above wins when it isn't).
# "Rocko"/"Flo" are Apple's multilingual persona voices — the same name
# exists once per language, disambiguated by a localized "(<language>)"
# suffix (e.g. "Rocko (中文（台灣）)") that _resolve_say_voice() looks up by
# locale instead of hardcoding, since that suffix text itself changes with
# the *rendering* machine's system language.
FEMALE_SAY_VOICES = dict(DEFAULT_SAY_VOICES, fr="Flo")
MALE_SAY_VOICES = {
    "en": "Daniel", "zh-tw": "Rocko", "zh": "Rocko", "ja": "Rocko",
    "ko": "Rocko", "de": "Rocko", "fr": "Thomas", "es": "Rocko",
}
# macOS locale each language id renders as, for disambiguating a persona
# voice name that repeats across languages (see _resolve_say_voice()).
_SAY_LOCALES = {
    "en": "en_US", "zh-tw": "zh_TW", "zh": "zh_CN", "ja": "ja_JP",
    "ko": "ko_KR", "de": "de_DE", "fr": "fr_FR", "es": "es_ES",
}


def normalize_voice_lang(raw: Optional[str]) -> str:
    s = str(raw or "").strip().replace("_", "-").lower()
    if not s:
        return ""
    parts = s.split("-")
    a = parts[0]
    b = parts[1] if len(parts) > 1 else ""
    if a == "zh" and b in ("tw", "hant", "hk", "mo"):
        return "zh-tw"
    if a == "zh" and b in ("cn", "sg", "hans"):
        return "zh"
    return a or ""


def pick_voice_lang(
    preferred: Optional[str],
    available: Sequence[str],
    fallback: str = "en",
) -> str:
    ids = [normalize_voice_lang(x) for x in available]
    ids = [x for x in ids if x]
    want = normalize_voice_lang(preferred)
    if want and want in ids:
        return want
    if want:
        prefix = want.split("-")[0]
        for item in ids:
            if item == prefix or item.startswith(f"{prefix}-"):
                return item
    fb = normalize_voice_lang(fallback) or "en"
    if fb in ids:
        return fb
    if "en" in ids:
        return "en"
    return ids[0] if ids else fb


def voice_label(lang: str, explicit: str = "") -> str:
    n = normalize_voice_lang(lang)
    return (explicit or "").strip() or LABELS.get(n, n or lang)


def voice_path_candidates(
    path: Path,
    lang: str,
    default_lang: str = "en",
) -> List[Path]:
    """``voice/<lang>/<file>``, then flat ``voice/<file>``, then ``voice/<default>/``."""
    n = path.as_posix()
    parts = n.split("/")
    try:
        # The last such folder: one above the demo may be called "voice" too.
        voice_idx = next(i for i in range(len(parts) - 2, -1, -1)
                         if parts[i].lower() == "voice")
    except StopIteration:
        return [path]
    prefix = "/".join(parts[: voice_idx + 1])
    rest = parts[voice_idx + 1 :]
    basename_parts = rest
    if len(rest) >= 2 and LANG_RE.match(rest[0] or ""):
        basename_parts = rest[1:]
    basename = "/".join(basename_parts)
    lang_n = normalize_voice_lang(lang)
    def_n = normalize_voice_lang(default_lang) or "en"
    out: List[str] = []

    def add(item: str) -> None:
        # The two slashes before a server's name (``//server/share``) stay.
        s = re.sub(r"(?<!^)/{2,}", "/", item)
        if s and s not in out:
            out.append(s)

    if lang_n:
        add(f"{prefix}/{lang_n}/{basename}")
    add(f"{prefix}/{basename}")
    if def_n and def_n != lang_n:
        add(f"{prefix}/{def_n}/{basename}")
    add(n)
    return [Path(s) for s in out]


def resolve_demo_dir(path: Path) -> Path:
    p = Path(path).expanduser().resolve()
    if p.is_file() and p.suffix.lower() == ".xml":
        # Package-mirror layout: the script lives at <demo>/demo/script.xml.
        if p.name == "script.xml" and p.parent.name == "demo":
            return p.parent.parent
        return p.parent
    if p.is_dir():
        return p
    raise FileNotFoundError(f"demo folder not found: {path}")


def find_demo_xml(demo_dir: Path) -> Optional[Path]:
    # Package-mirror layout: the script lives at demo/script.xml.
    packaged = demo_dir / "demo" / "script.xml"
    if packaged.is_file():
        return packaged
    xmls = sorted(demo_dir.glob("*.xml"))
    if not xmls:
        return None
    demoish = [p for p in xmls if "demo" in p.name.lower()]
    return (demoish or xmls)[0]


def is_audio_name(name: str) -> bool:
    return Path(name).suffix.lower() in AUDIO_EXTS


def is_text_name(name: str) -> bool:
    return Path(name).suffix.lower() in TEXT_EXTS


def posix_rel(path: Path) -> str:
    return path.as_posix().replace("\\", "/").lstrip("./")


def safe_zip_name(name: str) -> str:
    n = name.replace("\\", "/").lstrip("/")
    if not n or n.endswith("/") or ".." in Path(n).parts:
        raise ValueError(f"unsafe zip member: {name!r}")
    return n


def read_manifest(path: Path) -> Dict[str, Any]:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        return {}
    return data


def write_manifest(
    path: Path,
    lang: str,
    label: str = "",
    extra: Optional[Dict[str, Any]] = None,
) -> None:
    n = normalize_voice_lang(lang)
    body: Dict[str, Any] = {
        "schema": SCHEMA,
        "version": SCHEMA_VERSION,
        "id": n,
        "label": voice_label(n, label),
    }
    if extra:
        for key, value in extra.items():
            if key not in body:
                body[key] = value
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(body, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def manifest_lang(data: Dict[str, Any]) -> str:
    return normalize_voice_lang(
        str(data.get("id") or data.get("lang") or data.get("language") or "")
    )


def load_lang_manifest(demo_dir: Path, lang: str, voice_root: str = VOICE_ROOT) -> Dict[str, Any]:
    n = normalize_voice_lang(lang)
    for cand in (
        demo_dir / voice_root / n / MANIFEST_NAME,
        demo_dir / TEXT_ROOT / n / MANIFEST_NAME,
    ):
        if cand.is_file():
            try:
                return read_manifest(cand)
            except (OSError, json.JSONDecodeError):
                continue
    return {}


def iter_lang_records(
    demo_dir: Path, default_lang: str = "en", voice_root: str = VOICE_ROOT,
) -> List[Dict[str, Any]]:
    """One record per language found under ``attachments/text/`` and <voice_root>/.

    ``voice_root`` defaults to the live ``demo/voice/`` tree; pass
    ``demo/voice-male`` / ``demo/voice-female`` to inspect a
    rendered-but-not-yet-live take instead (see render --gender / use-voice).
    """
    demo_dir = Path(demo_dir)
    found: Dict[str, Dict[str, Any]] = {}

    def ensure(lang: str) -> Dict[str, Any]:
        n = normalize_voice_lang(lang)
        rec = found.setdefault(
            n,
            {"id": n, "label": voice_label(n), "scripts": [], "clips": []},
        )
        return rec

    def add_file(kind: str, lang: str, path: Path) -> None:
        rec = ensure(lang)
        key = "scripts" if kind == "text" else "clips"
        rel = posix_rel(path.relative_to(demo_dir))
        if rel not in rec[key]:
            rec[key].append(rel)

    for kind, root_name, exts in (
        ("text", TEXT_ROOT, TEXT_EXTS), ("voice", voice_root, AUDIO_EXTS),
    ):
        root = demo_dir / root_name
        if not root.is_dir():
            continue
        try:
            entries = list(root.iterdir())
        except OSError:
            continue
        for entry in entries:
            try:
                if entry.is_dir():
                    lang = normalize_voice_lang(entry.name)
                    if not lang:
                        continue
                    for child in entry.iterdir():
                        if not child.is_file():
                            continue
                        if kind == "voice" and child.name == MANIFEST_NAME:
                            data = read_manifest(child)
                            rec = ensure(lang)
                            rec["label"] = voice_label(lang, str(data.get("label") or ""))
                            continue
                        if child.suffix.lower() in exts:
                            add_file(kind, lang, child)
                elif entry.is_file() and entry.suffix.lower() in exts:
                    add_file(kind, default_lang, entry)
            except OSError:
                continue

    for lang, rec in list(found.items()):
        data = load_lang_manifest(demo_dir, lang, voice_root)
        if data:
            rec["label"] = voice_label(lang, str(data.get("label") or rec.get("label") or ""))
        rec["scripts"].sort()
        rec["clips"].sort()
    return [found[k] for k in sorted(found)]


def discover_voice_langs(demo_dir: Path, default_lang: str = "en") -> List[str]:
    return [r["id"] for r in iter_lang_records(demo_dir, default_lang)]


def merge_voice_langs(
    parsed: Optional[Dict[str, Any]],
    discovered: Sequence[Any],
) -> Dict[str, Any]:
    parsed = parsed or {}
    raw_list = parsed.get("list") or []
    base: List[Dict[str, str]] = (
        [{"id": x["id"], "label": x["label"]} for x in raw_list]
        if raw_list
        else [{"id": "en", "label": "English"}]
    )
    for item in discovered or []:
        if isinstance(item, dict):
            n = normalize_voice_lang(item.get("id"))
            label = voice_label(n, str(item.get("label") or ""))
        else:
            n = normalize_voice_lang(item)
            label = voice_label(n)
        if n and not any(x["id"] == n for x in base):
            base.append({"id": n, "label": label})
        elif n:
            for row in base:
                if row["id"] == n and label and row["label"] == n:
                    row["label"] = label
    default_id = parsed.get("defaultId") or "en"
    if not any(x["id"] == default_id for x in base):
        default_id = base[0]["id"]
    return {"defaultId": default_id, "list": base}


def _copy_file(src: Path, dest: Path, overwrite: bool) -> bool:
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists() and not overwrite:
        return False
    shutil.copy2(src, dest)
    return True


def normalize_demo(
    demo_dir: Path,
    default_lang: str = "en",
    *,
    remove_flat: bool = True,
    overwrite: bool = False,
) -> Dict[str, Any]:
    """Move legacy flat narration/clips into ``<root>/<lang>/``
    (``attachments/text/<lang>/`` and ``demo/voice/<lang>/``).

    A flat file that differs from an existing one in ``<lang>/`` stays where it
    is without ``overwrite``; ``kept`` in the result names it."""
    demo_dir = resolve_demo_dir(demo_dir)
    lang = normalize_voice_lang(default_lang) or "en"
    moved = 0
    skipped = 0
    kept: List[str] = []
    for _kind, root_name, exts in (
        ("text", TEXT_ROOT, TEXT_EXTS), ("voice", VOICE_ROOT, AUDIO_EXTS),
    ):
        root = demo_dir / root_name
        if not root.is_dir():
            continue
        dest_dir = root / lang
        dest_dir.mkdir(parents=True, exist_ok=True)
        for entry in list(root.iterdir()):
            if not entry.is_file() or entry.suffix.lower() not in exts:
                continue
            dest = dest_dir / entry.name
            if dest.exists() and not overwrite:
                skipped += 1
                if not filecmp.cmp(entry, dest, shallow=False):
                    kept.append(posix_rel(entry.relative_to(demo_dir)))
                    continue
            else:
                shutil.copy2(entry, dest)
                moved += 1
            if remove_flat:
                entry.unlink()
    write_manifest(
        demo_dir / VOICE_ROOT / lang / MANIFEST_NAME,
        lang,
        extra={"demo": demo_dir.name},
    )
    return {"moved": moved, "skipped": skipped, "lang": lang, "kept": kept}


def _iter_source_files(root: Path) -> List[Tuple[str, Path]]:
    out: List[Tuple[str, Path]] = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in {".git", "__pycache__"}]
        base = Path(dirpath)
        for name in filenames:
            path = base / name
            rel = posix_rel(path.relative_to(root))
            out.append((rel, path))
    return out


def detect_pack_files(
    files: Sequence[Tuple[str, Path]],
    lang_hint: str = "",
) -> Tuple[str, List[Tuple[str, str, Path, str]]]:
    """Return (lang, items) where items are (kind, filename, path, lang).

    ``kind`` is ``text``, ``voice``, or ``manifest``. The files of a pack with
    several languages keep their own; with ``lang_hint`` only that one is
    returned. All files of any other pack get the language of the pack.
    """
    hint = normalize_voice_lang(lang_hint)
    items: List[Tuple[str, str, Path, str]] = []
    langs: List[str] = []
    manifest_lang_id = ""

    def consider(kind: str, filename: str, path: Path, lang: str = "") -> None:
        n = normalize_voice_lang(lang)
        items.append((kind, filename, path, n))
        if n:
            langs.append(n)

    has_live_voice = any("voice" in rel.lower().split("/")[:-1] for rel, _path in files)
    for rel, path in files:
        parts = [p for p in rel.split("/") if p]
        name = parts[-1] if parts else ""
        lower = [p.lower() for p in parts]
        if has_live_voice and ("voice-male" in lower[:-1] or "voice-female" in lower[:-1]):
            continue  # a take that is not live has the same file names
        if name.lower() in {MANIFEST_NAME, "manifest.json"}:
            try:
                data = read_manifest(path)
            except (OSError, json.JSONDecodeError):
                data = {}
            consider("manifest", MANIFEST_NAME, path, manifest_lang(data))
            manifest_lang_id = manifest_lang_id or manifest_lang(data)
            continue
        if is_text_name(name):
            kind = "text"
        elif is_audio_name(name):
            kind = "voice"
        else:
            continue
        folder = next((f for f in (kind, "text", "voice") if f in lower[:-1]), "")
        if folder:
            idx = lower.index(folder)
            before = parts[idx - 1] if idx > 0 else ""
            after = parts[idx + 1] if idx + 1 < len(parts) - 1 else ""
            lang = ""
            filename = name
            if after and LANG_RE.match(after):
                lang = after
                filename = Path(parts[-1]).name
            elif before and LANG_RE.match(before):
                lang = before
            consider(kind, filename, path, lang)
            continue
        if len(parts) >= 2 and LANG_RE.match(parts[0]):
            consider(kind, name, path, parts[0])
            continue
        consider(kind, name, path, "")

    lang = (
        hint
        or manifest_lang_id
        or (langs[0] if len(set(langs)) == 1 else "")
        or (langs[0] if langs else "")
    )
    if not lang:
        lang = hint
    if not lang:
        raise ValueError(
            "could not detect language id; pass --lang (en, zh-tw, ja, …)"
        )
    lang = normalize_voice_lang(lang)
    file_langs = {n for kind, _name, _path, n in items if kind != "manifest" and n}
    if len(file_langs) < 2:
        return lang, [(kind, name, path, lang) for kind, name, path, _n in items]
    items = [(kind, name, path, n or lang) for kind, name, path, n in items]
    if hint:
        items = [item for item in items if item[3] == hint]
        if not any(kind != "manifest" for kind, _name, _path, _n in items):
            raise ValueError(
                f"the pack has no files for {hint}, only for {', '.join(sorted(file_langs))}")
    return lang, items


def install_pack(
    demo_dir: Path,
    source: Path,
    lang: str = "",
    *,
    overwrite: bool = True,
    label: str = "",
) -> Dict[str, Any]:
    demo_dir = resolve_demo_dir(demo_dir)
    source = Path(source).expanduser().resolve()
    tmp: Optional[tempfile.TemporaryDirectory] = None
    try:
        if source.is_file() and zipfile.is_zipfile(source):
            tmp = tempfile.TemporaryDirectory(prefix="btf-voice-")
            root = Path(tmp.name)
            with zipfile.ZipFile(source) as zf:
                for info in zf.infolist():
                    if info.is_dir():
                        continue
                    name = safe_zip_name(info.filename)
                    dest = root / name
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    with zf.open(info) as src, dest.open("wb") as out:
                        shutil.copyfileobj(src, out)
        elif source.is_dir():
            root = source
        else:
            raise FileNotFoundError(f"voice pack not found: {source}")
        files = _iter_source_files(root)
        lang_n, items = detect_pack_files(files, lang)
        copied = {"text": 0, "voice": 0}
        labels: Dict[str, str] = {}
        for kind, filename, path, item_lang in items:
            if kind == "manifest":
                try:
                    labels[item_lang] = str(read_manifest(path).get("label") or "")
                except (OSError, json.JSONDecodeError):
                    pass
                continue
            dest = demo_dir / kind_root(kind) / item_lang / filename
            if _copy_file(path, dest, overwrite):
                copied[kind] += 1
        langs = sorted({n for kind, _name, _path, n in items if kind != "manifest"}) or [lang_n]
        if len(langs) == 1:
            lang_n = langs[0]
            labels[lang_n] = label or labels.get(lang_n, "")
        for n in langs:
            write_manifest(
                demo_dir / VOICE_ROOT / n / MANIFEST_NAME,
                n,
                label=labels.get(n, ""),
                extra={"demo": demo_dir.name},
            )
        return {
            "lang": lang_n, "langs": langs, "copied": copied,
            "label": voice_label(lang_n, label),
        }
    finally:
        if tmp is not None:
            tmp.cleanup()


def export_pack(
    demo_dir: Path,
    lang: str,
    dest: Path,
    *,
    include_empty: bool = False,
) -> Path:
    demo_dir = resolve_demo_dir(demo_dir)
    lang_n = normalize_voice_lang(lang)
    if not lang_n:
        raise ValueError("export requires --lang")
    dest = Path(dest).expanduser()
    if dest.is_dir() or str(dest).endswith(("/", os.sep)):
        dest = dest / f"{demo_dir.name}-{lang_n}.zip"
    dest.parent.mkdir(parents=True, exist_ok=True)
    recs = {r["id"]: r for r in iter_lang_records(demo_dir)}
    rec = recs.get(lang_n)
    if rec is None and not include_empty:
        raise FileNotFoundError(
            f"no {TEXT_ROOT}/ or {VOICE_ROOT}/ files for language {lang_n}")
    data = load_lang_manifest(demo_dir, lang_n)
    label = voice_label(lang_n, str(data.get("label") or (rec or {}).get("label") or ""))
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        manifest = {
            "schema": SCHEMA,
            "version": SCHEMA_VERSION,
            "id": lang_n,
            "label": label,
            "demo": demo_dir.name,
        }
        zf.writestr(MANIFEST_NAME, json.dumps(manifest, ensure_ascii=False, indent=2) + "\n")
        for kind, folder in (("text", demo_dir / TEXT_ROOT / lang_n), ("voice", demo_dir / VOICE_ROOT / lang_n)):
            if not folder.is_dir():
                continue
            for path in sorted(folder.iterdir()):
                if not path.is_file():
                    continue
                if path.name == MANIFEST_NAME:
                    continue
                if kind == "text" and path.suffix.lower() not in TEXT_EXTS:
                    continue
                if kind == "voice" and path.suffix.lower() not in AUDIO_EXTS:
                    continue
                zf.write(path, f"{kind}/{path.name}")
    return dest


def _which(name: str) -> Optional[str]:
    return shutil.which(name)


_say_voices_cache: Optional[List[Tuple[str, str]]] = None


def _list_say_voices() -> List[Tuple[str, str]]:
    """``[(display_name, locale), ...]`` from ``say -v ?``, cached per run."""
    global _say_voices_cache
    if _say_voices_cache is not None:
        return _say_voices_cache
    out: List[Tuple[str, str]] = []
    if sys.platform == "darwin" and _which("say"):
        try:
            proc = subprocess.run(["say", "-v", "?"], capture_output=True, text=True, check=True)
            for line in proc.stdout.splitlines():
                m = re.match(r"^(.*\S)\s{2,}([a-zA-Z]{2}[_-][a-zA-Z0-9]+)\s", line)
                if m:
                    out.append((m.group(1).strip(), m.group(2)))
        except (OSError, subprocess.CalledProcessError):
            pass
    _say_voices_cache = out
    return out


def _resolve_say_voice(name: str, lang_n: str) -> str:
    """Disambiguate a persona voice name (e.g. "Rocko") that macOS repeats
    across languages, each with a localized "(<language>)" display suffix —
    that suffix's text depends on the *rendering* machine's own system
    language, so it can't be hardcoded. Returns ``name`` unchanged when it
    is already unambiguous (a single-locale voice, e.g. "Samantha") or when
    voice discovery isn't available (non-macOS, or "say" missing)."""
    if not name:
        return name
    voices = _list_say_voices()
    base = name.strip().lower()
    matches = [(disp, loc) for disp, loc in voices if disp.split(" (", 1)[0].strip().lower() == base]
    if len(matches) <= 1:
        return name
    target_locale = _SAY_LOCALES.get(lang_n, "")
    for disp, loc in matches:
        if loc == target_locale:
            return disp
    return name


def render_lang(
    demo_dir: Path,
    lang: str,
    *,
    voice: str = "",
    gender: str = "",
    rate: int = 170,
    tts_cmd: str = "",
    overwrite: bool = False,
) -> Dict[str, Any]:
    demo_dir = resolve_demo_dir(demo_dir)
    lang_n = normalize_voice_lang(lang) or "en"
    text_dir = demo_dir / TEXT_ROOT / lang_n
    if not text_dir.is_dir():
        raise FileNotFoundError(f"missing scripts: {text_dir}")
    scripts = sorted(
        p for p in text_dir.iterdir() if p.is_file() and p.suffix.lower() in TEXT_EXTS
    )
    if not scripts:
        raise FileNotFoundError(f"no .txt scripts in {text_dir}")
    gender_n = gender.strip().lower()
    # A gendered render lands in its own demo/voice-male/ or demo/voice-female/
    # tree, never the live demo/voice/ tree the app actually plays from — so
    # rendering one gender never clobbers the other, and both can be kept side
    # by side. "use-voice" below copies one into demo/voice/ to make it live.
    voice_root = gender_root(gender_n)
    voice_dir = demo_dir / voice_root / lang_n
    voice_dir.mkdir(parents=True, exist_ok=True)
    if voice:
        voice_name = voice
    elif gender_n == "male":
        voice_name = MALE_SAY_VOICES.get(lang_n, "")
    elif gender_n == "female":
        voice_name = FEMALE_SAY_VOICES.get(lang_n, "")
    else:
        voice_name = DEFAULT_SAY_VOICES.get(lang_n, "")
    voice_name = _resolve_say_voice(voice_name, lang_n)
    made = 0
    skipped = 0
    for src in scripts:
        dest_mp3 = voice_dir / (src.stem + ".mp3")
        dest_aiff = voice_dir / (src.stem + ".aiff")
        dest_wav = voice_dir / (src.stem + ".wav")
        existing = next((p for p in (dest_mp3, dest_aiff, dest_wav) if p.is_file()), None)
        if existing is not None and not overwrite:
            skipped += 1
            continue
        text = src.read_text(encoding="utf-8").strip()
        if not text:
            skipped += 1
            continue
        _render_one(
            text,
            dest_mp3,
            voice_name=voice_name,
            rate=rate,
            tts_cmd=tts_cmd,
            lang=lang_n,
        )
        made += 1
    write_manifest(voice_dir / MANIFEST_NAME, lang_n, extra={"demo": demo_dir.name})
    return {
        "lang": lang_n, "rendered": made, "skipped": skipped,
        "voice": voice_name, "root": voice_root,
    }


def _render_one(
    text: str,
    dest_mp3: Path,
    *,
    lang: str,
    voice_name: str,
    rate: int,
    tts_cmd: str,
) -> None:
    dest_mp3.parent.mkdir(parents=True, exist_ok=True)
    if tts_cmd:
        subprocess.run(tts_cmd.split() + [text, str(dest_mp3)], check=True)
        return
    if sys.platform == "darwin" and _which("say"):
        aiff = dest_mp3.with_suffix(".aiff")
        cmd = ["say", "-r", str(rate), "-o", str(aiff)]
        if voice_name:
            cmd[1:1] = ["-v", voice_name]
        subprocess.run(cmd + [text], check=True)
        if _which("ffmpeg"):
            subprocess.run(
                [
                    "ffmpeg", "-y", "-i", str(aiff),
                    "-codec:a", "libmp3lame", "-q:a", "4", str(dest_mp3),
                ],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            aiff.unlink(missing_ok=True)
        return
    espeak = _which("espeak-ng") or _which("espeak")
    if espeak:
        wav = dest_mp3.with_suffix(".wav")
        cmd = [espeak, "-s", str(rate), "-w", str(wav), text]
        if lang.startswith("zh"):
            cmd[1:1] = ["-v", "zh"]
        subprocess.run(cmd, check=True)
        if _which("ffmpeg"):
            subprocess.run(
                [
                    "ffmpeg", "-y", "-i", str(wav),
                    "-codec:a", "libmp3lame", "-q:a", "4", str(dest_mp3),
                ],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            wav.unlink(missing_ok=True)
        return
    raise SystemExit("no TTS backend (macOS say, espeak, or --tts-cmd)")


def use_voice(
    demo_dir: Path,
    gender: str,
    lang: str = "",
    *,
    overwrite: bool = True,
) -> Dict[str, Any]:
    """Copy a previously rendered demo/voice-<gender>/ take into demo/voice/ —
    the tree the app actually plays from — without re-running TTS. ``lang``
    empty means every language demo/voice-<gender>/ has."""
    demo_dir = resolve_demo_dir(demo_dir)
    gender_n = gender.strip().lower()
    if gender_n not in ("male", "female"):
        raise ValueError(f"gender must be 'male' or 'female', got {gender!r}")
    src_root = demo_dir / gender_root(gender_n)
    if not src_root.is_dir():
        raise FileNotFoundError(
            f"no {src_root.name}/ — render it first: "
            f"demo_voice.py render {demo_dir} --gender {gender_n} --lang <lang>"
        )
    lang_dirs = (
        [src_root / normalize_voice_lang(lang)] if lang
        else sorted(p for p in src_root.iterdir() if p.is_dir())
    )
    copied = 0
    langs: List[str] = []
    for lang_dir in lang_dirs:
        if not lang_dir.is_dir():
            raise FileNotFoundError(f"no {lang_dir}")
        lang_n = normalize_voice_lang(lang_dir.name) or lang_dir.name
        dest_dir = demo_dir / VOICE_ROOT / lang_n
        for src in lang_dir.iterdir():
            if not src.is_file():
                continue
            if src.suffix.lower() not in AUDIO_EXTS and src.name != MANIFEST_NAME:
                continue
            if _copy_file(src, dest_dir / src.name, overwrite):
                copied += 1
        langs.append(lang_n)
    return {"gender": gender_n, "langs": langs, "copied": copied}


def sync_xml_languages(
    demo_dir: Path,
    default_lang: str = "en",
) -> Path:
    demo_dir = resolve_demo_dir(demo_dir)
    xml_path = find_demo_xml(demo_dir)
    if xml_path is None:
        raise FileNotFoundError(f"no demo XML in {demo_dir}")
    recs = iter_lang_records(demo_dir, default_lang)
    if not recs:
        recs = [{"id": default_lang, "label": voice_label(default_lang)}]
    default_id = normalize_voice_lang(default_lang) or recs[0]["id"]
    ids = [r["id"] for r in recs]
    if default_id not in ids:
        recs.insert(0, {"id": default_id, "label": voice_label(default_id)})
    lines = [f'    <languages default="{default_id}">']
    for rec in recs:
        label = rec.get("label") or voice_label(rec["id"])
        lines.append(f'      <language id="{rec["id"]}" label="{label}"/>')
    lines.append("    </languages>")
    block = "\n".join(lines)
    text = xml_path.read_text(encoding="utf-8")
    pattern = re.compile(
        r"[ \t]*<languages\b[^>]*>.*?</languages>\s*",
        re.S,
    )
    if pattern.search(text):
        text = pattern.sub(block + "\n", text, count=1)
    else:
        meta_end = re.search(r"[ \t]*</meta>", text)
        if not meta_end:
            raise ValueError(f"{xml_path.name} has no <meta> to insert <languages>")
        text = text[: meta_end.start()] + block + "\n" + text[meta_end.start():]
    xml_path.write_text(text, encoding="utf-8")
    return xml_path


def format_status(demo_dir: Path) -> str:
    demo_dir = resolve_demo_dir(demo_dir)
    recs = iter_lang_records(demo_dir)
    xml = find_demo_xml(demo_dir)
    header = f"demo={demo_dir.name}  xml={xml.name if xml else '-'}"
    if not recs:
        return header + f"\n  (no {TEXT_ROOT}/ or {VOICE_ROOT}/ files)"
    rows = [header, f"  {'lang':<8} {'label':<10} {'scripts':>7} {'clips':>7}"]
    for rec in recs:
        rows.append(
            f"  {rec['id']:<8} {rec['label']:<10} {len(rec['scripts']):>7} {len(rec['clips']):>7}"
        )
    genders = []
    for g in ("male", "female"):
        root = demo_dir / gender_root(g)
        if root.is_dir():
            langs = sorted(p.name for p in root.iterdir() if p.is_dir())
            genders.append(f"{g}=[{', '.join(langs) or '-'}]")
    if genders:
        rows.append(f"  rendered takes not yet live: {'  '.join(genders)}")
        rows.append(f"  (make one live: demo_voice.py use-voice {demo_dir} --gender <male|female>)")
    return "\n".join(rows)


def _add_demo_arg(sp: argparse.ArgumentParser) -> None:
    sp.add_argument(
        "demo",
        type=Path,
        help="demo folder or XML (e.g. demos/demo_8cores)",
    )


def main(argv: Optional[Sequence[str]] = None) -> int:
    ap = argparse.ArgumentParser(
        description="Pack, install, and render demo narration languages",
    )
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_status = sub.add_parser("status", help="list languages and file counts")
    _add_demo_arg(p_status)

    p_norm = sub.add_parser(
        "normalize",
        help="move flat text/ and voice/ into <lang> folders",
    )
    _add_demo_arg(p_norm)
    p_norm.add_argument("--lang", default="en", help="language id for flat files (default en)")
    p_norm.add_argument("--keep-flat", action="store_true", help="copy instead of moving flat files")
    p_norm.add_argument("--overwrite", action="store_true")

    p_inst = sub.add_parser(
        "install",
        help="install a zip or folder into text/<lang>/ and voice/<lang>/",
    )
    _add_demo_arg(p_inst)
    p_inst.add_argument("source", type=Path, help="zip or directory (uniform pack or loose files)")
    p_inst.add_argument(
        "--lang", default="",
        help="language id if the pack does not declare one, or the only one to install of several",
    )
    p_inst.add_argument("--label", default="", help="display label (default from voice.json)")
    p_inst.add_argument("--no-overwrite", action="store_true")

    p_exp = sub.add_parser("export", help="write a uniform zip: voice.json + text/ + voice/")
    _add_demo_arg(p_exp)
    p_exp.add_argument("--lang", required=True, help="language id to export")
    p_exp.add_argument("-o", "--output", type=Path, required=True, help="zip path")

    p_ren = sub.add_parser(
        "render",
        help="TTS text/<lang>/*.txt into voice/<lang>/ (or voice-<gender>/<lang>/ with --gender)",
    )
    _add_demo_arg(p_ren)
    p_ren.add_argument("--lang", default="en")
    p_ren.add_argument("--voice", default="", help="TTS voice name (macOS say -v); overrides --gender")
    p_ren.add_argument(
        "--gender", default="", choices=("", "male", "female"),
        help="pick a male/female voice; written to its own voice-<gender>/ tree, "
             "not the live voice/ tree — see 'use-voice' to make one live",
    )
    p_ren.add_argument("--rate", type=int, default=170)
    p_ren.add_argument("--tts-cmd", default="", help="command prefix; text and output path appended")
    p_ren.add_argument("--overwrite", action="store_true")

    p_use = sub.add_parser(
        "use-voice",
        help="copy a rendered voice-<gender>/ take into voice/ (the tree the app plays), no re-render",
    )
    _add_demo_arg(p_use)
    p_use.add_argument("--gender", required=True, choices=("male", "female"))
    p_use.add_argument("--lang", default="", help="one language id; default: every language rendered")
    p_use.add_argument("--no-overwrite", action="store_true")

    p_sync = sub.add_parser("sync-xml", help="rewrite <languages> from discovered folders")
    _add_demo_arg(p_sync)
    p_sync.add_argument("--default", default="en", dest="default_lang")

    args = ap.parse_args(argv)
    demo = args.demo
    if args.cmd == "status":
        print(format_status(demo))
        return 0
    if args.cmd == "normalize":
        stats = normalize_demo(
            demo,
            args.lang,
            remove_flat=not args.keep_flat,
            overwrite=args.overwrite,
        )
        print(
            f"normalize lang={stats['lang']} moved={stats['moved']} skipped={stats['skipped']}"
        )
        for name in stats["kept"]:
            print(f"  kept {name}: {stats['lang']}/ has another version (--overwrite replaces it)")
        return 0
    if args.cmd == "install":
        info = install_pack(
            demo,
            args.source,
            args.lang,
            overwrite=not args.no_overwrite,
            label=args.label,
        )
        print(
            f"install lang={','.join(info['langs'])} "
            f"text={info['copied']['text']} voice={info['copied']['voice']}"
        )
        return 0
    if args.cmd == "export":
        out = export_pack(demo, args.lang, args.output)
        print(f"export {out}")
        return 0
    if args.cmd == "render":
        info = render_lang(
            demo,
            args.lang,
            voice=args.voice,
            gender=args.gender,
            rate=args.rate,
            tts_cmd=args.tts_cmd,
            overwrite=args.overwrite,
        )
        print(
            f"render lang={info['lang']} rendered={info['rendered']} "
            f"skipped={info['skipped']} voice={info['voice'] or '-'} root={info['root']}/"
        )
        return 0
    if args.cmd == "use-voice":
        info = use_voice(demo, args.gender, args.lang, overwrite=not args.no_overwrite)
        print(
            f"use-voice gender={info['gender']} langs={','.join(info['langs'])} "
            f"copied={info['copied']} -> voice/"
        )
        return 0
    if args.cmd == "sync-xml":
        path = sync_xml_languages(demo, args.default_lang)
        print(f"sync-xml {path}")
        return 0
    return 2


if __name__ == "__main__":
    sys.exit(main())
