"""Settings ▸ System ▸ Logs and Diagnostics: the diagnostics bundle (CFA4-SETTINGS-PAGES-001 §8, P7).

A ``.zip`` the user attaches to a bug report by hand; CFA4 never sends it anywhere. It holds the
last seven days of the engine's and the editor's logs (``engine-*.log``, ``crash-*.log``), the
reports the Settings pages already show (``hardware.inventory``, ``media.backends``), the versions
list, and the preferences. It holds no media, no project file and no environment variables. The
user's home folder is written ``~`` in every text of it.

No Qt import: the module is plain Python so a test (and the ``diagnostics.bundle`` control method)
can use it without a window. Bounds: logs of the last [`LOG_DAYS`] days only, at most
[`MAX_BYTES`] of them (the oldest are left out, and ``README.txt`` says so), each log read in
one piece but never more than [`MAX_LOG_BYTES`].
"""

from __future__ import annotations

import json
import time
import zipfile
from collections.abc import Callable
from pathlib import Path
from typing import Any

LOG_DAYS = 7
MAX_BYTES = 50 * 1024 * 1024
MAX_LOG_BYTES = 16 * 1024 * 1024
LOG_PATTERNS = ("engine-*.log", "crash-*.log")
REPORTS = ("hardware.inventory.json", "media.backends.json", "versions.json", "preferences.json")


def redact(text: str, home: str | None) -> str:
    """``text`` with the home folder written ``~``."""
    if home and len(home) > 1:
        return text.replace(home.rstrip("/"), "~")
    return text


def recent_logs(log_dir: Path | None, now: float, days: int = LOG_DAYS) -> list[Path]:
    """The engine and crash logs in ``log_dir`` changed in the last ``days`` days, newest first."""
    if log_dir is None or not log_dir.is_dir():
        return []
    found: dict[Path, float] = {}
    for pattern in LOG_PATTERNS:
        for path in log_dir.glob(pattern):
            try:
                if path.is_file() and now - path.stat().st_mtime <= days * 86_400:
                    found[path] = path.stat().st_mtime
            except OSError:
                continue
    return sorted(found, key=lambda p: found[p], reverse=True)


def build(dest: Path, data_dir: Path | None, reports: dict[str, Any], home: str | None, now: float | None = None,
          max_bytes: int = MAX_BYTES) -> dict[str, Any]:
    """Writes the bundle to ``dest`` and returns ``{"path", "files": [names], "leftOut": [names]}``.

    ``reports`` maps a file name of [`REPORTS`] (without ``.json`` it is added) to the JSON value of
    the report; a missing report is left out and named in ``README.txt``."""
    now = time.time() if now is None else now
    log_dir = data_dir / "Logs" if data_dir is not None else None
    logs = recent_logs(log_dir, now)
    kept: list[tuple[str, str]] = []
    left_out: list[str] = []
    budget = max_bytes
    for path in logs:  # newest first: when the budget runs out the oldest go
        try:
            raw = path.read_bytes()[-MAX_LOG_BYTES:]
        except OSError:
            left_out.append(path.name)
            continue
        text = redact(raw.decode("utf-8", errors="replace"), home)
        size = len(text.encode("utf-8"))
        if size > budget:
            left_out.append(path.name)
            continue
        budget -= size
        kept.append((f"logs/{path.name}", text))
    names: list[str] = []
    with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in kept:
            z.writestr(name, text)
            names.append(name)
        missing: list[str] = []
        for name in REPORTS:
            key = name.removesuffix(".json")
            if key not in reports and name not in reports:
                missing.append(name)
                continue
            value = reports[key] if key in reports else reports[name]
            z.writestr(name, redact(json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False, default=str), home))
            names.append(name)
        z.writestr("README.txt", _readme(names, left_out, missing))
        names.append("README.txt")
    return {"path": str(dest), "files": names, "leftOut": left_out}


def _readme(names: list[str], left_out: list[str], missing: list[str]) -> str:
    lines = [
        "CFA4 diagnostics bundle",
        "",
        "Made by Settings > System > Logs and Diagnostics. CFA4 does not send it anywhere: attach it to a",
        "bug report yourself if you want to. It holds no media, no project and no environment variables;",
        "your home folder is written ~.",
        "",
        "Files:",
        *[f"  {n}" for n in names],
    ]
    if left_out:
        lines += ["", f"Left out because the {MAX_BYTES // (1024 * 1024)} MiB limit was reached or the file could not be read:",
                  *[f"  {n}" for n in left_out]]
    if missing:
        lines += ["", "Not available when the bundle was made:", *[f"  {n}" for n in missing]]
    return "\n".join(lines) + "\n"


def collect(engine: Any, done: Callable[[dict[str, Any]], None], editor_version: str, qt_versions: dict[str, str]) -> None:
    """Asks the engine for the reports and calls ``done(reports)`` once, even when some are missing.

    ``reports`` has the keys ``hardware.inventory``, ``media.backends``, ``versions`` and
    ``preferences``. ``qt_versions`` (Qt, PySide6, Python) and ``editor_version`` go into ``versions``."""
    reports: dict[str, Any] = {}
    pending = {"hardware.inventory", "media.backends", "app.versions", "prefs.get"}

    def settle(key: str, value: Any) -> None:
        if value is not None:
            reports[key] = value
        pending.discard(key)
        if not pending:
            versions: dict[str, Any] = {"editor": editor_version, **qt_versions}
            engine_versions = reports.pop("app.versions", None)
            if isinstance(engine_versions, dict):
                versions["engine"] = engine_versions.get("engine")
            reports["versions"] = versions
            prefs = reports.pop("prefs.get", None)
            if isinstance(prefs, dict):
                reports["preferences"] = prefs.get("values", prefs)
            done(reports)

    def ask(kind: str, method: str, params: dict[str, Any]) -> None:
        send = engine.call if kind == "call" else engine.execute
        send(method, params, on_reply=lambda r, _b=None, m=method: settle(m, r), on_error=lambda _m, m=method: settle(m, None))

    for kind, method in (("call", "hardware.inventory"), ("execute", "media.backends"), ("call", "app.versions"), ("execute", "prefs.get")):
        ask(kind, method, {})
