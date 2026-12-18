# Stream with S-frames / random access switch fails to parse after frame 4 ("Error parsing frame header")

**Summary.** A 4:2:0 8-bit stream encoded by avmenc v1.0.0 with switch frames (`--enable-sframe=1 --sframe-dist=4 --sframe-type=1`) decodes bit-exact for frames 0–3. At the first switch frame dav2d reports `Error parsing frame header` / `Error parsing OBU data` and outputs no further frames. avmdec decodes all 10 frames.

**File:** `420-8bit-ras.ivf` (11 180 bytes, md5 d3c71e67dde0022dcb2e41fa1ba78ef3)

**Encode**
```
ffmpeg -f lavfi -i testsrc2=size=352x288:rate=30 -frames:v 10 -pix_fmt yuv420p cif8.y4m
avmenc --good --cpu-used=5 --end-usage=q --qp=150 --lag-in-frames=0 \
  --enable-sframe=1 --sframe-dist=4 --sframe-type=1 --limit=10 -o 420-8bit-ras.ivf cif8.y4m
```

**Reproduce**
```
avmdec -o ref.y4m 420-8bit-ras.ivf          # 10 frames
dav2d -i 420-8bit-ras.ivf -o out.y4m         # 4 frames, then:
Error decoding frame: Invalid argument       (x3)
dav2d --threads 1 --cpumask 0 -i 420-8bit-ras.ivf -o out.y4m
Error parsing frame header
Error parsing OBU data
```

**Result:** frames 0–3 match avmdec (md5 equal), frames 4–9 missing. See `420-8bit-ras.md5cmp.txt`.

The same happens with `--threads 1 --cpumask 0`, so it is not threading or SIMD related.
