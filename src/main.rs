use anyhow::{Context, Result, ensure};
use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use std::{env, fs, io::Write, path::Path, process::Command};

mod desktop;
mod models;
mod settings;
use settings::Settings;
mod transcription;
mod translation;
mod video;
use transcription::Transcriber;
use translation::Translator;

fn parse(input: &str) -> Result<(Vec<String>, Vec<String>)> {
    let normalized = input.replace("\r\n", "\n");
    let mut times = Vec::new();
    let mut dialogue = Vec::new();
    for block in normalized
        .trim_start_matches('\u{feff}')
        .split("\n\n")
        .filter(|b| !b.trim().is_empty())
    {
        let mut lines = block.trim().lines();
        lines
            .next()
            .context("Missing cue number")?
            .parse::<usize>()?;
        let time = lines
            .next()
            .filter(|t| t.contains(" --> "))
            .context("Expected SRT timing")?;
        let line = lines.collect::<Vec<_>>().join("\n");
        ensure!(!line.trim().is_empty(), "Empty cue at {time}");
        times.push(time.to_owned());
        dialogue.push(line);
    }
    ensure!(!times.is_empty(), "No subtitles found");
    Ok((times, dialogue))
}

fn subtitles(input: &str, translate: impl Fn(&[String]) -> Result<Value>) -> Result<String> {
    let (times, dialogue) = parse(input)?;
    let mut output = String::new();
    let mut i = 0;
    for batch in dialogue.chunks(16) {
        let translated: Vec<String> = serde_json::from_value(translate(batch)?)?;
        ensure!(
            translated.len() == batch.len(),
            "Wrong translation count near cue {}",
            i + 1
        );
        for line in translated {
            let text = line.split_whitespace().collect::<Vec<_>>().join(" ");
            ensure!(!text.is_empty(), "Empty translation at cue {}", i + 1);
            output.push_str(&format!("{}\n{}\n{text}\n\n", i + 1, times[i]));
            i += 1;
        }
    }
    Ok(output)
}

fn main() -> Result<()> {
    if env::args_os().len() == 1 {
        return desktop::run();
    }
    let args: Vec<_> = env::args().skip(1).collect();
    ensure!(
        args.len() >= 2 && matches!(args[0].as_str(), "ja" | "zh" | "auto"),
        "Usage: reeltext ja|zh|auto FILE [FILE ...]"
    );
    let config = Settings::environment();
    let mut host = None;
    let mut whisper = None;
    for file in &args[1..] {
        let input = Path::new(file).canonicalize()?;
        let output = input.with_extension("en.srt");
        if output.try_exists()? {
            eprintln!("Skipping existing {}", output.display());
            continue;
        }
        let llm = match &host {
            Some(client) => client,
            None => host.insert(Translator::new(&config)?),
        };
        let source = if input
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("srt"))
        {
            fs::read_to_string(&input)?
        } else {
            let recognizer = match &whisper {
                Some(ctx) => ctx,
                None => whisper.insert(Transcriber::new(&config)?),
            };
            recognizer.transcribe(&input, &args[0])?
        };
        let english =
            subtitles(&source, |lines| llm.translate(lines)).with_context(|| file.clone())?;
        let mut temp = tempfile::NamedTempFile::new_in(input.parent().context("Expected file")?)?;
        temp.write_all(english.as_bytes())?;
        temp.persist_noclobber(&output)?;
        println!("{}", output.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = "1\r\n00:00:01,000 --> 00:00:02,000\r\n你好\r\n\r\n";
    #[test]
    fn timing_and_batches() {
        let s = subtitles(&SAMPLE.repeat(17), |lines| {
            assert!(lines.len() <= 16);
            assert_eq!(lines[0], "你好");
            Ok(json!(vec!["Hello"; lines.len()]))
        })
        .unwrap();
        assert!(s.ends_with("17\n00:00:01,000 --> 00:00:02,000\nHello\n\n"));
    }
    #[test]
    fn rejects_missing_or_blank_translation() {
        for reply in [json!([]), json!([" "]), json!([1])] {
            assert!(subtitles(SAMPLE, |_| Ok(reply.clone())).is_err());
        }
    }
}
