use std::sync::atomic::AtomicBool;

use crate::app_settings::DictationStyle;
use crate::dictation::context::{ContextSelector, ContextSnapshot};
use crate::dictation::numbers::numbers_only;
use crate::dictation::text_replacements::ReplacementSet;
use crate::dictation::vocabulary::VocabularyEntry;

mod processed;

pub use self::processed::{Processed, ProcessingObservation};

/// The processing profile a run records when only the person's
/// transformations ran, with no mode rewrite. It is not a
/// mode, so Output time leaves these runs out.
pub const CUSTOM_TRANSFORMATIONS: &str = "Custom transformations";

/// Where the text a mode processes came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    /// A hotkey, API, or meeting dictation: heard speech.
    Dictation,
    /// Labs › Transform typed text: the selection already written in the
    /// focused field.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    TypedText,
}

impl Source {
    /// The `source` field transformations receive.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dictation => "dictation",
            Self::TypedText => "typed-text",
        }
    }
}

/// The speech-only Labs steps, read once per processing run.
#[derive(Clone, Copy, Debug, Default)]
struct DictationLabs {
    spoken_formatting: bool,
    spoken_symbols: bool,
    filler_words: bool,
    /// Labs › Clean up Italian: hesitations leave Italian dictations and
    /// accent and apostrophe slips are respelled.
    italian_cleanup: bool,
    /// Clean up what I say: the on-device tagger removes disfluencies and
    /// formats spoken numbers, emails, and links in English dictations.
    clean_up_what_i_say: bool,
    /// Labs › Dictation style's choice while on; None leaves the text as
    /// the corrections and rewrite wrote it.
    dictation_style: Option<DictationStyle>,
    /// Labs › Tech terms: spoken letters and listed tech words take their
    /// standard spelling in English dictations.
    tech_words: bool,
}

impl DictationLabs {
    /// The switches as this process holds them now.
    fn current() -> Self {
        Self {
            spoken_formatting: crate::labs::spoken_formatting(),
            spoken_symbols: crate::labs::spoken_symbols(),
            filler_words: crate::labs::filler_words(),
            italian_cleanup: crate::labs::italian_cleanup(),
            clean_up_what_i_say: crate::app_settings::clean_up_what_i_say(),
            dictation_style: crate::labs::dictation_style(),
            tech_words: crate::labs::tech_words(),
        }
    }
}

#[derive(Clone)]
pub struct Profile {
    name: String,
    replacements: ReplacementSet,
    transformations: Vec<String>,
    /// The mode's own vocabulary, heard and spelled ahead of the shared list.
    vocabulary: Vec<VocabularyEntry>,
    /// The mode's speech model and language while it matches the foreground
    /// app (Labs › Switch model with app).
    speech: Option<crate::app_settings::KeyboardModelChoice>,
    /// Rewrite this mode's dictations into plain, neutral wording on this Mac
    /// (Labs › Neutral voice, macOS).
    neutral_voice: bool,
    /// Restructure this mode's dictations into a prompt for a coding agent
    /// on this Mac (Labs › Rewrite as a prompt, macOS).
    prompt_rewrite: bool,
}

impl Profile {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            replacements: ReplacementSet::default(),
            transformations: Vec::new(),
            vocabulary: Vec::new(),
            speech: None,
            neutral_voice: false,
            prompt_rewrite: false,
        }
    }

    pub(crate) fn speech(
        mut self,
        speech: Option<crate::app_settings::KeyboardModelChoice>,
    ) -> Self {
        self.speech = speech;
        self
    }

    pub(crate) fn vocabulary(mut self, vocabulary: Vec<VocabularyEntry>) -> Self {
        self.vocabulary = vocabulary;
        self
    }

    pub(crate) fn replacements(mut self, replacements: ReplacementSet) -> Self {
        self.replacements = replacements;
        self
    }

    pub fn transformations(mut self, transformations: Vec<String>) -> Self {
        self.transformations = transformations;
        self
    }

    pub(crate) fn from_mode(mode: &crate::app_settings::DictationMode) -> Self {
        let name = if mode.name.trim().is_empty() {
            "Untitled mode"
        } else {
            &mode.name
        };
        let mut profile = Self::configured(
            name,
            ReplacementSet::new(&mode.replacements),
            mode.transformations.clone(),
        )
        .vocabulary(mode.vocabulary.clone())
        .speech(mode.speech.clone());
        profile.neutral_voice = mode.neutral_voice;
        profile.prompt_rewrite = mode.prompt_rewrite;
        profile
    }

    /// Builds a runtime profile from persisted settings.
    pub(crate) fn configured(
        name: impl Into<String>,
        replacements: ReplacementSet,
        transformations: Vec<String>,
    ) -> Self {
        Self::configured_under(
            name,
            replacements,
            transformations,
            crate::policy::Policy::current(),
        )
    }

    /// [`Self::configured`] under `policy`: a managed lock drops every
    /// transformation, leaving the mode saved as is.
    fn configured_under(
        name: impl Into<String>,
        replacements: ReplacementSet,
        transformations: Vec<String>,
        policy: crate::policy::Policy,
    ) -> Self {
        use crate::policy::Lock;
        let transformations = if policy.locks(Lock::Transforms) {
            Vec::new()
        } else {
            transformations
        };
        Self::new(name)
            .replacements(replacements)
            .transformations(transformations)
    }
}

#[derive(Clone)]
struct ContextualProfile {
    selector: ContextSelector,
    profile: Profile,
}

#[derive(Clone)]
pub struct Profiles {
    default: Profile,
    contextual: Vec<ContextualProfile>,
    /// Global's corrections, run after speech preparation and before the mode's.
    global: ReplacementSet,
    /// Every saved mode's profile, Global included, by name: what a shortcut
    /// that picks its mode reads (Labs › Each shortcut picks a mode).
    saved: Vec<Profile>,
}

impl Profiles {
    pub(crate) fn from_settings(
        settings: &crate::app_settings::DictationProcessingSettings,
    ) -> Self {
        let mut global = Profile::from_mode(&settings.default_mode);
        global.name = "Global".into();
        let replacements = std::mem::take(&mut global.replacements);
        let mut profiles = Self::new(global).global_replacements(replacements);
        profiles.saved = std::iter::once(&settings.default_mode)
            .chain(&settings.modes)
            .map(Profile::from_mode)
            .collect();
        for mode in &settings.modes {
            let profile = Profile::from_mode(mode);
            for application in &mode.applications {
                let selector = if cfg!(target_os = "macos") {
                    ContextSelector::application(application.clone())
                } else {
                    ContextSelector::ApplicationSubstring(application.trim().to_lowercase())
                };
                profiles = profiles.push(selector, profile.clone());
            }
            for host in &mode.browser_hosts {
                profiles = profiles.browser_host(host.clone(), profile.clone());
            }
        }
        profiles
    }

    pub fn new(default: Profile) -> Self {
        Self {
            default,
            contextual: Vec::new(),
            global: ReplacementSet::default(),
            saved: Vec::new(),
        }
    }

    pub(crate) fn global_replacements(mut self, replacements: ReplacementSet) -> Self {
        self.global = replacements;
        self
    }

    #[cfg(test)]
    pub fn application(self, application: impl Into<String>, profile: Profile) -> Self {
        self.push(ContextSelector::application(application.into()), profile)
    }

    pub fn browser_host(self, host: impl Into<String>, profile: Profile) -> Self {
        self.push(ContextSelector::browser_host(host.into()), profile)
    }

    fn push(mut self, selector: ContextSelector, profile: Profile) -> Self {
        if self
            .contextual
            .iter()
            .any(|existing| existing.selector == selector)
        {
            tracing::warn!(?selector, "ignored duplicate dictation processor selector");
            return self;
        }
        self.contextual
            .push(ContextualProfile { selector, profile });
        self
    }

    fn select<'a>(&'a self, context: &ContextSnapshot) -> &'a Profile {
        // Labs › Each shortcut picks a mode: a capture a shortcut started with
        // a mode uses it whatever app is in front, and a saved name that is no
        // longer a mode falls back to matching.
        if let Some(picked) = context.mode.as_deref().and_then(|name| self.picked(name)) {
            return picked;
        }
        let selected = self
            .contextual
            .iter()
            .find(|candidate| {
                candidate.selector.is_browser() && candidate.selector.matches(context)
            })
            .or_else(|| {
                self.contextual.iter().find(|candidate| {
                    !candidate.selector.is_browser() && candidate.selector.matches(context)
                })
            });
        selected.map_or(&self.default, |selected| &selected.profile)
    }

    /// The saved mode named `name`, whether or not it matches an app: every
    /// mode has a profile, so a shortcut can pick one the app picker never
    /// selects. Names compare without case.
    fn picked(&self, name: &str) -> Option<&Profile> {
        self.saved
            .iter()
            .find(|profile| profile.name.eq_ignore_ascii_case(name))
    }

    /// The selected mode's own vocabulary.
    pub(crate) fn vocabulary_for(&self, context: &ContextSnapshot) -> Vec<VocabularyEntry> {
        self.select(context).vocabulary.clone()
    }

    /// The speech model and language the selected mode carries, if any.
    pub(crate) fn speech_for(
        &self,
        context: &ContextSnapshot,
    ) -> Option<crate::app_settings::KeyboardModelChoice> {
        self.select(context).speech.clone()
    }

    pub fn processes(&self, context: &ContextSnapshot) -> bool {
        let profile = self.select(context);
        // A cleanup-only or neutral-only dictation still shows the HUD's
        // processing stage.
        !profile.transformations.is_empty()
            || crate::dictation::apple_cleanup::runs_here()
            || (profile.neutral_voice && crate::dictation::neutral_voice::runs_here())
            || (profile.prompt_rewrite && crate::dictation::prompt_rewrite::runs_here())
    }

    fn corrected(
        &self,
        profile: &Profile,
        transcript: &str,
        language: &str,
        source: Source,
        labs: DictationLabs,
    ) -> String {
        let prepared = prepare_transcript(transcript, language, source, labs);
        profile
            .replacements
            .replace(&self.global.replace(&prepared))
    }

    pub fn process_cancellable(
        &self,
        transcript: &str,
        language: &str,
        context: &ContextSnapshot,
        cancelled: &AtomicBool,
        source: Source,
    ) -> Processed {
        self.process_cancellable_inner(
            transcript,
            language,
            context,
            cancelled,
            source,
            true,
            DictationLabs::current(),
        )
    }

    /// The local API's `process=global`: Global mode's replacements,
    /// corrections, and transformations, without the dictation
    /// style, which belongs to a dictation's own paste.
    pub fn process_api_cancellable(
        &self,
        transcript: &str,
        language: &str,
        context: &ContextSnapshot,
        cancelled: &AtomicBool,
        source: Source,
    ) -> Processed {
        self.process_cancellable_inner(
            transcript,
            language,
            context,
            cancelled,
            source,
            false,
            DictationLabs::current(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn process_cancellable_inner(
        &self,
        transcript: &str,
        language: &str,
        context: &ContextSnapshot,
        cancelled: &AtomicBool,
        source: Source,
        style_dictation: bool,
        labs: DictationLabs,
    ) -> Processed {
        let profile = self.select(context);
        // Labs › Spoken formatting, spoken symbols, and filler words only
        // make sense for speech: typed text starts from what is already
        // written and skips them.
        let corrected = self.corrected(profile, transcript, language, source, labs);
        // Labs › Dictation style writes a dictation's final text, after the
        // corrections and any rewrite and before the transformations.
        let is_dictation = style_dictation && source == Source::Dictation;
        let style = labs.dictation_style.filter(|_| is_dictation);
        // Labs › Tech terms spells the final text's tech words, with the
        // vocabulary's own spellings first.
        let tech_terms: Option<Vec<String>> = (labs.tech_words && source == Source::Dictation)
            .then(|| {
                crate::dictation::vocabulary::merged(
                    &profile.vocabulary,
                    &crate::dictation::vocabulary::entries(),
                )
                .into_iter()
                .map(|entry| entry.term)
                .collect()
            });
        let tech_terms = tech_terms.as_deref();
        // A transcript of numbers alone has nothing to rewrite; a model only
        // turns it into digits and re-punctuates it (#949). The neutral pass
        // and Labs › Clean up with Apple Intelligence skip those too.
        let numbers_only = numbers_only(&corrected);
        // Labs › Neutral voice replaces the cleanup for an opted-in mode.
        if let Some(processed) = crate::dictation::neutral_voice::processed(
            &corrected,
            numbers_only,
            cancelled,
            profile.neutral_voice,
            source,
            &profile.transformations,
        ) {
            return with_style(processed, style, is_dictation, language, tech_terms);
        }
        // Labs › Clean up what I say: the tagger takes the ums, repeats, and
        // spoken corrections out of what was heard, ahead of the Apple
        // Intelligence pass. Verbatim, numbers alone,
        // and typed text stay as they are.
        let (corrected, tagged) = if source == Source::Dictation {
            let (cleaned, tagged) = crate::dictation::cleanup::stage(
                labs.clean_up_what_i_say,
                &corrected,
                &crate::dictation::cleanup::Dictation {
                    model: context.transcription_model,
                    language,
                    heard: context.heard_language.as_deref(),
                    style,
                    numbers_only,
                    cancelled,
                    vocabulary: &profile.vocabulary,
                    screen_terms: &context.screen_terms,
                },
            );
            (
                crate::dictation::english_casing::apply_if(
                    &cleaned,
                    language,
                    style,
                    numbers_only,
                    &profile.vocabulary,
                    &context.screen_terms,
                ),
                tagged,
            )
        } else {
            (corrected, None)
        };
        // Labs › Rewrite as a prompt replaces the cleanup for
        // an opted-in mode. An accepted prompt keeps its own layout, so the
        // dictation style leaves it alone.
        if let Some(outcome) = crate::dictation::prompt_rewrite::run(
            &corrected,
            numbers_only,
            cancelled,
            profile.prompt_rewrite,
            source,
        ) {
            return with_style(
                Processed {
                    text: outcome.text,
                    observation: outcome.observation.or(tagged),
                    transformations: profile.transformations.clone(),
                },
                style.filter(|_| !outcome.rewritten),
                is_dictation,
                language,
                tech_terms,
            );
        }
        let (text, observation) = if source == Source::Dictation {
            crate::dictation::apple_cleanup::stage(&corrected, numbers_only, cancelled)
        } else {
            (corrected, None)
        };
        with_style(
            Processed {
                text,
                // One step is recorded: the Apple Intelligence pass when
                // it ran, else the tagger's.
                observation: observation.or(tagged),
                transformations: profile.transformations.clone(),
            },
            style,
            is_dictation,
            language,
            tech_terms,
        )
    }
}

fn with_style(
    mut processed: Processed,
    style: Option<DictationStyle>,
    is_dictation: bool,
    language: &str,
    tech_terms: Option<&[String]>,
) -> Processed {
    processed.text =
        crate::dictation::style::format_dictation(&processed.text, style, is_dictation, language);
    // Verbatim keeps the model's words exactly as heard.
    if let Some(terms) = tech_terms
        && style != Some(DictationStyle::Verbatim)
    {
        processed.text =
            crate::dictation::tech_words::apply_if(&processed.text, language, true, terms);
    }
    processed
}

/// The transcript ahead of mode corrections. Spoken formatting, spoken
/// symbols, and filler words only apply to heard speech, so typed text skips
/// every one of them.
fn prepare_transcript(
    transcript: &str,
    language: &str,
    source: Source,
    labs: DictationLabs,
) -> String {
    if source != Source::Dictation {
        return transcript.to_owned();
    }
    let formatted;
    let transcript = if labs.spoken_formatting {
        formatted = crate::dictation::spoken_formatting::apply(transcript);
        formatted.as_str()
    } else if labs.clean_up_what_i_say
        && crate::dictation::cleanup::applies_to(language)
        && labs.dictation_style != Some(DictationStyle::Verbatim)
    {
        formatted = crate::dictation::spoken_formatting::apply_paired_quotes(transcript);
        formatted.as_str()
    } else {
        transcript
    };
    let symbolized;
    let transcript = if labs.spoken_symbols {
        symbolized = crate::dictation::spoken_symbols::apply(transcript, language);
        symbolized.as_str()
    } else {
        transcript
    };
    // Only English dictations drop fillers: "er" and "um" are ordinary words
    // in other languages, and "auto" says nothing about the language.
    let unfilled =
        crate::dictation::filler_words::strip_if(transcript, language, labs.filler_words)
            .unwrap_or_else(|| transcript.to_owned());
    crate::dictation::italian_cleanup::apply_if(
        &unfilled,
        language,
        labs.italian_cleanup,
        labs.dictation_style == Some(DictationStyle::Verbatim),
    )
    .unwrap_or(unfilled)
}

#[cfg(test)]
mod tests {
    use super::*;

    use url::Url;

    #[test]
    fn managed_locks_drop_the_transformations() {
        use crate::policy::{Lock, Policy};
        let build = |policy| {
            Profile::configured_under(
                "Mode",
                ReplacementSet::default(),
                vec!["lowercase".into()],
                policy,
            )
        };
        let open = build(Policy::default());
        assert_eq!(open.transformations, ["lowercase"]);
        let transforms = build(Policy::default().with(Lock::Transforms));
        assert!(transforms.transformations.is_empty());
    }

    fn context(application: &str, url: Option<&str>) -> ContextSnapshot {
        ContextSnapshot {
            transcription_model: None,
            heard_language: None,
            application: Some(application.into()),
            browser_url: url.map(|url| Url::parse(url).unwrap()),
            window_title: None,
            input_revision: None,
            screen_terms: Vec::new(),
            bundle_name: None,
            mode: None,
        }
    }

    fn profiles() -> Profiles {
        Profiles::new(Profile::new("default"))
            .application("Slack", Profile::new("slack"))
            .browser_host("x.com", Profile::new("x"))
    }

    #[test]
    fn browser_host_beats_application_and_application_beats_default() {
        let profiles = profiles();
        assert_eq!(
            profiles
                .select(&context("Brave Browser", Some("https://x.com/home")))
                .name,
            "x"
        );
        assert_eq!(profiles.select(&context("Slack", None)).name, "slack");
        assert_eq!(profiles.select(&context("Zed", None)).name, "default");
    }

    #[test]
    fn tech_terms_spell_the_final_text_unless_verbatim() {
        let processed = |_: ()| Processed {
            text: "open a p r for the api".into(),
            observation: None,
            transformations: Vec::new(),
        };
        let terms: &[String] = &[];
        assert_eq!(
            with_style(processed(()), None, true, "en", Some(terms)).text,
            "open a PR for the API"
        );
        assert_eq!(
            with_style(processed(()), None, true, "en", None).text,
            "open a p r for the api"
        );
        assert_eq!(
            with_style(
                processed(()),
                Some(DictationStyle::Verbatim),
                true,
                "en",
                Some(terms)
            )
            .text,
            "open a p r for the api"
        );
    }

    #[test]
    fn typed_text_skips_the_dictation_only_labs() {
        let labs = DictationLabs {
            spoken_formatting: true,
            spoken_symbols: true,
            filler_words: true,
            italian_cleanup: false,
            clean_up_what_i_say: false,
            dictation_style: None,
            tech_words: true,
        };
        let speech = "um first new line done comma thanks";
        let dictated = prepare_transcript(speech, "en", Source::Dictation, labs);
        assert!(dictated.contains('\n'), "{dictated}");
        assert!(dictated.contains(", "), "{dictated}");
        assert!(!dictated.to_lowercase().contains("um "), "{dictated}");
        assert!(!dictated.contains("new line"), "{dictated}");
        assert!(
            !dictated.contains("comma"),
            "spoken symbols should have replaced it: {dictated}"
        );

        // Typed text runs the same profile but none of the speech Labs.
        assert_eq!(
            prepare_transcript(speech, "en", Source::TypedText, labs),
            speech
        );
        assert_eq!(
            prepare_transcript(speech, "en", Source::Dictation, DictationLabs::default()),
            speech
        );
    }

    #[test]
    fn clean_up_italian_tidies_italian_dictations_only() {
        let on = DictationLabs {
            italian_cleanup: true,
            ..DictationLabs::default()
        };
        let said = "Ehm, perchè non vieni? Mmm, un pò tardi.";
        let tidied = "Perché non vieni? Un po' tardi.";
        assert_eq!(
            prepare_transcript(said, "it", Source::Dictation, on),
            tidied
        );
        assert_eq!(
            prepare_transcript(said, "it-IT", Source::Dictation, on),
            tidied
        );
        for language in ["en", "es", "auto"] {
            assert_eq!(
                prepare_transcript(said, language, Source::Dictation, on),
                said,
                "{language}"
            );
        }
        assert_eq!(prepare_transcript(said, "it", Source::TypedText, on), said);
        assert_eq!(
            prepare_transcript(said, "it", Source::Dictation, DictationLabs::default()),
            said
        );
        let verbatim = DictationLabs {
            dictation_style: Some(DictationStyle::Verbatim),
            ..on
        };
        assert_eq!(
            prepare_transcript(said, "it", Source::Dictation, verbatim),
            said
        );
    }

    #[test]
    fn cleanup_applies_only_paired_quotes_without_spoken_formatting() {
        let raw = "quote weekly sync unquote new line period";
        let labs = DictationLabs {
            clean_up_what_i_say: true,
            ..DictationLabs::default()
        };
        assert_eq!(
            prepare_transcript(raw, "en", Source::Dictation, labs),
            "\"weekly sync\" new line period"
        );
        assert_eq!(prepare_transcript(raw, "en", Source::TypedText, labs), raw);
        assert_eq!(
            prepare_transcript(raw, "en", Source::Dictation, DictationLabs::default()),
            raw
        );
    }

    /// Labs › Dictation style writes a dictation's final text after its
    /// corrections and before the transformations; typed text and the local
    /// API's process=global keep their text exactly.
    #[test]
    fn the_dictation_style_writes_a_dictation_and_leaves_typed_text_and_the_api_alone() {
        use crate::app_settings::DictationStyle;
        let profiles =
            Profiles::new(Profile::new("Global").transformations(vec!["lowercase".into()]));
        let context = context("Zed", None);
        let cancelled = AtomicBool::new(false);
        let casual = DictationLabs {
            dictation_style: Some(DictationStyle::Casual),
            ..DictationLabs::default()
        };
        let dictated = profiles.process_cancellable_inner(
            "Um, I'll call Ravi.",
            "en",
            &context,
            &cancelled,
            Source::Dictation,
            true,
            casual,
        );
        assert_eq!(dictated.text, "i'll call Ravi");
        // The transformation runs after the style, so its lowercase output
        // proves the style wrote "i'll call Ravi" first.
        let mut dictated = dictated;
        dictated.apply_transformations(
            &crate::personal_commands::TransformationClient::default(),
            &context,
            &cancelled,
            Source::Dictation,
        );
        assert_eq!(dictated.text, "i'll call ravi");
        let typed = profiles.process_cancellable_inner(
            "Um, I'll call Ravi.",
            "en",
            &context,
            &cancelled,
            Source::TypedText,
            true,
            casual,
        );
        assert_eq!(typed.text, "Um, I'll call Ravi.");
        let api = profiles.process_cancellable_inner(
            "Um, I'll call Ravi.",
            "en",
            &context,
            &cancelled,
            Source::Dictation,
            false,
            casual,
        );
        assert_eq!(api.text, "Um, I'll call Ravi.");
        assert_eq!(dictated.transformations, ["lowercase"]);
    }

    /// Clean up what I say: the tagger's deletions reach the paste of an
    /// English dictation, after the corrections and ahead of the style and
    /// the transformations, and nothing else.
    #[test]
    fn the_cleanup_tagger_cleans_an_english_dictation_and_nothing_else() {
        use crate::app_settings::DictationStyle;
        use crate::dictation::text_replacements::TextReplacement;
        let profiles = Profiles::new(
            Profile::new("Global")
                .replacements(ReplacementSet::new(&[TextReplacement {
                    matched_phrase: "ravi".into(),
                    output: "Ravi".into(),
                }]))
                .transformations(vec!["lowercase".into()]),
        );
        let context = context("Zed", None);
        let cancelled = AtomicBool::new(false);
        let on = DictationLabs {
            clean_up_what_i_say: true,
            ..DictationLabs::default()
        };
        let said = "Um, so call ravi on Thursday.";
        let run = |text: &str, language: &str, source: Source, labs: DictationLabs| {
            profiles.process_cancellable_inner(
                text, language, &context, &cancelled, source, true, labs,
            )
        };
        crate::dictation::cleanup::stand_in_v2(Some(Ok(&["um", "so"])));

        let cleaned = run(said, "en", Source::Dictation, on);
        assert_eq!(cleaned.text, "Call Ravi on Thursday.");
        let observation = cleaned.observation.as_ref().unwrap();
        assert_eq!(observation.profile, "Clean up what I say");
        assert_eq!((&observation.model, &observation.fallback), (&None, &None));
        assert_eq!(cleaned.transformations, ["lowercase"]);

        // Turned off, another language, typed text, Verbatim, and numbers
        // alone never reach the tagger.
        let as_heard = "Um, so call Ravi on Thursday.";
        let off = run(said, "en", Source::Dictation, DictationLabs::default());
        assert_eq!((off.text.as_str(), &off.observation), (as_heard, &None));
        for language in ["de", "zh", "es", "auto"] {
            let other = run(said, language, Source::Dictation, on);
            assert_eq!(other.text, as_heard);
            // Auto with no language reported says nothing about it, so
            // History says why the words stayed as heard (#3767); a picked
            // language is as asked.
            let fallback = other.observation.as_ref().map(|seen| {
                assert_eq!(seen.profile, "Clean up what I say");
                assert!(crate::dictation::cleanup::skipped_on_detect_language(seen));
                seen.fallback.as_deref().unwrap()
            });
            let detect = "the dictation language is Auto, and the speech model doesn't say which language it heard";
            assert_eq!(
                fallback,
                (language == "auto").then_some(detect),
                "{language}"
            );
        }
        let detect_off = run(said, "auto", Source::Dictation, DictationLabs::default());
        assert_eq!(detect_off.observation, None);
        let detect_verbatim = DictationLabs {
            dictation_style: Some(DictationStyle::Verbatim),
            ..on
        };
        let detect_verbatim = run(said, "auto", Source::Dictation, detect_verbatim);
        assert_eq!(detect_verbatim.observation, None);
        let typed = run(said, "en", Source::TypedText, on);
        assert_eq!((typed.text.as_str(), &typed.observation), (as_heard, &None));
        let verbatim = DictationLabs {
            dictation_style: Some(DictationStyle::Verbatim),
            ..on
        };
        let verbatim = run(said, "en", Source::Dictation, verbatim);
        assert_eq!(verbatim.text, as_heard);
        assert_eq!(verbatim.observation, None);
        let numbers = run("1, 2, 3", "en", Source::Dictation, on);
        assert_eq!(
            (numbers.text.as_str(), &numbers.observation),
            ("1, 2, 3", &None)
        );

        // The style writes the tagger's text, not the words as heard.
        let casual = DictationLabs {
            dictation_style: Some(DictationStyle::Casual),
            ..on
        };
        assert_eq!(
            run(said, "en", Source::Dictation, casual).text,
            "call Ravi on Thursday"
        );
        crate::dictation::cleanup::stand_in_v2(None);
    }

    #[test]
    fn paired_quote_cleanup_obeys_language_and_verbatim_gates() {
        let raw = "quote hello unquote";
        let on = DictationLabs {
            clean_up_what_i_say: true,
            ..Default::default()
        };
        assert_eq!(
            prepare_transcript(raw, "en", Source::Dictation, on),
            "\"hello\""
        );
        for language in ["es", "auto"] {
            assert_eq!(
                prepare_transcript(raw, language, Source::Dictation, on),
                raw
            );
        }
        assert_eq!(prepare_transcript(raw, "en", Source::TypedText, on), raw);
        let verbatim = DictationLabs {
            dictation_style: Some(DictationStyle::Verbatim),
            ..on
        };
        assert_eq!(
            prepare_transcript(raw, "en", Source::Dictation, verbatim),
            raw
        );
    }

    /// A tagger that is still downloading, late, or broken pastes the
    /// corrected words as heard and says why in History.
    #[test]
    fn a_tagger_that_cannot_answer_keeps_the_corrected_transcript() {
        use crate::dictation::cleanup::Skip;
        let profiles = Profiles::new(Profile::new("Global"));
        let on = DictationLabs {
            clean_up_what_i_say: true,
            ..DictationLabs::default()
        };
        for (skip, why) in [
            (Skip::ModelMissing, "the cleanup model is still downloading"),
            (Skip::Late, "the cleanup took longer than 350 ms"),
            (Skip::Failed("no model".into()), "no model"),
        ] {
            crate::dictation::cleanup::stand_in_v2(Some(Err(skip)));
            let processed = profiles.process_cancellable_inner(
                "Um, so we go",
                "en",
                &context("Zed", None),
                &AtomicBool::new(false),
                Source::Dictation,
                true,
                on,
            );
            assert_eq!(processed.text, "Um, so we go");
            let observation = processed.observation.unwrap();
            assert_eq!(observation.profile, "Clean up what I say");
            assert_eq!(observation.fallback.as_deref(), Some(why));
        }
        crate::dictation::cleanup::stand_in_v2(None);
    }

    /// Labs › Transform typed text runs the same profile but never the
    /// dictation cleanup, so its text and observation are untouched.
    #[test]
    fn typed_text_never_reaches_the_dictation_cleanup() {
        let profiles = Profiles::new(Profile::new("Global"));
        let processed = profiles.process_cancellable(
            "ship it",
            "en",
            &context("Zed", None),
            &AtomicBool::new(false),
            Source::TypedText,
        );
        assert_eq!(processed.text, "ship it");
        assert!(processed.observation.is_none());
        assert!(processed.transformations.is_empty());
    }

    /// A transcript of nothing but numbers gets no cleanup pass either: the
    /// guard's digit rule would refuse anything a model could add.
    #[test]
    fn a_numbers_only_dictation_skips_the_cleanup() {
        let profiles = Profiles::new(Profile::new("Global"));
        let processed = profiles.process_cancellable(
            "one two three four five",
            "en",
            &context("Zed", None),
            &AtomicBool::new(false),
            Source::Dictation,
        );
        assert_eq!(processed.text, "one two three four five");
        assert!(processed.observation.is_none());
    }

    /// Only a mode that opts in carries Labs › Neutral voice into its
    /// profile; every other mode behaves as before.
    #[test]
    fn only_a_mode_that_asks_for_neutral_voice_carries_it() {
        use crate::app_settings::{DictationMode, DictationProcessingSettings};
        let profiles = Profiles::from_settings(&DictationProcessingSettings {
            modes: vec![
                DictationMode {
                    applications: vec!["Notes".into()],
                    ..Default::default()
                },
                DictationMode {
                    applications: vec!["Slack".into()],
                    neutral_voice: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        assert!(!profiles.select(&context("Notes", None)).neutral_voice);
        assert!(profiles.select(&context("Slack", None)).neutral_voice);
        assert!(!profiles.select(&context("Zed", None)).neutral_voice);
    }

    /// Labs › Each shortcut picks a mode: a capture that names a mode uses
    /// it whatever app is in front, even one no app rule ever selects, and a
    /// name that is not a mode falls back to matching.
    #[test]
    fn a_capture_naming_a_mode_uses_that_mode() {
        use crate::app_settings::{DictationMode, DictationProcessingSettings};
        let profiles = Profiles::from_settings(&DictationProcessingSettings {
            modes: vec![
                DictationMode {
                    name: "Email".into(),
                    applications: vec!["Mail".into()],
                    neutral_voice: true,
                    ..Default::default()
                },
                DictationMode {
                    name: "Terminal".into(),
                    prompt_rewrite: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        let picked = |app: &str, mode: &str| ContextSnapshot {
            mode: Some(mode.into()),
            ..context(app, None)
        };
        // The app in front names no mode; the shortcut's pick does.
        assert!(profiles.select(&picked("Zed", "Email")).neutral_voice);
        assert!(profiles.select(&picked("Zed", "Terminal")).prompt_rewrite);
        // The pick outranks the app's own mode.
        assert!(profiles.select(&picked("Mail", "Terminal")).prompt_rewrite);
        // A saved name that is no longer a mode matches as before.
        assert!(!profiles.select(&picked("Zed", "Deleted")).neutral_voice);
        assert!(profiles.select(&picked("Mail", "Deleted")).neutral_voice);
        // No pick at all is unchanged.
        assert!(!profiles.select(&context("Zed", None)).neutral_voice);
        assert!(profiles.select(&context("Mail", None)).neutral_voice);
        // A mode no app rule selects still answers, and with its own
        // vocabulary.
        let terminal = profiles.select(&picked("Zed", "TERMINAL"));
        assert!(terminal.prompt_rewrite);
    }

    #[test]
    fn only_a_mode_that_asks_for_a_prompt_rewrite_carries_it() {
        use crate::app_settings::{DictationMode, DictationProcessingSettings};
        let profiles = Profiles::from_settings(&DictationProcessingSettings {
            modes: vec![DictationMode {
                applications: vec!["Terminal".into()],
                prompt_rewrite: true,
                ..Default::default()
            }],
            ..Default::default()
        });
        assert!(profiles.select(&context("Terminal", None)).prompt_rewrite);
        assert!(!profiles.select(&context("Notes", None)).prompt_rewrite);
        // With the lab off, the opted-in mode's dictation runs as before.
        let processed = profiles.process_cancellable(
            "so in the settings page the save button stays grey after I change the language",
            "en",
            &context("Terminal", None),
            &AtomicBool::new(false),
            Source::Dictation,
        );
        assert_eq!(
            processed.text,
            "so in the settings page the save button stays grey after I change the language"
        );
        assert!(processed.observation.is_none());
    }

    #[test]
    fn speech_preparation_precedes_global_and_mode_corrections() {
        use crate::app_settings::{DictationMode, DictationProcessingSettings};
        use crate::dictation::text_replacements::TextReplacement;
        let pair = |from: &str, to: &str| TextReplacement {
            matched_phrase: from.into(),
            output: to.into(),
        };
        let profiles = Profiles::from_settings(&DictationProcessingSettings {
            default_mode: DictationMode {
                replacements: vec![pair("comma", "WRONG"), pair("thanks", "thank you")],
                ..Default::default()
            },
            modes: vec![DictationMode {
                applications: vec!["Notes".into()],
                replacements: vec![pair("thank you", "cheers")],
                ..Default::default()
            }],
        });
        let profile = profiles.select(&context("Notes", None));
        let labs = DictationLabs {
            spoken_symbols: true,
            ..Default::default()
        };
        assert_eq!(
            profiles.corrected(profile, "done comma thanks", "en", Source::Dictation, labs),
            "done, cheers"
        );
        assert_eq!(
            profiles.corrected(profile, "done comma thanks", "en", Source::TypedText, labs),
            "done WRONG cheers"
        );
    }

    #[test]
    fn shared_pipeline_preserves_the_macos_corpus_output() {
        use crate::app_settings::{AppSettings, DictationMode};
        use crate::dictation::text_replacements::TextReplacement;
        let mut settings = AppSettings::default();
        settings.dictation_processing.default_mode.replacements = vec![TextReplacement {
            matched_phrase: "notes".into(),
            output: "documents".into(),
        }];
        settings.dictation_processing.default_mode.transformations = vec!["lowercase".into()];
        settings.dictation_processing.modes = vec![DictationMode {
            name: "Writing".into(),
            applications: vec!["Notes".into()],
            browser_hosts: vec!["example.com".into()],
            replacements: vec![TextReplacement {
                matched_phrase: "documents".into(),
                output: "drafts".into(),
            }],
            transformations: vec!["no-trailing-punctuation".into()],
            ..Default::default()
        }];
        // The former macOS compiler, independent of the shared settings entry point.
        let global = &settings.dictation_processing.default_mode;
        let mode = &settings.dictation_processing.modes[0];
        let reference = Profiles::new(Profile::configured(
            "Global",
            ReplacementSet::default(),
            global.transformations.clone(),
        ))
        .global_replacements(ReplacementSet::new(&global.replacements))
        .application("Notes", Profile::from_mode(mode))
        .browser_host("example.com", Profile::from_mode(mode));
        let runtime = crate::dictation::modes::ModeRuntime::from_settings(&settings);
        let transformations = crate::personal_commands::TransformationClient::default();
        let corpus: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/vocabulary/manifest.json"
        ))
        .unwrap();
        for clip in corpus["clips"].as_array().unwrap() {
            let text = clip["expected"].as_str().unwrap();
            for context in [
                context("Other", None),
                context("Notes", None),
                context("Browser", Some("https://example.com/page")),
            ] {
                let mut expected = reference.process_cancellable(
                    text,
                    "en",
                    &context,
                    &AtomicBool::new(false),
                    Source::Dictation,
                );
                expected.apply_transformations(
                    &transformations,
                    &context,
                    &AtomicBool::new(false),
                    Source::Dictation,
                );
                let actual =
                    runtime.process(text, "en", &context, &transformations, Source::Dictation);
                assert_eq!(actual.text, expected.text, "{}", clip["id"]);
                assert_eq!(
                    actual
                        .observation
                        .as_ref()
                        .and_then(|value| value.fallback.as_ref()),
                    None
                );
            }
        }
    }

    #[test]
    fn mode_corrections_run_before_registered_transformations() {
        let profile = Profile::new("Global")
            .replacements(ReplacementSet::new(&[
                crate::dictation::text_replacements::TextReplacement {
                    matched_phrase: "open code".into(),
                    output: "OpenCode".into(),
                },
            ]))
            .transformations(vec!["lowercase".into()]);
        let profiles = Profiles::new(profile);

        let processed = profiles.process_cancellable(
            "Use open code.",
            "en",
            &context("Zed", None),
            &AtomicBool::new(false),
            Source::Dictation,
        );

        assert_eq!(processed.text, "Use OpenCode.");
        assert_eq!(processed.transformations, ["lowercase"]);
        assert!(processed.observation.is_none());
    }

    #[test]
    fn numbers_only_transcripts_skip_the_rewrite() {
        for numbers in [
            "One, two, three, four, five, six, seven, eight, nine, ten.",
            "1355",
            "Twenty-one point five.",
            "one hundred and forty two",
        ] {
            assert!(numbers_only(numbers), "{numbers}");
        }
        for speech in [
            "",
            "And.",
            "Point one, the dataset has 1355 evaluation windows.",
            "Call me at five.",
        ] {
            assert!(!numbers_only(speech), "{speech}");
        }

        let profiles = Profiles::new(Profile::new("default"));
        let processed = profiles.process_cancellable(
            "one two three four five",
            "en",
            &context("Zed", None),
            &AtomicBool::new(false),
            Source::Dictation,
        );
        assert_eq!(processed.text, "one two three four five");
        assert!(processed.observation.is_none());
    }

    #[test]
    fn english_casing_postpass_runs_with_cleanup_v2_both_off_and_on() {
        let profiles = Profiles::new(Profile::new("Global"));
        let ctx = context("Zed", None);
        let cancelled = AtomicBool::new(false);
        let said = "yeah i don't know. and the canvas UI could be nicer And sort of clean";
        let expected = "yeah I don't know. And the canvas UI could be nicer and sort of clean";

        // Cleanup v2 OFF.
        let off = profiles.process_cancellable_inner(
            said,
            "en",
            &ctx,
            &cancelled,
            Source::Dictation,
            true,
            DictationLabs::default(),
        );
        assert_eq!(off.text, expected);
        assert!(off.observation.is_none());

        // Cleanup v2 ON.
        crate::dictation::cleanup::stand_in_v2(Some(Ok(&["um"])));
        let v2_on = DictationLabs {
            clean_up_what_i_say: true,
            ..DictationLabs::default()
        };
        let on = profiles.process_cancellable_inner(
            "um, yeah i don't know. and the canvas UI could be nicer And sort of clean",
            "en-US",
            &ctx,
            &cancelled,
            Source::Dictation,
            true,
            v2_on,
        );
        assert_eq!(
            on.text,
            "yeah I don't know. And the canvas UI could be nicer and sort of clean"
        );
        crate::dictation::cleanup::stand_in_v2(None);

        // Non-English, Verbatim, and TypedText respect their contracts.
        let italian = profiles.process_cancellable_inner(
            "dimmi i nomi. e poi And vai",
            "it",
            &ctx,
            &cancelled,
            Source::Dictation,
            true,
            DictationLabs::default(),
        );
        assert_eq!(italian.text, "dimmi i nomi. e poi And vai");

        let verbatim = profiles.process_cancellable_inner(
            said,
            "en",
            &ctx,
            &cancelled,
            Source::Dictation,
            true,
            DictationLabs {
                dictation_style: Some(DictationStyle::Verbatim),
                ..DictationLabs::default()
            },
        );
        assert_eq!(verbatim.text, said);

        let typed = profiles.process_cancellable_inner(
            said,
            "en",
            &ctx,
            &cancelled,
            Source::TypedText,
            true,
            DictationLabs::default(),
        );
        assert_eq!(typed.text, said);
    }

    /// An Auto dictation the model heard as English runs Clean up what I
    /// say; another language or no report leave it as heard.
    #[test]
    fn an_auto_dictation_heard_as_english_is_cleaned() {
        let profiles = Profiles::new(Profile::new("Global"));
        let cancelled = AtomicBool::new(false);
        let said = "Um, so we go";
        let run = |heard: Option<&str>| {
            let context = ContextSnapshot {
                heard_language: heard.map(str::to_owned),
                ..context("Zed", None)
            };
            let labs = DictationLabs {
                clean_up_what_i_say: true,
                ..DictationLabs::default()
            };
            profiles
                .process_cancellable_inner(
                    said,
                    "auto",
                    &context,
                    &cancelled,
                    Source::Dictation,
                    true,
                    labs,
                )
                .text
        };
        crate::dictation::cleanup::stand_in_v2(Some(Ok(&["um", "so"])));
        assert_eq!(run(Some("en")), "We go");
        assert_eq!(run(Some("es")), said);
        assert_eq!(run(None), said);
        crate::dictation::cleanup::stand_in_v2(None);
    }
}
