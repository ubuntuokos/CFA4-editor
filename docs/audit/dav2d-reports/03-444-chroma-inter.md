# 4:4:4 8-bit: chroma mismatch on all inter frames

**File:** `444-8bit.ivf` (18 994 bytes, md5 53e4901ae28ca832e0043853ed1c32ad), Main_444_10_IP1 profile, 6 frames.

**Encode**
```
ffmpeg -f lavfi -i testsrc2=size=352x288:rate=30 -frames:v 6 -pix_fmt yuv444p cif444.y4m
avmenc --good --cpu-used=5 --end-usage=q --qp=150 --lag-in-frames=0 --profile=4 --limit=6 \
  -o 444-8bit.ivf cif444.y4m
```

**Result** (`dav2d -i 444-8bit.ivf -o out.y4m` vs `avmdec -o ref.y4m 444-8bit.ivf`):
frame 0 (key frame) matches; frames 1–5 differ. Luma is identical in every frame; only U and V differ, and the difference grows from frame to frame:

| frame | U | V |
|---|---|---|
| 1 | 247 px, first at x=256 y=180 | 240 px, first at x=256 y=180 |
| 2 | 303 px, first at x=48 y=40 | 286 px, first at x=48 y=40 |
| 3 | 349 px, first at x=208 y=8 | 303 px, first at x=208 y=8 |
| 4 | 449 px, first at x=211 y=8 | 336 px, first at x=210 y=8 |
| 5 | 506 px, first at x=211 y=8 | 547 px, first at x=210 y=8 |

Identical with `--threads 1` and with `--threads 1 --cpumask 0` (C path). No ASan/UBSan report on this file. It no longer crashes (the earlier 4:4:4 SIGSEGV is gone at this commit), but the output is still not bit-exact. Per-frame md5: `444-8bit.md5cmp.txt`.

As with the 4:2:2 8-bit case (separate report), only chroma of inter frames is wrong, so both may share a cause in chroma inter prediction for non-4:2:0 subsampling.
