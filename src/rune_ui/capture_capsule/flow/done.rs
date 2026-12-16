//! The finished capsule's lines, and how long each stays.
use super::*;

/// The permission helper as the finished capsule draws it: what's needed
/// and why in one line, and the one thing to do about it.
pub(super) fn permission_done(need: CaptureNeed, grant: Grant) -> Done {
    Done {
        no_frame: true,
        ..permission_lines(need, grant)
    }
}

pub(super) fn permission_lines(need: CaptureNeed, grant: Grant) -> Done {
    let name = tr(need.name());
    let why = match need {
        CaptureNeed::ScreenRecording => None,
        CaptureNeed::Microphone => Some(tr("to hear you")),
        CaptureNeed::Accessibility => Some(tr("to follow your clicks")),
    };
    match grant {
        Grant::Off => Done {
            why: why.map(Into::into),
            ask: Some(tr("Allow").into()),
            ask_button: true,
            ..Done::plain(Lead::Warning, tr_fill("Appa needs {}", name))
        },
        Grant::Asked => Done {
            why: Some(tr("turn Appa on in System Settings").into()),
            ask: Some(tr("Allow").into()),
            ask_button: true,
            ..Done::plain(Lead::Warning, tr_fill("Appa needs {}", name))
        },
        Grant::Restart => Done {
            why: Some(tr("restart Appa to start annotating").into()),
            ask: Some(tr("Restart Appa").into()),
            ask_button: true,
            ..Done::plain(Lead::Warning, tr_fill("{} allowed", name))
        },
        Grant::Ready => Done {
            ask: Some(tr("Annotate").into()),
            ask_keys: true,
            ..Done::plain(Lead::Check, tr_fill("{} is on", name))
        },
    }
}

pub(super) fn hold_until(phase: &Phase) -> Option<f64> {
    match phase {
        Phase::Saved { at } => Some(at + tuning::get().done_hold_s),
        Phase::Failed { at, .. } => Some(at + tuning::get().brief_hold_s),
        Phase::Permission {
            grant: Grant::Ready,
            at,
            ..
        } => Some(at + tuning::get().done_hold_s),
        // Waiting on Kit: it stays a good while, and ✕ closes it.
        Phase::Permission { at, .. } => Some(at + PERMISSION_HOLD_S),
        _ => None,
    }
}
