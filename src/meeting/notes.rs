//! Meeting notes (a title and a short summary) that earlier builds of Appa
//! wrote with Apple Intelligence or OpenCode. Nothing writes new notes now;
//! notes already in a manifest still read, title the meeting, and render in
//! its Markdown.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;

use color_eyre::eyre::Result;
use serde::{Deserialize, Deserializer, Serialize};

use super::{MeetingManifest, TranscriptEntry};
use crate::desktop::events::now_ms;

/// The writer that produced a meeting's notes, kept with them in the
/// manifest and named in the exported Markdown.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "writer", rename_all = "snake_case")]
pub enum NotesWriter {
    /// Written by an earlier Appa with Apple Intelligence.
    AppleIntelligence,
    /// Written by an earlier Appa through OpenCode.
    #[serde(rename = "opencode")]
    OpenCode {
        /// `provider/model`, when Appa named the model; `None` when
        /// OpenCode's own default answered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
}

pub(super) const NOTES_START: &str = "<!-- appa:notes -->";
pub(super) const NOTES_END: &str = "<!-- /appa:notes -->";

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct MeetingNotes {
    pub title: String,
    /// At most two sentences. Older manifests stored a list of points, and
    /// action items and decisions, which are read as joined text or ignored.
    #[serde(default, deserialize_with = "summary_text")]
    pub summary: String,
    #[serde(default)]
    pub generated_at_ms: u64,
    #[serde(default)]
    pub elapsed_ms: u64,
    /// Transcript characters in the prompt; fewer than `transcript_chars`
    /// when a long meeting was excerpted.
    #[serde(default)]
    pub excerpt_chars: usize,
    #[serde(default)]
    pub transcript_chars: usize,
    /// The writer, and for OpenCode its `provider/model`. Notes written
    /// before Appa recorded it have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_by: Option<NotesWriter>,
}

impl MeetingNotes {
    pub fn excerpted(&self) -> bool {
        self.excerpt_chars < self.transcript_chars
    }
}

fn summary_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Summary {
        Text(String),
        Points(Vec<String>),
    }
    Ok(match Option::<Summary>::deserialize(deserializer)? {
        Some(Summary::Text(text)) => text,
        Some(Summary::Points(points)) => points
            .iter()
            .map(|point| point.trim())
            .filter(|point| !point.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        None => String::new(),
    })
}

/// The title shown for a meeting. A meeting with a default app-and-time
/// title shows its generated title, else its provisional title; a named or
/// renamed meeting keeps its name. Chapters extend any title but one the
/// user typed.
pub fn display_title(manifest: &MeetingManifest) -> String {
    let base = base_title(manifest);
    if manifest.chapters.is_empty() || manifest.title_source() == super::TitleSource::User {
        return base;
    }
    // While recording, the last chapter runs until now.
    let end_ms = manifest.duration_ms.or_else(|| {
        manifest
            .status
            .is_active()
            .then(|| now_ms().saturating_sub(manifest.created_at_ms))
    });
    super::chapters::titled(&base, &manifest.chapters, end_ms)
}

fn base_title(manifest: &MeetingManifest) -> String {
    if manifest.title_source() != super::TitleSource::Default {
        return manifest.title.clone();
    }
    manifest
        .notes
        .as_ref()
        .map(|notes| notes.title.trim())
        .filter(|title| !title.is_empty())
        .or_else(|| {
            manifest
                .provisional_title
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty())
        })
        .map_or_else(|| manifest.title.clone(), str::to_owned)
}

pub(super) fn render_notes_block(notes: &MeetingNotes) -> String {
    let summary = notes.summary.trim();
    format!(
        "{NOTES_START}\n## Summary\n\n{}\n\n_{}_\n{NOTES_END}\n",
        if summary.is_empty() {
            "_Nothing to summarize._"
        } else {
            summary
        },
        notes_footer(notes.written_by.as_ref()),
    )
}

/// The line under the summary, naming the writer that actually wrote it.
pub(super) fn notes_footer(writer: Option<&NotesWriter>) -> String {
    notes_footer_for(
        writer,
        "the transcript below has the details.",
        "The transcript below has the details.",
    )
}

/// The line under the separate notes file's summary: the same writer, but
/// pointing at the linked transcript rather than the one below.
pub(super) fn notes_file_footer(writer: Option<&NotesWriter>) -> String {
    notes_footer_for(
        writer,
        "the transcript has the details.",
        "The transcript has the details.",
    )
}

fn notes_footer_for(writer: Option<&NotesWriter>, details: &str, without_a_writer: &str) -> String {
    match writer {
        Some(NotesWriter::AppleIntelligence) => {
            format!("Written on this Mac by Apple Intelligence; {details}")
        }
        Some(NotesWriter::OpenCode { model: Some(model) }) => {
            format!("Written by {model} through OpenCode; {details}")
        }
        Some(NotesWriter::OpenCode { model: None }) => {
            format!("Written by OpenCode's default model; {details}")
        }
        None => without_a_writer.into(),
    }
}

/// Replaces the first heading only while it still reads `previous_title`.
pub(super) fn apply_title(markdown: &str, previous_title: &str, title: &str) -> String {
    let mut output = String::with_capacity(markdown.len() + title.len());
    let mut heading_seen = false;
    for line in markdown.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if !heading_seen && bare.starts_with("# ") {
            heading_seen = true;
            if bare[2..].trim() == previous_title.trim() {
                output.push_str(&format!("# {}\n", title.trim()));
                continue;
            }
        }
        output.push_str(line);
    }
    output
}

/// Rewrites the whole user-facing Markdown copy from the current manifest
/// and `entries` after transcript lines were deleted. Only a copy Appa still
/// wrote is touched: a file the user edited, or one with no recorded hash,
/// is left alone. The transcript edit clears notes and chapters first, so
/// the new document has none of their old text.
pub(super) fn rewrite_export_transcript(
    manifest: &mut MeetingManifest,
    entries: &[TranscriptEntry],
) -> Result<()> {
    let Some(path) = manifest.export_path.clone().filter(|path| path.exists()) else {
        return Ok(());
    };
    let mut written = manifest.export_sha256.clone();
    super::write::markdown::rewrite(
        &path,
        &mut written,
        super::write::markdown::RewritePolicy::WholeFileIfOwned,
        |_| super::markdown::render_document(manifest, entries),
    )?;
    manifest.export_sha256 = written;
    Ok(())
}

/// Merge only Appa's known sections. The shared writer rechecks observed
/// bytes after syncing the temporary, without acquiring edited-file ownership.
pub(super) fn retitle_markdown_file(
    path: &Path,
    written: &mut Option<String>,
    previous_title: &str,
    title: &str,
) -> Result<()> {
    rewrite_markdown_file(path, written, |markdown| {
        apply_title(markdown, previous_title, title)
    })
}

fn rewrite_markdown_file(
    path: &Path,
    written: &mut Option<String>,
    rewrite: impl FnOnce(&str) -> String,
) -> Result<()> {
    super::write::markdown::rewrite(
        path,
        written,
        super::write::markdown::RewritePolicy::MergeKnownSections,
        rewrite,
    )
    .map(|_| ())
}

static IN_PROGRESS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(super) struct InProgress(String);

impl InProgress {
    /// Claims the process-local writer slot for notes, transcript edits and
    /// renames. It does not lock out another process or the active recorder.
    pub(super) fn claim(id: &str) -> Option<Self> {
        IN_PROGRESS
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(id.to_string())
            .then(|| Self(id.to_string()))
    }
}

impl Drop for InProgress {
    fn drop(&mut self) {
        IN_PROGRESS
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .remove(&self.0);
    }
}

pub fn notes_in_progress(id: &str) -> bool {
    IN_PROGRESS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .contains(id)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::meeting::MeetingSource;

    fn entry(source: MeetingSource, start_ms: u64, text: &str) -> TranscriptEntry {
        TranscriptEntry::new(source, start_ms, start_ms + 1_000, text)
    }

    fn conversation(turns: usize) -> Vec<TranscriptEntry> {
        (0..turns)
            .map(|index| {
                entry(
                    if index % 2 == 0 {
                        MeetingSource::Microphone
                    } else {
                        MeetingSource::System
                    },
                    index as u64 * 10_000,
                    &format!("Turn {index} talks about the launch plan and the docs."),
                )
            })
            .collect()
    }

    fn meeting_notes() -> MeetingNotes {
        MeetingNotes {
            title: "Launch plan review".into(),
            summary: "They agreed to ship v2 on Friday.".into(),
            ..Default::default()
        }
    }

    const EXPORT: &str = "# Zoom call — 2:30 PM\n\n- **Date:** Thursday, October 15, 2026, 2:30 PM\n\n## Transcript\n\n**You** · 00:01\nHi.\n\n**Them** · 00:04\nHello.\n\n";

    #[test]
    fn the_notes_footer_names_the_writer_that_wrote_them() {
        let mut notes = meeting_notes();
        assert!(!render_notes_block(&notes).contains("Apple Intelligence"));

        notes.written_by = Some(NotesWriter::AppleIntelligence);
        assert!(render_notes_block(&notes).contains("Written on this Mac by Apple Intelligence"));

        notes.written_by = Some(NotesWriter::OpenCode {
            model: Some("openai/gpt-5".into()),
        });
        let block = render_notes_block(&notes);
        assert!(block.contains("Written by openai/gpt-5 through OpenCode"));
        assert!(!block.contains("Apple Intelligence") && !block.contains("this Mac"));

        // The manifest keeps the writer and model, and older notes still read.
        let json = serde_json::to_value(&notes).unwrap();
        assert_eq!(
            json["written_by"],
            serde_json::json!({"writer": "opencode", "model": "openai/gpt-5"})
        );
        let read: MeetingNotes = serde_json::from_value(json).unwrap();
        assert_eq!(read.written_by, notes.written_by);
        let older: MeetingNotes =
            serde_json::from_value(serde_json::json!({"title": "Launch"})).unwrap();
        assert_eq!(older.written_by, None);
    }

    fn manifest() -> MeetingManifest {
        serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "id": "1",
            "title": "placeholder",
            "status": "complete",
            "created_at_ms": 1_760_000_000_000_u64,
            "ended_at_ms": null,
            "duration_ms": 1_000,
            "system": {"file": "system.wav", "samples": 0, "dropped_packets": 0},
            "microphone": {"file": "microphone.wav", "samples": 0, "dropped_packets": 0},
            "error": null
        }))
        .unwrap()
    }

    #[test]
    fn generated_and_provisional_titles_replace_only_default_titles() {
        let mut manifest = manifest();
        assert!(manifest.notes.is_none() && manifest.provisional_title.is_none());
        manifest.app = Some("Zoom".into());
        manifest.title = super::super::default_title(Some("Zoom"), manifest.created_at_ms);
        assert_eq!(display_title(&manifest), manifest.title);
        manifest.provisional_title = Some("Launch planning".into());
        assert_eq!(display_title(&manifest), "Launch planning");
        manifest.notes = Some(meeting_notes());
        assert_eq!(display_title(&manifest), "Launch plan review");
        manifest.title = "Design sync".into();
        assert_eq!(display_title(&manifest), "Design sync");
    }

    #[test]
    fn older_notes_with_points_action_items_and_decisions_still_read() {
        let notes: MeetingNotes = serde_json::from_value(serde_json::json!({
            "title": "Scheduled sessions",
            "summary": ["Dax proposed scheduled sessions.", " ", "They agreed to try it."],
            "action_items": [{"task": "Write the spec", "owner": "You"}],
            "decisions": ["Ship next week."],
            "generated_at_ms": 1,
            "elapsed_ms": 2,
            "chunks": 1,
            "total_chunks": 3
        }))
        .unwrap();
        assert_eq!(
            notes.summary,
            "Dax proposed scheduled sessions. They agreed to try it."
        );
        assert!(!notes.excerpted());
        let written = serde_json::to_value(&notes).unwrap();
        assert!(written.get("action_items").is_none());
    }

    #[test]
    fn retitling_replaces_only_a_matching_first_heading() {
        let markdown = "# Zoom call — 2:30 PM\n\nText\n# Zoom call — 2:30 PM\n";
        assert_eq!(
            apply_title(markdown, "Zoom call — 2:30 PM", "Launch review"),
            "# Launch review\n\nText\n# Zoom call — 2:30 PM\n"
        );
        assert_eq!(apply_title(markdown, "Other", "Launch review"), markdown);
    }
}
