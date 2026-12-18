use super::*;

pub fn render(times: &[String], lines: &[String]) -> Result<String> {
    ensure!(
        !times.is_empty() && times.len() == lines.len(),
        "Missing subtitles"
    );
    let mut s = String::new();
    for (index, (time, line)) in times.iter().zip(lines).enumerate() {
        let n = index + 1;
        ensure!(
            !line.trim().is_empty() && line.trim().lines().all(|l| !l.trim().is_empty()),
            "Remove blank lines in cue {n}"
        );
        s.push_str(&format!("{n}\n{time}\n{}\n\n", line.trim()));
    }
    Ok(s)
}

pub fn save(output: &Path, srt: &str) -> Result<()> {
    let mut temp =
        tempfile::NamedTempFile::new_in(output.parent().context("Invalid destination")?)?;
    temp.write_all(srt.as_bytes())?;
    temp.persist_noclobber(output)
        .context("Choose a new filename")?;
    Ok(())
}

pub fn export(
    input: &Path,
    output: &Path,
    srt: &str,
    burn: bool,
    options: &settings::Export,
) -> Result<()> {
    ensure!(
        !output.try_exists()?,
        "Choose a new filename. The destination already exists."
    );
    let input = input.canonicalize()?;
    let temp = tempfile::NamedTempFile::new_in(output.parent().context("Invalid destination")?)?;
    // Fixed relative filter path avoids interpreting movie filenames as filter syntax.
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("english.srt"), srt)?;
    let mut cmd = Command::new("ffmpeg");
    cmd.current_dir(dir.path())
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(input);
    if burn {
        cmd.args([
            "-map",
            "0:V:0",
            "-map",
            "0:a?",
            "-vf",
            &options.filter()?,
            "-c:v",
            &options.encoder,
            "-crf",
            &options.quality.to_string(),
            "-c:a",
            "copy",
        ]);
    } else {
        cmd.args([
            "-i",
            "english.srt",
            "-map",
            "0:V:0",
            "-map",
            "0:a?",
            "-map",
            "1:s:0",
            "-map",
            "0:s?",
            "-map",
            "0:t?",
            "-c",
            "copy",
            "-c:s:0",
            "srt",
            "-metadata:s:s:0",
            "language=eng",
            "-metadata:s:s:0",
            "title=English",
            "-disposition:s",
            "0",
            "-disposition:s:0",
            "default",
        ]);
    }
    let result = cmd
        .args(["-f", "matroska"])
        .arg(temp.path().canonicalize()?)
        .output()
        .context("Cannot start FFmpeg")?;
    ensure!(
        result.status.success(),
        "FFmpeg failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    temp.persist_noclobber(output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/m1a")
            .join(name)
    }

    fn probe(path: &Path) -> Result<Vec<Value>> {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_streams", "-of", "json"])
            .arg(path)
            .output()?;
        assert!(
            out.status.success(),
            "ffprobe failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let info: Value = serde_json::from_slice(&out.stdout)?;
        Ok(info["streams"].as_array().cloned().context("No streams")?)
    }

    fn stream_hash(path: &Path, map: &str) -> Result<String> {
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-map",
                map,
                "-c",
                "copy",
                "-f",
                "streamhash",
                "-hash",
                "sha256",
                "-",
            ])
            .output()?;
        assert!(
            out.status.success(),
            "stream hash failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?.trim().to_owned())
    }

    fn audio_hashes(path: &Path) -> Result<Vec<String>> {
        let count = probe(path)?
            .iter()
            .filter(|stream| stream["codec_type"] == "audio")
            .count();
        (0..count)
            .map(|index| stream_hash(path, &format!("0:a:{index}")))
            .collect()
    }

    fn frame(path: &Path, at: &str) -> Result<Vec<u8>> {
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-ss", at, "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
            .output()?;
        assert!(
            out.status.success(),
            "frame extraction failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(out.stdout)
    }

    fn visible(frame: &[u8]) -> bool {
        frame.iter().any(|pixel| *pixel > 100)
    }

    #[test]
    fn review_roundtrip() -> Result<()> {
        let (times, mut lines) = parse("1\n00:00:00,000 --> 00:00:01,000\nOld\n")?;
        lines[0] = "Better\ntranslation".into();
        let updated = render(&times, &lines)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("draft.srt");
        save(&path, &updated)?;
        assert!(save(&path, "overwrite").is_err());
        assert_eq!(parse(&fs::read_to_string(path)?)?.1, lines);
        lines[0].clear();
        assert!(render(&times, &lines).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires FFmpeg with libass, libx264, and ffprobe"]
    fn edited_video() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let input = dir.path().join("Movie's [test].mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=320x240:d=2",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=2",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
            ])
            .arg(&input)
            .status()?;
        assert!(status.success());
        let source = fs::read(&input)?;
        let srt = render(
            &["00:00:00,500 --> 00:00:01,500".into()],
            &["Corrected line".into()],
        )?;
        for burn in [false, true] {
            let out = dir.path().join(format!("{burn}.mkv"));
            export(&input, &out, &srt, burn, &Default::default())?;
            assert!(export(&input, &out, &srt, burn, &Default::default()).is_err());
            let probe = Command::new("ffprobe")
                .args(["-v", "error", "-show_streams", "-of", "json"])
                .arg(&out)
                .output()?;
            let info: Value = serde_json::from_slice(&probe.stdout)?;
            let streams = info["streams"].as_array().unwrap();
            assert_eq!(streams[1]["codec_type"], "audio");
            if burn {
                assert_eq!(streams.len(), 2);
                for (t, visible) in [("0.2", false), ("1", true)] {
                    let frame = Command::new("ffmpeg")
                        .args(["-v", "error", "-ss", t, "-i"])
                        .arg(&out)
                        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"])
                        .output()?;
                    assert_eq!(frame.stdout.len(), 320 * 240);
                    assert_eq!(frame.stdout.iter().any(|p| *p > 100), visible);
                }
            } else {
                assert_eq!(streams[2]["tags"]["language"], "eng");
                assert_eq!(streams[2]["disposition"]["default"], 1);
                let sub = Command::new("ffmpeg")
                    .args(["-v", "error", "-i"])
                    .arg(&out)
                    .args(["-map", "0:s:0", "-f", "srt", "-"])
                    .output()?;
                assert!(String::from_utf8(sub.stdout)?.contains("Corrected line"));
            }
        }
        // Exercise custom styling and the optional HEVC encoder when available.
        let encoders = Command::new("ffmpeg")
            .args(["-hide_banner", "-encoders"])
            .output()?;
        if String::from_utf8_lossy(&encoders.stdout).contains("libx265") {
            let out = dir.path().join("styled.mkv");
            let options = settings::Export {
                color: [255, 0, 0],
                size: 30,
                encoder: "libx265".into(),
                quality: 22,
                ..Default::default()
            };
            export(&input, &out, &srt, true, &options)?;
            let codec = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=codec_name",
                    "-of",
                    "csv=p=0",
                ])
                .arg(&out)
                .output()?;
            assert_eq!(String::from_utf8(codec.stdout)?.trim(), "hevc");
            let frame = Command::new("ffmpeg")
                .args(["-v", "error", "-ss", "1", "-i"])
                .arg(&out)
                .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .output()?;
            assert!(
                frame
                    .stdout
                    .chunks_exact(3)
                    .any(|pixel| pixel[0] > 150 && pixel[1] < 80 && pixel[2] < 80)
            );
        }
        assert_eq!(source, fs::read(input)?);
        Ok(())
    }

    #[test]
    #[ignore = "requires FFmpeg with libass, libx264, and ffprobe"]
    fn multi_track_draft_export_acceptance() -> Result<()> {
        let input = fixture("multi-audio.mkv");
        let source_path = fixture("source.srt");
        let draft_path = fixture("english.srt");
        let source_text = fs::read_to_string(&source_path)?;
        let draft_text = fs::read_to_string(&draft_path)?;
        let input_bytes = fs::read(&input)?;
        let input_streams = probe(&input)?;
        assert_eq!(
            input_streams
                .iter()
                .filter(|stream| stream["codec_type"] == "audio")
                .count(),
            2
        );
        let input_audio = audio_hashes(&input)?;
        assert_eq!(input_audio.len(), 2);
        let input_video = stream_hash(&input, "0:v:0")?;

        let (source_times, source_lines) = parse(&source_text)?;
        let (draft_times, mut draft_lines) = parse(&draft_text)?;
        assert_eq!(source_times, draft_times);
        assert_eq!(source_lines.len(), draft_lines.len());

        // Search the prepared English draft for cue 2, then correct it.
        let cue = draft_lines
            .iter()
            .position(|line| line.to_lowercase().contains("two"))
            .context("No draft cue contains 'two'")?;
        assert_eq!(cue, 1);
        draft_lines[cue] = "First corrected line.".into();

        // Save the draft, reject an occupied destination, and reopen with the source SRT.
        let dir = tempfile::tempdir()?;
        let saved = dir.path().join("first.srt");
        let first_srt = render(&draft_times, &draft_lines)?;
        save(&saved, &first_srt)?;
        assert!(save(&saved, &first_srt).is_err());
        let saved_text = fs::read_to_string(&saved)?;
        let (reopened_times, mut reopened_lines) = parse(&saved_text)?;
        assert_eq!(reopened_times, source_times);
        assert_eq!(parse(&source_text)?.1, source_lines);
        assert_eq!(reopened_lines[cue], "First corrected line.");
        assert_eq!(reopened_lines[0], draft_lines[0]);

        // Edit again without saving, then export the latest unsaved text.
        reopened_lines[cue] = "Second corrected line.".into();
        let latest_srt = render(&reopened_times, &reopened_lines)?;
        assert!(latest_srt.contains("Second corrected line."));
        assert!(!latest_srt.contains("First corrected line."));
        assert_eq!(reopened_times, source_times);
        assert_eq!(saved_text, fs::read_to_string(&saved)?);

        let selectable = dir.path().join("selectable.mkv");
        let burn = dir.path().join("burn.mkv");
        let control = dir.path().join("control.mkv");
        let options = settings::Export::default();
        export(&input, &selectable, &latest_srt, false, &options)?;
        export(&input, &burn, &latest_srt, true, &options)?;
        export(&input, &control, &first_srt, true, &options)?;
        assert!(export(&input, &selectable, &latest_srt, false, &options).is_err());
        assert!(export(&input, &burn, &latest_srt, true, &options).is_err());
        assert_eq!(input_bytes, fs::read(&input)?);

        // Selectable: video copied, both source audio tracks intact, English SRT
        // default and tagged eng, original timings and the second correction.
        let streams = probe(&selectable)?;
        assert_eq!(streams.len(), 4);
        let audio: Vec<_> = streams
            .iter()
            .filter(|stream| stream["codec_type"] == "audio")
            .collect();
        assert_eq!(audio.len(), 2);
        let source_audio: Vec<_> = input_streams
            .iter()
            .filter(|stream| stream["codec_type"] == "audio")
            .collect();
        for (before, after) in source_audio.iter().zip(&audio) {
            assert_eq!(before["codec_name"], after["codec_name"]);
            assert_eq!(before["tags"]["language"], after["tags"]["language"]);
            assert_eq!(before["tags"]["title"], after["tags"]["title"]);
        }
        assert_eq!(audio_hashes(&selectable)?, input_audio);
        assert_eq!(stream_hash(&selectable, "0:v:0")?, input_video);
        let subtitles: Vec<_> = streams
            .iter()
            .filter(|stream| stream["codec_type"] == "subtitle")
            .collect();
        assert_eq!(subtitles.len(), 1);
        assert_eq!(subtitles[0]["tags"]["language"], "eng");
        assert_eq!(subtitles[0]["tags"]["title"], "English");
        assert_eq!(subtitles[0]["disposition"]["default"], 1);
        let extracted = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&selectable)
            .args(["-map", "0:s:0", "-f", "srt", "-"])
            .output()?;
        assert!(extracted.status.success());
        let (out_times, out_lines) = parse(&String::from_utf8(extracted.stdout)?)?;
        assert_eq!(out_times, source_times);
        assert_eq!(out_lines, reopened_lines);

        // Burned-in: no separate subtitle stream, both audio tracks intact, text
        // only in the cue windows, and cue 2 changes from the first correction.
        let burned = probe(&burn)?;
        assert_eq!(burned.len(), 3);
        assert_eq!(
            burned
                .iter()
                .filter(|stream| stream["codec_type"] == "subtitle")
                .count(),
            0
        );
        assert_eq!(burned[0]["codec_type"], "video");
        assert_eq!(burned[0]["codec_name"], "h264");
        assert_eq!(audio_hashes(&burn)?, input_audio);

        let cue_one = frame(&burn, "0.75")?;
        let gap_one = frame(&burn, "1.25")?;
        let cue_two = frame(&burn, "1.6")?;
        let gap_two = frame(&burn, "1.95")?;
        assert_eq!(cue_one.len(), 320 * 240);
        assert!(!visible(&frame(&burn, "0.1")?));
        assert!(!visible(&gap_one));
        assert!(visible(&cue_one));
        assert!(visible(&cue_two));
        assert!(!visible(&gap_two));
        assert_eq!(frame(&control, "0.75")?, cue_one);
        assert_eq!(frame(&control, "1.95")?, gap_two);
        assert!(visible(&frame(&control, "1.6")?));
        assert_ne!(frame(&control, "1.6")?, cue_two);
        Ok(())
    }
}
