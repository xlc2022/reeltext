use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const PROMPT: &str = "Translate Chinese or Japanese movie dialogue into concise, natural English subtitles. Keep character names consistent.";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub whisper: String,
    pub device: String,
    pub gpu: i32,
    pub threads: i32,
    pub base: String,
    pub model: String,
    pub prompt: String,
    pub ca: String,
    pub allow_http: bool,
    pub stored_for: String,
    pub use_env_key: bool,
    #[serde(skip)]
    pub key: String,
    pub export: Export,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            whisper: String::new(),
            device: "auto".into(),
            gpu: 0,
            threads: 0,
            base: String::new(),
            model: String::new(),
            prompt: PROMPT.into(),
            ca: String::new(),
            allow_http: false,
            stored_for: String::new(),
            key: String::new(),
            use_env_key: false,
            export: Export::default(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Export {
    pub directory: String,
    pub burn: bool,
    pub font: String,
    pub size: u8,
    pub color: [u8; 3],
    pub outline: u8,
    pub encoder: String,
    pub quality: u8,
}
impl Default for Export {
    fn default() -> Self {
        Self {
            directory: String::new(),
            burn: false,
            font: "Arial".into(),
            size: 20,
            color: [255; 3],
            outline: 2,
            encoder: "libx264".into(),
            quality: 18,
        }
    }
}

impl Export {
    pub fn filter(&self) -> Result<String> {
        ensure!(
            !self.font.trim().is_empty()
                && self
                    .font
                    .chars()
                    .all(|c| c.is_alphanumeric() || " -_.".contains(c)),
            "Use a font family name with letters, digits, spaces, hyphens, periods or underscores"
        );
        ensure!(
            matches!(self.encoder.as_str(), "libx264" | "libx265")
                && self.quality <= 51
                && self.size > 0,
            "Invalid burn-in settings"
        );
        let [r, g, b] = self.color;
        Ok(format!(
            "subtitles=english.srt:force_style='FontName={},FontSize={},PrimaryColour=&H00{b:02X}{g:02X}{r:02X},Outline={},OutlineColour=&H00000000,Shadow=0'",
            self.font.trim(),
            self.size,
            self.outline
        ))
    }
}

fn config_path() -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .context("No user configuration folder")?
        .join("reeltext/settings.toml"))
}

impl Settings {
    pub fn environment() -> Self {
        let var = |name| env::var(name).unwrap_or_default();
        Self {
            whisper: var("WHISPER_MODEL"),
            device: env::var("WHISPER_DEVICE").unwrap_or_else(|_| "auto".into()),
            base: var("OPENAI_BASE_URL"),
            model: var("OPENAI_MODEL"),
            use_env_key: !var("OPENAI_API_KEY").trim().is_empty()
                && !var("OPENAI_BASE_URL").is_empty(),
            allow_http: var("REELTEXT_ALLOW_HTTP") == "1",
            ca: var("OPENAI_CA"),
            ..Default::default()
        }
    }

    pub fn load() -> Result<Self> {
        let path = config_path()?;
        if !path.try_exists()? {
            return Ok(Self::environment());
        }
        toml::from_str(&fs::read_to_string(&path)?)
            .map_err(|_| anyhow::anyhow!("Invalid settings file {}", path.display()))
    }

    fn account(&self) -> Result<String> {
        let url = crate::translation::endpoint(&self.base, self.allow_http)?;
        Ok(format!("{:x}", Sha256::digest(url.as_str().as_bytes())))
    }

    fn entry(&self) -> Result<keyring::Entry> {
        keyring::Entry::new("Reeltext", &self.account()?)
            .context("Cannot open OS credential manager")
    }

    pub fn has_saved_key(&self) -> bool {
        !self.stored_for.is_empty() && self.account().is_ok_and(|v| v == self.stored_for)
    }

    pub fn api_key(&self) -> Result<Option<String>> {
        if !self.key.trim().is_empty() {
            return Ok(Some(self.key.trim().to_owned()));
        }
        if self.has_saved_key() {
            return Ok(Some(self.entry()?.get_password().context(
                "Cannot read saved key. Unlock your credential manager or enter a replacement.",
            )?));
        }
        if self.use_env_key && env::var("OPENAI_BASE_URL").as_deref() == Ok(self.base.as_str()) {
            return Ok(env::var("OPENAI_API_KEY")
                .ok()
                .filter(|v| !v.trim().is_empty()));
        }
        Ok(None)
    }

    pub fn save(mut self, remember: bool, forget: bool) -> Result<Self> {
        let path = config_path()?;
        self.persist(&path, remember, forget)?;
        Ok(self)
    }

    fn persist(&mut self, path: &Path, remember: bool, forget: bool) -> Result<()> {
        if !self.base.is_empty() {
            self.account()?;
        }
        ensure!(
            self.key.is_empty() || !self.base.is_empty(),
            "Enter the endpoint for this key"
        );
        self.export.filter()?;
        ensure!(
            self.export.directory.is_empty() || Path::new(&self.export.directory).is_dir(),
            "Output folder does not exist"
        );
        let dir = path.parent().context("Invalid configuration path")?;
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        if !self.key.trim().is_empty() {
            self.use_env_key = false;
            if remember {
                self.entry()?.set_password(self.key.trim()).context("Could not store the API key. Unlock your credential manager or turn off Remember key.")?;
                self.stored_for = self.account()?;
                self.key.clear();
            }
        }
        if forget {
            if self.has_saved_key() {
                match self.entry()?.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => {}
                    Err(e) => return Err(e.into()),
                }
            }
            self.stored_for.clear();
            self.use_env_key = false;
            self.key.clear();
        }
        tmp.write_all(toml::to_string_pretty(self)?.as_bytes())?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_never_writes_session_secret() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("prefs.toml");
        let mut s = Settings {
            base: "https://example.org/v1".into(),
            key: "mock-secret".into(),
            threads: 3,
            ..Default::default()
        };
        s.export.color = [15, 30, 255];
        s.persist(&path, false, false)?;
        let raw = fs::read_to_string(&path)?;
        assert!(!raw.contains("mock-secret"));
        let mut reopened: Settings = toml::from_str(&raw)?;
        assert_eq!(reopened.threads, 3);
        assert!(reopened.export.filter()?.contains("&H00FF1E0F"));
        assert!(reopened.api_key()?.is_none());
        reopened.stored_for = reopened.account()?;
        reopened.base = "https://other.org".into();
        assert!(!reopened.has_saved_key());
        reopened.export.font = "bad',movie=somefile".into();
        assert!(reopened.export.filter().is_err());
        Ok(())
    }
}
