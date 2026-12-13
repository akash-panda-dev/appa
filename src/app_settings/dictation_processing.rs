//! What happens to a dictation's text before it pastes: Global's steps and
//! the modes chosen by application or website.

use serde::{Deserialize, Serialize};

use super::{KeyboardModelChoice, TextReplacement};
use crate::dictation::vocabulary::{VocabularyEntry, serialize_saved};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct DictationProcessingSettings {
    pub default_mode: DictationMode,
    pub modes: Vec<DictationMode>,
}

impl Default for DictationProcessingSettings {
    fn default() -> Self {
        Self {
            default_mode: DictationMode {
                name: "Global".into(),
                ..Default::default()
            },
            modes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct DictationMode {
    pub name: String,
    pub applications: Vec<String>,
    pub browser_hosts: Vec<String>,
    pub replacements: Vec<TextReplacement>,
    pub transformations: Vec<String>,
    /// The speech model and language this mode selects while it matches the
    /// foreground app (Labs › Switch model with app). None means don't switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<KeyboardModelChoice>,
    /// Names heard and spelled here ahead of the shared vocabulary.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "serialize_saved"
    )]
    pub vocabulary: Vec<VocabularyEntry>,
    /// Rewrite this mode's dictations into plain, neutral wording on this Mac
    /// (Labs › Neutral voice, macOS). Off for every existing mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub neutral_voice: bool,
    /// Restructure this mode's dictations into a short prompt for a coding
    /// agent on this Mac (Labs › Rewrite as a prompt, macOS). Off for every
    /// existing mode.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prompt_rewrite: bool,
}

#[cfg(test)]
mod tests {
    use super::DictationMode;

    /// A mode saved before Labs › Neutral voice has no field, and loads with
    /// the stage off.
    #[test]
    fn a_mode_without_neutral_voice_loads_it_off() {
        let mode: DictationMode = serde_json::from_str(
            r#"{"name":"Chat","applications":["Slack"],"replacements":[],"transformations":[]}"#,
        )
        .unwrap();
        assert!(!mode.neutral_voice);
        assert!(!mode.prompt_rewrite);
    }

    /// A mode saved with the retired OpenCode rewrite still loads; the
    /// key is dropped on the next save.
    #[test]
    fn a_mode_with_a_retired_rewrite_still_loads() {
        let mode: DictationMode = serde_json::from_str(
            r#"{"name":"Terminal","applications":["Terminal"],"post_processing":{"enabled":true,"prompt":"Fix it.","skip_under_words":30}}"#,
        )
        .unwrap();
        assert_eq!(mode.applications, ["Terminal"]);
        let saved = serde_json::to_value(&mode).unwrap();
        assert!(saved.get("post_processing").is_none());
    }

    #[test]
    fn a_mode_keeps_its_prompt_rewrite_choice() {
        let mode: DictationMode =
            serde_json::from_str(r#"{"name":"Terminal","prompt_rewrite":true}"#).unwrap();
        assert!(mode.prompt_rewrite);
        let saved = serde_json::to_value(&mode).unwrap();
        assert_eq!(saved["prompt_rewrite"], true);
        let off = serde_json::to_value(DictationMode::default()).unwrap();
        assert!(off.get("prompt_rewrite").is_none());
    }

    #[test]
    fn a_mode_keeps_its_neutral_voice_choice() {
        let mode: DictationMode =
            serde_json::from_str(r#"{"name":"Chat","neutral_voice":true}"#).unwrap();
        assert!(mode.neutral_voice);
        let saved = serde_json::to_value(&mode).unwrap();
        assert_eq!(saved["neutral_voice"], true);
    }

    /// An off mode writes no key, so an existing settings file isn't
    /// rewritten with `"neutral_voice": false`.
    #[test]
    fn an_off_mode_serializes_without_neutral_voice() {
        let saved = serde_json::to_value(DictationMode::default()).unwrap();
        assert!(saved.get("neutral_voice").is_none());
    }
}
