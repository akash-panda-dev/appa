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
}

#[cfg(test)]
mod tests {
    use super::DictationMode;

    /// A mode saved with the retired Labs › Neutral voice or Rewrite as a
    /// prompt choice (Apple Intelligence) still loads, and saves without it.
    #[test]
    fn a_mode_with_a_retired_apple_intelligence_choice_loads() {
        let mode: DictationMode = serde_json::from_str(
            r#"{"name":"Chat","applications":["Slack"],"neutral_voice":true,"prompt_rewrite":true}"#,
        )
        .unwrap();
        assert_eq!(mode.applications, ["Slack"]);
        let saved = serde_json::to_value(&mode).unwrap();
        assert!(saved.get("neutral_voice").is_none());
        assert!(saved.get("prompt_rewrite").is_none());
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
}
