#!/usr/bin/env python3
"""CFA4 F5: non-invasive staged runtime audit on Ubuntu 26.04 AMD64.

Smart Cut (WP-10, docs/plans/CFA4-SMART-CUT-RENDER-R1.md): every format's packaged CLI cuts an
MPEG-2 transport stream on its GOP boundaries with CFA4's own Rust code, verifies the copy and
reads the result back; no package carries or depends on GOPchop.

Media QC (stage G, docs/plans/MEDIA-QC-2026-10-27.md): every format's packaged CLI checks an MP4
with the built-in `delivery-web` profile (`cfa4-cli qc`). A sound file decodes, a truncated one
and one that misses its render plan FAIL, and no file passes without a human review. The packaged
FFmpeg makes the second-opinion reading (`crosscheck.*`) run and the report names its version;
with Settings > Media Backends > FFmpeg off every `crosscheck.*` row is NOT_RUN and the file still
does not pass (docs/plans/MEDIA-QC-FFMPEG-KERESZTELLENORZES-2026-11-28.md, X3).

Does NOT certify actual system .deb install, Flatpak sandbox launch, GPU/GUI,
AppImage AppRun, legal redistribution, or complete dlopen dependency inventory.
All extracted files, trial prefix installs and imported bundle data are temporary.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

from verify_cfa4_packages import APP_ID, AuditError, pinned_ffmpeg_version, repo_version, verify_package_set

MAX_OUTPUT = 64000


def invoke(args: list[str], *, cwd: Path | None = None, env: dict | None = None,
           timeout: int = 90) -> str:
    try:
        result = subprocess.run(
            args, cwd=cwd, env=env, capture_output=True, text=True,
            timeout=timeout, check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise AuditError(f"unable to run {args[0]}: {exc}") from exc
    if result.returncode:
        raise AuditError(
            f"{args[0]} exited {result.returncode}: "
            f"{(result.stderr + result.stdout)[-1500:]}"
        )
    return (result.stdout + result.stderr)[:MAX_OUTPUT]


def isolated_env(root: Path) -> dict[str, str]:
    home = root / "home"
    for name in ("config", "cache", "data"):
        (home / f".{name}").mkdir(parents=True, exist_ok=True)
    return {
        **os.environ,
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(home / ".config"),
        "XDG_CACHE_HOME": str(home / ".cache"),
        "XDG_DATA_HOME": str(home / ".data"),
        "XDG_STATE_HOME": str(home / ".state"),
    }


def library_inventory(exe: Path, *, env: dict[str, str]) -> dict:
    if not exe.is_file():
        raise AuditError(f"missing executable: {exe}")
    result = invoke(["ldd", str(exe)], env=env)
    missing = re.findall(r"^\s*(\S+)\s*=>\s*not found\b", result, flags=re.MULTILINE)
    if missing:
        raise AuditError(f"missing ELF runtime dependencies for {exe.name}: {missing}")
    return {"executable": exe.name, "missing": [], "ldd": result.strip()}


def cli_smoke(exe: Path, version: str, env: dict[str, str]) -> dict:
    if not exe.is_file() or not os.access(exe, os.X_OK):
        raise AuditError(f"missing executable CFA4 CLI: {exe}")
    output = invoke([str(exe), "--version"], env=env, timeout=20).strip()
    if version not in output:
        raise AuditError(f"CFA4 CLI output lacks expected version {version}: {output!r}")
    return {"cli_version": output, "version_match": True}


# The Smart Cut smoke cuts frames [10, 50) of a 4 s, 25 fps MPEG-2 stream with closed GOPs of 10.
SMART_CUT_RANGE = (10, 50)
SMART_CUT_FRAMES = SMART_CUT_RANGE[1] - SMART_CUT_RANGE[0]
# The frame-accurate cut [5, 45): the pictures it can copy whole are copied, the boundary pictures
# re-encoded with CFA4's MPEG-2 encoder.
FRAME_ACCURATE_RANGE = (5, 45)
FRAME_ACCURATE_FRAMES = FRAME_ACCURATE_RANGE[1] - FRAME_ACCURATE_RANGE[0]
FRAME_ACCURATE_MIN_PSNR = 30.0


MKV_FIXTURE_NAME = "smart-cut-source.mkv"
# R2-08c: the frame-accurate Matroska case needs H.264 or HEVC video (MPEG-2 in Matroska cuts on GOPs only).
MKV_H264_FIXTURE_NAME = "smart-cut-source-h264.mkv"


def fixture_ffmpeg() -> str:
    """FFmpeg makes the Smart Cut fixture: CFA4's own pinned build, else the one on PATH."""
    default = f"/opt/cfa4/ffmpeg-{pinned_ffmpeg_version()}"
    build = Path(os.environ.get("CFA4_FFMPEG_BUILD", default)) / "bin/ffmpeg"
    if build.is_file() and os.access(build, os.X_OK):
        return str(build)
    found = shutil.which("ffmpeg")
    if not found:
        raise AuditError("the Smart Cut smoke needs ffmpeg for its MPEG-2 fixture "
                         "(CFA4_FFMPEG_BUILD/bin/ffmpeg or PATH)")
    return found


def make_smart_cut_fixture(ffmpeg: str, work: Path, env: dict[str, str]) -> Path:
    """An MPEG-2 transport stream: closed GOPs of 10 with two B pictures, and MP2 audio."""
    source = work / "smart-cut-source.ts"
    invoke([
        ffmpeg, "-v", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=176x144:rate=25",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "4",
        "-c:v", "mpeg2video", "-g", "10", "-bf", "2", "-flags", "+cgop",
        "-sc_threshold", "1000000000", "-c:a", "mp2", "-b:a", "128k",
        "-f", "mpegts", str(source),
    ], env=env, timeout=60)
    if not source.is_file() or source.stat().st_size == 0:
        raise AuditError("ffmpeg wrote no Smart Cut fixture")
    return source


def make_smart_cut_mkv_fixture(ffmpeg: str, work: Path, env: dict[str, str]) -> Path:
    """The same picture as `make_smart_cut_fixture`, in Matroska with AC-3 audio (R2-07: the Matroska case of the
    packaged-CLI trial). It sits next to the transport stream and is found by `mkv_companion`."""
    source = work / MKV_FIXTURE_NAME
    invoke([
        ffmpeg, "-v", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=176x144:rate=25",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "4",
        "-c:v", "mpeg2video", "-g", "10", "-bf", "2", "-flags", "+cgop",
        "-sc_threshold", "1000000000", "-c:a", "ac3", "-b:a", "192k",
        "-f", "matroska", str(source),
    ], env=env, timeout=60)
    if not source.is_file() or source.stat().st_size == 0:
        raise AuditError("ffmpeg wrote no Smart Cut Matroska fixture")
    return source


def make_smart_cut_mkv_h264_fixture(ffmpeg: str, work: Path, env: dict[str, str]) -> Path:
    """H.264 with closed GOPs of 10 and AC-3 audio in Matroska (R2-08c: the frame-accurate Matroska case)."""
    source = work / MKV_H264_FIXTURE_NAME
    invoke([
        ffmpeg, "-v", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=176x144:rate=25",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "4",
        "-c:v", "libx264", "-x264-params", "keyint=10:min-keyint=10:scenecut=0:open-gop=0:bframes=2",
        "-pix_fmt", "yuv420p", "-c:a", "ac3", "-b:a", "192k",
        "-f", "matroska", str(source),
    ], env=env, timeout=60)
    if not source.is_file() or source.stat().st_size == 0:
        raise AuditError("ffmpeg wrote no Smart Cut H.264 Matroska fixture")
    return source


def mkv_h264_companion(source: Path) -> Path | None:
    """The H.264 Matroska twin of the Smart Cut fixture, when `audit` made one."""
    twin = source.with_name(MKV_H264_FIXTURE_NAME)
    return twin if twin.is_file() else None


def smart_cut_mkv_frame_accurate_smoke(cli: Path, source: Path, work: Path, env: dict[str, str]) -> dict:
    """Matroska to Matroska frame accurately: the boundary pictures re-encoded, the whole GOPs and the
    audio copied, verified by the executor and read back (R2-08c)."""
    work.mkdir(parents=True, exist_ok=True)
    output = work / "smart-cut-frame-accurate.mkv"
    first, end = FRAME_ACCURATE_RANGE
    cut = {"path": str(source), "in": {"frame": first}, "out": {"frame": end},
           "mode": "frame-accurate", "output": str(output), "confirm": True}
    steps = [
        {"id": "export.plan", "params": cut},
        {"id": "export.start", "params": cut},
        {"id": "export.analyze", "params": {"path": str(output)}},
    ]
    script = work / "smart-cut-mkv-frame-accurate.jsonl"
    script.write_text("".join(json.dumps(step) + "\n" for step in steps), encoding="utf-8")
    results = run_results(invoke([str(cli), "run", str(script), "--data-dir", str(work / "data")],
                                 env=env, timeout=180))
    if len(results) != len(steps) or not all(r.get("ok") for r in results):
        raise AuditError(f"Smart Cut Matroska frame-accurate smoke failed: {results}")
    planned, done, back = (r.get("result") or {} for r in results)
    tracks = (done.get("audio") or {}).get("tracks") or []
    if len(tracks) != 1:
        raise AuditError(f"Smart Cut Matroska frame-accurate smoke: the audio was not copied: {done}")
    # The Matroska report nests the picture figures under `video` (the audio has its own report).
    video = (done.get("report") or {}).get("video") or {}
    result = check_frame_accurate(output, planned, {**done, "report": video}, back, codec="h264")
    result.update(scope="SMART_CUT_MKV_TO_MKV_FRAME_ACCURATE_IN_PACKAGED_CLI", audio_tracks=len(tracks))
    return result


def mkv_companion(source: Path) -> Path | None:
    """The Matroska twin of the Smart Cut fixture, when `audit` made one."""
    twin = source.with_name(MKV_FIXTURE_NAME)
    return twin if twin.is_file() else None


def smart_cut_mkv_smoke(cli: Path, source: Path, work: Path, env: dict[str, str]) -> dict:
    """Matroska to Matroska on GOP boundaries with the audio copied: planned lossless, verified
    by the executor, and the output read back (R2-07)."""
    work.mkdir(parents=True, exist_ok=True)
    output = work / "smart-cut.mkv"
    first, end = SMART_CUT_RANGE
    cut = {"path": str(source), "in": {"frame": first}, "out": {"frame": end},
           "mode": "gop-boundary", "output": str(output)}
    steps = [
        {"id": "export.analyze", "params": {"path": str(source)}},
        {"id": "export.plan", "params": cut},
        {"id": "export.start", "params": cut},
        {"id": "export.analyze", "params": {"path": str(output)}},
    ]
    script = work / "smart-cut-mkv.jsonl"
    script.write_text("".join(json.dumps(step) + "\n" for step in steps), encoding="utf-8")
    results = run_results(invoke([str(cli), "run", str(script), "--data-dir", str(work / "data")],
                                 env=env, timeout=180))
    if len(results) != len(steps) or not all(r.get("ok") for r in results):
        raise AuditError(f"Smart Cut Matroska smoke failed: {results}")
    analyzed, planned, done, back = (r.get("result") or {} for r in results)
    if analyzed.get("codec") != "mpeg2-video":
        raise AuditError(f"Smart Cut Matroska smoke: the fixture is not MPEG-2 video: {analyzed}")
    summary = planned.get("summary") or {}
    want = {"lossless": True, "requiresConfirmation": False,
            "copiedFrames": SMART_CUT_FRAMES, "reencodedFrames": 0}
    if any(summary.get(k) != v for k, v in want.items()):
        raise AuditError(f"Smart Cut Matroska smoke: unexpected plan {summary}")
    report = done.get("report") or {}
    tracks = (done.get("audio") or {}).get("tracks") or []
    if done.get("verified") is not True or report.get("frames") != SMART_CUT_FRAMES or len(tracks) != 1:
        raise AuditError(f"Smart Cut Matroska smoke: the copy was not verified: {done}")
    if not output.is_file() or output.stat().st_size != done.get("bytes"):
        raise AuditError("Smart Cut Matroska smoke: the output file differs from the reported copy")
    if back.get("codec") != "mpeg2-video" or back.get("frames") != SMART_CUT_FRAMES:
        raise AuditError(f"Smart Cut Matroska smoke: the output reads back wrong: {back}")
    return {"scope": "SMART_CUT_MKV_TO_MKV_GOP_COPY_IN_PACKAGED_CLI",
            "copied_frames": SMART_CUT_FRAMES, "audio_tracks": len(tracks),
            "output_bytes": done.get("bytes"), "verified": True}


def run_results(output: str) -> list[dict]:
    """The result lines of `cfa4-cli run`, in order."""
    results = []
    for line in output.splitlines():
        line = line.strip()
        if line.startswith("{"):
            try:
                value = json.loads(line)
            except json.JSONDecodeError:
                continue
            if isinstance(value, dict) and "line" in value:
                results.append(value)
    return results


def smart_cut_smoke(cli: Path, source: Path, work: Path, env: dict[str, str]) -> dict:
    """The packaged CLI cuts `source` on GOP boundaries and frame accurately (re-encoding the
    boundary pictures with CFA4's MPEG-2 encoder), verifies both cuts and reads them back."""
    work.mkdir(parents=True, exist_ok=True)
    output = work / "smart-cut.ts"
    accurate = work / "smart-cut-frame-accurate.ts"
    first, end = SMART_CUT_RANGE
    cut = {"path": str(source), "in": {"frame": first}, "out": {"frame": end},
           "mode": "gop-boundary", "output": str(output)}
    fa_first, fa_end = FRAME_ACCURATE_RANGE
    fa_cut = {"path": str(source), "in": {"frame": fa_first}, "out": {"frame": fa_end},
              "mode": "frame-accurate", "output": str(accurate), "confirm": True}
    steps = [
        {"id": "export.analyze", "params": {"path": str(source)}},
        {"id": "export.plan", "params": cut},
        {"id": "export.start", "params": cut},
        {"id": "export.analyze", "params": {"path": str(output)}},
        {"id": "export.plan", "params": fa_cut},
        {"id": "export.start", "params": fa_cut},
        {"id": "export.analyze", "params": {"path": str(accurate)}},
    ]
    script = work / "smart-cut.jsonl"
    script.write_text("".join(json.dumps(step) + "\n" for step in steps), encoding="utf-8")
    results = run_results(invoke([str(cli), "run", str(script), "--data-dir", str(work / "data")],
                                 env=env, timeout=180))
    if len(results) != len(steps) or not all(r.get("ok") for r in results):
        raise AuditError(f"Smart Cut smoke failed: {results}")
    analyzed, planned, done, back, fa_planned, fa_done, fa_back = (r.get("result") or {} for r in results)
    if analyzed.get("codec") != "mpeg2-video":
        raise AuditError(f"Smart Cut smoke: the fixture is not MPEG-2 video: {analyzed}")
    summary = planned.get("summary") or {}
    want = {"lossless": True, "requiresConfirmation": False,
            "copiedFrames": SMART_CUT_FRAMES, "reencodedFrames": 0}
    if any(summary.get(k) != v for k, v in want.items()):
        raise AuditError(f"Smart Cut smoke: unexpected plan {summary}")
    report = done.get("report") or {}
    tracks = (done.get("audio") or {}).get("tracks") or []
    if done.get("verified") is not True or report.get("samples") != SMART_CUT_FRAMES or len(tracks) != 1:
        raise AuditError(f"Smart Cut smoke: the copy was not verified: {done}")
    if not output.is_file() or output.stat().st_size != done.get("bytes"):
        raise AuditError("Smart Cut smoke: the output file differs from the reported copy")
    if back.get("codec") != "mpeg2-video" or back.get("frames") != SMART_CUT_FRAMES:
        raise AuditError(f"Smart Cut smoke: the output reads back wrong: {back}")
    frame_accurate = check_frame_accurate(accurate, fa_planned, fa_done, fa_back)
    result = {
        "scope": "SMART_CUT_MPEG2_GOP_COPY_AND_FRAME_ACCURATE_IN_PACKAGED_CLI",
        "copied_frames": SMART_CUT_FRAMES,
        "audio_tracks": len(tracks),
        "output_bytes": done.get("bytes"),
        "verified": True,
        "frame_accurate": frame_accurate,
    }
    mkv = mkv_companion(source)
    if mkv is not None:
        result["matroska"] = smart_cut_mkv_smoke(cli, mkv, work / "mkv", env)
    h264 = mkv_h264_companion(source)
    if h264 is not None:
        result["matroska_frame_accurate"] = smart_cut_mkv_frame_accurate_smoke(cli, h264, work / "mkv-fa", env)
    return result


def check_frame_accurate(output: Path, planned: dict, done: dict, back: dict,
                         codec: str = "mpeg2-video") -> dict:
    """The frame-accurate cut: boundaries re-encoded, whole GOPs copied, verified and readable."""
    ready = (planned.get("boundaryReencode") or {}).get("ready")
    summary = planned.get("summary") or {}
    if ready is not True or summary.get("lossless") is not False or not summary.get("reencodedFrames"):
        raise AuditError(f"Smart Cut smoke: unexpected frame-accurate plan {planned}")
    report = done.get("report") or {}
    psnr = report.get("minPsnr")
    if (done.get("verified") is not True or report.get("samples") != FRAME_ACCURATE_FRAMES
            or not report.get("reencoded") or not report.get("copied")
            or not isinstance(psnr, (int, float)) or psnr < FRAME_ACCURATE_MIN_PSNR):
        raise AuditError(f"Smart Cut smoke: the frame-accurate cut was not verified: {done}")
    if not output.is_file() or output.stat().st_size != done.get("bytes"):
        raise AuditError("Smart Cut smoke: the frame-accurate output differs from the reported file")
    if back.get("codec") != codec or back.get("frames") != FRAME_ACCURATE_FRAMES:
        raise AuditError(f"Smart Cut smoke: the frame-accurate output reads back wrong: {back}")
    return {"frames": FRAME_ACCURATE_FRAMES, "copied": report["copied"],
            "reencoded": report["reencoded"], "min_psnr": psnr}


# The QC fixture: 4 s at 25 fps, MPEG-2 video (no encoder licence question) and AAC in MP4.
QC_FRAMES = 100
# `cfa4-cli qc` exit codes (apps/cfa4-cli/src/qc.rs): the verdict, never 1 (error) or 2 (usage)
QC_EXIT = {"PASS": 0, "WARN": 3, "FAIL": 4, "INCOMPLETE": 5}
# /2 adds the per-event severity, track and channel; a /1 report is still accepted
QC_REPORT_SCHEMAS = ("cfa4-qc-report/1", "cfa4-qc-report/2")


def make_qc_fixture(ffmpeg: str, work: Path, env: dict[str, str]) -> Path:
    """An MP4 the QC reads sample by sample: MPEG-2 video and AAC audio."""
    source = work / "qc-source.mp4"
    invoke([
        ffmpeg, "-v", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=176x144:rate=25",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "4",
        "-c:v", "mpeg2video", "-g", "10", "-c:a", "aac", "-b:a", "128k",
        "-movflags", "+faststart", str(source),
    ], env=env, timeout=60)
    if not source.is_file() or source.stat().st_size == 0:
        raise AuditError("ffmpeg wrote no QC fixture")
    return source


def run_qc(cli: Path, media: Path, out: Path, env: dict[str, str],
           expect: Path | None = None, data_dir: Path | None = None,
           profile_id: str = "delivery-web") -> dict:
    """`cfa4-cli qc media --out out`: the report, checked against the exit code. `data_dir`: the
    preferences (Media Backends switches) to read instead of the isolated default."""
    args = [str(cli), "qc", str(media), "--profile", profile_id, "--out", str(out)]
    if expect is not None:
        args += ["--expect", str(expect)]
    if data_dir is not None:
        args += ["--data-dir", str(data_dir)]
    try:
        result = subprocess.run(args, env=env, capture_output=True, text=True, timeout=180,
                                check=False)
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise AuditError(f"QC smoke: unable to run {cli.name} qc: {exc}") from exc
    said = (result.stderr + result.stdout)[-1500:]
    if result.returncode not in QC_EXIT.values():
        raise AuditError(f"QC smoke: {cli.name} qc exited {result.returncode}: {said}")
    try:
        report = json.loads(out.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise AuditError(f"QC smoke: no readable report for {media.name}: {exc}") from exc
    if not isinstance(report, dict) or report.get("schema") not in QC_REPORT_SCHEMAS:
        raise AuditError(f"QC smoke: the report is not {' or '.join(QC_REPORT_SCHEMAS)}: {str(report)[:300]}")
    profile = report.get("profile") or {}
    if profile.get("id") != profile_id or not re.fullmatch(r"[0-9a-f]{64}", str(profile.get("sha256"))):
        raise AuditError(f"QC smoke: the report names no profile `{profile_id}`: {profile}")
    verdict = (report.get("summary") or {}).get("verdict")
    if QC_EXIT.get(verdict) != result.returncode:
        raise AuditError(f"QC smoke: verdict {verdict} but exit code {result.returncode}")
    # crates/format/src/atomic.rs writes `.<name>.<pid>-<n>.tmp` and renames it over the report
    leftovers = sorted(p.name for p in out.parent.iterdir()
                       if p.name.startswith(f".{out.name}.") and p.name.endswith(".tmp"))
    if leftovers:
        raise AuditError(f"QC smoke: the report was not written atomically: {leftovers}")
    return report


def qc_status(report: dict, check: str) -> str:
    for c in report.get("checks") or []:
        if isinstance(c, dict) and c.get("id") == check:
            return str(c.get("status"))
    return "MISSING"


CROSSCHECK = ("crosscheck.streams", "crosscheck.duration", "crosscheck.frameCount", "crosscheck.loudness")


def crosscheck_smoke(cli: Path, source: Path, sound: dict, work: Path, env: dict[str, str]) -> dict:
    """X3: the packaged FFmpeg makes the second reading run, and the switch turns it off."""
    version = (sound.get("tools") or {}).get("ffmpeg")
    major = pinned_ffmpeg_version().split(".")[0]
    if not isinstance(version, str) or version.split(".")[0] != major:
        raise AuditError(f"QC smoke: the report names no packaged FFmpeg {major}.x (tools.ffmpeg={version!r})")
    for check in CROSSCHECK:
        if qc_status(sound, check) not in ("PASS", "WARN"):
            raise AuditError(f"QC smoke: the packaged FFmpeg did not make {check} run and agree: "
                             f"{qc_status(sound, check)}")
    prefs = work / "ffmpeg-off"
    prefs.mkdir(parents=True, exist_ok=True)
    (prefs / "preferences.json").write_text(json.dumps({"mediaBackends": {"ffmpeg": False}}),
                                            encoding="utf-8")
    off = run_qc(cli, source, work / "ffmpeg-off.cfa4qc.json", env, data_dir=prefs)
    not_run = [c for c in CROSSCHECK if qc_status(off, c) != "NOT_RUN"]
    if not_run:
        raise AuditError(f"QC smoke: with FFmpeg off these rows still ran: {not_run}")
    if (off.get("tools") or {}).get("ffmpeg"):
        raise AuditError("QC smoke: with FFmpeg off the report still names an FFmpeg version")
    if off["summary"]["verdict"] == "PASS":
        raise AuditError("QC smoke: a file PASSed without its second opinion and a human review")
    return {"ffmpeg": version, "with_ffmpeg": {c: qc_status(sound, c) for c in CROSSCHECK},
            "ffmpeg_off": "NOT_RUN"}


ARCHIVE_PROFILES = ("archive-ffv1-mkv", "archive-prores-mov", "mezzanine", "custom-blank")
FORMAT_CHECKS = ("probe.container", "probe.videoFormat", "probe.audioFormat")

# The user's own profile, written the way the editor saves it (plan MEDIA-QC chapter 9.5).
USER_PROFILE_ID = "f5-own-archive"
USER_PROFILE = """schema = "cfa4-qc-profile/2"
id = "f5-own-archive"
version = 1
title = "F5 own archive"
human_review = "optional"

[target.container]
allow = ["QuickTime"]

[tolerance]
decode_errors = 0

[checks."probe.open"]
"""


def make_prores_fixture(ffmpeg: str, work: Path, env: dict[str, str]) -> Path:
    """A 2 s QuickTime file with ProRes 422 HQ (10 bit 4:2:2) and 24 bit PCM at 48 kHz."""
    source = work / "archive-prores.mov"
    invoke([
        ffmpeg, "-v", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=176x144:rate=24",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000", "-t", "2",
        "-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le",
        "-c:a", "pcm_s24le", str(source),
    ], env=env, timeout=60)
    if not source.is_file() or source.stat().st_size == 0:
        raise AuditError("ffmpeg wrote no ProRes archive fixture")
    return source


def profile_rows(cli: Path, env: dict[str, str]) -> list[dict]:
    """`cfa4-cli qc profiles list`: the rows, each with its id and source."""
    try:
        result = subprocess.run([str(cli), "qc", "profiles", "list"], env=env, capture_output=True,
                                text=True, timeout=60, check=False)
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise AuditError(f"QC profiles smoke: unable to run {cli.name} qc profiles list: {exc}") from exc
    text = result.stdout
    if result.returncode:
        raise AuditError(f"QC profiles smoke: `qc profiles list` exited {result.returncode}: "
                         f"{(result.stderr + text)[-1500:]}")
    try:
        rows = json.loads(text).get("profiles")
    except (ValueError, AttributeError) as exc:
        raise AuditError(f"QC profiles smoke: `qc profiles list` printed no JSON: {text[:300]}") from exc
    if not isinstance(rows, list) or not all(isinstance(r, dict) for r in rows):
        raise AuditError(f"QC profiles smoke: `qc profiles list` has no profile rows: {text[:300]}")
    return rows


def qc_profiles_smoke(cli: Path, bad_source: Path, work: Path, env: dict[str, str]) -> dict:
    """The selectable archive profiles of the packaged CLI (plan MEDIA-QC 9.8): the four built-in
    sets are listed, a ProRes archive file meets `archive-prores-mov` and a file in another format
    FAILs it, and the user's own profile is listed from the user folder and runs. Nothing is
    downloaded or packaged (R6.4): the fixture is made on the spot."""
    work.mkdir(parents=True, exist_ok=True)
    listed = {str(r.get("id")): r for r in profile_rows(cli, env)}
    absent = [i for i in ARCHIVE_PROFILES if listed.get(i, {}).get("source") != "builtin"]
    if absent:
        raise AuditError(f"QC profiles smoke: the packaged CLI lacks built-in profiles {absent}")
    prores = make_prores_fixture(fixture_ffmpeg(), work, env)
    good = run_qc(cli, prores, work / "prores.cfa4qc.json", env, profile_id="archive-prores-mov")
    off = [c for c in FORMAT_CHECKS if qc_status(good, c) != "PASS"]
    if off:
        raise AuditError("QC smoke: a ProRes 422 HQ QuickTime file does not meet archive-prores-mov: "
                         f"{ {c: qc_status(good, c) for c in off} }")
    bad = run_qc(cli, bad_source, work / "mpeg2.cfa4qc.json", env, profile_id="archive-prores-mov")
    if qc_status(bad, "probe.container") != "FAIL" or bad["summary"]["verdict"] != "FAIL":
        raise AuditError("QC profiles smoke: an MP4 with MPEG-2 video did not FAIL archive-prores-mov")
    # the user's own profile lives in the user folder, not in the package
    mine_dir = Path(env["XDG_CONFIG_HOME"]) / "cfa4" / "qc-profiles"
    mine_dir.mkdir(parents=True, exist_ok=True)
    mine = mine_dir / f"{USER_PROFILE_ID}.toml"
    mine.write_text(USER_PROFILE, encoding="utf-8")
    try:
        row = {str(r.get("id")): r for r in profile_rows(cli, env)}.get(USER_PROFILE_ID, {})
        if row.get("source") != "user":
            raise AuditError(f"QC profiles smoke: the user's profile is not listed as `user`: {row}")
        own = run_qc(cli, prores, work / "own.cfa4qc.json", env, profile_id=USER_PROFILE_ID)
        if qc_status(own, "probe.container") != "PASS":
            raise AuditError("QC profiles smoke: the user's profile did not run on the ProRes file")
    finally:
        mine.unlink(missing_ok=True)
    return {
        "scope": "MEDIA_QC_ARCHIVE_PROFILES_IN_PACKAGED_CLI",
        "builtin": list(ARCHIVE_PROFILES),
        "archive_prores_mov": {"prores_422hq_mov": {c: "PASS" for c in FORMAT_CHECKS}, "mpeg2_mp4": "FAIL"},
        "user_profile": {"id": USER_PROFILE_ID, "source": "user", "probe.container": "PASS"},
    }


def qc_smoke(cli: Path, source: Path, work: Path, env: dict[str, str]) -> dict:
    """The packaged CLI's QC: the profile is built in, the decoders run, a broken file and a
    render-plan mismatch FAIL, and nothing PASSes without a human review."""
    work.mkdir(parents=True, exist_ok=True)
    sound = run_qc(cli, source, work / "sound.cfa4qc.json", env)
    if qc_status(sound, "probe.open") != "PASS" or qc_status(sound, "integrity.decode") != "PASS":
        raise AuditError("QC smoke: the packaged decoders did not read the fixture: "
                         f"{(sound.get('summary') or {}).get('reasons')}")
    if sound["summary"]["verdict"] == "PASS":
        raise AuditError("QC smoke: a file without a human review PASSed")
    second_opinion = crosscheck_smoke(cli, source, sound, work, env)
    plan = work / "plan.json"
    plan.write_text(json.dumps({"frames": QC_FRAMES + 1}), encoding="utf-8")
    mismatch = run_qc(cli, source, work / "mismatch.cfa4qc.json", env, expect=plan)
    if qc_status(mismatch, "integrity.frameCount") != "FAIL" or mismatch["summary"]["verdict"] != "FAIL":
        raise AuditError("QC smoke: a frame count that misses the render plan did not FAIL")
    truncated = work / "truncated.mp4"
    data = source.read_bytes()
    truncated.write_bytes(data[: len(data) * 6 // 10])
    broken = run_qc(cli, truncated, work / "truncated.cfa4qc.json", env)
    if qc_status(broken, "integrity.decode") != "FAIL" or broken["summary"]["verdict"] != "FAIL":
        raise AuditError("QC smoke: a truncated file did not FAIL its decode check")
    return {
        "scope": "MEDIA_QC_DELIVERY_WEB_IN_PACKAGED_CLI",
        "profile_sha256": sound["profile"]["sha256"],
        "verdicts": {"sound": sound["summary"]["verdict"], "frame_count_mismatch": "FAIL",
                     "truncated": "FAIL"},
        "crosscheck": second_opinion,
    }


def assert_no_gopchop(root: Path, what: str) -> None:
    """Smart Cut is CFA4's own code: no package ships GOPchop (WP-10 gate)."""
    found = sorted(str(p.relative_to(root)) for p in root.rglob("*") if "gopchop" in p.name.lower())
    if found:
        raise AuditError(f"{what} ships GOPchop files: {found[:10]}")


def assert_cfa4_is_the_qt_launcher(bindir: Path, package: str) -> None:
    """Q4.3 (owner 2026-11-12, 2026-11-14): no package carries or starts egui; `cfa4` is a copy of
    the Qt GUI's launcher."""
    cfa4, qt = bindir / "cfa4", bindir / "cfa4-qt"
    if not (cfa4.is_file() and qt.is_file()) or cfa4.read_bytes() != qt.read_bytes():
        raise AuditError(f"{package}: bin/cfa4 is not the Qt GUI launcher (the egui editor must not ship)")


def ff_smoke(cli: Path, source: Path, work: Path, env: dict[str, str]) -> dict:
    """The packaged `cfa4-cli ff` (CFA4-FF-CLI-001 §8, CS-8): `help` lists it, the dry-run JSON has its
    schema version, an unsupported option exits 2 and is named first, and a real transcode runs on the
    packaged engine and opens again. The packaged FFmpeg libraries are used; no ffmpeg command is."""
    work.mkdir(parents=True, exist_ok=True)
    if "ff [-y|-n] -i <input>" not in invoke([str(cli), "help"], env=env, timeout=20):
        raise AuditError("ff smoke: `cfa4-cli help` has no ff section")
    dry = json.loads(invoke([str(cli), "ff", "-i", "in.mov", "-an", "-y", "out.mp4", "--dry-run"], env=env, timeout=20))
    calls = [call.get("command") for call in dry.get("calls", [])]
    if dry.get("schema_version") != 1 or calls != ["file.import", "file.newSequence", "file.exportMedia"]:
        raise AuditError(f"ff smoke: the dry-run JSON has the wrong shape: {dry!r}"[:600])
    refused = subprocess.run([str(cli), "ff", "-i", "in.mov", "-filter_complex", "x", "out.mp4"],
                             env=env, capture_output=True, text=True, timeout=20, check=False)
    if refused.returncode != 2 or not refused.stderr.startswith("cfa4-cli: ff: -filter_complex:"):
        raise AuditError(f"ff smoke: an unsupported option must exit 2 and be named first, got "
                         f"{refused.returncode}: {refused.stderr[:300]!r}")
    out = work / "ff-out.mp4"
    invoke([str(cli), "ff", "-i", str(source), "-c:v", "libx264", "-an", "-y", str(out)], env=env, timeout=120)
    if not out.is_file() or out.stat().st_size == 0:
        raise AuditError("ff smoke: the transcode wrote no output")
    invoke([str(cli), "import", str(out)], env=env, timeout=60)
    return {
        "scope": "FF_HELP_DRY_RUN_REFUSAL_AND_TRANSCODE_IN_PACKAGED_CLI",
        "schema_version": dry["schema_version"],
        "refusal_exit": refused.returncode,
        "output_bytes": out.stat().st_size,
    }


def stage_tarball(archive_path: Path, target: Path, version: str,
                  env: dict[str, str], fixture: Path, qc_fixture: Path) -> dict:
    stage = target / "tar-source"
    stage.mkdir()
    # Already inspected by verify_package_set; tarfile data filter also rejects
    # unexpected links, traversal and device nodes.
    with tarfile.open(archive_path, "r:gz") as archive:
        archive.extractall(stage, filter="data")
    unpacked = stage / f"cfa4-{version}-linux-x86_64"
    installed = target / "tar-prefix"
    invoke(["bash", str(unpacked / "install.sh"), "--prefix", str(installed)], env=env)
    if not (installed / "share/applications" / f"{APP_ID}.desktop").is_file():
        raise AuditError("tar prefix installer omitted CFA4 desktop entry")
    if not (installed / "share/metainfo" / f"{APP_ID}.metainfo.xml").is_file():
        raise AuditError("tar prefix installer omitted CFA4 AppStream data")
    # Q4.3: `cfa4` is the Qt GUI's launcher (a script), the engine is the only native program
    binaries = [installed / "bin/cfa4-cli"]
    assert_cfa4_is_the_qt_launcher(installed / "bin", "the tarball")
    assert_no_gopchop(installed, "the tarball")
    return {
        "scope": "PREFIX_INSTALL_AND_CLI_SMOKE_NOT_GUI",
        **cli_smoke(binaries[0], version, env),
        "smart_cut": smart_cut_smoke(binaries[0], fixture, target / "tar-smart-cut", env),
        "qc": qc_smoke(binaries[0], qc_fixture, target / "tar-qc", env),
        "qc_profiles": qc_profiles_smoke(binaries[0], qc_fixture, target / "tar-qc-profiles", env),
        "ff": ff_smoke(binaries[0], qc_fixture, target / "tar-ff", env),
        "libraries": [library_inventory(path, env=env) for path in binaries],
        "cleanup": "isolated temporary prefix deleted by TemporaryDirectory",
    }


def stage_deb(package: Path, target: Path, version: str,
              env: dict[str, str], fixture: Path, qc_fixture: Path) -> dict:
    stage = target / "deb-unpacked"
    stage.mkdir()
    invoke(["dpkg-deb", "--extract", str(package), str(stage)], env=env)
    binaries = [stage / "usr/bin/cfa4-cli"]
    assert_cfa4_is_the_qt_launcher(stage / "usr/bin", "the .deb")
    assert_no_gopchop(stage, "the .deb")
    relations = invoke(["dpkg-deb", "--field", str(package), "Depends", "Recommends", "Suggests"], env=env)
    if "gopchop" in relations.lower():
        raise AuditError(f"the .deb depends on GOPchop: {relations.strip()}")
    return {
        "scope": "DEB_UNPACK_AND_CLI_SMOKE_NOT_DPKG_INSTALL",
        **cli_smoke(binaries[0], version, env),
        "smart_cut": smart_cut_smoke(binaries[0], fixture, target / "deb-smart-cut", env),
        "qc": qc_smoke(binaries[0], qc_fixture, target / "deb-qc", env),
        "qc_profiles": qc_profiles_smoke(binaries[0], qc_fixture, target / "deb-qc-profiles", env),
        "ff": ff_smoke(binaries[0], qc_fixture, target / "deb-ff", env),
        "libraries": [library_inventory(path, env=env) for path in binaries],
        "cleanup": "temporary extracted FHS tree removed",
    }


def stage_appimage(package: Path, target: Path, version: str,
                   env: dict[str, str], fixture: Path, qc_fixture: Path) -> dict:
    work = target / "appimage-unpacked"
    work.mkdir()
    invoke([str(package), "--appimage-extract"], cwd=work, env=env, timeout=120)
    appdir = work / "squashfs-root"
    if not (appdir / "AppRun").exists():
        raise AuditError("AppImage extract has no AppRun")
    binaries = [appdir / "usr/bin/cfa4-cli"]
    assert_cfa4_is_the_qt_launcher(appdir / "usr/bin", "the AppImage")
    assert_no_gopchop(appdir, "the AppImage")
    return {
        "scope": "APPIMAGE_EXTRACT_AND_CLI_SMOKE_NOT_APPRUN",
        **cli_smoke(binaries[0], version, env),
        "smart_cut": smart_cut_smoke(binaries[0], fixture, target / "appimage-smart-cut", env),
        "qc": qc_smoke(binaries[0], qc_fixture, target / "appimage-qc", env),
        "qc_profiles": qc_profiles_smoke(binaries[0], qc_fixture, target / "appimage-qc-profiles", env),
        "ff": ff_smoke(binaries[0], qc_fixture, target / "appimage-ff", env),
        "libraries": [library_inventory(path, env=env) for path in binaries],
        "cleanup": "temporary AppDir extracted files removed",
    }


def stage_flatpak(package: Path, target: Path, env: dict[str, str]) -> dict:
    # Import to a private temporary OSTree repo, not ~/.local/share/flatpak or
    # the system installation. Neither app nor runtime is installed.
    repo = target / "private-flatpak-repo"
    invoke(["ostree", "init", f"--repo={repo}", "--mode=archive-z2"], env=env)
    invoke(["flatpak", "build-import-bundle", str(repo), str(package)], env=env,
           timeout=120)
    refs = invoke(["ostree", f"--repo={repo}", "refs"], env=env).splitlines()
    prefix = f"app/{APP_ID}/x86_64/"
    found = sorted(ref for ref in refs if ref.startswith(prefix))
    if len(found) != 1:
        raise AuditError(f"Flatpak bundle unexpected app refs: {refs}")
    return {
        "scope": "PRIVATE_BUNDLE_IMPORT_NOT_FLATPAK_INSTALL_OR_RUNTIME",
        "ref": found[0],
        "cleanup": "private temporary OSTree repo removed",
    }


def flatpak_payload(target: Path, ref: str, version: str, env: dict[str, str],
                    fixture: Path, qc_fixture: Path) -> dict:
    """The bundle's /app tree, checked out of the private repo: the same CLI and Smart Cut smoke
    on the host (not inside the Flatpak sandbox or runtime)."""
    repo = target / "private-flatpak-repo"
    tree = target / "flatpak-checkout"
    invoke(["ostree", f"--repo={repo}", "checkout", "--user-mode", ref, str(tree)], env=env,
           timeout=120)
    cli = tree / "files/bin/cfa4-cli"
    assert_no_gopchop(tree, "the Flatpak bundle")
    return {
        "scope": "CHECKOUT_AND_CLI_SMOKE_ON_HOST_NOT_FLATPAK_SANDBOX",
        **cli_smoke(cli, version, env),
        "smart_cut": smart_cut_smoke(cli, fixture, target / "flatpak-smart-cut", env),
        "qc": qc_smoke(cli, qc_fixture, target / "flatpak-qc", env),
        "qc_profiles": qc_profiles_smoke(cli, qc_fixture, target / "flatpak-qc-profiles", env),
        "ff": ff_smoke(cli, qc_fixture, target / "flatpak-ff", env),
    }


def check_platform() -> None:
    if sys.platform != "linux" or os.uname().machine != "x86_64":
        raise AuditError("F5 requires Ubuntu 26.04 x86_64")
    data = {}
    for line in Path("/etc/os-release").read_text().splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            data[k] = v.strip('"')
    if data.get("VERSION_ID") != "26.04" or (
        data.get("ID") != "ubuntu" and "ubuntu" not in data.get("ID_LIKE", "").split()
    ):
        raise AuditError("F5 requires Ubuntu 26.04 or an Ubuntu 26.04 flavour")


def audit(dist: Path, version: str) -> dict:
    check_platform()
    # Verify integrity of all four artifacts before executing any CFA4 binary.
    structure = verify_package_set(dist, version)
    basename = f"cfa4-{version}-linux-x86_64"
    with tempfile.TemporaryDirectory(prefix="cfa4-f5-staging-") as tmp:
        root = Path(tmp)
        env = isolated_env(root)
        ffmpeg = fixture_ffmpeg()
        fixture = make_smart_cut_fixture(ffmpeg, root, env)
        make_smart_cut_mkv_fixture(ffmpeg, root, env)
        make_smart_cut_mkv_h264_fixture(ffmpeg, root, env)
        qc_fixture = make_qc_fixture(ffmpeg, root, env)
        flatpak = stage_flatpak(dist / f"{basename}.flatpak", root, env)
        flatpak["payload"] = flatpak_payload(root, flatpak["ref"], version, env, fixture, qc_fixture)
        result = {
            "schema": "CFA4_F5_STAGING_V1",
            "build_version": version,
            "structure": structure["status"],
            "tarball": stage_tarball(dist / f"{basename}.tar.gz", root, version, env, fixture, qc_fixture),
            "deb": stage_deb(dist / f"{basename}.deb", root, version, env, fixture, qc_fixture),
            "appimage": stage_appimage(dist / f"{basename}.AppImage", root, version, env, fixture, qc_fixture),
            "flatpak": flatpak,
            "status": "PASS_STAGING_ONLY",
            "not_proven": [
                "clean VM .deb install and removal",
                "Flatpak runtime install/sandbox launch/removal",
                "AppImage AppRun GUI launch",
                "cfa4-cli ff inside the Flatpak sandbox (the smoke runs on the host checkout; paths outside home, /media, /run/media and /mnt are a run error there)",
                "KDE/GNOME/Cinnamon desktop integration",
                "GPU, dynamic-loaded libraries, licensing and distribution",
            ],
        }
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--report", type=Path, help="Optional JSON audit report path")
    args = parser.parse_args()
    try:
        result = audit(args.dist.resolve(), repo_version())
    except (AuditError, OSError, subprocess.CalledProcessError, tarfile.TarError) as exc:
        print(f"FAIL CFA4 F5 staged validation: {exc}", file=sys.stderr)
        return 1
    payload = json.dumps(result, ensure_ascii=False, indent=2) + "\n"
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(payload, encoding="utf-8")
    print(payload)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
