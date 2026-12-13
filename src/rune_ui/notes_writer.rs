//! The progress line that names what writes a meeting's notes: one rule for
//! the Meetings pane and the finished-meeting capsule, which both say notes
//! are being written (#2062, #1151). Only Apple Intelligence writes them.

use crate::desktop::i18n::tr;

/// What a pane or capsule says while the notes are being written.
pub(super) fn running_label() -> &'static str {
    tr("Writing a title and summary with Apple Intelligence…")
}
