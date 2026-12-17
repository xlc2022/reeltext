use anyhow::{Context, Result, ensure};
use std::{fs::File, io::Read, path::Path, process::Command};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub struct Transcriber(WhisperContext, i32);

pub fn gpu_backend() -> Option<&'static str> {
    if cfg!(feature = "vulkan") {
        Some("Vulkan")
    } else if cfg!(feature = "cuda") {
        Some("CUDA")
    } else if cfg!(feature = "metal") {
        Some("Metal")
    } else {
        None
    }
}

impl Transcriber {
    pub fn new(config: &crate::Settings) -> Result<Self> {
        // Native debug output can contain every word of the transcript.
        whisper_rs::install_logging_hooks();
        ensure!(
            !config.whisper.is_empty(),
            "Choose a Whisper model in Settings or set WHISPER_MODEL"
        );
        let model = &config.whisper;
        let mut options = WhisperContextParameters::default();
        ensure!(
            (0..=128).contains(&config.threads) && config.gpu >= 0,
            "Invalid device or thread count"
        );
        options.gpu_device(config.gpu);
        match config.device.as_str() {
            "auto" => {}
            "cpu" => {
                options.use_gpu(false);
            }
            name if Some(name) == gpu_backend() => {
                options.use_gpu(true);
            }
            name => anyhow::bail!("{name} is unavailable in this build. Select Auto or CPU."),
        }
        let ctx = WhisperContext::new_with_params(Path::new(&model), options)
            .context("Cannot load local model. Check WHISPER_MODEL")?;
        ensure!(
            ctx.is_multilingual(),
            "Choose a multilingual Whisper model for Chinese and Japanese"
        );
        Ok(Self(ctx, config.threads))
    }

    pub fn transcribe(&self, input: &Path, lang: &str) -> Result<String> {
        let samples = decode(input, None)?;
        self.recognize(&samples, lang)
    }

    pub fn benchmark(&self, input: &Path) -> Result<String> {
        let samples = decode(input, Some(30))?;
        let duration = samples.len() as f64 / 16000.;
        let start = std::time::Instant::now();
        self.recognize(&samples, "auto")?;
        let elapsed = start.elapsed().as_secs_f64();
        Ok(format!(
            "{duration:.1} s of audio in {elapsed:.1} s  ·  {:.2}× real time (inference only)",
            duration / elapsed
        ))
    }

    fn recognize(&self, samples: &[f32], lang: &str) -> Result<String> {
        let mut state = self.0.create_state()?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        if self.1 > 0 {
            params.set_n_threads(self.1);
        }
        params.set_language(Some(lang));
        params.set_translate(false);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        state
            .full(params, samples)
            .context("Local Whisper transcription failed")?;

        let mut times = Vec::new();
        let mut text = Vec::new();
        for segment in state.as_iter() {
            let line = segment
                .to_str_lossy()?
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if line.is_empty() {
                continue;
            }
            let start = segment.start_timestamp();
            let end = segment.end_timestamp();
            ensure!(start >= 0 && end >= start, "Invalid Whisper segment timing");
            times.push(format!("{} --> {}", timestamp(start), timestamp(end)));
            text.push(line);
        }
        ensure!(!text.is_empty(), "Whisper detected no dialogue");
        crate::video::render(&times, &text)
    }
}

// whisper.cpp reports centiseconds. SRT uses hours, minutes, seconds and milliseconds.
fn timestamp(cs: i64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        cs / 360000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100 * 10
    )
}

fn decode(input: &Path, limit: Option<u32>) -> Result<Vec<f32>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("audio.pcm");
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-loglevel", "error", "-i"])
        .arg(input);
    if let Some(n) = limit {
        cmd.arg("-t").arg(n.to_string());
    }
    let status = cmd
        .args(["-map", "0:a:0", "-ac", "1", "-ar", "16000", "-f", "s16le"])
        .arg(&path)
        .status()
        .context("Cannot start FFmpeg")?;
    ensure!(
        status.success(),
        "FFmpeg could not decode the first audio track"
    );
    let mut file = File::open(path)?;
    let bytes = file.metadata()?.len();
    ensure!(
        bytes > 0 && bytes % 2 == 0 && bytes / 2 <= i32::MAX as u64,
        "Empty, truncated or oversized audio"
    );
    // Only the normalized samples need to stay in memory during inference.
    let mut samples = Vec::new();
    samples
        .try_reserve_exact((bytes / 2) as usize)
        .context("Not enough memory for decoded audio")?;
    let mut block = [0u8; 32768];
    let mut left = bytes;
    while left > 0 {
        let n = left.min(block.len() as u64) as usize;
        file.read_exact(&mut block[..n])?;
        samples.extend(
            block[..n]
                .chunks_exact(2)
                .map(|v| i16::from_le_bytes([v[0], v[1]]) as f32 / 32768.0),
        );
        left -= n as u64;
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires FFmpeg"]
    fn decodes_the_first_track_to_normalized_mono() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let input = dir.path().join("sample.mka");
        let mut cmd = Command::new("ffmpeg");
        let status = cmd
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=-0.5:d=1.5:s=48000",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=0.75:d=1.5:s=48000",
                "-map",
                "0:a",
                "-map",
                "1:a",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&input)
            .status()?;
        assert!(status.success());
        let audio = decode(&input, None)?;
        assert_eq!(audio.len(), 24000);
        assert!(audio.iter().all(|v| (v + 0.5).abs() < 0.001));
        Ok(())
    }

    #[test]
    fn whisper_times_are_centiseconds() {
        assert_eq!(timestamp(0), "00:00:00,000");
        assert_eq!(timestamp(359999), "00:59:59,990");
        assert_eq!(timestamp(1080001), "03:00:00,010");
    }
}
