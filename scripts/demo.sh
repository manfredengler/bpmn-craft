#!/usr/bin/env bash
# Builds the README demo from deterministic editor renders.
#   docs/media/demo.mp4  (1920x1080, H.264)   docs/media/demo.webp (animated, for the README)
#   docs/media/*.webp    (key stills)          local/demo-mobile.mp4 (1080x1920, not committed)
# Needs: cargo, python3 + numpy (music), ffmpeg (libx264), img2webp and cwebp (libwebp), Node 22+ (HyperFrames, Apache-2.0,
# fetched by npx). Rendering uses the GPU (wgpu) and headless Chrome.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo test -q -p bpmn-craft-desktop --release -- --ignored demo_frames look_and_feel
src=target/demo; tmp=$src/tmp; rm -rf "$tmp"; mkdir -p "$tmp" docs/media local
FADE=0.5
ff() { ffmpeg -hide_banner -loglevel error -y "$@"; }

# compose <out.png> <W> <H> <strip.png> <strip_y> <shot.png> <crop or ""> <shot_w> <shot_y>
compose() {
  local crop=${7:+crop=$7,}
  ff -f lavfi -i "color=black:s=${2}x${3}" -i "$4" -i "$6" -frames:v 1 -filter_complex \
    "[2]${crop}scale=${8}:-2:flags=lanczos[s];[0][1]overlay=(W-w)/2:${5}[a];[a][s]overlay=(W-w)/2:${9}" "$1"
}
# clip <out.mp4> <seconds> <image...>   (images share the seconds evenly)
clip() {
  local out=$1 secs=$2; shift 2
  local each; each=$(awk -v s="$secs" -v n=$# 'BEGIN{printf "%.4f", s/n}'); : > "$out.txt"
  for i in "$@"; do printf "file '%s'\nduration %s\n" "$PWD/$i" "$each" >> "$out.txt"; done
  printf "file '%s'\n" "$PWD/${*: -1}" >> "$out.txt"
  ff -f concat -safe 0 -i "$out.txt" -vf "fps=30,format=yuv420p" -c:v libx264 -crf 18 "$out"
}
# join <out.mp4> <crf> <clip:secs...>   cross-fades every clip into the next
join() {
  local out=$1 crf=$2; shift 2
  local inputs=() chain="" prev="0:v" t=0 n=0 i
  for i in "$@"; do inputs+=(-i "${i%%:*}"); done
  for i in "$@"; do
    local d=${i##*:}
    if [ $n -gt 0 ]; then
      t=$(awk -v a="$t" -v b="$FADE" 'BEGIN{printf "%.4f", a-b}')
      chain+="[$prev][$n:v]xfade=transition=fade:duration=$FADE:offset=$t[v$n];"; prev="v$n"
    fi
    t=$(awk -v a="$t" -v b="$d" 'BEGIN{printf "%.4f", a+b}'); n=$((n + 1))
  done
  ff "${inputs[@]}" -filter_complex "${chain%;}" -map "[$prev]" -c:v libx264 -preset slow -crf "$crf" -pix_fmt yuv420p -movflags +faststart "$out"
}

builds=$(ls $src/shots/build_*.png)
render() { # render <desk|mob> <W> <H> <strip_y> <crop> <shot_w> <shot_y> <out.mp4> <crf>
  local p=$1 w=$2 h=$3 sy=$4 crop=$5 sw=$6 shy=$7 out=$8 crf=$9 b frames=()
  for b in $builds; do
    compose "$tmp/$p-$(basename "$b")" "$w" "$h" "$src/cards/${p}_agent.png" "$sy" "$b" "$crop" "$sw" "$shy"
    frames+=("$tmp/$p-$(basename "$b")")
  done
  compose "$tmp/$p-live.png" "$w" "$h" "$src/cards/${p}_live.png" "$sy" "$src/shots/select.png" "$crop" "$sw" "$shy"
  compose "$tmp/$p-lanes.png" "$w" "$h" "$src/cards/${p}_lanes.png" "$sy" "$src/shots/subprocess.png" "$crop" "$sw" "$shy"
  clip "$tmp/$p-1.mp4" 2.5 "$src/cards/${p}_title.png"
  clip "$tmp/$p-2.mp4" 5.5 "${frames[@]}" "${frames[${#frames[@]}-1]}"
  clip "$tmp/$p-3.mp4" 2.5 "$tmp/$p-live.png"
  clip "$tmp/$p-4.mp4" 2.5 "$tmp/$p-lanes.png"
  clip "$tmp/$p-5.mp4" 2.5 "$src/cards/${p}_formats.png"
  clip "$tmp/$p-6.mp4" 3.0 "$src/cards/${p}_end.png"
  join "$tmp/$p-video.mp4" "$crf" "$tmp/$p-1.mp4:2.5" "$tmp/$p-2.mp4:5.5" "$tmp/$p-3.mp4:2.5" "$tmp/$p-4.mp4:2.5" "$tmp/$p-5.mp4:2.5" "$tmp/$p-6.mp4:3"
  # Original lo-fi track (scripts/demo_music.py), loudness-normalised for social/web playback.
  ff -i "$tmp/$p-video.mp4" -i "$tmp/music.wav" -map 0:v -map 1:a -c:v copy \
    -af "loudnorm=I=-16:TP=-1.5" -c:a aac -b:a 128k -ar 44100 -shortest -movflags +faststart "$out"
}
python3 scripts/demo_music.py "$tmp/music.wav" 19

# Desktop: the HyperFrames film in video/ (HTML + CSS over these renders), rendered by headless Chrome.
mkdir -p video/assets
cp $src/shots/build_0*.png $src/shots/select.png $src/shots/subprocess.png $src/looks/problems.png video/assets/
python3 scripts/demo_music.py video/assets/music.wav 26
(cd video && HYPERFRAMES_NO_TELEMETRY=1 DO_NOT_TRACK=1 npx --yes hyperframes@0.10.46 render -o renders/demo.mp4 --fps 30 --crf 24)
# Under 10 MB, so it can also be uploaded to GitHub as an inline video; faststart to play while loading.
ff -i video/renders/demo.mp4 -c copy -movflags +faststart docs/media/demo.mp4
# Mobile: only the canvas, cropped from the window.
render mob 1080 1920 360 "1560:690:450:470" 1060 860 local/demo-mobile.mp4 26

# Animated WebP for the README (GitHub renders it inline; the MP4 is linked).
mkdir -p "$tmp/webp"
ff -i docs/media/demo.mp4 -an -vf "fps=12,scale=1120:-2:flags=lanczos" "$tmp/webp/%04d.png"
img2webp -loop 0 -lossy -q 72 -m 6 -d 83 "$tmp"/webp/*.png -o docs/media/demo.webp >/dev/null

# Key stills.
cwebp -quiet -q 80 -resize 1600 0 $src/shots/select.png -o docs/media/editor.webp
cwebp -quiet -q 80 -resize 1600 0 $src/shots/subprocess.png -o docs/media/subproceso.webp
cwebp -quiet -q 80 -resize 1600 0 $src/shots/build_04.png -o docs/media/agente.webp
cwebp -quiet -q 80 -resize 1600 0 $src/shots/events.png -o docs/media/eventos.webp
cwebp -quiet -q 80 -resize 1600 0 $src/shots/english.png -o docs/media/editor-en.webp
cwebp -quiet -q 80 -resize 1600 0 $src/looks/light.png -o docs/media/colores.webp
cwebp -quiet -q 80 -resize 1600 0 $src/looks/plain-orange.png -o docs/media/seleccion.webp
ls -lh docs/media local/demo-mobile.mp4
