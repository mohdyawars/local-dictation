use crate::{
    audio::{self, microphone::Capture},
    engine::Engine,
    line_breaks,
    models::{self, Catalog},
    platform::{self, EventTap, Focus, Shortcut, ShortcutEvent},
    recording::{Recording, Released, StopReason},
};
use anyhow::{Result, ensure};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSString};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoop},
    platform::macos::{ActivationPolicy, EventLoopExtMacOS},
};
use tray_icon::{
    Icon, TrayIconBuilder,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
};

const HOLD: Duration = Duration::from_millis(160);
const FOCUS_CHECK: Duration = Duration::from_millis(250);
const MAX_CLIPBOARD: usize = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct Settings {
    language: String,
    left_command: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "en".into(),
            left_command: false,
        }
    }
}
fn read_settings(path: &Path, catalog: &Catalog) -> Settings {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
        .filter(|s| catalog.pack(&s.language).is_ok())
        .unwrap_or_default()
}
fn save_settings(path: &Path, settings: &Settings) -> Result<()> {
    use std::io::Write;
    let mut f = tempfile::NamedTempFile::new_in(
        path.parent()
            .ok_or_else(|| anyhow::anyhow!("Missing settings directory"))?,
    )?;
    f.write_all(&serde_json::to_vec_pretty(settings)?)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}

enum WorkResult {
    Download(Result<()>),
    Transcript(Result<String>, FocusMarker),
}
// Only a sequence number crosses threads; the actual AX target remains on the main thread.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FocusMarker(u64);
#[derive(Clone)]
struct Worker {
    engine: Arc<Engine>,
    sender: mpsc::Sender<WorkResult>,
}
/// Closes the microphone and transcribes on a worker thread. Returns the field to
/// insert into, if any, and the status to show, or None if there is too little audio.
fn stop_and_transcribe(
    capture: Capture,
    focus: Focus,
    reason: StopReason,
    marker: FocusMarker,
    language: String,
    worker: Worker,
) -> Option<(Option<Focus>, &'static str)> {
    let audio::microphone::Captured {
        samples,
        rate,
        failed,
    } = capture.stop();
    if samples.len() <= rate as usize / 5 {
        return None;
    }
    let reason = reason.after_capture(failed);
    let focused = reason != StopReason::FocusChanged && focus.still_focused();
    let status = match reason {
        StopReason::Released if focused => "Transcribing locally…",
        StopReason::Released | StopReason::FocusChanged => "Stopped, focus changed. Transcribing…",
        StopReason::Limit => "Limit reached. Transcribing…",
        StopReason::DeviceFailed => "Microphone disconnected. Transcribing what was captured…",
    };
    std::thread::spawn(move || {
        let result = worker
            .engine
            .transcribe(&language, &audio::resample(&samples, rate));
        let _ = worker.sender.send(WorkResult::Transcript(result, marker));
    });
    Some((reason.delivery(focused).target(focus), status))
}
struct ClipboardRestore {
    previous: Vec<Retained<NSPasteboardItem>>,
    count: isize,
    due: Instant,
}
impl ClipboardRestore {
    fn restore(self) {
        let pb = NSPasteboard::generalPasteboard();
        if pb.changeCount() != self.count {
            return;
        }
        pb.clearContents();
        if !self.previous.is_empty() {
            let refs: Vec<&ProtocolObject<dyn NSPasteboardWriting>> = self
                .previous
                .iter()
                .map(|item| ProtocolObject::from_ref(&**item))
                .collect();
            let items = NSArray::from_slice(&refs);
            let _ = pb.writeObjects(&items);
        }
    }
}
fn set_clipboard(text: &str) -> bool {
    let pb = NSPasteboard::generalPasteboard();
    pb.clearContents();
    // SAFETY: public AppKit constant, valid for the lifetime of the process.
    pb.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString })
}
fn paste_with_restore(focus: &Focus, text: &str) -> Result<ClipboardRestore> {
    ensure!(focus.still_focused(), "Focus changed");
    let pb = NSPasteboard::generalPasteboard();
    let before = pb.changeCount();
    let mut previous = Vec::new();
    let mut bytes = 0_usize;
    if let Some(items) = pb.pasteboardItems() {
        for item in items.iter() {
            let copy = NSPasteboardItem::new();
            for ty in item.types().iter() {
                let data = item.dataForType(&ty).ok_or_else(|| {
                    anyhow::anyhow!("Clipboard contains a format that cannot be preserved")
                })?;
                bytes = bytes.saturating_add(data.len());
                ensure!(
                    bytes <= MAX_CLIPBOARD,
                    "Clipboard too large to preserve safely"
                );
                ensure!(
                    copy.setData_forType(&data, &ty),
                    "Cannot preserve clipboard"
                );
            }
            previous.push(copy);
        }
    }
    ensure!(
        pb.changeCount() == before && focus.still_focused(),
        "Clipboard or focus changed"
    );
    let wrote = set_clipboard(text);
    let restore = ClipboardRestore {
        previous,
        count: pb.changeCount(),
        due: Instant::now() + Duration::from_millis(750),
    };
    if !wrote {
        restore.restore();
        anyhow::bail!("Unable to write temporary clipboard");
    }
    if let Err(e) = platform::paste(focus) {
        restore.restore();
        return Err(e);
    }
    Ok(restore)
}

fn icon() -> Result<Icon> {
    // Original monochrome microphone glyph, drawn at runtime.
    let mut rgba = vec![0_u8; 24 * 24 * 4];
    for y in 0..24_i32 {
        for x in 0..24_i32 {
            let body = (8..=15).contains(&x)
                && (3..=13).contains(&y)
                && (x - 11).abs() + (y - 8).abs() <= 8;
            let outline = ((x == 5 || x == 18) && (9..=14).contains(&y))
                || ((6..=17).contains(&x) && y == 16)
                || ((11..=12).contains(&x) && (16..=20).contains(&y))
                || ((8..=15).contains(&x) && y == 21);
            if body || outline {
                rgba[((y * 24 + x) * 4 + 3) as usize] = 255;
            }
        }
    }
    Ok(Icon::from_rgba(rgba, 24, 24)?)
}

pub fn run(catalog: Catalog, root: PathBuf) -> Result<()> {
    let config_path = models::data_dir()?.join("settings.json");
    let mut settings = read_settings(&config_path, &catalog);
    let catalog = Arc::new(catalog);
    let mut event_loop = EventLoop::new();
    event_loop.set_activation_policy(ActivationPolicy::Accessory);
    let menu = Menu::new();
    let status = MenuItem::new("Starting…", false, None);
    let setup = MenuItem::new("Download / verify selected language", true, None);
    let lang_menu = Submenu::new("Language", true);
    let mut lang_items = Vec::new();
    for (lang, name) in catalog.languages() {
        let item = CheckMenuItem::new(
            format!("{lang} — {name}"),
            true,
            lang == settings.language,
            None,
        );
        lang_menu.append(&item)?;
        lang_items.push((lang, item));
    }
    let shortcut_menu = Submenu::new("Hold to dictate", true);
    let right = CheckMenuItem::new("Right Command (⌘)", true, !settings.left_command, None);
    let left = CheckMenuItem::new("Left Command (⌘)", true, settings.left_command, None);
    shortcut_menu.append_items(&[&right, &left])?;
    let perms = Submenu::new("Permissions", true);
    let input = MenuItem::new("Request Input Monitoring", true, None);
    let access = MenuItem::new("Open Accessibility Settings", true, None);
    let mic = MenuItem::new("Open Microphone Settings", true, None);
    perms.append_items(&[&input, &access, &mic])?;
    let copy = MenuItem::new("Copy last dictation", false, None);
    let clear = MenuItem::new("Forget last dictation", false, None);
    let quit = MenuItem::new("Quit Local Dictation", true, None);
    menu.append_items(&[
        &status,
        &PredefinedMenuItem::separator(),
        &setup,
        &lang_menu,
        &shortcut_menu,
        &perms,
        &PredefinedMenuItem::separator(),
        &copy,
        &clear,
        &quit,
    ])?;
    let (tx, rx) = mpsc::channel::<WorkResult>();
    let mut tray = None;
    let mut tap: Option<(EventTap, mpsc::Receiver<platform::KeyEvent>)> = None;
    let mut next_tap = Instant::now();
    let mut shortcut = Shortcut::default();
    let mut recording: Recording<Focus, Capture> = Recording::Idle;
    let mut focus_checked = Instant::now();
    let mut working = false;
    let mut seq = 0_u64;
    let mut target: Option<(FocusMarker, Focus)> = None;
    let mut last = String::new();
    let mut restoration: Option<ClipboardRestore> = None;
    let idle_status = |settings: &Settings, catalog: &Catalog, root: &Path| -> String {
        if !catalog.ready(root, &settings.language) {
            format!("Setup required — {}", settings.language)
        } else if !platform::input_allowed() {
            "Enable Input Monitoring".into()
        } else if !platform::accessibility_allowed() {
            "Enable Accessibility".into()
        } else {
            format!(
                "Ready — hold {} ⌘ · {}",
                if settings.left_command {
                    "left"
                } else {
                    "right"
                },
                settings.language
            )
        }
    };
    let engine = Arc::new(Engine::new(catalog.clone(), root.clone()));
    let worker = Worker {
        engine: engine.clone(),
        sender: tx.clone(),
    };
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now()+Duration::from_millis(20));
        if let Event::NewEvents(tao::event::StartCause::Init) = event {
            let built = icon().and_then(|icon| Ok(TrayIconBuilder::new().with_menu(Box::new(menu.clone()))
                .with_icon(icon).with_icon_as_template(true).with_title("Dictate").build()?));
            match built {
                Ok(value) => tray = Some(value),
                Err(e) => { eprintln!("Menu bar unavailable: {e}"); *flow = ControlFlow::Exit; return; }
            }
            status.set_text(idle_status(&settings,&catalog,&root));
        }
        if !working && recording.is_idle() { engine.unload_idle(); }
        if let Some(old) = restoration.take() {
            if Instant::now() >= old.due { old.restore(); } else { restoration = Some(old); }
        }
        // Retry permission changes without having to restart where macOS permits it.
        if tap.is_none() && Instant::now() >= next_tap {
            next_tap = Instant::now()+Duration::from_secs(2);
            if platform::input_allowed() {
                tap = EventTap::new().ok();
            }
            if !working { status.set_text(idle_status(&settings,&catalog,&root)); }
        }
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            if e.id == *quit.id() {
                if let Some(old) = restoration.take() { old.restore(); }
                *flow = ControlFlow::Exit; return;
            } else if e.id == *input.id() { platform::request_input(); }
            else if e.id == *access.id() { platform::request_accessibility(); }
            else if e.id == *mic.id() {
                let _ = std::process::Command::new("open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone").spawn();
            } else if e.id == *copy.id() && !last.is_empty() {
                // Explicit user operation: no automatic restoration.
                restoration.take();
                if set_clipboard(&last) { status.set_text("Copied last dictation"); }
            } else if e.id == *clear.id() {
                last.clear(); copy.set_enabled(false); clear.set_enabled(false);
            } else if !working && recording.is_idle() {
                if e.id == *right.id() || e.id == *left.id() {
                    settings.left_command = e.id == *left.id();
                    left.set_checked(settings.left_command);
                    right.set_checked(!settings.left_command);
                    shortcut.reset(); recording = Recording::Idle;
                    if save_settings(&config_path,&settings).is_err() { status.set_text("Could not save shortcut"); }
                    else { status.set_text(idle_status(&settings,&catalog,&root)); }
                }
                let selected = lang_items.iter().find(|(_,item)| e.id == *item.id()).map(|(lang,_)| lang.clone());
                if let Some(lang) = selected.as_ref() {
                    settings.language = lang.clone();
                    for (code,item) in &lang_items { item.set_checked(code == lang); }
                    let _ = save_settings(&config_path, &settings);
                    engine.select(lang);
                }
                if e.id == *setup.id() || selected.is_some() {
                    // Installing may replace files, so read and check them again.
                    engine.clear();
                    working = true; status.set_text(format!("Downloading / verifying {}…", settings.language));
                    let (c, p, lang, sender) = (catalog.clone(),root.clone(),settings.language.clone(),tx.clone());
                    std::thread::spawn(move || { let _ = sender.send(WorkResult::Download(c.install(&p,&lang,None))); });
                }
            }
        }
        // Menu selection should not silently change during a recording or job.
        let enabled = !working && recording.is_idle();
        setup.set_enabled(enabled); lang_menu.set_enabled(enabled); shortcut_menu.set_enabled(enabled);
        let selected = if settings.left_command { platform::LEFT } else { platform::RIGHT };
        let key_events: Vec<_> = tap.as_ref().map(|(_,r)| r.try_iter().collect()).unwrap_or_default();
        for e in key_events {
            match shortcut.handle(e,selected) {
                ShortcutEvent::Press if !working && restoration.is_none() => {
                    if !catalog.ready(&root,&settings.language) {
                        status.set_text("Download the language pack first");
                        recording = Recording::Cancelled;
                    } else {
                        match Focus::capture() {
                            Ok(focus) => recording = Recording::Pending(Instant::now(), focus),
                            Err(_) => { status.set_text("Focus a text field and enable Accessibility"); recording = Recording::Cancelled; }
                        }
                    }
                }
                ShortcutEvent::Cancel => {
                    if recording.cancel() && !working { status.set_text("Cancelled — keyboard shortcut"); }
                }
                ShortcutEvent::Release => match recording.release() {
                    Released::Finish(capture, focus) => {
                        seq = seq.wrapping_add(1);
                        let marker = FocusMarker(seq);
                        match stop_and_transcribe(capture, focus, StopReason::Released, marker, settings.language.clone(), worker.clone()) {
                            Some((focus, text)) => {
                                working = true;
                                target = focus.map(|focus| (marker, focus));
                                status.set_text(text);
                            }
                            None => status.set_text("No audio captured — check microphone"),
                        }
                    }
                    Released::Reset if !working => status.set_text(idle_status(&settings,&catalog,&root)),
                    Released::Reset | Released::Ignore => {}
                },
                _ => {}
            }
        }
        if matches!(&recording, Recording::Pending(s,_) if s.elapsed() >= HOLD) {
            if let Recording::Pending(_,focus) = std::mem::replace(&mut recording, Recording::Cancelled) {
                if focus.still_focused() {
                    match Capture::start() {
                        Ok(capture) => {
                            engine.preload(&settings.language);
                            status.set_text("Listening… release Command to dictate");
                            focus_checked = Instant::now();
                            recording = Recording::Active(Instant::now(),capture,focus);
                        }
                        Err(_) => status.set_text("Microphone unavailable — check permissions"),
                    }
                } else { status.set_text("Cancelled — target changed"); }
            }
        }
        let early_stop = match &recording {
            Recording::Active(start,capture,focus) => {
                if capture.failed.load(std::sync::atomic::Ordering::Relaxed) { Some(StopReason::DeviceFailed) }
                else if start.elapsed() >= Duration::from_secs(audio::MAX_SECONDS as u64) { Some(StopReason::Limit) }
                else if focus_checked.elapsed() >= FOCUS_CHECK {
                    focus_checked = Instant::now();
                    (!focus.still_focused()).then_some(StopReason::FocusChanged)
                } else { None }
            }
            _ => None,
        };
        if let Some(reason) = early_stop {
            if let Recording::Active(_,capture,focus) = std::mem::replace(&mut recording, Recording::Stopped) {
                seq = seq.wrapping_add(1);
                let marker = FocusMarker(seq);
                match stop_and_transcribe(capture, focus, reason, marker, settings.language.clone(), worker.clone()) {
                    Some((focus, text)) => {
                        working = true;
                        target = focus.map(|focus| (marker, focus));
                        status.set_text(text);
                    }
                    None => status.set_text("No audio captured — check microphone"),
                }
            }
        }
        while let Ok(result) = rx.try_recv() {
            working = false;
            match result {
                WorkResult::Download(Ok(())) => status.set_text(idle_status(&settings,&catalog,&root)),
                WorkResult::Download(Err(_)) => status.set_text("Model verification/download failed — retry"),
                WorkResult::Transcript(Ok(text), marker) => {
                    if text.trim().is_empty() { status.set_text("No speech detected"); target.take(); }
                    else {
                        last = text;
                        copy.set_enabled(true); clear.set_enabled(true);
                        if let Some((id,focus)) = target.take().filter(|(id,_)| *id == marker) {
                            let _ = id;
                            // Only what is inserted changes; Copy last dictation keeps the breaks.
                            let text = line_breaks::for_app(focus.bundle_id().as_deref(), &last);
                            if focus.insert(&text).is_ok() { status.set_text("Dictated"); }
                            else if let Ok(restore) = paste_with_restore(&focus,&text) { restoration = Some(restore); status.set_text("Dictated"); }
                            else { status.set_text("Could not insert — Copy last dictation"); }
                        } else { status.set_text("Use Copy last dictation"); }
                    }
                }
                WorkResult::Transcript(Err(_),_) => {
                    target.take();
                    status.set_text("Transcription failed — verify language pack");
                }
            }
        }
        if let Some(tray) = &tray {
            let title = if matches!(recording, Recording::Active(..)) { "Listening" }
            else if working { "Working…" } else { "Dictate" };
            tray.set_title(Some(title));
        }
    });
}
