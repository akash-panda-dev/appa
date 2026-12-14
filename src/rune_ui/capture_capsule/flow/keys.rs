//! The keys the capsule takes from Appa's tap, and what the capture shortcut
//! does over a finished capsule that shows Paste.
use super::*;

impl Flow {
    /// Whether the capture shortcut presses Paste now (Labs › Shortcut
    /// pastes a capture): the lab is on and the capsule shows Paste.
    pub(super) fn shortcut_pastes_now(&self) -> bool {
        self.shortcut_pastes && self.paste_bundle().is_some()
    }

    /// Whether the capture shortcut presses Paste while it shows; read from
    /// Labs › Shortcut pastes a capture on every poll.
    pub(crate) fn set_shortcut_pastes(&mut self, on: bool) {
        self.shortcut_pastes = on;
    }

    /// The keys the capsule takes from Appa's tap: the picker's, or, with
    /// Labs › Shortcut pastes a capture, the shortcut that presses Paste.
    pub(crate) fn keys(&self) -> Option<crate::capture_host::CapsuleKeys> {
        use crate::capture_host::CapsuleKeys;
        if self.shortcut_pastes_now() {
            return Some(CapsuleKeys::Shortcut);
        }
        match &self.phase {
            Phase::Selecting(_) => Some(CapsuleKeys::Picker),
            // Never Escape here: it goes to the app in front.
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture_host::CapsuleKeys;

    fn written(shortcut_pastes: bool) -> Flow {
        let mut flow = Flow::new();
        flow.set_shortcut_pastes(shortcut_pastes);
        flow.input(
            Input::Written {
                bundle: "shown.scrawl".into(),
            },
            0.0,
        );
        flow
    }

    fn shows_paste(flow: &Flow) -> bool {
        matches!(flow.pres(0.2), Pres::Done(done) if done.paste)
    }

    #[test]
    fn the_capture_shortcut_pastes_while_paste_shows() {
        let mut flow = written(true);
        assert!(shows_paste(&flow));
        assert_eq!(
            flow.keys(),
            Some(CapsuleKeys::Shortcut),
            "the capsule takes the shortcut"
        );
        assert_eq!(
            flow.input(Input::Record, 0.3),
            [Action::Paste("shown.scrawl".into())]
        );
        assert_eq!(flow.keys(), None, "the next press records");
        assert!(flow.input(Input::Record, 0.4).is_empty());
    }

    #[test]
    fn the_capture_shortcut_records_while_the_lab_is_off() {
        let mut off = written(false);
        assert_eq!(off.keys(), None);
        assert!(off.input(Input::Record, 0.2).is_empty());
        assert!(shows_paste(&off));
    }
}
