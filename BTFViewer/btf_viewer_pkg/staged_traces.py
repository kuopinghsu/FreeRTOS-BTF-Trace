"""The traces of opened packages (``.btfw``), copied to temporary folders.

Each folder notes the settings file it belongs to, the package, and the running
programs that use it. So a folder goes when nobody needs it any more, and never
one of another program, of a test, or of an earlier version.
"""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
import time
from typing import Dict, Iterable, List, Optional, Set

from .parser import _split_zip_member_path

_STAGE_PREFIX = "btfw_"
_STAGE_OWNER = ".btfviewer.json"
_STAGE_USE_PREFIX = ".use-"
# A program that crashed never says that it is done with a folder.
_STAGE_USE_LASTS_S = 7 * 24 * 3600
_STAGE_USE_NAME = f"{_STAGE_USE_PREFIX}{os.getpid()}-{os.urandom(8).hex()}"
_stages_in_use: Set[str] = set()


def new_stage(settings_path: str, package: str) -> str:
    """A new private folder for the trace of *package*."""
    folder = tempfile.mkdtemp(prefix=_STAGE_PREFIX)
    with open(os.path.join(folder, _STAGE_OWNER), "w", encoding="utf-8") as fh:
        json.dump({"settings": os.path.abspath(settings_path),
                   "package": os.path.abspath(package)}, fh)
    use_stage(os.path.join(folder, "trace"))
    return folder


def _stage_of(path: str) -> str:
    """The folder of a staged trace, or ``""``."""
    if not path:
        return ""
    folder = os.path.dirname(os.path.abspath(_split_zip_member_path(path)[0] or path))
    parent, name = os.path.split(folder)
    if not name.startswith(_STAGE_PREFIX) or os.path.islink(folder):
        return ""
    return folder if os.path.realpath(parent) == os.path.realpath(tempfile.gettempdir()) else ""


def _stage_owner(folder: str) -> Dict[str, str]:
    try:
        with open(os.path.join(folder, _STAGE_OWNER), encoding="utf-8") as fh:
            owner = json.load(fh)
    except (OSError, ValueError):
        return {}
    return owner if isinstance(owner, dict) else {}


def stage_package(path: str) -> Optional[str]:
    """The package that the staged trace *path* came from, if it is still there."""
    folder = _stage_of(path)
    package = str(_stage_owner(folder).get("package") or "") if folder else ""
    return package if package and os.path.isfile(package) else None


def use_stage(path: str) -> None:
    """This program shows the trace *path*: its folder has to stay."""
    folder = _stage_of(path)
    if not folder or not os.path.isfile(os.path.join(folder, _STAGE_OWNER)):
        return
    try:
        with open(os.path.join(folder, _STAGE_USE_NAME), "w", encoding="utf-8"):
            pass
    except OSError:
        return
    _stages_in_use.add(folder)


def _process_lives(pid: int) -> bool:
    if sys.platform == "win32":
        import ctypes  # os.kill() would end the process here
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.restype = ctypes.c_void_p
        handle = ctypes.c_void_p(kernel.OpenProcess(0x1000, False, ctypes.c_ulong(pid)))
        if not handle:
            return ctypes.get_last_error() == 5  # access denied
        code = ctypes.c_ulong()
        known = kernel.GetExitCodeProcess(handle, ctypes.byref(code))
        kernel.CloseHandle(handle)
        return not known or code.value == 259  # still active
    try:
        os.kill(pid, 0)
    except (ProcessLookupError, OverflowError):
        return False
    except OSError:
        pass
    return True


def _use_mark_counts(entry: "os.DirEntry") -> bool:
    """Whether the mark is of a running program, or too new to be sure."""
    if time.time() - entry.stat().st_mtime < _STAGE_USE_LASTS_S:
        return True
    pid = entry.name[len(_STAGE_USE_PREFIX):].split("-")[0]
    return pid.isdigit() and int(pid) > 0 and _process_lives(int(pid))


def _drop_stage(folder: str, settings_path: str) -> bool:
    """Delete *folder* if it belongs to *settings_path* and nobody uses it."""
    if _stage_owner(folder).get("settings") != os.path.abspath(settings_path):
        return False
    try:
        with os.scandir(folder) as entries:
            if any(e.name.startswith(_STAGE_USE_PREFIX) and _use_mark_counts(e)
                   for e in entries):
                return False
    except OSError:
        return False
    shutil.rmtree(folder, ignore_errors=True)
    return True


def leave_stage(path: str, settings_path: str) -> None:
    """This program is done with the trace *path*."""
    folder = _stage_of(path)
    if folder not in _stages_in_use:
        return
    _stages_in_use.discard(folder)
    try:
        os.unlink(os.path.join(folder, _STAGE_USE_NAME))
    except OSError:
        pass
    _drop_stage(folder, settings_path)


def leave_all_stages(settings_path: str, keep: Iterable[str]) -> None:
    """The program ends. The traces *keep* are opened again at the next start."""
    kept = {_stage_of(p) for p in keep}
    for folder in list(_stages_in_use):
        if folder in kept:
            _stages_in_use.discard(folder)
            try:
                os.unlink(os.path.join(folder, _STAGE_USE_NAME))
            except OSError:
                pass
        else:
            leave_stage(os.path.join(folder, "trace"), settings_path)


def clean_stages(settings_path: str, keep: Iterable[str]) -> List[str]:
    """At the start: delete the folders that an earlier run left behind, except
    those of the traces *keep*. Returns the deleted folders."""
    kept = {_stage_of(p) for p in keep}
    try:
        with os.scandir(tempfile.gettempdir()) as entries:
            folders = [e.path for e in entries
                       if e.name.startswith(_STAGE_PREFIX) and e.is_dir(follow_symlinks=False)]
    except OSError:
        return []
    return [f for f in map(os.path.abspath, folders)
            if f not in kept and _drop_stage(f, settings_path)]
