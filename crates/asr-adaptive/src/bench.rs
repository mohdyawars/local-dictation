//! Local, opt-in benchmark. Dataset and model paths are supplied by the caller.
use anyhow::{Context, Result, bail, ensure};
use asr_adaptive::{Metrics, Recognizer, Vocabulary, backend::TinyAsr, evaluate};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::Instant,
};

const MAX_DATASET: u64 = 2 * 1024 * 1024;
const MAX_SAMPLES: u32 = 16_000 * 120;
const MODEL_MANIFEST: &str = include_str!("../../../assets/models.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dataset {
    vocabulary: Vec<String>,
    #[serde(default)]
    feedback: Vec<Feedback>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feedback {
    phrase: String,
    wanted: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    reference: String,
    audio: Option<PathBuf>,
    hypothesis: Option<String>,
}

#[derive(Serialize, Default)]
struct Report {
    metrics: Metrics,
    inference_ms: f64,
    audio_seconds: f64,
}
impl Report {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "metrics": self.metrics,
            "word_error_rate": self.metrics.word_error_rate(),
            "term_recall": self.metrics.term_recall(),
            "inference_ms": self.inference_ms,
            "audio_seconds": self.audio_seconds,
            "real_time_factor": (self.audio_seconds > 0.0).then(|| self.inference_ms / (1000.0 * self.audio_seconds)),
        })
    }
    fn add(
        &mut self,
        reference: &str,
        hypothesis: &str,
        terms: &[&str],
        elapsed_ms: f64,
        seconds: f64,
    ) -> Result<()> {
        ensure!(
            hypothesis.len() <= 16_384,
            "Hypothesis exceeds scoring limit"
        );
        self.metrics
            .accumulate(&evaluate(reference, hypothesis, terms));
        self.inference_ms += elapsed_ms;
        self.audio_seconds += seconds;
        Ok(())
    }
}

fn read_dataset(path: &Path) -> Result<Dataset> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_DATASET + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_DATASET,
        "Dataset file exceeds size limit"
    );
    let dataset: Dataset = serde_json::from_slice(&bytes)?;
    ensure!(
        !dataset.cases.is_empty() && dataset.cases.len() <= 1000,
        "Dataset requires 1–1000 cases"
    );
    ensure!(
        dataset.vocabulary.len() <= 256 && dataset.feedback.len() <= 4096,
        "Dataset vocabulary or feedback exceeds limit"
    );
    ensure!(
        dataset.cases.iter().all(|c| c.reference.len() <= 16_384),
        "Reference exceeds scoring limit"
    );
    Ok(dataset)
}

fn vocabulary(ds: &Dataset) -> Result<Vocabulary> {
    let mut vocabulary = Vocabulary::new();
    for term in &ds.vocabulary {
        vocabulary.add(term).map_err(anyhow::Error::msg)?;
    }
    for feedback in &ds.feedback {
        ensure!(
            ds.vocabulary
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&feedback.phrase)),
            "Feedback must refer to a registered vocabulary phrase"
        );
        vocabulary
            .record_feedback(&feedback.phrase, feedback.wanted)
            .map_err(anyhow::Error::msg)?;
    }
    Ok(vocabulary)
}

fn score(path: &Path) -> Result<serde_json::Value> {
    let ds = read_dataset(path)?;
    // Validate vocabulary even though scoring doesn't use a decoder.
    vocabulary(&ds)?;
    let terms: Vec<_> = ds.vocabulary.iter().map(String::as_str).collect();
    let mut report = Report::default();
    for c in &ds.cases {
        ensure!(
            c.audio.is_none(),
            "Score mode expects supplied hypotheses, not audio"
        );
        let hypothesis = c.hypothesis.as_deref().context("Missing hypothesis")?;
        report.add(&c.reference, hypothesis, &terms, 0.0, 0.0)?;
    }
    Ok(report.json())
}

#[derive(Deserialize)]
struct Catalog {
    shared: Vec<Asset>,
    packs: Vec<Pack>,
}
#[derive(Deserialize)]
struct Pack {
    languages: Vec<String>,
    asset: Asset,
}
#[derive(Deserialize)]
struct Asset {
    file: String,
    size: u64,
    sha256: String,
}

fn verified_unpack(root: &Path, asset: &Asset) -> Result<Vec<u8>> {
    // Only compiled-in manifest names, sizes, and digests are accepted.
    let mut bytes = Vec::new();
    File::open(root.join(&asset.file))
        .with_context(|| format!("Missing verified model pack: {}", asset.file))?
        .take(asset.size + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == asset.size && format!("{:x}", Sha256::digest(&bytes)) == asset.sha256,
        "Model integrity check failed: {}",
        asset.file
    );
    let mut decoded = Vec::new();
    const MAX_DECODED: u64 = 256 * 1024 * 1024;
    GzDecoder::new(&bytes[..])
        .take(MAX_DECODED + 1)
        .read_to_end(&mut decoded)?;
    ensure!(
        decoded.len() as u64 <= MAX_DECODED,
        "Model decompression limit exceeded"
    );
    Ok(decoded)
}

fn load_model(root: &Path, language: &str) -> Result<TinyAsr> {
    let catalog: Catalog = serde_json::from_str(MODEL_MANIFEST)?;
    let pack = catalog
        .packs
        .iter()
        .find(|p| p.languages.iter().any(|l| l == language))
        .context("Unsupported language")?;
    let vad = catalog
        .shared
        .iter()
        .find(|a| a.file == "silero_vad.onnx.gz")
        .context("Missing VAD manifest")?;
    TinyAsr::from_bytes(
        &verified_unpack(root, &pack.asset)?,
        &verified_unpack(root, vad)?,
    )
}

fn read_wav(path: &Path) -> Result<Vec<f32>> {
    let mut reader =
        hound::WavReader::open(path).with_context(|| format!("Open WAV: {}", path.display()))?;
    let spec = reader.spec();
    ensure!(
        spec.channels == 1 && spec.sample_rate == 16_000 && reader.duration() <= MAX_SAMPLES,
        "Expected mono 16 kHz WAV of at most 120 seconds"
    );
    let pcm = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .map(|s| s.map(|v| v as f32 / 32768.0))
            .collect::<Result<Vec<_>, _>>()?,
        (hound::SampleFormat::Float, 32) => {
            reader.samples::<f32>().collect::<Result<Vec<_>, _>>()?
        }
        _ => bail!("Expected 16-bit PCM or 32-bit float WAV"),
    };
    ensure!(!pcm.is_empty(), "Empty WAV");
    Ok(pcm)
}

fn benchmark(
    models: &Path,
    language: &str,
    path: &Path,
    bias_score: f32,
) -> Result<serde_json::Value> {
    let ds = read_dataset(path)?;
    let plan = vocabulary(&ds)?
        .plan(32, bias_score)
        .map_err(anyhow::Error::msg)?;
    let terms: Vec<_> = ds.vocabulary.iter().map(String::as_str).collect();
    let model = load_model(models, language)?;
    let mut baseline = Report::default();
    let mut adapted = Report::default();
    for (i, c) in ds.cases.iter().enumerate() {
        ensure!(
            c.hypothesis.is_none(),
            "Benchmark mode expects audio, not supplied hypotheses"
        );
        let audio = c.audio.as_ref().context("Missing audio path")?;
        let pcm = read_wav(&path.parent().unwrap_or(Path::new(".")).join(audio))?;
        let seconds = pcm.len() as f64 / 16_000.0;
        // Alternate order to reduce systematic warm-cache bias.
        for biased in if i % 2 == 0 {
            [false, true]
        } else {
            [true, false]
        } {
            let start = Instant::now();
            let text = model.transcribe(&pcm, language, biased.then_some(&plan))?;
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let report = if biased { &mut adapted } else { &mut baseline };
            report.add(&c.reference, &text, &terms, ms, seconds)?;
        }
    }
    Ok(serde_json::json!({
        "cases": ds.cases.len(), "language": language,
        "selected_phrase_count": plan.phrases().len(), "bias_score": plan.score(),
        "baseline": baseline.json(), "adapted": adapted.json(),
    }))
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let report = match args.as_slice() {
        [command, path] if command == "score" => score(Path::new(path))?,
        [command, models, lang, path] if command == "benchmark" => {
            benchmark(Path::new(models), lang, Path::new(path), 1.3)?
        }
        [command, models, lang, path, value] if command == "benchmark" => {
            benchmark(Path::new(models), lang, Path::new(path), value.parse()?)?
        }
        [arg] if arg == "--help" || arg == "-h" => {
            println!(
                "asr-bench score DATASET.json\nasr-bench benchmark VERIFIED_MODEL_DIR LANG DATASET.json [BIAS_SCORE]"
            );
            return Ok(());
        }
        _ => bail!("Invalid arguments; use --help"),
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("asr-bench: {e:#}");
        std::process::exit(1)
    }
}
