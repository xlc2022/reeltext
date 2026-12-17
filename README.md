# Reeltext

Reeltext generates English subtitles for local Japanese and Chinese videos.
It can transcribe the video's audio with Whisper or reuse an existing UTF-8
SRT file for the video. Review the translation in the egui desktop editor and export a new
MKV with a selectable English track or permanently visible text.

Reeltext runs [whisper-rs](https://docs.rs/whisper-rs/) in the app. Audio,
video and timestamps stay local. For English translation, the app sends dialogue
in batches of up to 16 cues to the OpenAI-compatible Chat Completions endpoint
you select. Use a local endpoint to keep the dialogue on your computer too.

See the [product brief](BRIEF.md) for scope, the [roadmap](ROADMAP.md) for
release milestones and [AGENTS.md](AGENTS.md) for contributor coordination.

## Setup

Build with stable Rust, CMake, a C++ toolchain and libclang. On Linux install
OpenSSL development files and pkg-config. Put FFmpeg on PATH with libass
and libx264 for burn-in. No separate Whisper executable is required.

Install with `cargo install --locked --path .` and launch `reeltext` to open the
desktop app. A source SRT bypasses Whisper. An existing English draft can be
reviewed and exported without either a model or a translation endpoint.

## Desktop settings

Open **Settings…** in the top bar before or after choosing a video. Changes
apply when you click **Save settings**. **Cancel** keeps the previous settings.
Downloaded files remain on disk.

- **Transcription** — Browse for a multilingual Whisper model or choose a size
  and click **Download & select**. Reeltext verifies the SHA-256 checksum and
  reuses existing models in the user data folder under `reeltext/models`.
  Auto uses the compiled backend defaults. Only backends in the build are
  selectable. Set the GPU device index or adjust CPU threads (0 for automatic).
  **Benchmark a file** times inference on up to 30 seconds from the beginning
  of a local file. Choose a clip with speech.
- **Translation** — Enter the base URL including the API version, model ID and
  optional bearer key. **List models** can query the server when supported.
  **Test connection** sends a Japanese greeting and your instructions, which
  may incur a small charge. The app appends its required JSON output format.
  Expand **Certificate and transport** for private CA or remote HTTP options.
- **Export** — Choose the default folder and mode. Leave the folder blank to
  save beside the input file. For burn-in select a font installed on your
  computer, size, color, outline, encoder and CRF. Lower CRF increases quality
  and typically increases file size. H.265 needs FFmpeg with libx265.

Reeltext saves desktop preferences in `reeltext/settings.toml` under the OS
configuration directory (normally `~/.config` on Linux). It never writes the
API key to TOML. Remembered keys are scoped to the endpoint in macOS Keychain,
Windows Credential Manager or Linux Secret Service. If the credential manager
is unavailable, uncheck **Remember new key** to use a key for this session.
To delete a stored key, choose **Forget key** and save before changing URLs.

## Environment variables

The desktop starts with environment defaults until you save settings.
The batch CLI always uses the environment. For CLI transcription set
`WHISPER_MODEL` to a multilingual model file. Avoid English-only `.en` models.

### Example with a local translation server

```bash
export WHISPER_MODEL=/path/to/ggml-small.bin
export OPENAI_BASE_URL=http://127.0.0.1:8080/v1
export OPENAI_MODEL=your-chat-model-id
unset OPENAI_API_KEY  # For a keyless server
reeltext ja film.mkv
```

For a hosted provider, use its HTTPS base URL and exact model ID. If it
requires bearer authentication, set `OPENAI_API_KEY` in the launching shell.
Any nonblank key is sent to the configured endpoint. Check the URL and key
together when switching providers. For a private CA, set `OPENAI_CA` to
its PEM file. HTTP works on loopback. Only set `REELTEXT_ALLOW_HTTP=1` for
a trusted unencrypted network where exposing dialogue and credentials is acceptable.

Reeltext appends `/chat/completions` unless already present. Include any
version prefix in the URL. Discovery only runs on request. The endpoint must
support non-streaming chat with system and user messages. The model should
return a JSON array of translated strings in order, one per input cue.

### Local acceleration

The default build uses CPU. To build with an optional backend, install the
matching SDK and use one Cargo feature, for example
`cargo install --locked --path . --features vulkan`. Other build options are
`cuda` and `metal`. With `WHISPER_DEVICE=auto` (default), whisper-rs uses
its compiled backend defaults. Set `WHISPER_DEVICE=cpu` to disable GPU use.
GPU builds still need verification on the target hardware.

## Desktop workflow

1. Choose a video. Select its spoken language or use auto detection.
2. Click **Translate to English** to transcribe and translate the first audio
   track. To skip transcription, choose **Source SRT** first. To review an
   existing translation without contacting a server, use **Open English draft**.
3. Search either language and edit the English text beside each timestamp.
   The editor keeps timings fixed. **Save draft as** writes an English SRT.
   When reopening a draft, select a matching source SRT first if you want
   both languages visible. Set `REELTEXT_FONT` to a CJK font file if needed.
4. Choose **Selectable English track** or **Burn into video** and click
   **Export MKV**. Export uses the current edits even without saving a draft.
   Always choose a new filename. Existing files are protected.

Both modes copy audio tracks. Selectable mode copies the first video stream
and existing subtitle tracks, adding English as the default. The source codecs
must be compatible with MKV. Burn-in encodes H.264 by default and omits separate subtitles.

## Batch CLI

Run with arguments to generate SRT files without opening the editor.

```bash
reeltext ja film.mkv
reeltext zh episode*.srt
reeltext auto other.mp4
```

The language selects Whisper recognition. Existing subtitles go directly to
the model. The first audio track is decoded to temporary raw mono PCM
(about 115 MB per hour). The CLI skips existing outputs and stops on error.
Check translations before encoding. Count checks cannot detect reordered text.

To burn the sidecar into a new copy using FFmpeg with libass, run

```bash
ffmpeg -n -i film.mkv -vf subtitles=film.en.srt -c:v libx264 -c:a copy film.english.mkv
```

Run `cargo test` for editor and cue tests. With FFmpeg and ffprobe installed,
run `cargo test -- --include-ignored` to exercise both export modes.

## Long videos

FFmpeg decodes audio directly from disk without playing the movie. A three-hour
file needs about 346 MB of temporary disk for 16 kHz mono 16-bit PCM and
691 MB of RAM for normalized samples plus the model and inference buffers.
The batch CLI reuses the loaded model across video files. To estimate inference time, measure five minutes
of representative dialogue on your hardware and multiply by 36. Translation
and video export take additional time.

The current app runs transcription as one job. Partial results do not survive
an interruption. For repeat translations, select an existing source SRT.
Save an English draft after translation to resume editing later.
