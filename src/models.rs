//! Model files are immutable, verified data, never executable downloads.
use anyhow::{Context, Result, bail, ensure};
use flate2::read::GzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

const MANIFEST: &str = include_str!("../assets/models.json");
const BASE: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve";
const MAX_MODEL: u64 = 64 * 1024 * 1024;
const MAX_UNCOMPRESSED: u64 = 256 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct Catalog {
    revision: String,
    pub shared: Vec<Asset>,
    pub packs: Vec<Pack>,
}
#[derive(Debug, Deserialize)]
pub struct Pack {
    pub name: String,
    pub languages: Vec<String>,
    pub asset: Asset,
}
#[derive(Debug, Deserialize)]
pub struct Asset {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}
impl Catalog {
    pub fn load() -> Result<Self> {
        let catalog: Self = serde_json::from_str(MANIFEST)?;
        for asset in catalog
            .shared
            .iter()
            .chain(catalog.packs.iter().map(|p| &p.asset))
        {
            asset.validate()?;
        }
        Ok(catalog)
    }
    pub fn pack(&self, language: &str) -> Result<&Pack> {
        self.packs
            .iter()
            .find(|p| p.languages.iter().any(|l| l == language))
            .with_context(|| format!("Unknown language code: {language}"))
    }
    pub fn languages(&self) -> BTreeMap<String, String> {
        let mut langs = BTreeMap::new();
        for p in &self.packs {
            for lang in &p.languages {
                langs.entry(lang.clone()).or_insert_with(|| p.name.clone());
            }
        }
        langs
    }
    pub fn ready(&self, root: &Path, lang: &str) -> bool {
        self.pack(lang).is_ok_and(|p| {
            self.shared
                .iter()
                .chain(std::iter::once(&p.asset))
                .all(|a| root.join(&a.file).is_file())
        })
    }
    pub fn install(&self, root: &Path, lang: &str, source: Option<&Path>) -> Result<()> {
        let pack = self.pack(lang)?;
        private_dir(root)?;
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(60))
            .timeout(Duration::from_secs(600))
            .build();
        for asset in self.shared.iter().chain(std::iter::once(&pack.asset)) {
            if asset.verified(root).is_ok() {
                continue;
            }
            if let Some(source) = source {
                let input = File::open(source.join(&asset.file)).context("Open imported model")?;
                asset.install_from(root, input)?;
            } else {
                let url = format!("{}/{}/models/{}", BASE, self.revision, asset.file);
                let res = agent
                    .get(&url)
                    .call()
                    .with_context(|| format!("Download {}", asset.file))?;
                asset.install_from(root, res.into_reader())?;
            }
        }
        Ok(())
    }
    pub fn recognize(&self, root: &Path, lang: &str, audio: &[f32]) -> Result<String> {
        let pack = self.pack(lang)?;
        if audio.is_empty() {
            return Ok(String::new());
        }
        let asr = pack.asset.unpack(root)?;
        let vad = self
            .shared
            .iter()
            .find(|a| a.file == "silero_vad.onnx.gz")
            .context("Missing VAD manifest")?
            .unpack(root)?;
        let para = self
            .shared
            .iter()
            .find(|a| a.file == "tinypar.tpar.gz")
            .context("Missing punctuation manifest")?
            .unpack(root)?;
        let mut models = tinyasr::Models::load(tinyasr::Files {
            asr: &asr,
            vad: &vad,
        })
        .map_err(anyhow::Error::msg)?;
        models.set_para(Some(&para)).map_err(anyhow::Error::msg)?;
        models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
        let mut session = tinyasr::Transcription::new(&models, lang, tinyasr::DEFAULT_BEAM)
            .map_err(anyhow::Error::msg)?;
        let mut result = String::new();
        for chunk in audio.chunks(80_000) {
            session.push(chunk);
            for words in session.by_ref() {
                append_words(&mut result, words);
            }
        }
        session.finish();
        for words in session {
            append_words(&mut result, words);
        }
        Ok(result.trim().to_owned())
    }
}
fn append_words(out: &mut String, words: Vec<tinyasr::Word>) {
    for word in words {
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
}

impl Asset {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.file.is_empty()
                && self.file.ends_with(".gz")
                && self
                    .file
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
            "Invalid model name"
        );
        ensure!(
            self.size > 0 && self.size <= MAX_MODEL,
            "Invalid model size"
        );
        ensure!(
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid SHA-256"
        );
        Ok(())
    }
    // Hash and decode the same bytes, preventing file replacement between check and use.
    fn verified(&self, root: &Path) -> Result<Vec<u8>> {
        self.validate()?;
        let path = root.join(&self.file);
        let mut bytes = Vec::new();
        File::open(&path)
            .with_context(|| format!("Missing {}", self.file))?
            .take(self.size + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 == self.size,
            "Model size mismatch: {}",
            self.file
        );
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == self.sha256,
            "SHA-256 mismatch: {}",
            self.file
        );
        Ok(bytes)
    }
    fn install_from(&self, root: &Path, reader: impl Read) -> Result<()> {
        self.validate()?;
        let mut temp = tempfile::NamedTempFile::new_in(root)?;
        let mut bytes = Vec::new();
        reader.take(self.size + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 == self.size,
            "Download size mismatch: {}",
            self.file
        );
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == self.sha256,
            "SHA-256 mismatch: {}",
            self.file
        );
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(root.join(&self.file))?;
        Ok(())
    }
    fn unpack(&self, root: &Path) -> Result<Vec<u8>> {
        let bytes = self.verified(root)?;
        let mut decoded = Vec::new();
        GzDecoder::new(&bytes[..])
            .take(MAX_UNCOMPRESSED + 1)
            .read_to_end(&mut decoded)?;
        ensure!(
            (decoded.len() as u64) <= MAX_UNCOMPRESSED,
            "Model decompression limit exceeded"
        );
        Ok(decoded)
    }
}
pub fn private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    ensure!(
        !fs::symlink_metadata(path)?.file_type().is_symlink(),
        "Refusing symlink directory"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
pub fn data_dir() -> Result<PathBuf> {
    let Some(home) = std::env::var_os("HOME") else {
        bail!("HOME not set");
    };
    let home = PathBuf::from(home);
    #[cfg(target_os = "macos")]
    let dir = home
        .join("Library/Application Support")
        .join("Local Dictation Rust");
    #[cfg(not(target_os = "macos"))]
    let dir = home.join(".local/share/local-dictation");
    private_dir(&dir)?;
    Ok(dir)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_is_valid() {
        let c = Catalog::load().unwrap();
        assert!(c.languages().contains_key("en"));
        assert!(c.languages().contains_key("hi"));
        assert!(c.languages().contains_key("ur"));
        assert!(c.pack("../evil").is_err());
        assert!(c.packs.len() >= 30);
    }
    #[test]
    fn bad_download_is_never_installed() {
        let dir = tempfile::tempdir().unwrap();
        let asset = Asset {
            file: "test.gz".into(),
            size: 3,
            sha256: format!("{:x}", Sha256::digest(b"abc")),
        };
        assert!(asset.install_from(dir.path(), &b"xyz"[..]).is_err());
        assert!(!dir.path().join("test.gz").exists());
        assert!(asset.install_from(dir.path(), &b"abcd"[..]).is_err());
        asset.install_from(dir.path(), &b"abc"[..]).unwrap();
        assert_eq!(asset.verified(dir.path()).unwrap(), b"abc");
        std::fs::write(dir.path().join("test.gz"), b"xbc").unwrap();
        assert!(asset.verified(dir.path()).is_err());
    }
}
