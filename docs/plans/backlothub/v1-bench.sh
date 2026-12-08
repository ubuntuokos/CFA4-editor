#!/bin/bash
# decode throughput: 1080p, 20 s @24 fps = 480 frames; pinned to 4 cores
for f in h264_g24.mp4 h264_g250.mp4 h264_intra.mp4 vp9_g24.webm av1_g24.mp4; do
 for th in 1 4; do
  best=999
  for r in 1 2 3; do
   s=$(date +%s.%N); taskset -c 0-3 ffmpeg -hide_banner -loglevel error -threads $th -i $f -map 0:v:0 -f null - ; e=$(date +%s.%N)
   t=$(echo "$e - $s" | bc -l); best=$(echo "if ($t<$best) $t else $best" | bc -l)
  done
  printf "%s threads=%s decode=%.2fs fps=%.0f\n" $f $th $best $(echo "480/$best" | bc -l)
 done
done
