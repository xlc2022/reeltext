# Working on Reeltext

These instructions apply throughout this repository. Start with the user's current request, then read the [brief](BRIEF.md), the relevant [roadmap](ROADMAP.md) milestone and the [README](README.md). The brief describes intended behavior. Verify current behavior in code. A roadmap item alone does not authorize implementing it.

## Coordinate before editing

For a solo task, follow the same safety and verification practices without creating a team. When multiple agents are assigned, use one coordinator and one owner per change.

1. **Plan.** The coordinator identifies the base commit, acceptance check, dependencies, editable paths and integration order for each task. Share assignments in the active task thread or issue. Keep live claims out of tracked files.
2. **Claim.** Each agent checks `git status --short --branch` and `git log -1 --oneline`, acknowledges its assignment and reports conflicting changes before editing the affected paths. Preserve user work. Use separate branches or worktrees when available. In a shared checkout, use disjoint paths and name one committer.
3. **Agree on interfaces.** The coordinator owns shared signatures, schema versions, dependency choices and integration tests unless explicitly assigned. For a cross-cutting change, land a minimal contract and a fixture first. Communicate the commit to consumers. If a contract must change, notify consumers and agree on the change before editing it. Work on independent tests while waiting.
4. **Implement and review.** Keep changes limited to the assigned outcome. One agent reviews a neighboring component's assumptions using the acceptance check. Report findings with paths, reproduction steps and impact. The owner resolves them. Never discard another agent's edits, rewrite shared history or stage unrelated changes.
5. **Integrate.** The coordinator reconciles changes in dependency order, reruns combined checks, updates progress with evidence and reports remaining gaps. Stage explicit paths. In a shared checkout verify the staged diff before each commit. Follow the user's delivery instructions for publishing.

A claim can be as short as `M1c | editor | base <sha> | draft-only export check | owns <paths> | needs M1b for real draft`. If two tasks need the same file, the coordinator sequences those edits or assigns one owner and asks the other agent for a review or fixture.

## Current ownership boundaries

| Area | Current paths | Coordination notes |
| --- | --- | --- |
| Settings | `src/settings.rs`, `src/desktop/preferences.rs`, `src/models.rs` | TOML, OS credentials, settings tabs and verified model downloads. Keep secret values out of files, tests and logs. |
| Desktop | `src/desktop.rs` | egui state, dialogs, background task messages, search and review. Keep media processing and network requests off the UI thread. |
| Core and CLI | `src/main.rs` | Cue parsing, translation batching and CLI entry point. Coordinate shared contract changes. |
| Transcription | `src/transcription.rs` | Local whisper-rs context, FFmpeg audio conversion and segment timestamps. |
| Translation | `src/translation.rs` | Provider-neutral Chat Completions client, model selection, transport and authentication. |
| Media output | `src/video.rs` | SRT rendering, safe writes, FFmpeg mapping and export tests. Coordinate any timing or input type change with core and desktop. |
| Integration | `Cargo.toml`, `Cargo.lock`, root Markdown files | One writer for dependencies and shared guidance. Keep the lockfile consistent and update this map after moving modules. |

Tests currently live beside their implementation and share its ownership. For M1, separate agents can measure media behavior, exercise the host and review the editor using independent fixtures. The coordinator consolidates the report. Do not launch competing benchmarks on the same device.

## Protect the viewer's work

- Run whisper-rs locally. Translation uses the configured OpenAI-compatible Chat Completions endpoint and model ID. Support keyless local servers and optional bearer authentication. Keep provider-specific SDKs, model discovery and server administration out of the required path.
- Send only the text needed for translation to the configured host. Treat dialogue and model output as untrusted data. Never commit credentials, private recordings, transcripts, local caches or identifying logs. Use generated media and mock responses for repeatable tests.
- Preserve source files, cue timing and edits. Use explicit FFmpeg stream maps and argument arrays. Write to temporary files, then publish without clobbering existing files. Exercise failure paths as well as success.
- Prefer the existing Rust, egui, FFmpeg and whisper-rs stack. Check upstream licenses and attribution requirements before incorporating code or assets. Record the source and revision for copied material.

## Verify and hand off

Run from the repository root. Use targeted tests during development. For integrated Rust changes run the following checks.

```sh
cargo fmt --all -- --check
cargo test --locked
```

For media or export changes, also run `cargo test --locked -- --include-ignored` with ffprobe and FFmpeg built with libass and libx264. For UI changes, exercise the affected workflow with `cargo run --locked` where a display is available. A headless egui test covers interaction logic only. For documentation changes check links, commands and `git diff --check`.

Report each check as passed, failed or skipped with a reason. Distinguish synthetic fixtures, mock responses and real inference. A worker hands off the following information to the coordinator.

```text
Task and outcome
Base and commit or changed paths
Shared interface or dependency changes
Checks run and evidence
Unresolved risks, blockers and next owner
```
