//! Small macOS FFI boundary. The event tap is listen-only; ordinary key values
//! are discarded, and the app never intercepts or suppresses keyboard events.
use anyhow::{Result, bail, ensure};
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use std::{
    ffi::c_void,
    ptr::{NonNull, null_mut},
    sync::mpsc::{Receiver, Sender, channel},
};

type Cf = *mut c_void;
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: Cf);
    fn CFEqual(a: Cf, b: Cf) -> u8;
    fn CFStringCreateWithBytes(
        allocator: Cf,
        bytes: *const u8,
        length: isize,
        encoding: u32,
        external: u8,
    ) -> Cf;
    fn CFRunLoopGetMain() -> Cf;
    fn CFMachPortCreateRunLoopSource(allocator: Cf, port: Cf, order: isize) -> Cf;
    fn CFRunLoopAddSource(run_loop: Cf, source: Cf, mode: Cf);
    fn CFRunLoopRemoveSource(run_loop: Cf, source: Cf, mode: Cf);
    fn CFMachPortInvalidate(port: Cf);
    static kCFRunLoopCommonModes: Cf;
    static kCFBooleanTrue: Cf;
}
type TapFn = extern "C" fn(Cf, u32, Cf, Cf) -> Cf;
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        location: u32,
        placement: u32,
        options: u32,
        event_mask: u64,
        callback: TapFn,
        info: Cf,
    ) -> Cf;
    fn CGEventTapEnable(tap: Cf, enable: bool);
    fn CGEventGetFlags(event: Cf) -> u64;
    fn CGEventGetIntegerValueField(event: Cf, field: u32) -> i64;
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGEventCreateKeyboardEvent(source: Cf, key: u16, down: bool) -> Cf;
    fn CGEventSetFlags(event: Cf, flags: u64);
    fn CGEventPost(tap: u32, event: Cf);
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateSystemWide() -> Cf;
    fn AXUIElementCreateApplication(pid: i32) -> Cf;
    fn AXUIElementCopyAttributeValue(element: Cf, attr: Cf, value: *mut Cf) -> i32;
    fn AXUIElementSetAttributeValue(element: Cf, attr: Cf, value: Cf) -> i32;
    fn AXUIElementGetPid(element: Cf, pid: *mut i32) -> i32;
    fn AXUIElementIsAttributeSettable(element: Cf, attr: Cf, settable: *mut u8) -> i32;
}

pub const LEFT: u16 = 55;
pub const RIGHT: u16 = 54;
const COMMAND: u64 = 1 << 20;
const OTHER_MODIFIERS: u64 = (1 << 17) | (1 << 18) | (1 << 19) | (1 << 23);
#[derive(Clone, Copy, Debug)]
pub enum KeyEvent {
    Modifier { key: u16, flags: u64 },
    OtherKey,
    TapLost,
}

struct TapContext {
    sender: Sender<KeyEvent>,
    tap: Cf,
}
extern "C" fn callback(_: Cf, kind: u32, event: Cf, info: Cf) -> Cf {
    // SAFETY: context remains boxed until the run-loop source is invalidated.
    let context = unsafe { &*(info.cast::<TapContext>()) };
    if kind == 0xFFFF_FFFE || kind == 0xFFFF_FFFF {
        if !context.tap.is_null() {
            unsafe { CGEventTapEnable(context.tap, true) };
        }
        let _ = context.sender.send(KeyEvent::TapLost);
    } else if kind == 12 && !event.is_null() {
        let key = unsafe { CGEventGetIntegerValueField(event, 9) } as u16;
        let flags = unsafe { CGEventGetFlags(event) };
        let _ = context.sender.send(KeyEvent::Modifier { key, flags });
    } else if kind == 10 {
        let _ = context.sender.send(KeyEvent::OtherKey);
    }
    event
}
pub struct EventTap {
    tap: Cf,
    source: Cf,
    _context: Box<TapContext>,
}
impl EventTap {
    pub fn new() -> Result<(Self, Receiver<KeyEvent>)> {
        let (sender, receiver) = channel();
        let mut context = Box::new(TapContext {
            sender,
            tap: null_mut(),
        });
        // SAFETY: CoreGraphics creates retained objects; callback uses the stable box.
        unsafe {
            let tap = CGEventTapCreate(
                1,
                0,
                1,
                (1 << 12) | (1 << 10),
                callback,
                (&mut *context as *mut TapContext).cast(),
            );
            ensure!(
                !tap.is_null(),
                "Grant Input Monitoring permission, then restart"
            );
            context.tap = tap;
            let source = CFMachPortCreateRunLoopSource(null_mut(), tap, 0);
            if source.is_null() {
                CFMachPortInvalidate(tap);
                CFRelease(tap);
                bail!("Could not create event source");
            }
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            Ok((
                Self {
                    tap,
                    source,
                    _context: context,
                },
                receiver,
            ))
        }
    }
}
impl Drop for EventTap {
    fn drop(&mut self) {
        // SAFETY: these are owned retained CF objects, all accessed on the main run loop.
        unsafe {
            CGEventTapEnable(self.tap, false);
            CFRunLoopRemoveSource(CFRunLoopGetMain(), self.source, kCFRunLoopCommonModes);
            CFMachPortInvalidate(self.tap);
            CFRelease(self.source);
            CFRelease(self.tap);
        }
    }
}
pub fn input_allowed() -> bool {
    unsafe { CGPreflightListenEventAccess() }
}
pub fn accessibility_allowed() -> bool {
    unsafe { AXIsProcessTrusted() }
}
pub fn request_input() {
    unsafe {
        CGRequestListenEventAccess();
    }
}
pub fn request_accessibility() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

#[derive(Debug, PartialEq, Eq)]
pub enum ShortcutEvent {
    Press,
    Release,
    Cancel,
    Ignore,
}
#[derive(Default)]
pub struct Shortcut {
    held: bool,
}
impl Shortcut {
    pub fn handle(&mut self, event: KeyEvent, selected: u16) -> ShortcutEvent {
        match event {
            KeyEvent::Modifier { key, flags } if key == selected => {
                let side = if selected == RIGHT { 0x10 } else { 0x08 };
                let other_side = if selected == RIGHT { 0x08 } else { 0x10 };
                let down = flags & side != 0
                    || (flags & COMMAND != 0 && flags & (side | other_side) == 0 && !self.held);
                if down && !self.held {
                    self.held = true;
                    if flags & (OTHER_MODIFIERS | other_side) != 0 {
                        ShortcutEvent::Cancel
                    } else {
                        ShortcutEvent::Press
                    }
                } else if !down && self.held {
                    self.held = false;
                    ShortcutEvent::Release
                } else {
                    ShortcutEvent::Ignore
                }
            }
            KeyEvent::OtherKey | KeyEvent::Modifier { .. } if self.held => ShortcutEvent::Cancel,
            KeyEvent::TapLost => {
                self.held = false;
                ShortcutEvent::Cancel
            }
            _ => ShortcutEvent::Ignore,
        }
    }
    pub fn reset(&mut self) {
        self.held = false;
    }
}

struct OwnedCf(NonNull<c_void>);
impl OwnedCf {
    fn new(value: Cf) -> Option<Self> {
        NonNull::new(value).map(Self)
    }
    fn as_ptr(&self) -> Cf {
        self.0.as_ptr()
    }
}
impl Drop for OwnedCf {
    fn drop(&mut self) {
        unsafe { CFRelease(self.as_ptr()) }
    }
}
fn cfstring(text: &str) -> Result<OwnedCf> {
    OwnedCf::new(unsafe {
        CFStringCreateWithBytes(
            null_mut(),
            text.as_ptr(),
            text.len() as isize,
            0x08000100,
            0,
        )
    })
    .ok_or_else(|| anyhow::anyhow!("Cannot allocate text"))
}
/// Captured before opening the microphone; insertion requires the same
/// accessibility element and process at completion. Never activates another app.
pub struct Focus {
    element: OwnedCf,
    pid: i32,
}
impl Focus {
    pub fn capture() -> Result<Self> {
        ensure!(accessibility_allowed(), "Grant Accessibility permission");
        let sys = OwnedCf::new(unsafe { AXUIElementCreateSystemWide() })
            .ok_or_else(|| anyhow::anyhow!("No accessibility system element"))?;
        let attr = cfstring("AXFocusedUIElement")?;
        let mut element = null_mut();
        ensure!(
            unsafe { AXUIElementCopyAttributeValue(sys.as_ptr(), attr.as_ptr(), &mut element) }
                == 0,
            "No focused text field"
        );
        let element =
            OwnedCf::new(element).ok_or_else(|| anyhow::anyhow!("No focused text field"))?;
        let mut pid = 0;
        ensure!(
            unsafe { AXUIElementGetPid(element.as_ptr(), &mut pid) } == 0
                && pid > 0
                && pid != std::process::id() as i32,
            "No external target"
        );
        Ok(Self { element, pid })
    }
    /// The target app's bundle ID, if macOS can name it.
    pub fn bundle_id(&self) -> Option<String> {
        NSRunningApplication::runningApplicationWithProcessIdentifier(self.pid)?
            .bundleIdentifier()
            .map(|id| id.to_string())
    }
    pub fn still_focused(&self) -> bool {
        Self::capture().is_ok_and(|current| {
            current.pid == self.pid
                && unsafe { CFEqual(current.element.as_ptr(), self.element.as_ptr()) } != 0
        })
    }
    fn in_web_content(&self) -> bool {
        let Ok(web_area) = cfstring("AXWebArea") else {
            return false;
        };
        let is_web_area = |element: &OwnedCf| {
            attribute(element, "AXRole")
                // SAFETY: both are valid CF objects.
                .is_some_and(|role| unsafe { CFEqual(role.as_ptr(), web_area.as_ptr()) } != 0)
        };
        if is_web_area(&self.element) {
            return true;
        }
        let mut parent = attribute(&self.element, "AXParent");
        // Bounded, in case an app reports a cycle.
        for _ in 0..64 {
            let Some(element) = parent else {
                break;
            };
            if is_web_area(&element) {
                return true;
            }
            parent = attribute(&element, "AXParent");
        }
        false
    }
    pub fn insert(&self, text: &str) -> Result<()> {
        ensure!(
            self.still_focused(),
            "Focus changed; use Copy last dictation"
        );
        // Web content can report success here and ignore the text, so it is pasted instead.
        ensure!(!self.in_web_content(), "Web content needs a paste");
        // The same is true of a browser's own fields, such as the address bar.
        ensure!(
            !crate::browsers::is_browser(self.bundle_id().as_deref()),
            "Browsers need a paste"
        );
        let attr = cfstring("AXSelectedText")?;
        let value = cfstring(text)?;
        let mut settable = 0;
        if unsafe {
            AXUIElementIsAttributeSettable(self.element.as_ptr(), attr.as_ptr(), &mut settable)
        } == 0
            && settable != 0
            && unsafe {
                AXUIElementSetAttributeValue(self.element.as_ptr(), attr.as_ptr(), value.as_ptr())
            } == 0
        {
            return Ok(());
        }
        bail!("Target does not support direct accessibility insertion")
    }
}

/// Asks the frontmost app to expose its fields. Chromium and Electron apps do not
/// until asked, and take a moment, so the next press is the one that works.
pub fn request_app_accessibility() {
    let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
        return;
    };
    // SAFETY: creating an element for any process id is allowed; it is released by OwnedCf.
    let element = OwnedCf::new(unsafe { AXUIElementCreateApplication(app.processIdentifier()) });
    let Some(element) = element else {
        return;
    };
    // Electron documents the first attribute and Chrome watches the second. Either may
    // report an error even when it takes effect, so the results are ignored.
    for name in ["AXManualAccessibility", "AXEnhancedUserInterface"] {
        if let Ok(attr) = cfstring(name) {
            unsafe {
                AXUIElementSetAttributeValue(element.as_ptr(), attr.as_ptr(), kCFBooleanTrue)
            };
        }
    }
}

fn attribute(element: &OwnedCf, name: &str) -> Option<OwnedCf> {
    let attr = cfstring(name).ok()?;
    let mut value = null_mut();
    // SAFETY: a successful copy returns a retained value, released by OwnedCf.
    let code =
        unsafe { AXUIElementCopyAttributeValue(element.as_ptr(), attr.as_ptr(), &mut value) };
    let value = OwnedCf::new(value);
    (code == 0).then_some(value).flatten()
}

// A paste operation is scoped to the focused element. The desktop layer
// restores the prior pasteboard items only if nobody changed the clipboard.
pub fn paste(focus: &Focus) -> Result<()> {
    ensure!(
        focus.still_focused(),
        "Focus changed; use Copy last dictation"
    );
    for down in [true, false] {
        let ev = OwnedCf::new(unsafe { CGEventCreateKeyboardEvent(null_mut(), 9, down) })
            .ok_or_else(|| anyhow::anyhow!("Failed to create paste event"))?;
        unsafe {
            CGEventSetFlags(ev.as_ptr(), COMMAND);
            CGEventPost(0, ev.as_ptr());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_hold_and_release() {
        let mut s = Shortcut::default();
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: LEFT,
                    flags: COMMAND | 8
                },
                RIGHT
            ),
            ShortcutEvent::Ignore
        );
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: RIGHT,
                    flags: COMMAND | 16
                },
                RIGHT
            ),
            ShortcutEvent::Press
        );
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: RIGHT,
                    flags: 0
                },
                RIGHT
            ),
            ShortcutEvent::Release
        );
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: LEFT,
                    flags: COMMAND | 8
                },
                LEFT
            ),
            ShortcutEvent::Press
        );
        assert_eq!(s.handle(KeyEvent::OtherKey, LEFT), ShortcutEvent::Cancel);
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: LEFT,
                    flags: 0
                },
                LEFT
            ),
            ShortcutEvent::Release
        );
    }
    #[test]
    fn prevents_combo_and_resets_after_tap_loss() {
        let mut s = Shortcut::default();
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: RIGHT,
                    flags: COMMAND | 16 | 8
                },
                RIGHT
            ),
            ShortcutEvent::Cancel
        );
        assert_eq!(s.handle(KeyEvent::TapLost, RIGHT), ShortcutEvent::Cancel);
        assert_eq!(
            s.handle(
                KeyEvent::Modifier {
                    key: RIGHT,
                    flags: COMMAND | 16
                },
                RIGHT
            ),
            ShortcutEvent::Press
        );
    }
}
