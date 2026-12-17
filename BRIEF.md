# Reeltext product brief

**Goal** — Turn a local Chinese or Japanese movie into a new video with English subtitles that the viewer has had a chance to correct.

Reeltext is a standalone Rust desktop app built with egui. It serves someone working through a personal collection of older recordings, including films up to three hours long. A successful session ends with a playable file the viewer can keep or move to another device. No second subtitle file is needed for playback.

This brief describes the intended first release. The [roadmap](ROADMAP.md) separates the working prototype from the remaining work. See the [README](README.md) for what can be run today.

## One movie from start to finish

1. **Choose the source.** Select a video and confirm which dialogue track and language to use. Offer Chinese, Japanese and automatic language detection. If a timed source SRT already exists, let the viewer supply it and skip speech recognition. An English SRT can go straight to review.
2. **Generate a draft.** FFmpeg reads audio directly from the file. The Rust app runs multilingual Whisper locally through `whisper-rs`. Reeltext sends batches of dialogue to a user-selected OpenAI-compatible Chat Completions endpoint for English translation. Show which stage is running, how much has finished and what the viewer can do if a stage fails.
3. **Review before export.** Show each timed line (cue) with its original dialogue when available and editable English. Search either language, correct names or awkward phrasing, save a draft and come back later. Keep timestamps fixed. The viewer can accept the draft as it stands. Only an explicit export action creates a video.
4. **Choose the output.** Pick a new filename and one of the two modes below. Both use the latest text in the editor, including edits made since the last save. Exporting a second version should require no further inference.

| MKV output | What the viewer gets | Media handling |
| --- | --- | --- |
| Selectable English | English starts enabled and can be turned off in a player. | Copy the main video and compatible audio, preserve compatible subtitle tracks and add a default SRT track tagged `eng`. |
| Burned-in English | The same words appear on the picture even with subtitles disabled. | Render with libass, encode the picture as H.264 or H.265, copy compatible audio and omit separate subtitle tracks. |

MKV is the initial output choice because it supports selectable SRT and common source codecs. Explain incompatible streams before a long export. Never silently drop an audio track or replace the input, an existing output or a saved draft.

## What matters on older films

- **Trustworthy timing.** Music, silence, noisy transfers and overlapping speech make recognition difficult. Check dialogue around cuts and quiet passages. Preserve cue identity through translation, filtering, edits and export. Flag missing or mismatched lines for repair.
- **Recoverable work.** A three-hour movie requires no real-time playback. Processing speed depends on hardware and models. Keep the editor responsive, let the viewer stop work, and reuse completed results after interruption. A translation failure should never force another full transcription. Protect human corrections on retries.
- **Private media.** Audio, video, timestamps, drafts and recovery files stay local. The translation server may be local or remote. A remote provider receives the dialogue. Use HTTPS for remote translation. Send dialogue for translation, keep credentials out of projects and logs, and allow review and export from an English draft with the host offline.
- **Useful English.** Favor concise, natural lines and consistent names. Human review is central. A valid response shape cannot establish translation quality.

## Boundaries and decisions

The first release focuses on one local video at a time. Keep the existing SRT batch CLI usable. Browser support, streaming and live capture, dubbing, OCR of text in the picture, professional timeline editing, library monitoring and model server administration are outside this release.

Before setting performance targets, identify the target operating system, GPU and memory budget. Use representative recordings to decide which spoken Chinese varieties to validate, which legacy codecs need conversion, and whether in-editor clip playback is essential for review. Record the findings in the roadmap. Avoid making support claims from a clean synthetic clip alone.
