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
        let Some(request) = self.cache.reserve_preload(&pack.asset.file) else {
            return;
        };
        let engine = self.clone();
        if std::thread::Builder::new()
            .spawn(move || engine.cache.run_preload(request))
            .is_err()
        {
            self.cache.finish_preload();
        }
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
    preload_pending: bool,
    jobs: usize,
    /// Changes when a queued preload or a load in progress must not be kept.
    generation: u64,
}

/// Reserved before spawning a worker, so a delayed worker cannot adopt a newer generation.
struct PreloadRequest {
    key: String,
    generation: u64,
}

/// Release the single preload slot even if a worker unwinds.
struct PreloadCompletion<'a, M>(&'a ModelCache<M>);

impl<M> Drop for PreloadCompletion<'_, M> {
    fn drop(&mut self) {
        self.0.finish_preload();
    }
}

struct Loaded<M> {
    key: String,
    model: Arc<M>,
    last_used: Instant,
}

/// A model in use. The cache is not unloaded while any lease exists.
struct Lease<'a, M> {
    cache: &'a ModelCache<M>,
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
        if let Some(loaded) = state
            .loaded
            .as_mut()
            .filter(|l| Arc::ptr_eq(&l.model, &self.model))
        {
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
                preload_pending: false,
                jobs: 0,
                generation: 0,
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State<M>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lease(&self, state: &mut State<M>, model: Arc<M>) -> Lease<'_, M> {
        state.jobs += 1;
        Lease { cache: self, model }
    }

    fn cached(&self, key: &str) -> Option<Lease<'_, M>> {
        let mut state = self.state();
        let model = state
            .loaded
            .as_ref()
            .filter(|l| l.key == key)?
            .model
            .clone();
        Some(self.lease(&mut state, model))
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
        let model = self
            .load_model(key, None)?
            .context("Model load was skipped")?;
        Ok(self.lease(&mut self.state(), model))
    }

    /// Called on the requesting thread: no work is queued on a warm cache or
    /// while another preload is pending, and the generation belongs to this request.
    fn reserve_preload(&self, key: &str) -> Option<PreloadRequest> {
        let mut state = self.state();
        if state.preload_pending || state.loaded.as_ref().is_some_and(|l| l.key == key) {
            return None;
        }
        state.preload_pending = true;
        Some(PreloadRequest {
            key: key.to_owned(),
            generation: state.generation,
        })
    }

    fn finish_preload(&self) {
        self.state().preload_pending = false;
    }

    fn run_preload(&self, request: PreloadRequest) {
        let _completion = PreloadCompletion(self);
        let _loading = self.loading.lock().unwrap_or_else(PoisonError::into_inner);
        // Actual recognition reports failures. Preloading never takes a lease,
        // so a warm/cancelled request cannot extend the last recognition's idle time.
        let _ = self.load_model(&request.key, Some(request.generation));
    }

    /// Requires the loading mutex. A speculative request is skipped if it is
    /// outdated or recognition has already loaded the requested pack.
    fn load_model(&self, key: &str, expected_generation: Option<u64>) -> Result<Option<Arc<M>>> {
        let generation = {
            let mut state = self.state();
            if expected_generation.is_some_and(|expected| {
                state.generation != expected || state.loaded.as_ref().is_some_and(|l| l.key == key)
            }) {
                return Ok(None);
            }
            // Free the cached model before loading, while any active leases retain theirs.
            state.loaded = None;
            state.generation
        };
        let model = Arc::new((self.loader)(key)?);
        let now = (self.clock)();
        let mut state = self.state();
        if state.generation == generation {
            state.loaded = Some(Loaded {
                key: key.to_owned(),
                model: model.clone(),
                last_used: now,
            });
        }
        Ok(Some(model))
    }

    fn retain(&self, key: &str) {
        let mut state = self.state();
        if state.loaded.as_ref().is_some_and(|l| l.key != key) {
            state.loaded = None;
        }
        // Also invalidate queued preloads that haven't acquired the loading lock.
        state.generation = state.generation.wrapping_add(1);
    }

    fn clear(&self) {
        let mut state = self.state();
        state.loaded = None;
        state.generation = state.generation.wrapping_add(1);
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

    #[test]
    fn delayed_preload_cannot_replace_new_selected_pack() {
        let f = Fixture::working();
        let pending = f.cache.reserve_preload("old").unwrap();
        f.cache.retain("new");
        f.use_model("new");
        // The original worker starts only after the new selection has loaded.
        f.cache.run_preload(pending);
        assert_eq!(f.loads(), 1);
        assert_eq!(f.cache.state().loaded.as_ref().unwrap().key, "new");
    }

    #[test]
    fn delayed_preload_cannot_refill_cache_after_reinstall() {
        let f = Fixture::working();
        let pending = f.cache.reserve_preload("a").unwrap();
        f.cache.clear();
        f.cache.run_preload(pending);
        assert_eq!(f.loads(), 0);
        assert!(f.cache.state().loaded.is_none());
        f.use_model("a");
        assert_eq!(f.loads(), 1);
    }

    #[test]
    fn only_one_preload_is_reserved_and_recognition_reuses_it() {
        let f = Fixture::working();
        let pending = f.cache.reserve_preload("a").unwrap();
        assert!(f.cache.reserve_preload("a").is_none());
        assert!(f.cache.reserve_preload("b").is_none());
        f.cache.run_preload(pending);
        f.use_model("a");
        assert_eq!(f.loads(), 1);
        assert!(!f.cache.state().preload_pending);
    }

    #[test]
    fn warm_preload_does_not_extend_idle_time() {
        let f = Fixture::working();
        f.use_model("a");
        f.wait(299);
        assert!(f.cache.reserve_preload("a").is_none());
        f.wait(1);
        f.cache.unload_idle(IDLE_LIMIT);
        assert!(f.cache.state().loaded.is_none());
    }

    #[test]
    fn preload_does_not_reload_or_refresh_if_recognition_wins_race() {
        let f = Fixture::working();
        let pending = f.cache.reserve_preload("a").unwrap();
        f.use_model("a");
        f.wait(299);
        f.cache.run_preload(pending);
        assert_eq!(f.loads(), 1);
        f.wait(1);
        f.cache.unload_idle(IDLE_LIMIT);
        assert!(f.cache.state().loaded.is_none());
    }

    #[test]
    fn failed_preload_releases_slot_and_recognition_can_retry() {
        let f = Fixture::new(|_, load| {
            anyhow::ensure!(load > 1, "damaged file");
            Ok(())
        });
        f.cache.run_preload(f.cache.reserve_preload("a").unwrap());
        assert!(f.cache.state().loaded.is_none());
        assert!(!f.cache.state().preload_pending);
        f.use_model("a");
        assert_eq!(f.loads(), 2);
    }

    #[test]
    fn running_preload_is_discarded_on_reinstall() {
        let (started, wait_started) = std::sync::mpsc::channel();
        let (finish, wait_finish) = std::sync::mpsc::channel();
        let wait_finish = Mutex::new(wait_finish);
        let f = Fixture::new(move |_, _| {
            started.send(()).unwrap();
            wait_finish.lock().unwrap().recv().unwrap();
            Ok(())
        });
        let pending = f.cache.reserve_preload("a").unwrap();
        let cache = &f.cache;
        std::thread::scope(|scope| {
            scope.spawn(move || cache.run_preload(pending));
            wait_started.recv().unwrap();
            cache.clear();
            finish.send(()).unwrap();
        });
        assert!(f.cache.state().loaded.is_none());
        assert!(!f.cache.state().preload_pending);
    }

    #[test]
    fn lease_from_replaced_model_does_not_refresh_new_model() {
        let f = Fixture::working();
        let old = f.cache.get("a").unwrap();
        f.cache.clear();
        f.use_model("a");
        f.wait(300);
        drop(old);
        f.cache.unload_idle(IDLE_LIMIT);
        assert!(f.cache.state().loaded.is_none());
    }
}
