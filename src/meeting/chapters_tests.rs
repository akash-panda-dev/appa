use super::*;
use crate::meeting::MeetingSource;

fn chapter(title: &str, start_ms: u64) -> Chapter {
    Chapter {
        title: title.into(),
        summary: String::new(),
        start_ms,
    }
}

#[test]
fn a_title_adds_the_longest_chapters_in_meeting_order() {
    let chapters = [
        chapter("Image storage", 0),
        chapter("Hello", 300_000),
        chapter("Motion lint", 320_000),
        chapter("Chat app name", 900_000),
        chapter("Team sync", 1_200_000),
    ];
    assert_eq!(
        titled("Team sync", &chapters, Some(1_800_000)),
        "Team sync: Image storage, Motion lint, Chat app name"
    );
    assert_eq!(
        titled(" Team sync ", &chapters[..1], Some(60_000)),
        "Team sync"
    );
    // Only chapters repeating the base: nothing to add.
    assert_eq!(
        titled(
            "Team sync",
            &[chapter("Team syncs", 0), chapter("Sync team", 200_000)],
            None
        ),
        "Team sync"
    );
    let long = [
        chapter("A very long chapter name about storage buckets", 0),
        chapter("Another very long chapter name about linting", 600_000),
        chapter("Yet another long chapter name about naming", 1_200_000),
    ];
    let title = titled("Team sync", &long, Some(1_800_000));
    assert!(title.len() <= MAX_TITLE_CHARS, "{title}");
    assert_eq!(
        title,
        "Team sync: A very long chapter name about storage buckets"
    );
    // The cap holds for the first name too; a shorter one may still fit.
    let first_too_long = [
        chapter(&"Storage ".repeat(12), 0),
        chapter("Motion lint", 900_000),
    ];
    assert_eq!(
        titled("Team sync", &first_too_long, Some(1_200_000)),
        "Team sync: Motion lint"
    );
}

fn entry(source: MeetingSource, start_ms: u64, text: &str) -> TranscriptEntry {
    TranscriptEntry::new(source, start_ms, start_ms + 5_000, text)
}
