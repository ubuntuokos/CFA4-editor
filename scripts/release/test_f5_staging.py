"""F5 isolated runtime helpers: lightweight tests with no actual media binary."""
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import f5_staged_runtime as f5
from verify_cfa4_packages import AuditError


class F5StagingTests(unittest.TestCase):
    def test_isolated_environment_does_not_use_real_home(self):
        with tempfile.TemporaryDirectory() as tmp:
            env = f5.isolated_env(Path(tmp))
            self.assertTrue(env["HOME"].startswith(tmp))
            self.assertTrue(Path(env["XDG_DATA_HOME"]).is_dir())

    def test_cli_version_must_match_cfa4_package(self):
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp) / "cfa4-cli"
            app.write_text("#!/bin/sh\necho 'cfa4-cli 0.10.0'\n")
            app.chmod(0o755)
            self.assertTrue(f5.cli_smoke(app, "0.10.0", os.environ)["version_match"])
            with self.assertRaisesRegex(AuditError, "lacks expected version"):
                f5.cli_smoke(app, "0.11.0", os.environ)

    def test_cfa4_must_be_the_qt_launcher_not_the_egui_editor(self):
        """Q4.3 (owner 2026-11-12, 2026-11-14): no package carries or starts egui."""
        with tempfile.TemporaryDirectory() as tmp:
            bindir = Path(tmp)
            (bindir / "cfa4-qt").write_text("#!/usr/bin/python3\nlauncher\n")
            (bindir / "cfa4").write_text("#!/usr/bin/python3\nlauncher\n")
            f5.assert_cfa4_is_the_qt_launcher(bindir, "the tarball")
            (bindir / "cfa4").write_bytes(b"\x7fELF egui editor")
            with self.assertRaisesRegex(AuditError, "not the Qt GUI launcher"):
                f5.assert_cfa4_is_the_qt_launcher(bindir, "the tarball")
            (bindir / "cfa4").unlink()
            with self.assertRaisesRegex(AuditError, "not the Qt GUI launcher"):
                f5.assert_cfa4_is_the_qt_launcher(bindir, "the .deb")

    def test_ldd_missing_dependency_fails_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "cfa4"
            exe.write_bytes(b"fake-ELF")
            with (
                patch.object(f5, "invoke", return_value="libbroken.so => not found\n"),
                self.assertRaisesRegex(AuditError, "missing ELF runtime dependencies"),
            ):
                f5.library_inventory(exe, env=os.environ)

    def fake_cli(self, tmp: Path, results: list[dict], *, write: int | None = None) -> Path:
        """A stand-in `cfa4-cli run` that prints `results` and writes the cut file."""
        cli = tmp / "cfa4-cli"
        out = tmp / "work" / "smart-cut.ts"
        accurate = tmp / "work" / "smart-cut-frame-accurate.ts"
        lines = "\n".join(json.dumps({"line": n + 1, "id": "x", **r}) for n, r in enumerate(results))
        size = 0 if write is None else write
        cli.write_text(
            "#!/bin/sh\n"
            f"head -c {size} /dev/zero > '{out}'\n"
            f"head -c {size} /dev/zero > '{accurate}'\n"
            f"cat <<'EOF'\nnoise before\n{lines}\nEOF\n"
        )
        cli.chmod(0o755)
        return cli

    def good_results(self, size: int) -> list[dict]:
        frames, accurate = f5.SMART_CUT_FRAMES, f5.FRAME_ACCURATE_FRAMES
        return [
            {"ok": True, "result": {"codec": "mpeg2-video", "frames": 100}},
            {"ok": True, "result": {"summary": {"lossless": True, "requiresConfirmation": False,
                                                "copiedFrames": frames, "reencodedFrames": 0}}},
            {"ok": True, "result": {"verified": True, "bytes": size, "report": {"samples": frames},
                                    "audio": {"tracks": [{"trackId": 1}]}}},
            {"ok": True, "result": {"codec": "mpeg2-video", "frames": frames}},
            {"ok": True, "result": {"boundaryReencode": {"ready": True, "problem": None},
                                    "summary": {"lossless": False, "reencodedFrames": 6}}},
            {"ok": True, "result": {"verified": True, "bytes": size,
                                    "report": {"samples": accurate, "copied": 34, "reencoded": 6,
                                               "minPsnr": 46.0}}},
            {"ok": True, "result": {"codec": "mpeg2-video", "frames": accurate}},
        ]

    def test_smart_cut_smoke_accepts_a_verified_gop_copy(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            cli = self.fake_cli(tmp, self.good_results(188), write=188)
            result = f5.smart_cut_smoke(cli, tmp / "src.ts", tmp / "work", os.environ)
            self.assertEqual(result["copied_frames"], f5.SMART_CUT_FRAMES)
            self.assertEqual(result["audio_tracks"], 1)
            script = (tmp / "work" / "smart-cut.jsonl").read_text().splitlines()
            ids = [json.loads(line)["id"] for line in script]
            self.assertEqual(ids, ["export.analyze", "export.plan", "export.start", "export.analyze",
                                   "export.plan", "export.start", "export.analyze"])
            self.assertEqual(json.loads(script[1])["params"]["mode"], "gop-boundary")
            fa = json.loads(script[5])["params"]
            self.assertEqual((fa["mode"], fa["confirm"]), ("frame-accurate", True))
            self.assertEqual(result["frame_accurate"]["reencoded"], 6)

    def test_smart_cut_smoke_fails_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            cases = {
                "failed": lambda r: r[2].update(ok=False),
                "unexpected plan": lambda r: r[1]["result"]["summary"].update(reencodedFrames=2),
                "not verified": lambda r: r[2]["result"].update(verified=False),
                "reads back wrong": lambda r: r[3]["result"].update(frames=1),
                "not MPEG-2": lambda r: r[0]["result"].update(codec="h264"),
                "unexpected frame-accurate plan": lambda r: r[4]["result"].update(boundaryReencode={"ready": False}),
                "frame-accurate cut was not verified": lambda r: r[5]["result"]["report"].update(minPsnr=20.0),
                "frame-accurate output reads back wrong": lambda r: r[6]["result"].update(frames=39),
            }
            for message, spoil in cases.items():
                results = self.good_results(188)
                spoil(results)
                cli = self.fake_cli(tmp, results, write=188)
                with self.assertRaisesRegex(AuditError, message):
                    f5.smart_cut_smoke(cli, tmp / "src.ts", tmp / "work", os.environ)
            # the file on disk must be the one the CLI reported
            cli = self.fake_cli(tmp, self.good_results(188), write=10)
            with self.assertRaisesRegex(AuditError, "differs"):
                f5.smart_cut_smoke(cli, tmp / "src.ts", tmp / "work", os.environ)

    def mkv_results(self, size: int) -> list[dict]:
        frames = f5.SMART_CUT_FRAMES
        good = self.good_results(size)[:3]
        good[2]["result"]["report"] = {"frames": frames}
        return good + [{"ok": True, "result": {"codec": "mpeg2-video", "frames": frames}}]

    def test_smart_cut_mkv_smoke_checks_the_matroska_copy(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            out = tmp / "work" / "smart-cut.mkv"
            cases = {
                None: lambda r: None,
                "not verified": lambda r: r[2]["result"].update(verified=False),
                "unexpected plan": lambda r: r[1]["result"]["summary"].update(lossless=False),
                "reads back wrong": lambda r: r[3]["result"].update(frames=3),
            }
            for message, spoil in cases.items():
                results = self.mkv_results(188)
                spoil(results)
                lines = "\n".join(json.dumps({"line": n + 1, "id": "x", **r}) for n, r in enumerate(results))
                cli = tmp / "cfa4-cli"
                out.parent.mkdir(parents=True, exist_ok=True)
                cli.write_text(f"#!/bin/sh\nhead -c 188 /dev/zero > '{out}'\ncat <<'EOF'\n{lines}\nEOF\n")
                cli.chmod(0o755)
                if message is None:
                    result = f5.smart_cut_mkv_smoke(cli, tmp / "src.mkv", tmp / "work", os.environ)
                    self.assertEqual((result["verified"], result["audio_tracks"]), (True, 1))
                    script = (tmp / "work" / "smart-cut-mkv.jsonl").read_text().splitlines()
                    self.assertEqual(json.loads(script[2])["params"]["output"], str(out))
                else:
                    with self.assertRaisesRegex(AuditError, message):
                        f5.smart_cut_mkv_smoke(cli, tmp / "src.mkv", tmp / "work", os.environ)

    def test_smart_cut_mkv_frame_accurate_smoke_checks_the_cut(self):
        frames = f5.FRAME_ACCURATE_FRAMES
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            out = tmp / "work" / "smart-cut-frame-accurate.mkv"
            cases = {
                None: lambda r: None,
                "audio was not copied": lambda r: r[1]["result"]["audio"].update(tracks=[]),
                "not verified": lambda r: r[1]["result"].update(verified=False),
                "unexpected frame-accurate plan": lambda r: r[0]["result"]["boundaryReencode"].update(ready=False),
                "reads back wrong": lambda r: r[2]["result"].update(frames=3),
            }
            for message, spoil in cases.items():
                results = [
                    {"ok": True, "result": {"boundaryReencode": {"ready": True},
                                            "summary": {"lossless": False, "reencodedFrames": 9}}},
                    {"ok": True, "result": {"verified": True, "bytes": 188, "audio": {"tracks": [{}]},
                                            "report": {"video": {"samples": frames, "copied": 30, "reencoded": 10,
                                                                "minPsnr": 40.0}}}},
                    {"ok": True, "result": {"codec": "h264", "frames": frames}},
                ]
                spoil(results)
                lines = "\n".join(json.dumps({"line": n + 1, "id": "x", **r}) for n, r in enumerate(results))
                cli = tmp / "cfa4-cli"
                out.parent.mkdir(parents=True, exist_ok=True)
                cli.write_text(f"#!/bin/sh\nhead -c 188 /dev/zero > '{out}'\ncat <<'EOF'\n{lines}\nEOF\n")
                cli.chmod(0o755)
                if message is None:
                    result = f5.smart_cut_mkv_frame_accurate_smoke(cli, tmp / "src.mkv", tmp / "work", os.environ)
                    self.assertEqual((result["copied"], result["reencoded"], result["audio_tracks"]), (30, 10, 1))
                else:
                    with self.assertRaisesRegex(AuditError, message):
                        f5.smart_cut_mkv_frame_accurate_smoke(cli, tmp / "src.mkv", tmp / "work", os.environ)

    def test_h264_matroska_fixture_is_encoded_by_the_packaged_cli(self):
        """The base FFmpeg has no H.264 encoder: CFA4 encodes the picture, FFmpeg only remuxes."""
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            calls = []

            def fake_invoke(args, **_kwargs):
                calls.append(args)
                if args[0] == "ffmpeg":
                    Path(args[-1]).write_bytes(b"mkv")
                    return ""
                return "\n".join(json.dumps({"line": n, "ok": True}) for n in (1, 2, 3))

            with patch.object(f5, "invoke", fake_invoke):
                made = f5.make_smart_cut_mkv_h264_fixture(tmp / "cfa4-cli", "ffmpeg", tmp / "src.ts",
                                                          tmp / "work", {})
            self.assertEqual(made, tmp / "work" / f5.MKV_H264_FIXTURE_NAME)
            self.assertEqual(calls[1][calls[1].index("-c:v") + 1], "copy")
            with patch.object(f5, "invoke", return_value='{"line": 1, "ok": false}'), \
                    self.assertRaisesRegex(AuditError, "no Smart Cut H.264 fixture"):
                f5.make_smart_cut_mkv_h264_fixture(tmp / "cfa4-cli", "ffmpeg", tmp / "src.ts",
                                                   tmp / "work", {})

    def test_mkv_companion_is_found_next_to_the_fixture(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            self.assertIsNone(f5.mkv_companion(tmp / "smart-cut-source.ts"))
            (tmp / f5.MKV_FIXTURE_NAME).write_bytes(b"x")
            self.assertEqual(f5.mkv_companion(tmp / "smart-cut-source.ts"), tmp / f5.MKV_FIXTURE_NAME)

    def test_a_package_with_gopchop_files_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "usr/bin").mkdir(parents=True)
            (root / "usr/bin/cfa4-cli").write_text("")
            f5.assert_no_gopchop(root, "the tarball")
            (root / "usr/lib/GOPchop").mkdir(parents=True)
            with self.assertRaisesRegex(AuditError, "ships GOPchop"):
                f5.assert_no_gopchop(root, "the tarball")

    def fake_qc_cli(self, tmp: Path, cases: dict) -> Path:
        """A stand-in `cfa4-cli qc`: writes the report `cases` names for the run (sound,
        mismatch, truncated) to --out and exits with its code (default: the verdict's)."""
        spec = tmp / "qc-cases.json"
        spec.write_text(json.dumps(cases))
        cli = tmp / "cfa4-cli"
        cli.write_text(
            f"#!{sys.executable}\n"
            "import json, sys\n"
            f"cases = json.load(open({str(spec)!r}))\n"
            "args = sys.argv[1:]\n"
            "out = args[args.index('--out') + 1]\n"
            "kind = 'off' if '--data-dir' in args else 'mismatch' if '--expect' in args else 'truncated' if 'truncated' in args[1] else 'sound'\n"
            "case = cases[kind]\n"
            "if case.get('report') is not None:\n"
            "    open(out, 'w').write(json.dumps(case['report']))\n"
            "exits = {'PASS': 0, 'WARN': 3, 'FAIL': 4, 'INCOMPLETE': 5}\n"
            "sys.exit(case.get('exit', exits.get(((case.get('report') or {}).get('summary') or {}).get('verdict'), 1)))\n"
        )
        cli.chmod(0o755)
        return cli

    @staticmethod
    def qc_report(verdict: str, ffmpeg: str | None = None, **checks: str) -> dict:
        statuses = {"probe.open": "PASS", "integrity.decode": "PASS",
                    "integrity.frameCount": "NOT_RUN"}
        statuses.update({k.replace("_", "."): v for k, v in checks.items()})
        return {
            "tools": {"ffmpeg": ffmpeg},
            "schema": "cfa4-qc-report/1",
            "profile": {"id": "delivery-web", "version": 1, "sha256": "ab" * 32},
            "checks": [{"id": k, "status": v} for k, v in statuses.items()],
            "summary": {"verdict": verdict},
        }

    def good_qc_cases(self) -> dict:
        return {
            "sound": {"report": self.qc_report(
                "INCOMPLETE", ffmpeg=f"{f5.pinned_ffmpeg_version()}",
                crosscheck_streams="PASS", crosscheck_duration="PASS", crosscheck_frameCount="WARN",
                crosscheck_loudness="PASS")},
            "off": {"report": self.qc_report(
                "INCOMPLETE", crosscheck_streams="NOT_RUN", crosscheck_duration="NOT_RUN",
                crosscheck_frameCount="NOT_RUN", crosscheck_loudness="NOT_RUN")},
            "mismatch": {"report": self.qc_report("FAIL", integrity_frameCount="FAIL")},
            "truncated": {"report": self.qc_report("FAIL", integrity_decode="FAIL")},
        }

    def test_qc_smoke_accepts_the_packaged_qc(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            source = tmp / "qc-source.mp4"
            source.write_bytes(b"x" * 1000)
            cli = self.fake_qc_cli(tmp, self.good_qc_cases())
            result = f5.qc_smoke(cli, source, tmp / "work", os.environ)
            self.assertEqual(result["verdicts"], {"sound": "INCOMPLETE", "frame_count_mismatch": "FAIL",
                                                  "truncated": "FAIL"})
            self.assertEqual(result["crosscheck"]["ffmpeg_off"], "NOT_RUN")
            self.assertEqual(result["crosscheck"]["with_ffmpeg"]["crosscheck.frameCount"], "WARN")
            prefs = json.loads((tmp / "work" / "ffmpeg-off" / "preferences.json").read_text())
            self.assertEqual(prefs, {"mediaBackends": {"ffmpeg": False}})
            plan = json.loads((tmp / "work" / "plan.json").read_text())
            self.assertEqual(plan, {"frames": f5.QC_FRAMES + 1})
            self.assertEqual((tmp / "work" / "truncated.mp4").stat().st_size, 600)

    def test_qc_smoke_fails_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            source = tmp / "qc-source.mp4"
            source.write_bytes(b"x" * 1000)
            cases = {
                "exited 1": lambda c: c["sound"].update(exit=1),
                "no readable report": lambda c: c["sound"].update(report=None, exit=4),
                "is not cfa4-qc-report/1": lambda c: c["sound"]["report"].update(schema="other/1"),
                "names no profile `delivery-web`": lambda c: c["sound"]["report"]["profile"].update(sha256="x"),
                "but exit code": lambda c: c["sound"].update(exit=0),
                "did not read the fixture": lambda c: c["sound"]["report"]["checks"][1].update(status="FAIL"),
                "without a human review PASSed": lambda c: c["sound"]["report"]["summary"].update(verdict="PASS"),
                "names no packaged FFmpeg": lambda c: c["sound"]["report"]["tools"].update(ffmpeg=None),
                "crosscheck.streams run and agree: NOT_RUN": lambda c: c["sound"]["report"]["checks"][3].update(status="NOT_RUN"),
                "did not make crosscheck.streams run and agree": lambda c: c["sound"]["report"]["checks"][3].update(status="FAIL"),
                "did not make crosscheck.duration run and agree": lambda c: c["sound"]["report"]["checks"][4].update(status="FAIL"),
                "with FFmpeg off these rows still ran": lambda c: c["off"]["report"]["checks"][4].update(status="PASS"),
                "off the report still names": lambda c: c["off"]["report"]["tools"].update(ffmpeg=f5.pinned_ffmpeg_version()),
                "second opinion and a human review": lambda c: c["off"]["report"]["summary"].update(verdict="PASS"),
                "misses the render plan": lambda c: c["mismatch"]["report"]["checks"][2].update(status="NOT_RUN"),
                "truncated file did not FAIL": lambda c: c["truncated"]["report"].update(
                    self.qc_report("INCOMPLETE", integrity_decode="NOT_RUN")),
            }
            for message, spoil in cases.items():
                qc_cases = self.good_qc_cases()
                spoil(qc_cases)
                cli = self.fake_qc_cli(tmp, qc_cases)
                with self.assertRaisesRegex(AuditError, message):
                    f5.qc_smoke(cli, source, tmp / f"work-{len(message)}", os.environ)

    @staticmethod
    def fake_profiles_cli(tmp: Path, spec: dict) -> Path:
        """A stand-in `cfa4-cli`: `qc profiles list` and `qc <media> --profile <id> --out <file>`."""
        path = tmp / "spec-profiles.json"
        path.write_text(json.dumps(spec), encoding="utf-8")
        cli = tmp / "cfa4-cli-profiles"
        cli.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, sys\n"
            f"spec = json.load(open({str(path)!r}))\n"
            "args = sys.argv[1:]\n"
            "mine = os.path.join(os.environ['XDG_CONFIG_HOME'], 'cfa4', 'qc-profiles', 'f5-own-archive.toml')\n"
            "if args[:3] == ['qc', 'profiles', 'list']:\n"
            "    rows = list(spec['rows'])\n"
            "    if os.path.exists(mine):\n"
            "        rows.append({'id': 'f5-own-archive', 'source': 'user'})\n"
            "    print(json.dumps({'profiles': rows}))\n"
            "    sys.exit(0)\n"
            "profile = args[args.index('--profile') + 1]\n"
            "kind = 'mpeg2' if args[1].endswith('.mp4') else profile\n"
            "case = spec['reports'][kind]\n"
            "open(args[args.index('--out') + 1], 'w').write(json.dumps(case))\n"
            "exits = {'PASS': 0, 'WARN': 3, 'FAIL': 4, 'INCOMPLETE': 5}\n"
            "sys.exit(exits[case['summary']['verdict']])\n"
        )
        cli.chmod(0o755)
        return cli

    @staticmethod
    def profile_report(profile: str, verdict: str, **checks: str) -> dict:
        statuses = {"probe.container": "PASS", "probe.videoFormat": "PASS", "probe.audioFormat": "PASS"}
        statuses.update({k.replace("_", "."): v for k, v in checks.items()})
        return {
            "schema": "cfa4-qc-report/2",
            "profile": {"id": profile, "version": 1, "sha256": "cd" * 32},
            "checks": [{"id": k, "status": v} for k, v in statuses.items()],
            "summary": {"verdict": verdict},
        }

    def good_profile_spec(self) -> dict:
        return {
            "rows": [{"id": i, "source": "builtin"} for i in f5.ARCHIVE_PROFILES],
            "reports": {
                "archive-prores-mov": self.profile_report("archive-prores-mov", "INCOMPLETE"),
                "mpeg2": self.profile_report("archive-prores-mov", "FAIL", probe_container="FAIL"),
                "f5-own-archive": self.profile_report("f5-own-archive", "INCOMPLETE"),
            },
        }

    def run_profiles_smoke(self, tmp: Path, spec: dict, tag: str = "work") -> dict:
        source = tmp / "qc-source.mp4"
        source.write_bytes(b"x" * 1000)
        cli = self.fake_profiles_cli(tmp, spec)

        def fake_prores(_ffmpeg, work, _env):
            out = work / "archive-prores.mov"
            out.write_bytes(b"mov")
            return out

        with patch.object(f5, "fixture_ffmpeg", return_value="ffmpeg"), \
                patch.object(f5, "make_prores_fixture", fake_prores):
            env = f5.isolated_env(tmp / "root")
            return f5.qc_profiles_smoke(cli, source, tmp / tag, env)

    def test_qc_profiles_smoke_accepts_the_packaged_archive_profiles(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            result = self.run_profiles_smoke(tmp, self.good_profile_spec())
            self.assertEqual(result["builtin"], list(f5.ARCHIVE_PROFILES))
            self.assertEqual(result["archive_prores_mov"]["mpeg2_mp4"], "FAIL")
            self.assertEqual(result["user_profile"]["source"], "user")
            # the user's profile file is gone again, so the next format starts clean
            mine = tmp / "root" / "home" / ".config" / "cfa4" / "qc-profiles" / "f5-own-archive.toml"
            self.assertFalse(mine.exists())

    def test_qc_profiles_smoke_fails_closed(self):
        cases = {
            "lacks built-in profiles": lambda c: c["rows"].pop(1),
            "does not meet archive-prores-mov": lambda c: c["reports"]["archive-prores-mov"]["checks"][1].update(status="WARN"),
            "did not FAIL archive-prores-mov": lambda c: c["reports"]["mpeg2"]["checks"][0].update(status="PASS"),
            "did not run on the ProRes file": lambda c: c["reports"]["f5-own-archive"]["checks"][0].update(status="FAIL"),
            "names no profile `f5-own-archive`": lambda c: c["reports"]["f5-own-archive"]["profile"].update(id="other"),
        }
        for n, (message, spoil) in enumerate(cases.items()):
            with tempfile.TemporaryDirectory() as tmp:
                spec = self.good_profile_spec()
                spoil(spec)
                with self.assertRaisesRegex(AuditError, message):
                    self.run_profiles_smoke(Path(tmp), spec, f"work-{n}")

    def test_qc_smoke_refuses_a_half_written_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = Path(tmp)
            source = tmp / "qc-source.mp4"
            source.write_bytes(b"x" * 1000)
            cli = self.fake_qc_cli(tmp, self.good_qc_cases())
            work = tmp / "work"
            work.mkdir()
            (work / ".sound.cfa4qc.json.123-0.tmp").write_text("{")
            with self.assertRaisesRegex(AuditError, "not written atomically"):
                f5.qc_smoke(cli, source, work, os.environ)

    def test_ff_smoke_accepts_the_packaged_ff_and_fails_closed(self):
        """CFA4-FF-CLI-001 §8 (CS-8): help, dry-run JSON, a named refusal with exit 2, a real transcode."""
        script = """#!/usr/bin/env python3
import json, sys
a = sys.argv[1:]
if a == ["help"]:
    print("  ff [-y|-n] -i <input> [options] <output>" if "NOHELP" not in __import__("os").environ else "x")
elif a[:1] == ["ff"] and "--dry-run" in a:
    print(json.dumps({"schema_version": 1, "calls": [{"command": c} for c in
          ["file.import", "file.newSequence", "file.exportMedia"]]}))
elif a[:1] == ["ff"] and "-filter_complex" in a:
    sys.stderr.write("cfa4-cli: ff: -filter_complex: not supported\\n"); sys.exit(2)
elif a[:1] == ["ff"]:
    open(a[-1], "wb").write(b"mp4")
elif a[:1] == ["import"]:
    print("{}")
"""
        with tempfile.TemporaryDirectory() as tmp:
            cli = Path(tmp) / "cfa4-cli"
            cli.write_text(script)
            cli.chmod(0o755)
            result = f5.ff_smoke(cli, Path(tmp) / "in.mp4", Path(tmp) / "work", dict(os.environ))
            self.assertEqual(result["refusal_exit"], 2)
            self.assertEqual(result["schema_version"], 1)
            with self.assertRaisesRegex(AuditError, "no ff section"):
                f5.ff_smoke(cli, Path(tmp) / "in.mp4", Path(tmp) / "work", {**os.environ, "NOHELP": "1"})

    def test_invalid_command_is_not_success(self):
        with self.assertRaisesRegex(AuditError, "unable to run"):
            f5.invoke(["/nonexistent-cfa4-f5-command"], timeout=1)


if __name__ == "__main__":
    unittest.main()
