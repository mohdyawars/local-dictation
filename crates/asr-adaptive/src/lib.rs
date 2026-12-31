//! Opt-in, local vocabulary adaptation and ASR evaluation.
//! No automatic transcript rewriting or model training is performed.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

mod unicode_punctuation;

#[cfg(feature = "tinyasr-backend")]
pub mod backend;

/// Implementations accept 16 kHz mono PCM with samples in [-1, 1].
pub trait Recognizer {
    fn transcribe(
        &self,
        audio: &[f32],
        language: &str,
        bias: Option<&BiasPlan>,
    ) -> anyhow::Result<String>;
}

const MAX_TERMS: usize = 4096;
const MAX_PHRASES: usize = 32;
const MAX_PHRASE_BYTES: usize = 256;

#[derive(Debug, Default)]
pub struct Vocabulary {
    entries: BTreeMap<String, Entry>,
    next_order: usize,
}

#[derive(Debug)]
struct Entry {
    phrase: String,
    personal: bool,
    order: usize,
    // A new phrase starts at one; explicit feedback changes its rank.
    weight: i16,
}

/// A ranked list for an ASR decoder with a single shared bias score.
#[derive(Debug, PartialEq)]
pub struct BiasPlan {
    phrases: Vec<String>,
    score: f32,
}

impl BiasPlan {
    pub fn phrases(&self) -> &[String] {
        &self.phrases
    }
    pub fn score(&self) -> f32 {
        self.score
    }
}

impl Vocabulary {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a personal phrase. Repeated registration is idempotent;
    /// registering a pack phrase explicitly promotes it to personal priority.
    pub fn add(&mut self, phrase: &str) -> Result<(), &'static str> {
        self.register(phrase, true)
    }

    /// Register a lower-priority phrase from a vocabulary pack.
    pub fn add_pack_phrase(&mut self, phrase: &str) -> Result<(), &'static str> {
        self.register(phrase, false)
    }

    /// Check registration using exactly the same normalization as feedback.
    pub fn contains(&self, phrase: &str) -> Result<bool, &'static str> {
        let (_, key) = normalize_phrase(phrase)?;
        Ok(self.entries.contains_key(&key))
    }

    fn register(&mut self, phrase: &str, personal: bool) -> Result<(), &'static str> {
        let (phrase, key) = normalize_phrase(phrase)?;
        if let Some(entry) = self.entries.get_mut(&key) {
            if personal && !entry.personal {
                entry.personal = true;
                entry.phrase = phrase;
                entry.order = self.next_order;
                self.next_order += 1;
            }
            return Ok(());
        }
        if self.entries.len() >= MAX_TERMS {
            return Err("vocabulary limit exceeded");
        }
        self.entries.insert(
            key,
            Entry {
                phrase,
                personal,
                order: self.next_order,
                weight: 1,
            },
        );
        self.next_order += 1;
        Ok(())
    }

    /// Only call with user-approved feedback. Negative feedback can suppress
    /// a phrase; positive feedback can restore it. Existing pack entries retain
    /// their tier; unknown phrases are registered as personal. No text is rewritten.
    pub fn record_feedback(&mut self, phrase: &str, wanted: bool) -> Result<(), &'static str> {
        let (_, key) = normalize_phrase(phrase)?;
        if !self.entries.contains_key(&key) {
            self.add(phrase)?;
        }
        let entry = self.entries.get_mut(&key).expect("registered phrase");
        entry.weight = (entry.weight + if wanted { 1 } else { -1 }).clamp(-16, 16);
        Ok(())
    }

    /// Select at most 32 phrases: personal first, then feedback weight,
    /// then registration order within each tier. The score is a bounded global decoder
    /// parameter, not a learned probability or individual term weight.
    pub fn plan(&self, limit: usize, score: f32) -> Result<BiasPlan, &'static str> {
        if limit > MAX_PHRASES {
            return Err("phrase limit exceeds 32");
        }
        if !score.is_finite() || score <= 0.0 || score > 3.0 {
            return Err("bias score must be finite and in (0, 3]");
        }
        let mut entries: Vec<_> = self.entries.values().filter(|e| e.weight > 0).collect();
        entries.sort_by(|a, b| {
            b.personal
                .cmp(&a.personal)
                .then_with(|| b.weight.cmp(&a.weight))
                .then_with(|| a.order.cmp(&b.order))
        });
        Ok(BiasPlan {
            phrases: entries
                .into_iter()
                .take(limit)
                .map(|e| e.phrase.clone())
                .collect(),
            score,
        })
    }
}

fn normalize_phrase(phrase: &str) -> Result<(String, String), &'static str> {
    if phrase.len() > MAX_PHRASE_BYTES || phrase.chars().any(char::is_control) {
        return Err("invalid phrase");
    }
    let phrase = phrase.split_whitespace().collect::<Vec<_>>().join(" ");
    if phrase.is_empty() {
        return Err("empty phrase");
    }
    let key = phrase.to_lowercase();
    Ok((phrase, key))
}

/// Case-insensitive word edit distance and exact phrase occurrence counts.
/// Unicode punctuation and most ASCII punctuation at word boundaries are ignored; code symbols
/// such as +, #, _, -, and $ are retained; internal punctuation (e.g.
/// Cargo.lock and snake_case) is preserved. This is not semantic or phonetic scoring.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Metrics {
    pub reference_words: usize,
    pub word_errors: usize,
    pub expected_terms: usize,
    pub matched_terms: usize,
    pub extra_terms: usize,
}

impl Metrics {
    pub fn accumulate(&mut self, other: &Self) {
        self.reference_words += other.reference_words;
        self.word_errors += other.word_errors;
        self.expected_terms += other.expected_terms;
        self.matched_terms += other.matched_terms;
        self.extra_terms += other.extra_terms;
    }

    /// None represents an undefined rate, e.g. an empty reference corpus.
    pub fn word_error_rate(&self) -> Option<f64> {
        (self.reference_words > 0).then(|| self.word_errors as f64 / self.reference_words as f64)
    }

    pub fn term_recall(&self) -> Option<f64> {
        (self.expected_terms > 0).then(|| self.matched_terms as f64 / self.expected_terms as f64)
    }
}

fn tokens(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| {
                if c.is_ascii() {
                    c.is_ascii_punctuation() && !matches!(c, '_' | '+' | '#' | '-' | '$')
                } else {
                    unicode_punctuation::is_punctuation(c)
                }
            })
        })
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn distance(a: &[String], b: &[String]) -> usize {
    // Levenshtein distance, O(min(n,m)) working memory.
    if a.len() < b.len() {
        return distance(b, a);
    }
    let mut row: Vec<_> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let old = row[j + 1];
            row[j + 1] = (old + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(x != y));
            diagonal = old;
        }
    }
    row[b.len()]
}

/// Exact occurrence counts for a specific set of vocabulary phrases.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct TermMetrics {
    pub expected_terms: usize,
    pub matched_terms: usize,
    pub extra_terms: usize,
}

impl TermMetrics {
    pub fn accumulate(&mut self, other: &Self) {
        self.expected_terms += other.expected_terms;
        self.matched_terms += other.matched_terms;
        self.extra_terms += other.extra_terms;
    }

    pub fn term_recall(&self) -> Option<f64> {
        (self.expected_terms > 0).then(|| self.matched_terms as f64 / self.expected_terms as f64)
    }
}

pub fn evaluate(reference: &str, hypothesis: &str, terms: &[&str]) -> Metrics {
    let a = tokens(reference);
    let b = tokens(hypothesis);
    let t = count_terms(&a, &b, terms);
    Metrics {
        reference_words: a.len(),
        word_errors: distance(&a, &b),
        expected_terms: t.expected_terms,
        matched_terms: t.matched_terms,
        extra_terms: t.extra_terms,
    }
}

/// Score terms independently from word edit distance, e.g. for the subset
/// offered to a decoder.
pub fn evaluate_terms(reference: &str, hypothesis: &str, terms: &[&str]) -> TermMetrics {
    count_terms(&tokens(reference), &tokens(hypothesis), terms)
}

fn count_terms(a: &[String], b: &[String], terms: &[&str]) -> TermMetrics {
    let mut m = TermMetrics::default();
    let unique: BTreeSet<_> = terms
        .iter()
        .map(|t| tokens(t))
        .filter(|t| !t.is_empty())
        .collect();
    for phrase in unique {
        let wanted = a.windows(phrase.len()).filter(|w| *w == phrase).count();
        let actual = b.windows(phrase.len()).filter(|w| *w == phrase).count();
        m.expected_terms += wanted;
        m.matched_terms += wanted.min(actual);
        m.extra_terms += actual.saturating_sub(wanted);
    }
    m
}
