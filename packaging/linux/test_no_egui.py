#!/usr/bin/env python3
"""No CFA4 package carries or starts the egui editor (owner decisions 2026-11-12 and 2026-11-14,
docs/plans/CFA4-QT6-FINISH-001.md Q4.3).

Static checks of the packaging sources; the installer and the package audits exercise the
same rule at run time (test_install.py, scripts/release/test_four_formats.py).
"""

import re
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
APP_ID = "io.github.ubuntuokos.cfa4"


class NoEguiInPackagesTests(unittest.TestCase):
    def test_package_build_compiles_only_the_engine(self):
        script = (HERE / "package.sh").read_text()
        builds = re.findall(r"cargo build [^\n]*", script)
        self.assertTrue(builds)
        # the engine, plus the root helper of the Settings root page (ADR-0018) and the sandboxed
        # model downloader (gaps.md G19), the live-studio host (CFA4-LIVE-STUDIO-001 S0p) and the PostgreSQL cluster setup
        # (cfa4-store's cfa4-db-setup, CFA4-DATA-PG-001 PG-V3), none of which has a GUI
        self.assertTrue(any("-p cfa4-cli" in build for build in builds), builds)
        for build in builds:
            self.assertRegex(build, r"-p (cfa4-cli|cfa4-system-helper|cfa4-fetch|cfa4-provider-host-bin|cfa4-studio-host|cfa4-store)(\s|\)|$)", build)
            self.assertNotRegex(build, r"-p cfa4(\s|$)", build)
            self.assertNotIn("cfa4/", build.replace("cfa4-cli/", ""), build)
        self.assertNotIn('"$BIN/cfa4"', script)
        # the familiar `cfa4` command is the Qt GUI's launcher
        self.assertIn('install -Dm755 "$HERE/cfa4-qt" "$STAGE/usr/bin/cfa4"', script)

    def test_menu_entries_start_the_qt_gui(self):
        for name in (f"{APP_ID}.desktop", f"{APP_ID}.credits.desktop", f"{APP_ID}.quickclip.desktop"):
            entry = (HERE / name).read_text()
            self.assertRegex(entry, r"(?m)^Exec=cfa4-qt ", name)
            self.assertRegex(entry, r"(?m)^TryExec=cfa4-qt$", name)

    def test_installer_has_no_egui_branch(self):
        script = (HERE / "install.sh").read_text()
        self.assertNotIn("gui=cfa4\n", script)
        self.assertNotIn("keeps egui", script)
        self.assertIn('Exec=*) printf \'Exec="%s" %%F\\n\' "$exec_path"', script)
        self.assertIn('printf \'%s\' "$prefix/bin/cfa4-qt"', script)


if __name__ == "__main__":
    unittest.main()
