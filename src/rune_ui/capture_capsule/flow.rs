//! What the capture capsule shows, decided from what happens: the
//! capture's stages from `capture_host`, and the keys and clicks the
//! capture input sends. Pure: no Rune, no clock of its own.
//! [`Flow::input`] and [`Flow::tick`] move it, [`Flow::pres`] says what the
//! capsule draws, and each returns the [`Action`]s the host carries out.

use scrawl_capture::capture::Stage;

use crate::capture_host::{AskedBy, CaptureNeed};
use crate::desktop::i18n::{tr, tr_fill};

use super::tuning;
mod done;
mod keys;
mod press;
mod step;
mod words;
use done::*;
pub(crate) use words::annotation;
use words::plain_reason;

/// The chips stay at least this long even when work starts at once, so
/// they are seen (Scrawl's `REVEAL_MIN_MS`).
pub(crate) const CHIPS_MIN_S: f64 = 0.9;
/// The chips never fold under the pointer, and stay this much longer once
/// it leaves (Scrawl's `REVEAL_LINGER_MS`).
pub(crate) const CHIPS_LINGER_S: f64 = 1.2;
/// The recording's ✕ asks "Discard?" for this long, then the capsule goes
/// back to recording; never while the pointer is on it, and this much
/// longer once it leaves.
pub(crate) const DISCARD_ASK_S: f64 = 4.0;
pub(crate) const DISCARD_LINGER_S: f64 = 1.5;
/// The permission helper waits this long for a grant, then folds; the
/// capture shortcut brings it back.
pub(crate) const PERMISSION_HOLD_S: f64 = 120.0;

/// What a capture records, picked from the capsule's chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mode {
    Area,
    Window,
    Screen,
    /// A cabled iPhone, offered only while one is.
    Iphone,
}

impl Mode {
    /// The chips, left to right: iPhone last, and only with one cabled.
    pub(crate) fn chips(phone: bool) -> impl Iterator<Item = Mode> {
        [Mode::Area, Mode::Window, Mode::Screen]
            .into_iter()
            // Wayland gives Appa no pointer to aim an area with yet.
            .filter(|mode| cfg!(not(target_os = "linux")) || *mode != Mode::Area)
            .chain(phone.then_some(Mode::Iphone))
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Mode::Area => tr("Area"),
            Mode::Window => tr("Window"),
            Mode::Screen => tr("Screen"),
            Mode::Iphone => "iPhone",
        }
    }

    /// Area and Window start once something is picked on screen; Screen
    /// and iPhone need a Record press.
    pub(crate) fn shows_record(self) -> bool {
        matches!(self, Mode::Screen | Mode::Iphone)
    }
}

/// What failed, for the finished capsule's headline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The capture never started recording.
    Start,
    /// It recorded, but wasn't written.
    Save,
}

/// Where the permission helper's grant stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grant {
    Off,
    /// Allow was pressed: System Settings and its guide are open.
    Asked,
    /// Granted, but Appa must restart to use it.
    Restart,
    /// Granted: the next capture records.
    Ready,
}

/// Everything that moves the capsule.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Input {
    /// A capture (or the Screenshots picker) was refused for a permission
    /// Appa lacks: the helper opens in its place, and its grant returns to
    /// what asked.
    NeedsPermission(CaptureNeed, AskedBy),
    /// How that permission stands now, while the helper shows.
    Permission(CaptureNeed, Grant),
    /// A capture's stage, from `capture_host`'s engine events.
    Stage(Stage),
    /// The finished annotation this capsule represents.
    Written {
        bundle: std::path::PathBuf,
    },
    /// Something failed, and why, when the host knows.
    Failed(Failure, Option<String>),
    /// An iPhone was cabled (true) or unplugged.
    Phone(bool),
    Drawing(bool),
    /// Screenshots video clip (hides Annotate's pen and source switcher).
    Clip(bool),
    /// The recording got its first click, scroll, or stroke: the chips
    /// fold, once they have been seen.
    Worked,
    /// The capture shortcut while the picker is open: record what it's on.
    Record,
    Escape,
    /// The ✕, or anything that should just close it.
    Dismiss,
    /// The recording it shows left the snapshot with no outcome: a chip's
    /// discard (the picker is already up) or `appa capture discard`.
    Gone,
    /// The written capture has no words: the microphone heard no speech.
    NothingHeard,
    /// The written capture's summary didn't reach the clipboard.
    CopyFailed,
    /// A retry put the written capture on the clipboard.
    Copied,
}

/// What the host should do about an input or a click.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Start recording in this mode: the capsule's Record, or the capture
    /// shortcut while it picks. The picker turns it into [`Self::Start`]
    /// on what it shows; without one, it records the pointer's display.
    Record(Mode),
    /// Start recording what the picker picked on screen.
    Start(crate::capture_host::CaptureTarget),
    /// The Screenshots picker, once its permission is granted: opens it
    /// again to shoot, or to record when `record` is set, instead of
    /// starting an Annotate capture.
    OpenScreenshots {
        record: bool,
    },
    /// The permission helper's Allow: macOS's prompt, or System Settings
    /// with the guide beside it.
    Allow(CaptureNeed),
    /// The permission helper's Restart Appa.
    Restart,
    /// Switch the recording's mode.
    Switch(Mode),
    Finish,
    Cancel,
    /// Drop the recording without an outcome: a chip turned the capsule
    /// into the picker in its place.
    Discard,
    /// Copy the capture to the clipboard again after a failed copy.
    Copy(std::path::PathBuf),
    /// Paste the capture into the app in front.
    Paste(std::path::PathBuf),
    /// Open the capture to look it over.
    Inspect,
    /// The pen: drawing on until it's clicked again.
    Pen,
}

/// The glyph before the finished capsule's label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lead {
    Check,
    Warning,
    /// The capture's first frame, in the check's place once it's decoded.
    Thumbnail,
}

/// A moment the capsule marks with a sound ([`Flow::take_cues`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cue {
    /// A capture started recording.
    Start,
    /// It stopped and is being written.
    Stop,
    /// A recording was discarded.
    Discarded,
    Failed,
}

/// The finished capsule: its lead, a quiet word on why, and the one thing
/// to do about it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Done {
    pub(crate) lead: Lead,
    pub(crate) text: String,
    pub(crate) why: Option<String>,
    /// The chip's label (Allow, Restart Appa, Try again, Annotate).
    pub(crate) ask: Option<String>,
    /// The capture shortcut's keycaps sit on the chip ("Annotate ⌥⇧S").
    pub(crate) ask_keys: bool,
    /// Draw `ask` as a filled pill button (Allow, Restart Appa, Try again)
    /// rather than plain text.
    pub(crate) ask_button: bool,
    pub(crate) inspect: bool,
    pub(crate) paste: bool,
    /// About no capture (the permission helper): its glyph never gives
    /// way to an earlier capture's frame.
    pub(crate) no_frame: bool,
}

impl Done {
    /// On an ordinary result its preview doubles as Inspect. The explicit
    /// Inspect icon stays on outcomes whose title describes something else.
    pub(super) fn inspect_preview(&self) -> bool {
        self.inspect && self.paste && self.text == annotation()
    }
    pub(crate) fn plain(lead: Lead, text: impl Into<String>) -> Self {
        Self {
            lead,
            text: text.into(),
            why: None,
            ask: None,
            ask_keys: false,
            ask_button: false,
            inspect: false,
            paste: false,
            no_frame: false,
        }
    }
}

/// What the capsule draws.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pres {
    Hidden,
    /// `phone`: an iPhone is cabled, so it has a chip.
    Selecting {
        mode: Mode,
        phone: bool,
    },
    /// `discarding`: its ✕ was pressed, and it asks before discarding.
    /// `pen`: the drawing pen beside the timer.
    Recording {
        chips: bool,
        phone: bool,
        discarding: bool,
        pen: Pen,
    },
    Processing,
    Done(Done),
}

impl Pres {
    pub(crate) fn phase(&self) -> &'static str {
        match self {
            Pres::Hidden => "hidden",
            Pres::Selecting { .. } => "selecting",
            Pres::Recording { .. } => "recording",
            Pres::Processing => "processing",
            Pres::Done(_) => "done",
        }
    }
}

/// The recording capsule's pen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pen {
    /// Off, On, or Hidden (Screenshots clip).
    Off,
    On,
    Hidden,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Hidden,
    /// A written capture was dismissed or its hold expired.
    Dismissed,
    Selecting(Mode),
    /// `discard_until`: the ✕ asks "Discard?" until then (Escape never
    /// ends a recording, so discarding takes two clicks).
    Recording {
        chips_until: Option<f64>,
        discard_until: Option<f64>,
    },
    Processing,
    /// Written and copied.
    Saved {
        at: f64,
    },
    Failed {
        at: f64,
        what: Failure,
        why: Option<String>,
    },
    /// The permission helper: a capture needs `need`, and its grant returns
    /// to `asked_by`.
    Permission {
        need: CaptureNeed,
        grant: Grant,
        at: f64,
        asked_by: AskedBy,
    },
}

/// The capsule's state machine.
#[derive(Clone, Debug)]
pub(crate) struct Flow {
    phase: Phase,
    written: Option<std::path::PathBuf>,
    /// The pointer is on the capsule.
    hovered: bool,
    /// No finished capsule leaves before this: the pointer's leaving gives
    /// it a moment more.
    hold_floor: f64,
    /// An iPhone is cabled.
    phone: bool,
    /// Sounds due, in order, for the host to play.
    cues: Vec<Cue>,
    /// The capture shown has no words.
    silent: bool,
    /// The capture shown isn't on the clipboard: its copy failed.
    uncopied: bool,
    /// The capture shortcut presses Paste while it shows (Labs › Shortcut
    /// pastes a capture).
    shortcut_pastes: bool,
    /// Annotate draws now.
    drawing: bool,
    /// The active recording is a Screenshots video clip.
    clip: bool,
    /// A capture that just finished with no screen asked for the
    /// permission helper: it opens once that capture's capsule folds, and
    /// returns to what asked.
    helper_next: Option<(CaptureNeed, AskedBy)>,
}

impl Default for Flow {
    fn default() -> Self {
        Self::new()
    }
}

impl Flow {
    pub(crate) fn new() -> Self {
        Self {
            phase: Phase::Hidden,
            written: None,
            hovered: false,
            hold_floor: 0.0,
            phone: false,
            cues: Vec::new(),
            silent: false,
            uncopied: false,
            shortcut_pastes: false,
            drawing: false,
            clip: false,
            helper_next: None,
        }
    }

    /// The sounds due since the last call.
    pub(crate) fn take_cues(&mut self) -> Vec<Cue> {
        std::mem::take(&mut self.cues)
    }

    /// The cue for moving from `before` to the current phase, if any.
    fn cue(&mut self, before: &Phase, actions: &[Action]) {
        let cue = match (before, &self.phase) {
            (Phase::Recording { .. }, Phase::Recording { .. }) => None,
            (_, Phase::Recording { .. }) => Some(Cue::Start),
            (Phase::Recording { .. }, Phase::Processing) => Some(Cue::Stop),
            (Phase::Failed { .. }, Phase::Failed { .. }) => None,
            (_, Phase::Failed { .. }) => Some(Cue::Failed),
            (Phase::Recording { .. } | Phase::Selecting(_), Phase::Hidden)
                if actions.contains(&Action::Cancel) =>
            {
                Some(Cue::Discarded)
            }
            _ => None,
        };
        self.cues.extend(cue);
    }

    /// The pointer came onto the capsule or left it: nothing folds under
    /// it, and leaving gives what was due a moment more.
    pub(crate) fn hover(&mut self, on: bool, now: f64) {
        self.hovered = on;
        if !on {
            self.hold_floor = self.hold_floor.max(now + CHIPS_LINGER_S);
        }
        if let (
            false,
            Phase::Recording {
                chips_until,
                discard_until,
            },
        ) = (on, &mut self.phase)
        {
            if let Some(until) = chips_until {
                *until = until.max(now + CHIPS_LINGER_S);
            }
            if let Some(until) = discard_until {
                *until = until.max(now + DISCARD_LINGER_S);
            }
        }
    }

    pub(crate) fn input(&mut self, input: Input, now: f64) -> Vec<Action> {
        if input == Input::Record && self.shortcut_pastes_now() {
            return self.click(super::surface::Id::Paste, now);
        }
        let input = match input {
            Input::Written { bundle } => {
                self.written = Some(bundle);
                Input::Stage(Stage::Done)
            }
            Input::Stage(_) => {
                self.written = None;
                input
            }
            input => input,
        };
        let before = self.phase.clone();
        let actions = self.step(input, now);
        self.cue(&before, &actions);
        actions
    }

    /// Runs what time decides: the chips closing and the finished capsule
    /// leaving. True when one was due.
    pub(crate) fn tick(&mut self, now: f64) -> bool {
        match &mut self.phase {
            Phase::Recording {
                chips_until,
                discard_until,
            } => {
                let mut due = false;
                for until in [chips_until, discard_until] {
                    if !self.hovered && until.is_some_and(|t| now >= t) {
                        *until = None;
                        due = true;
                    }
                }
                due
            }
            phase => {
                let was_permission = matches!(phase, Phase::Permission { .. });
                let due = !self.hovered
                    && hold_until(phase).is_some_and(|at| now >= at.max(self.hold_floor));
                if due {
                    self.phase = if let Some((need, asked_by)) = self.helper_next.take() {
                        Phase::Permission {
                            need,
                            grant: Grant::Off,
                            at: now,
                            asked_by,
                        }
                    } else if was_permission {
                        Phase::Hidden
                    } else {
                        Phase::Dismissed
                    };
                }
                due
            }
        }
    }

    /// When `tick` next has something to do.
    pub(crate) fn next_due(&self, _now: f64) -> Option<f64> {
        let due = match &self.phase {
            Phase::Recording {
                chips_until,
                discard_until,
            } => [*chips_until, *discard_until]
                .into_iter()
                .flatten()
                .min_by(f64::total_cmp)
                .filter(|_| !self.hovered),
            _ => None,
        };
        let hold = hold_until(&self.phase)
            .map(|at| at.max(self.hold_floor))
            .filter(|_| !self.hovered);
        [due, hold].into_iter().flatten().min_by(f64::total_cmp)
    }

    /// What the capsule draws at `now`.
    pub(crate) fn pres(&self, now: f64) -> Pres {
        let mut pres = self.pres_of(now);
        if let Pres::Done(done) = &mut pres {
            done.paste = self.paste_bundle().is_some();
        }
        // A copy that failed never reads as one that worked, and never offers
        // Paste (which needs the clipboard that just failed).
        if let Pres::Done(done) = &mut pres
            && self.uncopied
            && done.lead == Lead::Check
            && done.text == annotation()
        {
            done.lead = Lead::Warning;
            done.text = tr("Couldn't copy").into();
            if done.ask.is_none() && self.written.is_some() {
                done.ask = Some(tr("Try again").into());
                done.ask_button = true;
            }
        }
        // Scrawl's "No speech": a capture with no words still copies.
        if let Pres::Done(done) = &mut pres
            && self.silent
            && done.text == annotation()
            && done.why.is_none()
        {
            done.why = Some(tr("no speech").into());
        }
        pres
    }

    fn pres_of(&self, now: f64) -> Pres {
        match &self.phase {
            Phase::Hidden | Phase::Dismissed => Pres::Hidden,
            Phase::Selecting(mode) => Pres::Selecting {
                mode: *mode,
                phone: self.phone,
            },
            Phase::Recording {
                chips_until,
                discard_until,
            } => {
                let discarding = discard_until.is_some_and(|t| self.hovered || now < t);
                let pen = match (self.clip, self.drawing) {
                    (true, _) => Pen::Hidden,
                    (false, true) => Pen::On,
                    (false, false) => Pen::Off,
                };
                Pres::Recording {
                    chips: !discarding && chips_until.is_some_and(|t| self.hovered || now < t),
                    phone: self.phone,
                    discarding,
                    pen,
                }
            }
            Phase::Processing => Pres::Processing,
            Phase::Saved { .. } => Pres::Done(Done {
                inspect: true,
                ..Done::plain(Lead::Check, annotation())
            }),
            Phase::Failed { what, why, .. } => Pres::Done(Done {
                why: why.clone(),
                ..Done::plain(
                    Lead::Warning,
                    match what {
                        Failure::Start => tr("Couldn't start"),
                        Failure::Save => tr("Couldn't save"),
                    },
                )
            }),
            Phase::Permission { need, grant, .. } => Pres::Done(permission_done(*need, *grant)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(flow: &Flow, now: f64) -> Done {
        match flow.pres(now) {
            Pres::Done(done) => done,
            other => panic!("not done: {other:?}"),
        }
    }

    #[test]
    fn paste_only_hands_off_the_shown_written_annotation_once() {
        use super::super::surface::Id;
        let mut flow = Flow::new();
        assert!(flow.click(Id::Paste, 0.0).is_empty());
        flow.input(
            Input::Written {
                bundle: "shown.scrawl".into(),
            },
            1.0,
        );
        assert!(done(&flow, 1.3).paste);
        assert_eq!(
            flow.click(Id::Paste, 1.3),
            [Action::Paste("shown.scrawl".into())]
        );
        assert!(flow.click(Id::Paste, 1.4).is_empty());
    }

    #[test]
    fn the_capsule_takes_only_the_keys_its_state_needs() {
        use crate::capture_host::CapsuleKeys;
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        assert_eq!(flow.keys(), None);
        flow.click(super::super::surface::Id::Source, 0.5);
        flow.click(super::super::surface::Id::Mode(Mode::Window), 1.0);
        assert_eq!(flow.keys(), Some(CapsuleKeys::Picker));
        flow.input(Input::Stage(Stage::Done), 20.0);
        assert_eq!(flow.keys(), None);
    }

    #[test]
    fn cues_mark_start_stop_discarding_and_failing() {
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        assert_eq!(flow.take_cues(), [Cue::Start]);
        flow.input(Input::Stage(Stage::Recording), 0.1);
        assert!(flow.take_cues().is_empty(), "a repeat stage is silent");
        flow.click(super::super::surface::Id::Finish, 1.0);
        flow.input(Input::Stage(Stage::Stopping), 1.0);
        assert_eq!(flow.take_cues(), [Cue::Stop]);
        flow.input(Input::Stage(Stage::Done), 2.0);
        assert!(flow.take_cues().is_empty());

        // A discarded recording (Escape sounds nothing), and a failure.
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.input(Input::Escape, 0.5);
        flow.click(super::super::surface::Id::Cancel, 0.8);
        assert_eq!(flow.take_cues(), [Cue::Start]);
        flow.click(super::super::surface::Id::Discard, 1.0);
        assert_eq!(flow.take_cues(), [Cue::Discarded]);
        flow.input(Input::Failed(Failure::Start, None), 2.0);
        assert_eq!(flow.take_cues(), [Cue::Failed]);
    }

    #[test]
    fn nothing_heard_says_so() {
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.input(Input::NothingHeard, 1.0);
        flow.input(Input::Stage(Stage::Done), 1.0);
        let shown = done(&flow, 1.0);
        assert_eq!(shown.text, "Annotation copied");
        assert_eq!(shown.why.as_deref(), Some("no speech"));
        // The next recording starts fresh.
        flow.input(Input::Stage(Stage::Recording), 2.0);
        flow.input(Input::Stage(Stage::Done), 3.0);
        assert_eq!(done(&flow, 3.0).why, None);
    }

    /// The capsule says what reached the clipboard, the summary, and only
    /// once it did: a copy that failed says so, with a warning.
    #[test]
    fn a_failed_copy_never_reads_as_copied() {
        use super::super::surface::Id;
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.input(Input::Stage(Stage::Done), 1.0);
        let shown = done(&flow, 1.0);
        assert_eq!(shown.text, "Annotation copied");
        assert_eq!(shown.lead, Lead::Check);

        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.input(Input::CopyFailed, 1.0);
        flow.input(
            Input::Written {
                bundle: "sample.scrawl".into(),
            },
            1.0,
        );
        let shown = done(&flow, 1.0);
        assert_eq!(shown.text, "Couldn't copy");
        assert_eq!(shown.lead, Lead::Warning);
        assert!(!shown.paste, "failed copy never offers Paste");
        assert_eq!(shown.ask.as_deref(), Some("Try again"));
        assert!(shown.ask_button);
        assert_eq!(
            flow.click(Id::Ask, 1.5),
            vec![Action::Copy("sample.scrawl".into())]
        );
        // Once the retry copies, the capsule recovers cleanly.
        flow.input(Input::Copied, 1.6);
        let recovered = done(&flow, 1.6);
        assert_eq!(recovered.lead, Lead::Check);
        assert_eq!(recovered.text, "Annotation copied");
        assert!(recovered.paste);
        // The next recording starts fresh.
        flow.input(Input::Stage(Stage::Recording), 2.0);
        flow.input(Input::Stage(Stage::Done), 3.0);
        assert_eq!(done(&flow, 3.0).text, "Annotation copied");
    }

    #[test]
    fn cancel_and_failure() {
        use super::super::surface::Id;
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.click(Id::Cancel, 0.5);
        assert_eq!(flow.click(Id::Discard, 1.0), vec![Action::Cancel]);
        assert_eq!(flow.pres(1.0), Pres::Hidden);
        flow.input(Input::Stage(Stage::Failed), 2.0);
        assert_eq!(done(&flow, 2.0).lead, Lead::Warning);
        flow.tick(2.0 + tuning::get().brief_hold_s);
        assert_eq!(flow.pres(9.0), Pres::Hidden);
        flow.input(
            Input::Failed(
                Failure::Start,
                Some("starting the capture: the window closed".into()),
            ),
            10.0,
        );
        assert_eq!(done(&flow, 10.0).text, "Couldn't start");
        assert_eq!(done(&flow, 10.0).why.as_deref(), Some("the window closed"));
        flow.input(Input::Failed(Failure::Save, None), 11.0);
        assert_eq!(done(&flow, 11.0).text, "Couldn't save");
    }

    #[test]
    fn a_recording_that_leaves_unseen_hides_the_capsule_but_not_the_picker() {
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.input(Input::Gone, 1.0);
        assert_eq!(flow.pres(1.0), Pres::Hidden);

        flow.input(Input::Stage(Stage::Recording), 2.0);
        flow.click(super::super::surface::Id::Source, 2.1);
        flow.click(super::super::surface::Id::Mode(Mode::Area), 2.5);
        flow.input(Input::Gone, 2.6);
        assert!(matches!(flow.pres(2.6), Pres::Selecting { .. }));
    }

    #[test]
    fn stages_walk_the_capsule_through_a_capture() {
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        assert_eq!(
            flow.pres(0.0),
            Pres::Recording {
                chips: false,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );
        flow.click(super::super::surface::Id::Source, 1.0);
        assert_eq!(
            flow.pres(1.0),
            Pres::Recording {
                chips: true,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );
        assert!(flow.tick(1.0 + tuning::get().chips_open_s));
        assert_eq!(
            flow.pres(5.0),
            Pres::Recording {
                chips: false,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );
        for stage in [Stage::Stopping, Stage::Transcribing, Stage::Writing] {
            flow.input(Input::Stage(stage), 6.0);
            assert_eq!(flow.pres(6.0), Pres::Processing);
        }
        flow.input(Input::Stage(Stage::Done), 7.0);
        assert_eq!(done(&flow, 7.0).text, annotation());
        assert!(flow.tick(7.0 + tuning::get().done_hold_s));
        assert_eq!(flow.pres(40.0), Pres::Hidden);
    }

    #[test]
    fn the_pen_lights_while_drawing() {
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        let pen = |flow: &Flow, now| match flow.pres(now) {
            Pres::Recording { pen, .. } => pen,
            other => panic!("{other:?}"),
        };
        assert_eq!(pen(&flow, 1.0), Pen::Off);
        flow.input(Input::Drawing(true), 4.0);
        assert_eq!(pen(&flow, 4.0), Pen::On);
        flow.input(Input::Drawing(false), 5.0);
        assert_eq!(pen(&flow, 5.0), Pen::Off);
        assert_eq!(
            flow.click(super::super::surface::Id::Pen, 6.0),
            [Action::Pen]
        );
        // A new recording starts with the pen off.
        flow.input(Input::Drawing(true), 7.0);
        flow.input(Input::Stage(Stage::Done), 8.0);
        flow.input(Input::Stage(Stage::Recording), 9.0);
        assert_eq!(pen(&flow, 9.5), Pen::Off);
    }

    #[test]
    fn chips_fold_once_seen_when_work_starts_but_never_under_the_pointer() {
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.click(super::super::surface::Id::Source, 0.0);
        flow.input(Input::Worked, 0.2);
        assert!(!flow.tick(0.5), "seen for CHIPS_MIN_S first");
        assert!(flow.tick(CHIPS_MIN_S));
        assert_eq!(
            flow.pres(1.0),
            Pres::Recording {
                chips: false,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );

        flow.click(super::super::surface::Id::Source, 2.0);
        flow.hover(true, 3.0);
        assert_eq!(flow.next_due(5.0), None);
        assert!(!flow.tick(2.0 + tuning::get().chips_open_s + 1.0));
        assert_eq!(
            flow.pres(7.0),
            Pres::Recording {
                chips: true,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );
        flow.hover(false, 7.0);
        assert!(!flow.tick(7.0 + CHIPS_LINGER_S - 0.1));
        assert!(flow.tick(7.0 + CHIPS_LINGER_S));
    }

    #[test]
    fn the_shortcut_records_the_pickers_screen_and_a_chip_discards_the_recording() {
        use super::super::surface::Id;
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.click(super::super::surface::Id::Source, 0.0);
        flow.click(Id::Mode(Mode::Window), 0.2);
        flow.click(Id::Mode(Mode::Screen), 0.3);
        assert_eq!(
            flow.input(Input::Record, 0.5),
            [Action::Record(Mode::Screen)]
        );
        flow.click(Id::Mode(Mode::Window), 0.6);
        assert_eq!(
            flow.input(Input::Record, 0.7),
            [Action::Record(Mode::Window)]
        );
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.click(super::super::surface::Id::Source, 0.0);
        assert_eq!(
            flow.click(super::super::surface::Id::Mode(Mode::Window), 0.5),
            [Action::Discard]
        );
        assert_eq!(
            flow.pres(0.5),
            Pres::Selecting {
                mode: Mode::Window,
                phone: false
            }
        );
    }

    #[test]
    fn the_screen_chip_folds_and_the_iphone_chip_restarts_on_the_phone() {
        use super::super::surface::Id;
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        flow.click(super::super::surface::Id::Source, 0.0);
        assert_eq!(
            flow.pres(0.1),
            Pres::Recording {
                chips: true,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );
        assert_eq!(flow.click(Id::Mode(Mode::Screen), 0.5), []);
        assert_eq!(
            flow.pres(0.5),
            Pres::Recording {
                chips: false,
                phone: false,
                discarding: false,
                pen: Pen::Off,
            }
        );

        flow.input(Input::Phone(true), 1.0);
        flow.click(super::super::surface::Id::Source, 1.0);
        assert_eq!(
            flow.pres(1.1),
            Pres::Recording {
                chips: true,
                phone: true,
                discarding: false,
                pen: Pen::Off,
            }
        );
        assert_eq!(
            flow.click(Id::Mode(Mode::Iphone), 1.5),
            [Action::Switch(Mode::Iphone)]
        );
        assert_eq!(
            flow.pres(1.5),
            Pres::Recording {
                chips: false,
                phone: true,
                discarding: false,
                pen: Pen::Off,
            }
        );

        // Unplugged while the picker is on it: back to Screen.
        flow.input(Input::Stage(Stage::Recording), 1.8);
        flow.click(super::super::surface::Id::Source, 1.8);
        flow.click(Id::Mode(Mode::Window), 1.9);
        flow.click(Id::Mode(Mode::Iphone), 2.0);
        flow.input(Input::Phone(false), 2.5);
        assert_eq!(
            flow.pres(2.5),
            Pres::Selecting {
                mode: Mode::Screen,
                phone: false
            }
        );
    }

    #[test]
    fn discarding_a_recording_takes_two_clicks() {
        use super::super::surface::Id;
        let discarding = |flow: &Flow, now| {
            matches!(
                flow.pres(now),
                Pres::Recording {
                    discarding: true,
                    chips: false,
                    ..
                }
            )
        };
        let mut flow = Flow::new();
        flow.input(Input::Stage(Stage::Recording), 0.0);
        assert_eq!(flow.keys(), None, "Escape stays the app's");
        assert!(flow.input(Input::Escape, 0.5).is_empty());
        assert!(matches!(flow.pres(0.5), Pres::Recording { .. }));
        assert!(flow.click(Id::Discard, 0.6).is_empty(), "not asked yet");

        assert!(flow.click(Id::Cancel, 1.0).is_empty());
        assert!(discarding(&flow, 1.0));
        assert!(flow.input(Input::Escape, 1.5).is_empty());
        assert!(discarding(&flow, 1.5));
        assert_eq!(flow.keys(), None);
        // Nothing clicked: back to recording on its own.
        assert_eq!(flow.next_due(1.0), Some(1.0 + DISCARD_ASK_S));
        assert!(!flow.tick(1.0 + DISCARD_ASK_S - 0.1));
        assert!(flow.tick(1.0 + DISCARD_ASK_S));
        assert!(!discarding(&flow, 1.0 + DISCARD_ASK_S));
        assert!(flow.cues.iter().all(|cue| *cue != Cue::Discarded));

        // Never under the pointer, and a moment after it leaves; the
        // chips' ✕ asks too.
        flow.click(super::super::surface::Id::Source, 9.0);
        assert!(flow.click(Id::Close, 10.0).is_empty());
        flow.hover(true, 10.0);
        assert!(!flow.tick(20.0));
        assert!(discarding(&flow, 20.0));
        flow.hover(false, 20.0);
        assert!(!flow.tick(20.0 + DISCARD_LINGER_S - 0.1));
        assert!(flow.tick(20.0 + DISCARD_LINGER_S));
        assert!(!discarding(&flow, 22.0));

        // Keep recording goes back at once.
        flow.click(Id::Cancel, 30.0);
        assert!(flow.click(Id::Keep, 31.0).is_empty());
        assert!(!discarding(&flow, 31.0));

        // Discard ends it, keeping nothing.
        flow.click(Id::Cancel, 40.0);
        assert_eq!(flow.click(Id::Discard, 41.0), [Action::Cancel]);
        assert_eq!(flow.pres(41.0), Pres::Hidden);

        // The picker still closes on Escape, and on ✕ at once.
        for close in [Input::Escape, Input::Dismiss] {
            let mut flow = Flow::new();
            flow.input(Input::Stage(Stage::Recording), 0.0);
            flow.click(super::super::surface::Id::Source, 0.5);
            flow.click(Id::Mode(Mode::Window), 1.0);
            assert_eq!(flow.keys(), Some(crate::capture_host::CapsuleKeys::Picker));
            if close == Input::Escape {
                assert_eq!(flow.input(close, 2.0), [Action::Cancel]);
            } else {
                assert_eq!(flow.click(Id::Close, 2.0), [Action::Cancel]);
            }
            assert_eq!(flow.pres(2.0), Pres::Hidden);
        }
    }

    #[test]
    fn the_permission_helper_asks_follows_the_grant_and_records_once_ready() {
        use super::super::surface::Id;
        let screen = CaptureNeed::ScreenRecording;
        let mut flow = Flow::new();
        // News of a grant with no helper up shows nothing.
        flow.input(Input::Permission(screen, Grant::Ready), 0.5);
        assert_eq!(flow.pres(0.5), Pres::Hidden);

        flow.input(Input::NeedsPermission(screen, AskedBy::Capture), 1.0);
        let shown = done(&flow, 1.0);
        assert_eq!(shown.lead, Lead::Warning);
        assert_eq!(shown.text, "Appa needs Screen Recording");
        assert_eq!(shown.why, None);
        assert_eq!(shown.ask.as_deref(), Some("Allow"));
        assert!(shown.ask_button);
        assert_eq!(flow.keys(), None);

        assert_eq!(flow.click(Id::Ask, 2.0), vec![Action::Allow(screen)]);
        // Still off: it waits on System Settings, and the shortcut again
        // leaves it as it stands.
        flow.input(Input::Permission(screen, Grant::Off), 3.0);
        flow.input(Input::NeedsPermission(screen, AskedBy::Capture), 4.0);
        let waiting = done(&flow, 4.0);
        assert_eq!(
            waiting.why.as_deref(),
            Some("turn Appa on in System Settings")
        );
        // It waits a good while, and never folds under the pointer.
        flow.tick(60.0);
        assert_ne!(flow.pres(60.0), Pres::Hidden);

        flow.input(Input::Permission(screen, Grant::Restart), 61.0);
        let restart = done(&flow, 61.0);
        assert_eq!(restart.text, "Screen Recording allowed");
        assert_eq!(
            restart.why.as_deref(),
            Some("restart Appa to start annotating")
        );
        assert_eq!(restart.ask.as_deref(), Some("Restart Appa"));
        assert!(restart.ask_button);
        assert_eq!(flow.click(Id::Ask, 62.0), vec![Action::Restart]);

        flow.input(Input::Permission(screen, Grant::Ready), 63.0);
        let ready = done(&flow, 63.0);
        assert_eq!(ready.lead, Lead::Check);
        assert_eq!(ready.ask.as_deref(), Some("Annotate"));
        assert!(ready.ask_keys);
        assert_eq!(
            flow.click(Id::Ask, 64.0),
            vec![Action::Record(Mode::Screen)]
        );
        assert_eq!(flow.pres(64.0), Pres::Hidden);

        // Unanswered, it folds; ✕ closes it at once.
        flow.input(
            Input::NeedsPermission(CaptureNeed::Microphone, AskedBy::Capture),
            70.0,
        );
        assert_eq!(done(&flow, 70.0).text, "Appa needs Microphone");
        assert!(flow.tick(70.0 + PERMISSION_HOLD_S));
        assert_eq!(flow.pres(70.0 + PERMISSION_HOLD_S), Pres::Hidden);
        flow.input(Input::NeedsPermission(screen, AskedBy::Capture), 300.0);
        flow.click(Id::Close, 301.0);
        assert_eq!(flow.pres(301.0), Pres::Hidden);
        // A capture that starts takes its place.
        flow.input(Input::NeedsPermission(screen, AskedBy::Capture), 302.0);
        flow.input(Input::Stage(Stage::Recording), 303.0);
        assert!(matches!(flow.pres(303.0), Pres::Recording { .. }));
    }

    #[test]
    fn a_granted_screenshots_permission_reopens_its_picker() {
        use super::super::surface::Id;
        let screen = CaptureNeed::ScreenRecording;
        for (record, action) in [
            (true, Action::OpenScreenshots { record: true }),
            (false, Action::OpenScreenshots { record: false }),
        ] {
            let mut flow = Flow::new();
            flow.input(
                Input::NeedsPermission(screen, AskedBy::Screenshots { record }),
                1.0,
            );
            assert_eq!(done(&flow, 1.0).text, "Appa needs Screen Recording");
            flow.input(Input::Permission(screen, Grant::Ready), 2.0);
            assert_eq!(flow.click(Id::Ask, 3.0), vec![action]);
            assert_eq!(flow.pres(3.0), Pres::Hidden, "the helper folds");
        }

        // The newest ask is what the grant returns to: Annotate asked
        // first, then the record shortcut.
        let mut flow = Flow::new();
        flow.input(Input::NeedsPermission(screen, AskedBy::Capture), 1.0);
        flow.input(
            Input::NeedsPermission(screen, AskedBy::Screenshots { record: true }),
            2.0,
        );
        flow.input(Input::Permission(screen, Grant::Ready), 3.0);
        assert_eq!(
            flow.click(Id::Ask, 4.0),
            vec![Action::OpenScreenshots { record: true }]
        );
        // The other way round, Annotate records its own capture.
        let mut flow = Flow::new();
        flow.input(
            Input::NeedsPermission(screen, AskedBy::Screenshots { record: false }),
            1.0,
        );
        flow.input(Input::NeedsPermission(screen, AskedBy::Capture), 2.0);
        flow.input(Input::Permission(screen, Grant::Ready), 3.0);
        assert_eq!(flow.click(Id::Ask, 4.0), vec![Action::Record(Mode::Screen)]);
    }
}
