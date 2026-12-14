//! The capsule's words for what happened, and host errors as a person
//! would say them.
use crate::desktop::i18n::tr;

/// Name the finished item and what happened to it (it can also be a ZIP).
pub(crate) fn annotation() -> &'static str {
    tr("Annotation copied")
}
/// A host error (`{error:#}`, outer context first) as the capsule's reason,
/// in words a person would say, or nothing: the technical cause goes to
/// the log, never beside the message.
pub(super) fn plain_reason(error: &str) -> Option<String> {
    const MAX: usize = 44;
    let line = error.lines().next().unwrap_or_default().trim();
    let cause = line.rsplit(": ").next().unwrap_or(line).trim();
    let technical = ["/", "\\", "://", "os error", "error:", "{", "0x"]
        .iter()
        .any(|mark| cause.contains(mark));
    if cause.is_empty() || technical || cause.chars().count() > MAX {
        tracing::warn!(error = %error, "capture capsule: reason left off the capsule");
        return None;
    }
    Some(cause.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_errors_read_plainly_or_not_at_all() {
        for (error, plain) in [
            (
                "Screen Recording permission is off for Appa",
                Some("Screen Recording permission is off for Appa"),
            ),
            (
                "the engine said: Unable to read attachment file:///Users/alex/a.png",
                None,
            ),
            ("writing the bundle: Permission denied (os error 13)", None),
        ] {
            assert_eq!(plain_reason(error).as_deref(), plain, "{error}");
        }
    }
}
