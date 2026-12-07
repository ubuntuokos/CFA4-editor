"""Output Mapping for devices with more than two channels (Settings ▸ Audio Hardware,
``audioHardware.mapLeft`` / ``mapRight``; CFA4-SETTINGS-HW-008 D4): where the programme's left and right go.
Used by the monitors' audio output and the Audio Hardware page's Test."""

from __future__ import annotations

from array import array

MAX_CHANNELS = 64


def layout(max_channels: int, left: int, right: int) -> tuple[int, int, int]:
    """``(channels, left, right)`` the output opens with: two-channel devices keep the stereo path;
    on more channels the mapping is used, and outputs beyond the device (or both on one) fall back to 1–2."""
    if max_channels <= 2:
        return 2, 0, 1
    ch = min(max_channels, MAX_CHANNELS)
    if not (0 <= left < ch and 0 <= right < ch) or left == right:
        return ch, 0, 1
    return ch, left, right


def spread(data: bytes, channels: int, left: int, right: int) -> bytes:
    """Interleaved stereo float32 ``data`` on ``channels`` channels: left on ``left``, right on
    ``right``, the others silent. Two channels in the usual order are returned as they are."""
    if channels == 2 and (left, right) == (0, 1):
        return data
    src = array("f")
    src.frombytes(data[: len(data) // 8 * 8])
    frames = len(src) // 2
    out = array("f", bytes(4 * channels * frames))
    out[left::channels] = src[0::2]
    out[right::channels] = src[1::2]
    return out.tobytes()
