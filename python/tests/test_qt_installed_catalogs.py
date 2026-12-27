"""An installed Qt GUI translates as a checkout does (parity row 1.10).

A package has no checkout, so packaging/linux/package.sh copies the top-level ``i18n/`` catalogs
into ``cfa4_qt/i18n``; ``cfa4_qt.i18n`` reads them from there when the checkout's are not beside
it. No Qt import: this runs in the plain Python CI job.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def test_installed_gui_reads_the_catalogs_from_its_package(tmp_path: Path):
    installed = tmp_path / "usr/lib/cfa4/python"
    shutil.copytree(ROOT / "python/cfa4_qt", installed / "cfa4_qt", ignore=shutil.ignore_patterns("__pycache__"))
    catalogs = installed / "cfa4_qt/i18n"
    catalogs.mkdir()
    shutil.copy(ROOT / "i18n/de.tsv", catalogs)
    shutil.copy(ROOT / "i18n/hu.tsv", catalogs)
    probe = (
        "from cfa4_qt.i18n import CATALOG_DIR, Translator; print(CATALOG_DIR); "
        "print(Translator('de').tr('About CFA4')); print(Translator('hu').tr('All files'))"
    )
    out = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, {str(installed)!r}); {probe}"],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        timeout=60,
        check=True,
    ).stdout.splitlines()
    assert out == [str(catalogs), "Über CFA4", "Minden fájl"], out


def test_a_checkout_reads_the_top_level_catalogs_in_place():
    from cfa4_qt.i18n import CATALOG_DIR

    assert CATALOG_DIR == ROOT / "i18n"


def test_an_installed_gui_has_every_language_code_with_its_attribution(tmp_path: Path):
    """Q6.3 (CFA4-QT6-FINISH-001 1.5): the package copies every catalog and sidecar, each code translates."""
    installed = tmp_path / "usr/lib/cfa4/python"
    shutil.copytree(ROOT / "python/cfa4_qt", installed / "cfa4_qt", ignore=shutil.ignore_patterns("__pycache__"))
    catalogs = installed / "cfa4_qt/i18n"
    catalogs.mkdir()
    for pattern in ("*.tsv", "*.tsv.attribution"):  # the two globs of packaging/linux/package.sh
        for source in sorted((ROOT / "i18n").glob(pattern)):
            shutil.copy(source, catalogs)
    probe = (
        "import json; from cfa4_qt.i18n import CATALOG_DIR, LANGUAGES, Translator; "
        "bad = [c for c in LANGUAGES if c != 'en' and not ((CATALOG_DIR / (c + '.tsv')).is_file() "
        "and (CATALOG_DIR / (c + '.tsv.attribution')).is_file())]; "
        "same = [c for c in LANGUAGES if c not in ('en', 'en-gb', 'en-au') "
        "and Translator(c).tr('All files') == 'All files']; "
        "print(json.dumps([len(LANGUAGES), bad, same]))"
    )
    out = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, {str(installed)!r}); {probe}"],
        cwd=tmp_path,
        capture_output=True,
        text=True,
        timeout=120,
        check=True,
    ).stdout.strip()
    assert out == "[35, [], []]", out


def test_every_package_format_takes_the_catalogs_from_the_one_staged_tree():
    script = (ROOT / "packaging/linux/package.sh").read_text(encoding="utf-8")
    assert 'cp "$ROOT"/i18n/*.tsv "$ROOT"/i18n/*.tsv.attribution "$QT_PY/cfa4_qt/i18n/"' in script
    assert 'cp -R "$STAGE" "$APPDIR"' in script  # the AppImage is the staged tree
    flatpak = (ROOT / "packaging/linux/flatpak-bundle.sh").read_text(encoding="utf-8")
    assert "$TARBALL" in flatpak  # the Flatpak is built from package.sh's tarball
