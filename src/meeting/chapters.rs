//! Meeting chapters by topic. Earlier builds of Appa wrote them with Apple
//! Intelligence or OpenCode while a meeting recorded; nothing writes new
//! ones now. Chapters already in a manifest still extend the shown title
//! and give the menu bar's Copy Section.

use std::collections::BTreeSet;

use color_eyre::eyre::{Result, eyre};
use serde::{Deserialize, Serialize};

use super::{TranscriptEntry, TranscriptReader, read_manifest, section_markdown};

/// A chapter name sharing more than this share of its words with the base
/// title adds nothing to it.
const SAME_TOPIC_OVERLAP: f32 = 0.5;
/// A title with chapters names at most this many.
const TITLE_CHAPTERS: usize = 3;
const MAX_TITLE_CHARS: usize = 100;

/// One topic of a meeting, from `start_ms` to the next chapter's start.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Chapter {
    pub title: String,
    /// One line on what the chapter covers.
    #[serde(default)]
    pub summary: String,
    pub start_ms: u64,
}

/// The entries of chapter `index`: those starting at or after its start and
/// before the next chapter's.
pub fn chapter_entries(
    entries: &[TranscriptEntry],
    chapters: &[Chapter],
    index: usize,
) -> Vec<TranscriptEntry> {
    let Some(chapter) = chapters.get(index) else {
        return Vec::new();
    };
    let end = chapters.get(index + 1).map(|next| next.start_ms);
    entries
        .iter()
        .filter(|entry| {
            entry.start_ms >= chapter.start_ms && end.is_none_or(|end| entry.start_ms < end)
        })
        .cloned()
        .collect()
}

/// Chapter `index` of meeting `id` as Markdown, from its current transcript
/// (rolling while it records). For the menu bar's Copy Section.
pub fn section_for_id(id: &str, index: usize) -> Result<String> {
    let manifest = read_manifest(&super::root()?.join(id))?;
    let chapter = manifest
        .chapters
        .get(index)
        .ok_or_else(|| eyre!("the meeting has no chapter {}", index + 1))?;
    let entries = TranscriptReader::default().read(id)?;
    Ok(section_markdown(
        chapter,
        &chapter_entries(&entries, &manifest.chapters, index),
        manifest.labels(),
    ))
}

/// `base` followed by the chapters that cover the most time, in meeting
/// order: `Team sync: image storage, motion lint, chat app name`. Chapters
/// that repeat the base, or would take the title past `MAX_TITLE_CHARS`,
/// are left out; with fewer than two chapters, or nothing left to add, the
/// base stands alone.
pub(super) fn titled(base: &str, chapters: &[Chapter], end_ms: Option<u64>) -> String {
    let base = base.trim();
    if chapters.len() < 2 {
        return base.into();
    }
    let bases = [base.to_string()];
    let last_start = chapters.last().map_or(0, |chapter| chapter.start_ms);
    let end_ms = end_ms.unwrap_or(last_start).max(last_start);
    let mut ranked = chapters
        .iter()
        .enumerate()
        .filter(|(_, chapter)| overlap(&chapter.title, &bases) <= SAME_TOPIC_OVERLAP)
        .map(|(index, chapter)| {
            let end = chapters.get(index + 1).map_or(end_ms, |next| next.start_ms);
            (end.saturating_sub(chapter.start_ms), index)
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(length, index)| (std::cmp::Reverse(*length), *index));
    let mut picked = ranked
        .into_iter()
        .take(TITLE_CHAPTERS)
        .map(|(_, index)| index)
        .collect::<Vec<_>>();
    picked.sort_unstable();
    let mut names = Vec::<&str>::new();
    for index in picked {
        let title = chapters[index].title.trim();
        if names.iter().any(|name| name.eq_ignore_ascii_case(title)) {
            continue;
        }
        let length = base.len() + 2 + names.iter().map(|name| name.len() + 2).sum::<usize>();
        // A shorter chapter later on may still fit.
        if length + title.len() <= MAX_TITLE_CHARS {
            names.push(title);
        }
    }
    if names.is_empty() {
        base.into()
    } else {
        format!("{base}: {}", names.join(", "))
    }
}

/// The share of `title`'s words found in `names`; a name without content
/// words counts as entirely known.
fn overlap(title: &str, names: &[String]) -> f32 {
    let words = content_words(title);
    if words.is_empty() {
        return 1.0;
    }
    let known = names
        .iter()
        .flat_map(|name| content_words(name))
        .collect::<BTreeSet<_>>();
    words.intersection(&known).count() as f32 / words.len() as f32
}

const STOP_WORDS: &[&str] = &[
    "the",
    "and",
    "for",
    "with",
    "about",
    "from",
    "that",
    "this",
    "into",
    "their",
    "our",
    "your",
    "are",
    "was",
    "will",
    "its",
    "discussion",
    "talk",
    "meeting",
    "review",
    "update",
];

fn content_words(text: &str) -> BTreeSet<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| word.chars().count() >= 3)
        .map(|word| {
            let word = word.to_lowercase();
            word.strip_suffix('s')
                .filter(|stem| stem.len() >= 3)
                .map_or(word.clone(), str::to_owned)
        })
        .filter(|word| !STOP_WORDS.contains(&word.as_str()))
        .collect()
}

#[cfg(test)]
#[path = "chapters_tests.rs"]
mod tests;
