//! How the capsule moves on an input from the host or the keys.
use super::*;

impl Flow {
    pub(super) fn step(&mut self, input: Input, now: f64) -> Vec<Action> {
        let mut actions = Vec::new();
        match input {
            Input::NothingHeard => {
                self.silent = true;
                return actions;
            }
            Input::CopyFailed => {
                self.uncopied = true;
                return actions;
            }
            Input::Copied => {
                self.uncopied = false;
                return actions;
            }
            Input::Drawing(on) => {
                self.drawing = on;
                return actions;
            }
            Input::Clip(clip) => {
                self.clip = clip;
                return actions;
            }
            Input::Phone(phone) => {
                self.phone = phone;
                if !phone && self.phase == Phase::Selecting(Mode::Iphone) {
                    self.phase = Phase::Selecting(Mode::Screen);
                }
                return actions;
            }
            // A capture finishing without its screen: its capsule says
            // what became of it first.
            Input::NeedsPermission(need, asked_by)
                if matches!(self.phase, Phase::Processing | Phase::Saved { .. }) =>
            {
                self.helper_next = Some((need, asked_by));
                return actions;
            }
            Input::NeedsPermission(need, asked_by) => {
                self.helper_next = None;
                // Pressed again while it's up: it stays as it stands, but
                // the newest ask is what its grant returns to.
                let grant = match &self.phase {
                    Phase::Permission {
                        need: shown, grant, ..
                    } if *shown == need => *grant,
                    _ => Grant::Off,
                };
                self.phase = Phase::Permission {
                    need,
                    grant,
                    at: now,
                    asked_by,
                };
                return actions;
            }
            Input::Permission(need, grant) => {
                if let Phase::Permission {
                    need: shown,
                    grant: was,
                    at,
                    ..
                } = &mut self.phase
                {
                    // Still off once Allow was pressed: it waits on System
                    // Settings.
                    let grant = if grant == Grant::Off && *was == Grant::Asked {
                        Grant::Asked
                    } else {
                        grant
                    };
                    if (*shown, *was) != (need, grant) {
                        *shown = need;
                        *was = grant;
                        *at = now;
                    }
                }
                return actions;
            }
            Input::Stage(Stage::Recording) => {
                self.silent = false;
                self.uncopied = false;
                if !matches!(self.phase, Phase::Recording { .. }) {
                    self.drawing = false;
                }
            }
            _ => {}
        }
        let phase = std::mem::replace(&mut self.phase, Phase::Hidden);
        self.phase = match (phase, input) {
            (_, Input::Stage(stage)) => match stage {
                Stage::Recording => Phase::Recording {
                    chips_until: None,
                    discard_until: None,
                },
                Stage::Stopping | Stage::Transcribing | Stage::Rendering | Stage::Writing => {
                    Phase::Processing
                }
                Stage::Done => Phase::Saved { at: now },
                Stage::Cancelled => {
                    self.clip = false;
                    Phase::Hidden
                }
                Stage::Failed => Phase::Failed {
                    at: now,
                    what: Failure::Save,
                    why: None,
                },
            },
            (_, Input::Failed(what, why)) => Phase::Failed {
                at: now,
                what,
                why: why.as_deref().and_then(plain_reason),
            },
            (
                Phase::Recording {
                    chips_until,
                    discard_until,
                },
                Input::Worked,
            ) => Phase::Recording {
                chips_until: chips_until.map(|until| {
                    until
                        .min(until - tuning::get().chips_open_s + CHIPS_MIN_S)
                        .max(now)
                }),
                discard_until,
            },
            (Phase::Recording { .. } | Phase::Processing, Input::Gone) => {
                self.clip = false;
                Phase::Hidden
            }
            (Phase::Selecting(mode), Input::Record) => {
                actions.push(Action::Record(mode));
                Phase::Selecting(mode)
            }
            // Escape closes the picker, but never ends a recording: it may be
            // meant for the app being recorded.
            (Phase::Selecting(_), Input::Escape) => {
                actions.push(Action::Cancel);
                Phase::Hidden
            }
            (Phase::Saved { .. } | Phase::Failed { .. }, Input::Dismiss) => Phase::Dismissed,
            (_, Input::Dismiss) => Phase::Hidden,
            (phase, _) => phase,
        };
        actions
    }
}
