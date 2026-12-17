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
}
