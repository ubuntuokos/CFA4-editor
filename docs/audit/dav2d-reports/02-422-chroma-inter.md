# 4:2:2: chroma mismatch on inter frames (8-bit), and heap-buffer-overflow in lr_stripe (10-bit)

## A. 4:2:2 8-bit: chroma differs from avmdec on inter frames

**File:** `422-8bit.ivf` (14 151 bytes, md5 ba3be18d6a1b8bc155521790174bd78b), Main_422_10_IP1 profile, 6 frames.

**Encode**
```
ffmpeg -f lavfi -i testsrc2=size=352x288:rate=30 -frames:v 6 -pix_fmt yuv422p cif422.y4m
avmenc --good --cpu-used=5 --end-usage=q --qp=150 --lag-in-frames=0 --profile=3 --limit=6 \
  -o 422-8bit.ivf cif422.y4m
```

**Result** (`dav2d -i 422-8bit.ivf -o out.y4m` vs `avmdec -o ref.y4m 422-8bit.ivf`):
frames 0 and 2 match; frames 1, 3, 4, 5 differ. Luma is identical in every frame; only U and V differ:

| frame | U | V |
|---|---|---|
| 1 | 28 px, first at x=112 y=240 | 28 px, first at x=112 y=240 |
| 3 | 24 px, first at x=136 y=200 | 37 px, first at x=137 y=199 |
| 4 | 59 px, first at x=124 y=199 | 78 px, first at x=126 y=198 |
| 5 | 52 px, first at x=120 y=200 | 47 px, first at x=120 y=200 |

(chroma plane coordinates). Identical with `--threads 1` and with `--threads 1 --cpumask 0`, so the C path has it too. An ASan/UBSan build reports nothing on this file. Per-frame md5: `422-8bit.md5cmp.txt`.

## B. 4:2:2 10-bit: heap-buffer-overflow READ in lr_stripe

**File:** `422-10bit.ivf` (37 507 bytes, md5 87b7c47d7cb8931115cc502668ea40bb), 6 frames. The decoded output matches avmdec (all 6 md5 equal), but an AddressSanitizer build reads past a buffer.

**Encode**
```
ffmpeg -f lavfi -i mandelbrot=size=352x288:rate=30 -frames:v 6 -pix_fmt yuv422p10le cif422p10.y4m
avmenc --good --cpu-used=5 --end-usage=q --qp=150 --lag-in-frames=0 --profile=3 \
  --input-bit-depth=10 --bit-depth=10 --limit=6 -o 422-10bit.ivf cif422p10.y4m
```

**Reproduce**
```
meson setup build-asan -Db_sanitize=address,undefined -Db_lundef=false --buildtype=debugoptimized
ninja -C build-asan tools/dav2d
ASAN_OPTIONS=detect_leaks=0 build-asan/tools/dav2d -q -i 422-10bit.ivf -o /dev/null --muxer null
```
(also with `--threads 1`)

```
ERROR: AddressSanitizer: heap-buffer-overflow ... READ of size 2 (dav2d-worker)
    #0 lr_stripe src/lr_apply_tmpl.c:213
    #1 lr_sbrow src/lr_apply_tmpl.c:378
    #2 dav2d_lr_slice_16bpc src/lr_apply_tmpl.c:459
    #3 dav2d_filter_slice_lr_16bpc src/recon_tmpl.c:4281
    #5 dav2d_worker_task src/thread_task.c:938
0x... is located 2 bytes after 48576-byte region
allocated by thread T4 (dav2d-worker) here:
    #0 malloc
    #1 dav2d_decode_frame_init src/decode.c:5044
```
