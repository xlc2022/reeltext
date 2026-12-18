# Reeltext roadmap

The [brief](BRIEF.md) defines the experience. This plan orders work by what must be proven before the next step. Milestones are proposed, with no calendar commitments. Update a milestone with evidence and outstanding limits when its acceptance checks pass.

## Baseline · Local transcription prototype

The desktop app can open a video, translate from the first audio track or a supplied SRT, open an English draft, search and edit timed lines, save an English SRT and export either MKV mode. The CLI produces SRT files. Automated tests cover cue handling, a filtered edit, draft saving and both export modes on generated media.

The desktop settings panel supports verified model downloads, local benchmarks, provider configuration and export preferences. Confirm secure key storage after restart on each target desktop and test hardware-specific controls on compatible builds.

A synthetic three-hour input verified audio extraction only. The current path creates one temporary raw PCM file (about 346 MB for three hours), runs one Whisper job and translates groups of 16 cues. Order is inferred from array position. There is no recovery journal. Reopening an English SRT alone loses the source column.
Local `whisper-rs` CPU inference passed a smoke test with the multilingual tiny model and a short public English speech sample. A loopback mock verified custom Chat Completions paths, keyless requests and bearer authentication. The GPU feature builds, Chinese and Japanese speech, real translation quality and desktop usability on target hardware remain unverified.

## M1 · Validate the complete workflow first

**Next work.** Establish a repeatable baseline before choosing an optimization or splitting the pipeline.

- **M1a · Media.** Inventory the target machine, FFmpeg build and codecs. Prepare short, authorized Chinese and Japanese samples, including noisy speech and silence. Use generated fixtures in Git. Include a known timed SRT and a movie with more than one audio track.
- **M1b · Inference.** Run local `whisper-rs` and a configured OpenAI-compatible chat model on representative samples. Compare CPU with Vulkan on compatible hardware. Record audio duration, model versions, device, wall time per stage, peak memory and temporary storage. Compare recognized text, timing and translations with a human review. Separate transcription errors from translation errors.
- **M1c · Editor and export.** With a prepared English draft, correct a line found via search, save, reopen, edit again and export both modes. Check the second correction, audio sync and subtitle visibility in a player. Confirm which source tracks survived with ffprobe. Repeat with the draft generated in M1b.

M1a and the draft-only part of M1c can proceed independently. M1b needs the samples and a configured host. **Exit when** both languages have completed the real workflow, the two outputs reflect reviewed text, and a reproducible report lists failures, resource measurements and the hardware used. Mark unavailable hardware tests pending.

**M1c draft-only evidence (18 December 2026, synthetic fixtures).** On `fixtures/m1a/multi-audio.mkv` with matching `source.srt` and `english.srt` (synthetic tone audio and placeholder dialogue, not speech), `desktop::tests::search_edit_save_reopen_and_second_edit` drives a headless egui review without native file dialogs: search "two" and the Japanese source line, replace cue 2, save, reopen through the `Done::Ready` state with the source SRT so both columns show, then make a second unsaved edit. `video::tests::multi_track_draft_export_acceptance` follows the same save, reopen, second-edit sequence and exports both MKV modes from the latest unsaved text. ffprobe and frame checks show the selectable export copies the H.264 video and both source AAC tracks (tags `jpn`/`chi`, packet hashes matching the source), adds one English subtitle tagged `eng` with default disposition, and preserves cue timings and the second correction; burn-in has no separate subtitle stream, keeps both audio packet hashes, shows text only in the cue windows, and cue 2 differs from the first-correction control while cues 1 and 3 match. Source file bytes are unchanged and occupied draft and export destinations are rejected. Fontconfig still prints its missing-default-config warning during burn-in, but the frames render text, and the existing styled libx265 frame check still passes. Native file-dialog clicks are not driven headlessly; real playback in a player on the target machine and repeating with the M1b-generated draft remain pending.

**M1a evidence (18 December 2026, synthetic fixtures).** Sandbox FFmpeg and ffprobe 8.1.3 report `--enable-libass`, `--enable-libx264` and `--enable-libx265`; filters `ass` and `subtitles` are present; encoders include libx264, libx265, AAC, PCM s16le and SubRip; muxers and demuxers include matroska, mp4, srt and wav. A one-frame libx265 encode produced a `hevc` stream (x265 printed `Failed to genrate CPU mask` on stderr) and a `subtitles=source.srt` run succeeded (fontconfig printed no default config file). `fixtures/m1a/generate.sh` regenerates byte-identical fixtures, with ffprobe output recorded in `fixtures/m1a/README.md`: `multi-audio.mkv` is 2 s of 320x240 H.264 with two mono AAC 16 kHz tracks tagged `jpn` and `chi` (3 streams, format duration 2.064 s); `source.srt` and `english.srt` carry cues at 0.3–1.2 s and 1.3–1.9 s; `noise-silence.wav` is 4 s of 16 kHz mono PCM alternating silence (0–1 s, 2–3 s) and noise (1–2 s, 3–4 s). Fixture audio is synthetic tones and noise, not speech.

**M1a outstanding.** Target machine OS, GPU and RAM inventory is pending until Xuyu supplies it. Authorized Chinese and Japanese speech samples, including noisy speech and silence, are still missing. Burn-in text visibility and the x265 and fontconfig warnings from inventory are left to M1c frame checks.

## M2 · Give the editor and workers a common model

Use M1 findings to agree on a small shared contract before parallel implementation. Define a cue with stable local identity, absolute start and end in integer milliseconds, source text, suggested English and any manual override. Define job identity, stage events, cancellation and errors. Move SRT parsing out of the CLI and connect the existing transcription and translation modules to the shared contract.

**Exit when** desktop and CLI share tested parsing and translation logic. A test with identical dialogue at different times shows that searching, retrying one batch and saving cannot move an edit to another cue. Round-trip multiline text and timestamps beyond two hours. Validate malformed timings before export.

## M3 · Make long jobs recoverable

After M2, the following work can proceed in parallel against the agreed interfaces.

| Work | Deliverable | Acceptance check |
| --- | --- | --- |
| M3a · Media | Probe streams, let the viewer confirm the audio track and persist usable transcription results. Evaluate segmented recognition against the M1 baseline. | Interrupt recognition and resume from a completed unit. If splitting audio, verify absolute offsets, overlapping speech, silence and the final partial segment with no repeated or missing boundary cues. |
| M3b · Translation | Identify returned cues, validate each batch, handle malformed responses and retry failed batches within a limit. | A mock host reorders or omits lines, times out and then recovers. No shifted text, repeated successful work or overwritten manual corrections. Authentication failures stop with a useful message. |
| M3c · Recovery | Save local progress and edits atomically. Track the input, selected track, model and settings that produced each stage. | Restart after forced interruption. Reuse valid results, reject stale results after a source change and allow removal of recovery data. Changing only the translator reuses transcription. |
| M3d · Desktop | Display stage progress and cancellation. Reopen a review with both columns and clearly distinguish pending, failed and edited cues. | The window remains responsive during a long job. Cancelling stops child work, retains completed units and leaves no partial final movie. |

**Integration check.** Run a three-hour job, interrupt transcription and translation separately, resume, and compare cues at the start, middle, end and restart boundaries. Record actual runtime and storage. Benchmark before committing to chunk length, concurrency or a GPU-specific backend.

## M4 · Verify a release on the target machine

After M3 integration, repeat M1 with both real languages and a full-length film. Check missing tools, unavailable host, invalid credentials, insufficient disk, unsupported streams, non-ASCII paths and occupied destinations. Document supported combinations and recovery steps in the README.

**Release check.** From a clean setup, complete the workflow in the [brief](BRIEF.md). Play both outputs, toggle the English track, check synchronization near the end and verify that the source and existing files are byte-for-byte unchanged. Reopen a saved English draft and export while disconnected. Record the tested versions, known limits and any remaining manual steps.
