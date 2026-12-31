//! Speech recognition and the model cache. The only code that calls the speech engine.
use crate::models::Catalog;
use anyhow::{Context, Result};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const IDLE_LIMIT: Duration = Duration::from_secs(5 * 60);

pub struct Engine {
    catalog: Arc<Catalog>,
    cache: ModelCache<tinyasr::Models>,
}

impl Engine {
    pub fn new(catalog: Arc<Catalog>, root: PathBuf) -> Self {
        let packs = catalog.clone();
        let cache = ModelCache::new(
            move |pack_file| load(&packs, &root, pack_file),
            Instant::now,
        );
        Self { catalog, cache }
    }

    pub fn transcribe(&self, language: &str, audio: &[f32]) -> Result<String> {
        let pack = self.catalog.pack(language)?;
        if audio.is_empty() {
            return Ok(String::new());
        }
        let models = self.cache.get(&pack.asset.file)?;
        let started = Instant::now();
        let mut session = tinyasr::Transcription::new(&models, language, tinyasr::DEFAULT_BEAM)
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
        report_timing("recognition", started);
        Ok(result.trim().to_owned())
    }

    /// Loads the language's models on a background thread. A failure is left for
    /// `transcribe` to report.
    pub fn preload(self: &Arc<Self>, language: &str) {
        let Ok(pack) = self.catalog.pack(language) else {
            return;
        };
        let (engine, pack_file) = (self.clone(), pack.asset.file.clone());
        std::thread::spawn(move || drop(engine.cache.get(&pack_file)));
    }

    /// Drops cached models that the language does not use.
    pub fn select(&self, language: &str) {
        if let Ok(pack) = self.catalog.pack(language) {
            self.cache.retain(&pack.asset.file);
        }
    }

    /// Drops any cached models, so the next use reads and checks the files again.
    pub fn clear(&self) {
        self.cache.clear();
    }

    pub fn unload_idle(&self) {
        self.cache.unload_idle(IDLE_LIMIT);
    }
}

fn load(catalog: &Catalog, root: &std::path::Path, pack_file: &str) -> Result<tinyasr::Models> {
    let started = Instant::now();
    let shared = |file: &str| {
        catalog
            .shared
            .iter()
            .find(|a| a.file == file)
            .with_context(|| format!("Missing manifest entry: {file}"))?
            .unpack(root)
    };
    let asr = catalog
        .packs
        .iter()
        .find(|p| p.asset.file == pack_file)
        .context("Unknown language pack")?
        .asset
        .unpack(root)?;
    let vad = shared("silero_vad.onnx.gz")?;
    let para = shared("tinypar.tpar.gz")?;
    let mut models = tinyasr::Models::load(tinyasr::Files {
        asr: &asr,
        vad: &vad,
    })
    .map_err(anyhow::Error::msg)?;
    models.set_para(Some(&para)).map_err(anyhow::Error::msg)?;
    models.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
    report_timing("model load", started);
    Ok(models)
}

fn append_words(out: &mut String, words: Vec<tinyasr::Word>) {
    for word in words {
        if !out.is_empty() && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
}

/// Prints a duration to stderr when `LOCAL_DICTATION_TIMING=1`. Never any content.
fn report_timing(label: &str, started: Instant) {
    if std::env::var_os("LOCAL_DICTATION_TIMING").is_some_and(|v| v == "1") {
        eprintln!("timing: {label} {} ms", started.elapsed().as_millis());
    }
}

type Loader<M> = Box<dyn Fn(&str) -> Result<M> + Send + Sync>;
type Clock = Box<dyn Fn() -> Instant + Send + Sync>;

/// Keeps one loaded model, keyed by pack file.
struct ModelCache<M> {
    loader: Loader<M>,
    clock: Clock,
    /// Held for the whole of a load, so requests made meanwhile wait for it.
    loading: Mutex<()>,
    /// Only held briefly, so the UI thread never waits for a load.
    state: Mutex<State<M>>,
}

struct State<M> {
    loaded: Option<Loaded<M>>,
    loading_key: Option<String>,
    jobs: usize,
    /// Changes when a load in progress must not be kept.
    generation: u64,
}

struct Loaded<M> {
    key: String,
    model: Arc<M>,
    last_used: Instant,
}

/// A model in use. The cache is not unloaded while any lease exists.
struct Lease<'a, M> {
    cache: &'a ModelCache<M>,
    key: String,
    model: Arc<M>,
}

impl<M> std::ops::Deref for Lease<'_, M> {
    type Target = M;
    fn deref(&self) -> &M {
        &self.model
    }
}

impl<M> Drop for Lease<'_, M> {
    fn drop(&mut self) {
        let now = (self.cache.clock)();
        let mut state = self.cache.state();
        state.jobs -= 1;
        if let Some(loaded) = state.loaded.as_mut().filter(|l| l.key == self.key) {
            loaded.last_used = now;
        }
    }
}

impl<M> ModelCache<M> {
    fn new(
        loader: impl Fn(&str) -> Result<M> + Send + Sync + 'static,
        clock: impl Fn() -> Instant + Send + Sync + 'static,
    ) -> Self {
        Self {
            loader: Box::new(loader),
            clock: Box::new(clock),
            loading: Mutex::new(()),
            state: Mutex::new(State {
                loaded: None,
                loading_key: None,
                jobs: 0,
                generation: 0,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State<M>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lease(&self, state: &mut State<M>, key: &str, model: Arc<M>) -> Lease<'_, M> {
        state.jobs += 1;
        Lease {
            cache: self,
            key: key.to_owned(),
            model,
        }
    }

    fn cached(&self, key: &str) -> Option<Lease<'_, M>> {
        let mut state = self.state();
        let model = state
            .loaded
            .as_ref()
            .filter(|l| l.key == key)?
            .model
            .clone();
        Some(self.lease(&mut state, key, model))
    }

    fn get(&self, key: &str) -> Result<Lease<'_, M>> {
        if let Some(lease) = self.cached(key) {
            return Ok(lease);
        }
        let _loading = self.loading.lock().unwrap_or_else(PoisonError::into_inner);
        // Another request may have loaded it while this one waited.
        if let Some(lease) = self.cached(key) {
            return Ok(lease);
        }
        let generation = {
            let mut state = self.state();
            // Free the old model before loading, to keep only one in memory.
            state.loaded = None;
            state.loading_key = Some(key.to_owned());
            state.generation
        };
        let result = (self.loader)(key);
        let now = (self.clock)();
        let mut state = self.state();
        state.loading_key = None;
        let model = Arc::new(result?);
        if state.generation == generation {
            state.loaded = Some(Loaded {
                key: key.to_owned(),
                model: model.clone(),
                last_used: now,
            });
        }
        Ok(self.lease(&mut state, key, model))
    }

    fn retain(&self, key: &str) {
        let mut state = self.state();
        if state.loaded.as_ref().is_some_and(|l| l.key != key) {
            state.loaded = None;
        }
        if state.loading_key.as_deref().is_some_and(|k| k != key) {
            state.generation += 1;
        }
    }

    fn clear(&self) {
        let mut state = self.state();
        state.loaded = None;
        state.generation += 1;
    }

    fn unload_idle(&self, limit: Duration) {
        let now = (self.clock)();
        let mut state = self.state();
        if state.jobs == 0
            && state
                .loaded
                .as_ref()
                .is_some_and(|l| now.duration_since(l.last_used) >= limit)
        {
            state.loaded = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture {
        cache: Arc<ModelCache<String>>,
        loads: Arc<AtomicUsize>,
        now: Arc<Mutex<Instant>>,
    }

    impl Fixture {
        /// `loader` gets the number of this load, starting at 1.
        fn new(loader: impl Fn(&str, usize) -> Result<()> + Send + Sync + 'static) -> Self {
            let loads = Arc::new(AtomicUsize::new(0));
            let now = Arc::new(Mutex::new(Instant::now()));
            let (count, time) = (loads.clone(), now.clone());
            let cache = Arc::new(ModelCache::new(
                move |key: &str| {
                    loader(key, count.fetch_add(1, Ordering::SeqCst) + 1)?;
                    Ok(key.to_owned())
                },
                move || *time.lock().unwrap(),
            ));
            Self { cache, loads, now }
        }

        fn working() -> Self {
            Self::new(|_, _| Ok(()))
        }

        fn loads(&self) -> usize {
            self.loads.load(Ordering::SeqCst)
        }

        fn wait(&self, seconds: u64) {
            *self.now.lock().unwrap() += Duration::from_secs(seconds);
        }

        fn use_model(&self, key: &str) {
            assert_eq!(*self.cache.get(key).unwrap(), key);
        }
    }

    #[test]
    fn same_pack_is_reused_and_another_reloads() {
        let f = Fixture::working();
        f.use_model("a");
        f.use_model("a");
        assert_eq!(f.loads(), 1);
        f.use_model("b");
        assert_eq!(f.loads(), 2);
    }

    #[test]
    fn unloads_after_five_idle_minutes() {
        let f = Fixture::working();
        f.use_model("a");
        f.wait(299);
        f.cache.unload_idle(IDLE_LIMIT);
        f.use_model("a");
        assert_eq!(f.loads(), 1);
        f.wait(300);
        f.cache.unload_idle(IDLE_LIMIT);
        f.use_model("a");
        assert_eq!(f.loads(), 2);
    }

    #[test]
    fn stays_loaded_during_a_job() {
        let f = Fixture::working();
        let lease = f.cache.get("a").unwrap();
        f.wait(600);
        f.cache.unload_idle(IDLE_LIMIT);
        f.use_model("a");
        assert_eq!(f.loads(), 1);
        drop(lease);
        // The idle time counts from the end of the job.
        f.cache.unload_idle(IDLE_LIMIT);
        f.use_model("a");
        assert_eq!(f.loads(), 1);
    }

    #[test]
    fn two_requests_at_once_load_once() {
        let f = Fixture::new(|_, _| {
            std::thread::sleep(Duration::from_millis(50));
            Ok(())
        });
        std::thread::scope(|scope| {
            scope.spawn(|| f.use_model("a"));
            scope.spawn(|| f.use_model("a"));
        });
        assert_eq!(f.loads(), 1);
    }

    #[test]
    fn failed_load_can_be_retried() {
        let f = Fixture::new(|_, load| {
            anyhow::ensure!(load > 1, "damaged file");
            Ok(())
        });
        assert!(f.cache.get("a").is_err());
        assert!(f.cache.state().loaded.is_none());
        f.use_model("a");
        assert_eq!(f.loads(), 2);
    }

    #[test]
    fn selecting_another_pack_drops_the_model() {
        let f = Fixture::working();
        f.use_model("a");
        f.cache.retain("a");
        f.use_model("a");
        assert_eq!(f.loads(), 1);
        f.cache.retain("b");
        assert!(f.cache.state().loaded.is_none());
    }

    #[test]
    fn a_load_in_progress_is_not_kept_after_clear() {
        let (started, wait_started) = std::sync::mpsc::channel();
        let (finish, wait_finish) = std::sync::mpsc::channel::<()>();
        let (started, wait_finish) = (Mutex::new(started), Mutex::new(wait_finish));
        let f = Fixture::new(move |_, _| {
            started.lock().unwrap().send(()).unwrap();
            wait_finish.lock().unwrap().recv().unwrap();
            Ok(())
        });
        std::thread::scope(|scope| {
            scope.spawn(|| f.use_model("a"));
            wait_started.recv().unwrap();
            f.cache.clear();
            finish.send(()).unwrap();
        });
        assert!(f.cache.state().loaded.is_none());
    }
}
