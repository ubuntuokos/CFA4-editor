"""R2-06: Matroska / WebM sources keep their container as the Smart Cut default output."""

from cfa4_qt.panels.smart_cut import KEPT_EXTENSIONS, OUTPUT_FILTER, default_output, default_pattern


def test_matroska_and_webm_keep_their_container() -> None:
    assert default_output("/a/clip.mkv") == "/a/clip_cut.mkv"
    assert default_output("/a/clip.WEBM") == "/a/clip_cut.webm"
    assert default_output("/a/clip.mka") == "/a/clip_cut.mkv"
    assert default_pattern("/a/clip.mkv") == "/a/clip_{n}-{name}.mkv"
    assert "mkv" in KEPT_EXTENSIONS and "*.mkv" in OUTPUT_FILTER and "*.webm" in OUTPUT_FILTER
