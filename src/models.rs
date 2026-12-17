use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

pub struct Model {
    pub name: &'static str,
    pub bytes: u64,
    hash: &'static str,
}

// SHA-256 and lengths from the upstream Hugging Face LFS manifest.
const REV: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";
pub const MODELS: &[Model] = &[
    Model {
        name: "tiny",
        bytes: 77691713,
        hash: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
    },
    Model {
        name: "base",
        bytes: 147951465,
        hash: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    Model {
        name: "small",
        bytes: 487601967,
        hash: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        name: "medium",
        bytes: 1533763059,
        hash: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
    },
    Model {
        name: "large-v3-turbo",
        bytes: 1624555275,
        hash: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    },
    Model {
        name: "large-v3",
        bytes: 3095033483,
        hash: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
    },
];

impl Model {
    fn verify_copy(
        &self,
        mut src: impl Read,
        mut dst: impl Write,
        progress: &AtomicU64,
    ) -> Result<()> {
        let mut hash = Sha256::new();
        let mut total = 0;
        let mut buf = [0; 65536];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            ensure!(total <= self.bytes, "Unexpected model size");
            hash.update(&buf[..n]);
            dst.write_all(&buf[..n])?;
            progress.store(total, Ordering::Relaxed);
        }
        ensure!(
            total == self.bytes && format!("{:x}", hash.finalize()) == self.hash,
            "Model length or SHA-256 mismatch"
        );
        Ok(())
    }

    pub fn download(&self, progress: &AtomicU64) -> Result<String> {
        let dir = dirs::data_local_dir()
            .context("Missing data folder")?
            .join("reeltext/models");
        fs::create_dir_all(&dir)?;
        let name = format!("ggml-{}.bin", self.name);
        let path = dir.join(&name);
        if path.try_exists()? {
            self.verify_copy(fs::File::open(&path)?, std::io::sink(), progress)
                .with_context(|| format!("Check existing file {}", path.display()))?;
        } else {
            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
            let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/{REV}/{name}");
            let response = reqwest::blocking::Client::builder()
                .https_only(true)
                .timeout(Duration::from_secs(3600))
                .build()?
                .get(url)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|e| e.without_url())?;
            self.verify_copy(response, &mut temp, progress)?;
            temp.persist_noclobber(&path)?;
        }
        Ok(path.to_string_lossy().into_owned())
    }
}

#[test]
fn reject_incomplete_or_corrupt_models() {
    let progress = AtomicU64::new(0);
    let model = Model {
        name: "test",
        bytes: 3,
        hash: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };
    for bytes in ["ab", "bad", "abcd", "abc"] {
        assert_eq!(
            model
                .verify_copy(bytes.as_bytes(), std::io::sink(), &progress)
                .is_ok(),
            bytes == "abc"
        );
    }
}
