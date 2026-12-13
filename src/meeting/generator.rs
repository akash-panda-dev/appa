//! What writes meeting titles, summaries, and live chapters: the OpenCode
//! model, when Meetings › Settings › Summaries turns it on. OpenCode
//! receives the transcript excerpt, so it is opt-in on every OS.

use std::sync::RwLock;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::app_settings::MeetingSummaries;
use crate::dictation::processor::Model;

/// OpenCode's models take far more than any excerpt Hex sends.
const OPENCODE_CONTEXT_TOKENS: usize = 32_000;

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
enum Writer {
    OpenCode,
}

/// The writer for a meeting's notes now: the one Summaries names, with no
/// fallback. Looking for OpenCode asks its running service over loopback,
/// so call this off the UI thread.
fn writer() -> Result<Writer, String> {
    decide(
        crate::app_settings::meeting_summaries(),
        crate::desktop::opencode_service::running,
    )
}

fn decide(
    summaries: MeetingSummaries,
    opencode_running: impl FnOnce() -> bool,
) -> Result<Writer, String> {
    match summaries {
        MeetingSummaries::OpenCode if opencode_running() => Ok(Writer::OpenCode),
        MeetingSummaries::OpenCode => Err("OpenCode isn't running".into()),
        MeetingSummaries::Off => {
            Err("Turn on Summaries in Meetings › Settings to write meeting notes".into())
        }
    }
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
        Ok(Writer::OpenCode) => OPENCODE_CONTEXT_TOKENS,
        Err(_) => 0,
    }
}

/// A meeting title and a short summary.
pub(crate) fn generate_notes(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<GeneratedNotes, GenerationError> {
    match writer().map_err(GenerationError::Failed)? {
        Writer::OpenCode => {
            let (notes, model) = opencode_reporting::<GeneratedNotes>(
                instructions,
                prompt,
                r#"{"title": "...", "summary": "..."}"#,
                timeout,
            )?;
            Ok(GeneratedNotes {
                written_by: Some(NotesWriter::OpenCode {
                    model: model.map(|model| format!("{}/{}", model.provider, model.id)),
                }),
                ..notes
            })
        }
    }
}

/// Only a meeting title.
pub(crate) fn generate_title(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<String, GenerationError> {
    match writer().map_err(GenerationError::Failed)? {
        Writer::OpenCode => {
            opencode::<GeneratedNotes>(instructions, prompt, r#"{"title": "..."}"#, timeout)
                .map(|notes| notes.title)
        }
    }
}

/// One live chapter pass over new transcript lines.
pub(crate) fn generate_chapter(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<GeneratedChapter, GenerationError> {
    match writer().map_err(GenerationError::Failed)? {
        Writer::OpenCode => opencode(
            instructions,
            prompt,
            r#"{"title": "...", "summary": "...", "same_topic": true}"#,
            timeout,
        ),
    }
}

/// The L numbers of the lines about the chapter after a boundary.
pub(crate) fn generate_chapter_lines(
    instructions: &str,
    prompt: &str,
    timeout: Duration,
) -> Result<Vec<i64>, GenerationError> {
    match writer().map_err(GenerationError::Failed)? {
        Writer::OpenCode => opencode::<GeneratedChapterLines>(
            instructions,
            prompt,
            r#"{"lines": [12, 13]}"#,
            timeout,
        )
        .map(|generated| generated.lines),
    }
}

/// One OpenCode generation answered as JSON of `shape`.
fn opencode<T: DeserializeOwned>(
    instructions: &str,
    prompt: &str,
    shape: &str,
    timeout: Duration,
) -> Result<T, GenerationError> {
    opencode_reporting(instructions, prompt, shape, timeout).map(|(answer, _)| answer)
}

/// [`opencode`], with the model that answered when Hex named one.
fn opencode_reporting<T: DeserializeOwned>(
    instructions: &str,
    prompt: &str,
    shape: &str,
    timeout: Duration,
) -> Result<(T, Option<Model>), GenerationError> {
    let request = format!(
        "{instructions}\n\n{prompt}\n\nAnswer with only a JSON object shaped like {shape}, \
         without code fences or any other text."
    );
    let cancelled = AtomicBool::new(false);
    // Exactly the chosen model, whose failure is the meeting's notes error;
    // otherwise OpenCode's own default model, and never the ranked models.
    let generated = match summary_model() {
        Some(model) => {
            crate::dictation::processor::generate_text_with(&request, &model, timeout, &cancelled)
                .map_err(|error| {
                GenerationError::Failed(format!("{}/{}: {error:#}", model.provider, model.id))
            })?
        }
        None => crate::dictation::processor::generate_text(&request, timeout, &cancelled)
            .map_err(|error| GenerationError::Failed(format!("{error:#}")))?,
    };
    Ok((parse_json(&generated.text)?, generated.model))
}

/// The saved `meetings.opencode_model`, as settings last applied it.
static SUMMARY_MODEL: RwLock<Option<String>> = RwLock::new(None);

/// Records the saved `meetings.opencode_model` (`AppSettings::apply_runtime`).
pub(crate) fn set_summary_model(saved: Option<&str>) {
    *SUMMARY_MODEL
        .write()
        .unwrap_or_else(|error| error.into_inner()) = saved.map(str::to_owned);
}

/// A `provider/model` identifier's two halves, or `None` unless both are
/// there. The model half may itself hold slashes (`openrouter/a/b`).
pub(crate) fn parse_model(saved: &str) -> Option<(&str, &str)> {
    let (provider, model) = saved.trim().split_once('/')?;
    let (provider, model) = (provider.trim(), model.trim());
    (!provider.is_empty() && !model.is_empty()).then_some((provider, model))
}

/// The model meeting notes must use: the saved `provider/model`, when it
/// is valid.
fn summary_model() -> Option<Model> {
    let saved = SUMMARY_MODEL
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone()?;
    let (provider, id) = parse_model(&saved)?;
    Some(Model {
        provider: provider.into(),
        id: id.into(),
        variant: None,
    })
}

/// The JSON object in a model's answer, ignoring code fences or prose
/// around it.
fn parse_json<T: DeserializeOwned>(text: &str) -> Result<T, GenerationError> {
    let start = text.find('{');
    let end = text.rfind('}');
    let object = match (start, end) {
        (Some(start), Some(end)) if start < end => &text[start..=end],
        _ => {
            return Err(GenerationError::Failed(
                "OpenCode answered without JSON".into(),
            ));
        }
    };
    serde_json::from_str(object).map_err(|error| {
        GenerationError::Failed(format!("OpenCode answered invalid JSON: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_through_fences_and_prose() {
        let notes: GeneratedNotes = parse_json(
            "Here you go:\n```json\n{\"title\": \"Launch plan\", \"summary\": \"Dates set.\"}\n```",
        )
        .unwrap();
        assert_eq!(notes.title, "Launch plan");
        assert_eq!(notes.summary, "Dates set.");
        let lines: GeneratedChapterLines = parse_json("{\"lines\": [3, 4]}").unwrap();
        assert_eq!(lines.lines, [3, 4]);
        assert!(parse_json::<GeneratedNotes>("no json here").is_err());
    }

    #[test]
    fn a_summary_model_needs_a_provider_and_a_model() {
        assert_eq!(parse_model(""), None);
        assert_eq!(parse_model("   "), None);
        assert_eq!(parse_model("gpt-5"), None);
        assert_eq!(parse_model("openai/"), None);
        assert_eq!(parse_model("/gpt-5"), None);
        assert_eq!(parse_model(" openai/gpt-5 "), Some(("openai", "gpt-5")));
        assert_eq!(
            parse_model("openrouter/anthropic/claude"),
            Some(("openrouter", "anthropic/claude"))
        );
    }

    #[test]
    fn the_writer_is_exactly_the_one_chosen() {
        let never = || -> bool { panic!("Off never asks for OpenCode") };
        assert_eq!(
            decide(MeetingSummaries::OpenCode, || true),
            Ok(Writer::OpenCode)
        );
        assert_eq!(
            decide(MeetingSummaries::OpenCode, || false),
            Err("OpenCode isn't running".into())
        );
        assert!(decide(MeetingSummaries::Off, never).is_err());
    }

    #[test]
    fn a_saved_summary_model_is_used() {
        set_summary_model(Some("openai/gpt-5"));
        assert_eq!(summary_model().map(|model| model.id), Some("gpt-5".into()));
        set_summary_model(None);
        assert_eq!(summary_model(), None);
    }
}
