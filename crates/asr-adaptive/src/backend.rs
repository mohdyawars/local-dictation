//! Adapter for the repository's pinned TinyASR engine.
use crate::{BiasPlan, Recognizer};
use anyhow::{Result, ensure};

pub struct TinyAsr {
    models: tinyasr::Models,
}

impl TinyAsr {
    /// Model bytes must come from a trusted, verified source. This adapter
    /// does not download files or authenticate arbitrary model bytes.
    pub fn from_bytes(asr: &[u8], vad: &[u8]) -> Result<Self> {
        let mut models =
            tinyasr::Models::load(tinyasr::Files { asr, vad }).map_err(anyhow::Error::msg)?;
        models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
        Ok(Self { models })
    }

    /// Optionally enable TinyPar with trusted, verified, decompressed model bytes.
    /// Without this step the paragraph splitter is disabled.
    pub fn with_paragraph_model(mut self, para: &[u8]) -> Result<Self> {
        ensure!(!para.is_empty(), "Empty paragraph model");
        self.models
            .set_para(Some(para))
            .map_err(anyhow::Error::msg)?;
        Ok(self)
    }
}

impl Recognizer for TinyAsr {
    fn transcribe(&self, audio: &[f32], language: &str, bias: Option<&BiasPlan>) -> Result<String> {
        ensure!(
            audio
                .iter()
                .all(|v| v.is_finite() && (-1.0..=1.0).contains(v)),
            "Invalid PCM"
        );
        let mut session =
            tinyasr::Transcription::new(&self.models, language, tinyasr::DEFAULT_BEAM)
                .map_err(anyhow::Error::msg)?;
        if let Some(bias) = bias {
            let phrases: Vec<_> = bias.phrases().iter().map(String::as_str).collect();
            session.set_context_phrases(&phrases, bias.score());
        }
        let mut result = String::new();
        let mut append = |words: Vec<tinyasr::Word>| {
            for w in words {
                if !result.is_empty() && !w.join {
                    result.push(' ');
                }
                result.push_str(&w.text);
            }
        };
        for chunk in audio.chunks(80_000) {
            session.push(chunk);
            for words in session.by_ref() {
                append(words);
            }
        }
        session.finish();
        for words in session {
            append(words);
        }
        Ok(result.trim().to_owned())
    }
}
