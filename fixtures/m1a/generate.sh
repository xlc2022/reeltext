#!/usr/bin/env bash
# Regenerate the M1a synthetic media fixtures deterministically.
# Requires FFmpeg 8.1.3 built with libx264, AAC, anoisesrc and anullsrc.
set -euo pipefail
cd -- "$(dirname -- "$0")"

# Two second, 320x240 H.264 video with two mono AAC audio tracks.
# The track language tags are nominal for track-selection tests; the audio is
# two sine tones, not Chinese or Japanese speech.
ffmpeg -nostdin -v error -y \
  -f lavfi -i "color=c=black:s=320x240:r=25:d=2" \
  -f lavfi -i "sine=frequency=440:sample_rate=16000:d=2" \
  -f lavfi -i "sine=frequency=660:sample_rate=16000:d=2" \
  -filter_complex "[1:a]aformat=channel_layouts=mono[a1];[2:a]aformat=channel_layouts=mono[a2]" \
  -map 0:v -map "[a1]" -map "[a2]" \
  -c:v libx264 -preset veryfast -crf 30 -pix_fmt yuv420p \
  -c:a aac -b:a 32k \
  -metadata:s:a:0 language=jpn -metadata:s:a:0 title="Synthetic track 1" \
  -metadata:s:a:1 language=chi -metadata:s:a:1 title="Synthetic track 2" \
  -fflags +bitexact -flags:v +bitexact -flags:a +bitexact -map_metadata -1 \
  multi-audio.mkv

# Four seconds of 16 kHz mono PCM: silence, white noise, silence, white noise.
ffmpeg -nostdin -v error -y \
  -f lavfi -i "anullsrc=r=16000:cl=mono:d=1" \
  -f lavfi -i "anoisesrc=color=white:r=16000:a=0.25:seed=4242:d=1" \
  -f lavfi -i "anullsrc=r=16000:cl=mono:d=1" \
  -f lavfi -i "anoisesrc=color=white:r=16000:a=0.25:seed=4242:d=1" \
  -filter_complex "[0:a][1:a][2:a][3:a]concat=n=4:v=0:a=1[a]" \
  -map "[a]" -c:a pcm_s16le -fflags +bitexact -map_metadata -1 \
  noise-silence.wav
