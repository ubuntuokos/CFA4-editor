"""Which launch files belong to the Subtitler (F3.5). No Qt: the launch code and the plain Python tests use it."""

from __future__ import annotations

from pathlib import Path

# the files the Subtitler is registered for (the .desktop MimeType= names the system's types for them)
SUBTITLE_SUFFIXES = (".ass", ".ssa", ".srt", ".vtt")
OPEN_FILTER = "Subtitles (*.ass *.ssa *.srt *.vtt)"


def subtitle_file(path: str | None) -> str | None:
    """`path` made absolute when it is a subtitle file (.ass .ssa .srt .vtt, any case); else None."""
    if not path or not path.lower().endswith(SUBTITLE_SUFFIXES):
        return None
    return str(Path(path).expanduser().resolve())


def subtitle_files(files: list[str]) -> list[str]:
    """The subtitle files among the launch files, in order, absolute; other files are not the
    Subtitler's (the video editor imports them)."""
    return [found for found in map(subtitle_file, files) if found]
