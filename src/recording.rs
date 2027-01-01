//! What happens to a recording when it stops. No macOS types, so it can be tested anywhere.
use std::time::Instant;

/// Why a recording that keeps its audio stopped. Pressing another key discards it instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Released,
    FocusChanged,
    Limit,
    DeviceFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    InsertIfFocused,
    CopyOnly,
}

impl StopReason {
    /// Update the reason after closing the microphone without losing a copy-only
    /// focus-change decision.
    pub fn after_capture(self, failed: bool) -> Self {
        if failed && self != Self::FocusChanged {
            Self::DeviceFailed
        } else {
            self
        }
    }

    /// `focused` says whether the original field has focus when the recording stops.
    pub fn delivery(self, focused: bool) -> Delivery {
        if self != Self::FocusChanged && focused {
            Delivery::InsertIfFocused
        } else {
            Delivery::CopyOnly
        }
    }
}

impl Delivery {
    /// A copy-only result gets no target, so it cannot be inserted later.
    pub fn target<F>(self, focus: F) -> Option<F> {
        (self == Self::InsertIfFocused).then_some(focus)
    }
}

/// `F` is the focused field and `C` the open microphone.
pub enum Recording<F, C> {
    Idle,
    Pending(Instant, F),
    Active(Instant, C, F),
    Cancelled,
    /// Stopped early while the shortcut may still be held. The audio is already being handled.
    Stopped,
}

/// What releasing the shortcut asks for.
pub enum Released<F, C> {
    Finish(C, F),
    Reset,
    Ignore,
}

impl<F, C> Recording<F, C> {
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle | Self::Cancelled | Self::Stopped)
    }

    pub fn release(&mut self) -> Released<F, C> {
        match std::mem::replace(self, Self::Idle) {
            Self::Active(_, capture, focus) => Released::Finish(capture, focus),
            Self::Stopped => Released::Ignore,
            _ => Released::Reset,
        }
    }

    /// Another key was pressed. False if there is nothing left to discard.
    pub fn cancel(&mut self) -> bool {
        if matches!(self, Self::Stopped) {
            return false;
        }
        *self = Self::Cancelled;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active() -> Recording<(), ()> {
        Recording::Active(Instant::now(), (), ())
    }

    #[test]
    fn release_in_the_same_field_inserts() {
        assert_eq!(
            StopReason::Released.delivery(true),
            Delivery::InsertIfFocused
        );
    }

    #[test]
    fn focus_change_while_recording_is_copy_only() {
        assert_eq!(StopReason::FocusChanged.delivery(false), Delivery::CopyOnly);
        // Returning to the field does not change that.
        assert_eq!(StopReason::FocusChanged.delivery(true), Delivery::CopyOnly);
    }

    #[test]
    fn focus_change_survives_microphone_failure_during_stop() {
        let reason = StopReason::FocusChanged.after_capture(true);
        assert_eq!(reason, StopReason::FocusChanged);
        assert_eq!(reason.delivery(true).target("original field"), None);
    }

    #[test]
    fn microphone_failure_after_other_stop_reasons_is_reported() {
        for reason in [
            StopReason::Released,
            StopReason::Limit,
            StopReason::DeviceFailed,
        ] {
            assert_eq!(reason.after_capture(true), StopReason::DeviceFailed);
            assert_eq!(reason.after_capture(false), reason);
        }
        assert_eq!(
            StopReason::FocusChanged.after_capture(false),
            StopReason::FocusChanged
        );
    }

    #[test]
    fn focus_changed_at_release_is_copy_only() {
        assert_eq!(StopReason::Released.delivery(false), Delivery::CopyOnly);
    }

    #[test]
    fn limit_inserts_only_with_focus() {
        assert_eq!(StopReason::Limit.delivery(true), Delivery::InsertIfFocused);
        assert_eq!(StopReason::Limit.delivery(false), Delivery::CopyOnly);
    }

    #[test]
    fn device_failure_inserts_only_with_focus() {
        assert_eq!(
            StopReason::DeviceFailed.delivery(true),
            Delivery::InsertIfFocused
        );
        assert_eq!(StopReason::DeviceFailed.delivery(false), Delivery::CopyOnly);
    }

    #[test]
    fn copy_only_has_no_insertion_target() {
        assert_eq!(Delivery::CopyOnly.target("field"), None);
        assert_eq!(Delivery::InsertIfFocused.target("field"), Some("field"));
    }

    #[test]
    fn release_finishes_an_active_recording() {
        let mut recording = active();
        assert!(matches!(recording.release(), Released::Finish((), ())));
        assert!(matches!(recording, Recording::Idle));
    }

    #[test]
    fn release_after_an_early_stop_does_nothing() {
        let mut recording: Recording<(), ()> = Recording::Stopped;
        assert!(matches!(recording.release(), Released::Ignore));
        assert!(matches!(recording, Recording::Idle));
    }

    #[test]
    fn another_key_after_an_early_stop_does_nothing() {
        let mut recording: Recording<(), ()> = Recording::Stopped;
        assert!(!recording.cancel());
        assert!(matches!(recording.release(), Released::Ignore));
    }

    #[test]
    fn another_key_discards_an_active_recording() {
        let mut recording = active();
        assert!(recording.cancel());
        assert!(matches!(recording.release(), Released::Reset));
    }
}
