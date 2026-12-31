# asr-adaptive (experimental)

An opt-in local Rust library for evaluating and adapting ASR context. The
first implementation ranks hotword phrases from explicit user feedback and
delivers them to TinyASR's existing decoder. It is **not** a new speech model,
an LLM, a training framework, or a guaranteed accuracy improvement.

## Library

```rust
use asr_adaptive::{Vocabulary, Recognizer, backend::TinyAsr};

fn recognize(
    model: &TinyAsr,
    pcm: &[f32],
) -> anyhow::Result<String> {
    let mut vocabulary = Vocabulary::new();
    vocabulary.add("Celery").map_err(anyhow::Error::msg)?;
    vocabulary.add("PostgreSQL").map_err(anyhow::Error::msg)?;

    // Feedback must be explicitly approved by the user.
    vocabulary.record_feedback("Celery", true).map_err(anyhow::Error::msg)?;
    let plan = vocabulary.plan(32, 1.3).map_err(anyhow::Error::msg)?;
    model.transcribe(pcm, "en", Some(&plan))
}
```

The `Recognizer` trait allows other adapters in future. `TinyAsr::from_bytes`
takes already verified, decompressed model and VAD bytes. For trusted packs,
use the pinned catalog and verification approach in the benchmark. Input is
16 kHz mono PCM in [-1, 1]. The core crate builds without the TinyASR backend
with `--no-default-features`.

The library has no model downloader, network calls, automatic keyboard
insertion, audio storage, or global correction replacements. Vocabulary and
feedback are in memory. Feedback changes selection rank, not neural weights;
TinyASR exposes one global bias score per explicit phrase list. At most 32
phrases are offered to the decoder; the score is limited to (0, 3]. A false
activation may suppress a phrase. This is a simple baseline policy, not a
validated personalization algorithm.

## Run the benchmark

From the repository root, install the matching pack through the app or CLI:

```sh
cargo run --locked --release -p local-dictation -- download en
```

The model directory on macOS is
`~/Library/Application Support/Local Dictation Rust/models`. On other
platforms it is `~/.local/share/local-dictation/models`. The benchmark checks
the bundled catalog's SHA-256 and compressed size before decoding model
bytes. Models are loaded once and no network is used during evaluation.

Create a dataset JSON file with consented local recordings, e.g.:

```json
{
  "vocabulary": ["Celery", "PostgreSQL"],
  "feedback": [{"phrase": "Celery", "wanted": true}],
  "cases": [
    {"audio": "technical.wav", "reference": "Restart the Celery worker."},
    {"audio": "ordinary.wav", "reference": "Check the salary report."}
  ]
}
```

Recordings must be real, separately captured WAVs (16 kHz mono, PCM16 or
float32, at most 120 seconds each). The example only defines the schema;
no audio is bundled. Relative audio paths are relative to the dataset file.
Feedback is optional, should come from a separate calibration set, and must
not be derived from held-out references. Give the same vocabulary to all test
cases, including negative examples such as ordinary speech.

```sh
cargo run --locked --release -p asr-adaptive --bin asr-bench -- \
  benchmark "$HOME/Library/Application Support/Local Dictation Rust/models" \
  en /path/to/dataset.json 1.3
```

The command emits JSON comparing the same audio with no bias versus our
selected phrases. Results include corpus word error rate, exact vocabulary
occurrence recall, extra occurrences, inference milliseconds and real-time
factor. It does not emit audio or transcripts. Model loading is excluded
from inference time, and pass order alternates by case. This is not a
controlled hardware benchmark: run multiple repetitions and record hardware,
model revision and dataset details for comparisons. It uses full-context
TinyASR and Silero VAD, without the desktop app's optional paragraph splitter.

You can also test scoring without downloading a model:

```sh
cargo run --locked -p asr-adaptive --bin asr-bench -- \
  score crates/asr-adaptive/fixtures/transcripts.json
cargo test --locked -p asr-adaptive
```

The fixture is **synthetic text**, not a result of ASR inference. Scoring uses
case-insensitive whitespace tokenization with ASCII boundary punctuation
removed except code symbols (+, #, _, -, $); internal identifier punctuation is retained. WER is total
Levenshtein edits / reference words (can exceed 100%). Term recall compares
exact phrase occurrence counts, not aligned positions; extra terms count
hypothesis occurrences beyond reference occurrences, a proxy for false
activations. Phrase overlaps may count separately. Undefined rates are JSON
`null`. These metrics are not appropriate for every language/script without
a language-specific tokenizer.

## Contribution boundaries

- Keep tests local, deterministic and free of model downloads in CI.
- Use explicit consent, separate calibration and held-out evaluation, and
  avoid recording secrets or private data. Never add personal audio to this repo.
- Compare bias against the no-bias baseline on both target and ordinary speech.
- Prefer measurable improvements over additional features. Publish no claims
  of improvement without data, including false-activation measurements.
- Phonetic matching, durable correction memory, automatic score calibration,
  other model adapters and mobile/Python bindings are future work.

The crate is private to this Cargo workspace (`publish = false`) until its API
and packaging are ready. It is not wired into Local Dictation's live UI.
