//! What wrote meeting titles, summaries, and live chapters. Both writers
//! (Apple Intelligence and OpenCode) were removed, so nothing writes them.

use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;

use crate::app_settings::MeetingSummaries;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
pub struct GeneratedNotes {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    /// Who wrote these notes; set by `generate_notes`, never by the model.
    #[serde(skip)]
    pub written_by: Option<NotesWriter>,
}

/// The writer that produced a meeting's notes, kept with them in the
/// manifest and named in the exported Markdown.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "writer", rename_all = "snake_case")]
pub enum NotesWriter {
    /// Written by an earlier Hex with Apple Intelligence, which this build
    /// no longer uses; kept so those meetings' manifests still read.
    AppleIntelligence,
    /// Notes an earlier Hex wrote through OpenCode, kept so their manifest
    /// and Markdown still name it.
    #[serde(rename = "opencode")]
    OpenCode {
        /// `provider/model`, when Hex named the model; `None` when
        /// OpenCode's own default answered.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
    },
}

/// One live chapter pass: what the new lines are about, and whether that is
/// still the current chapter's topic.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
pub struct GeneratedChapter {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub same_topic: bool,
}

#[derive(Deserialize)]
pub(crate) struct GeneratedChapterLines {
    #[serde(default)]
    pub(crate) lines: Vec<i64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GenerationError {
    /// The prompt exceeded the model's context window.
    ContextWindow,
    /// The model refused the prompt or its guardrails blocked it.
    Refused,
    Failed(String),
}

impl std::fmt::Display for GenerationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ContextWindow => formatter.write_str("the transcript exceeded the model context"),
            Self::Refused => formatter.write_str("the model refused the transcript"),
            Self::Failed(message) => formatter.write_str(message),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Writer {}

/// Nothing writes meeting notes in this build: both writers were removed.
fn writer() -> Result<Writer, String> {
    Err("Nothing writes meeting notes in this build".into())
}

/// The writer the user turned on, when it is available.
fn chosen() -> Option<Writer> {
    if crate::app_settings::meeting_summaries() == MeetingSummaries::Off {
        return None;
    }
    writer().ok()
}

/// Whether finished meetings get notes, and recording ones titles,
/// without being asked.
pub(crate) fn automatic() -> bool {
    chosen().is_some()
}

/// Whether notes can be written when asked; the reason when they cannot.
pub(crate) fn available() -> Result<(), String> {
    writer().map(|_| ())
}

/// The writer's context window in tokens, or zero when none is available.
pub(crate) fn context_tokens() -> usize {
    match writer() {
        Err(_) => 0,
    }
}

/// A meeting title and a short summary.
pub(crate) fn generate_notes(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<GeneratedNotes, GenerationError> {
    // Nothing writes notes off a Mac.
    #[cfg(not(target_os = "macos"))]
    let _ = (instructions, prompt, timeout);
    match writer().map_err(GenerationError::Failed)? {}
}

/// Only a meeting title.
pub(crate) fn generate_title(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<String, GenerationError> {
    // Nothing writes notes off a Mac.
    #[cfg(not(target_os = "macos"))]
    let _ = (instructions, prompt, timeout);
    match writer().map_err(GenerationError::Failed)? {}
}

/// One live chapter pass over new transcript lines.
pub(crate) fn generate_chapter(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<GeneratedChapter, GenerationError> {
    // Nothing writes notes off a Mac.
    #[cfg(not(target_os = "macos"))]
    let _ = (instructions, prompt, timeout);
    match writer().map_err(GenerationError::Failed)? {}
}

/// The L numbers of the lines about the chapter after a boundary.
pub(crate) fn generate_chapter_lines(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<Vec<i64>, GenerationError> {
    // Nothing writes notes off a Mac.
    #[cfg(not(target_os = "macos"))]
    let _ = (instructions, prompt, timeout);
    match writer().map_err(GenerationError::Failed)? {}
}
