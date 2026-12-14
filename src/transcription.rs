pub(crate) mod app_model_switching;
pub(crate) mod artifacts;
pub(crate) mod auto_languages;
pub(crate) mod background_priority;
#[cfg(target_os = "macos")]
pub(crate) mod benchmark;
pub(crate) mod cjk_spacing;
#[cfg(all(
    target_arch = "x86_64",
    any(target_os = "linux", target_os = "windows")
))]
pub(crate) mod cpu_floor;
pub(crate) mod custom_models;
pub(crate) mod definitions;
pub(crate) mod engine;
pub(crate) mod file_transcript;
pub(crate) mod found_models;
pub(crate) mod gguf_header;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) mod gguf_session;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod gpu_health;
pub(crate) mod hf_endpoint;
pub(crate) mod keyboard_model_switching;
pub(crate) mod languages;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod local_transcriber;
pub(crate) mod model_benchmarks;
pub(crate) mod model_details;
pub(crate) mod models;
pub(crate) mod other_model;
pub(crate) mod pause_segmenter;
pub(crate) mod pieces;
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) mod preparation;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) mod prompt_echo;
pub(crate) mod readiness;
pub(crate) mod service;
pub(crate) mod speech_detector;
pub(crate) mod stream;
pub(crate) mod stream_tuning;
pub(crate) mod subtitle_credits;
pub(crate) mod transcript;

#[cfg(target_os = "macos")]
use color_eyre::eyre::Result;
use serde::{Deserialize, Serialize};

#[cfg(target_os = "macos")]
use crate::parakeet::Parakeet;
#[cfg(target_os = "macos")]
use crate::transcription::models::{
    ModelRuntime, TranscriptionModelId, TranscriptionSelection, validate,
};
pub use crate::transcription::transcript::Heard;
#[cfg(target_os = "macos")]
pub use crate::transcription::transcript::{Transcript, TranscriptSegment};

/// Where a loaded speech model runs, for `appa status` and Settings.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SpeechBackend {
    /// The backend that runs it: `cpu`, `vulkan`, `cuda`, `rocm`, `metal`, or
    /// another backend's name.
    pub kind: String,
    /// The device as the backend describes it: "AMD Radeon RX 9060 XT" on a
    /// GPU, or ggml's CPU description (usually the processor name) on the CPU.
    #[serde(default)]
    pub device: String,
    /// This launch runs on the CPU because the GPU crashed twice starting
    /// (Windows' `gpu-start.pending`, #662).
    #[serde(default)]
    pub crash_fallback: bool,
}

#[cfg(target_os = "macos")]
pub enum Transcriber {
    Gguf(Box<Parakeet>),
}

#[cfg(target_os = "macos")]
#[derive(Default)]
pub struct WarmTranscriber {
    active: Option<Transcriber>,
}

#[cfg(target_os = "macos")]
impl Transcriber {
    pub fn load() -> Result<Self> {
        let (_, selection) = crate::app_settings::transcription_selection();
        Self::load_selection(&selection)
    }

    pub fn load_selection(selection: &TranscriptionSelection) -> Result<Self> {
        match validate(selection)?.runtime {
            ModelRuntime::Gguf(_) => Parakeet::load_selection(selection)
                .map(Box::new)
                .map(Self::Gguf),
        }
    }

    pub fn matches_selection(&self, selection: &TranscriptionSelection) -> bool {
        match self {
            Self::Gguf(model) => model.matches_selection(selection),
        }
    }

    /// Brings an idle GGUF model's weights back before audio arrives (see
    /// [`Parakeet::prewarm`]).
    pub fn prewarm(&mut self) -> Result<()> {
        match self {
            Self::Gguf(model) => model.prewarm(),
        }
    }

    /// Transcribe normalized 16 kHz audio. Backend padding is applied once here,
    /// before GGUF chunking or any appa retranscription.
    pub fn transcribe(&mut self, samples: Vec<f32>) -> Result<String> {
        self.transcribe_with_language(samples)
            .map(|heard| heard.text)
    }

    /// [`Self::transcribe`] with the language the model reported hearing.
    pub fn transcribe_with_language(&mut self, mut samples: Vec<f32>) -> Result<Heard> {
        match self {
            Self::Gguf(model) => {
                crate::dictation::pad_for_parakeet(&mut samples);
                model.transcribe_with_language(&samples)
            }
        }
    }

    /// Transcribe one normalized segment with the same input preparation as
    /// plain dictation. The caller retains ownership of segment offsets.
    pub fn transcribe_segments(&mut self, mut samples: Vec<f32>) -> Result<Transcript> {
        match self {
            Self::Gguf(model) => {
                crate::dictation::pad_for_parakeet(&mut samples);
                model.transcribe_segments(&samples)
            }
        }
    }

    /// [`Self::transcribe_segments`] in `language` for this run only.
    pub fn transcribe_segments_in(
        &mut self,
        mut samples: Vec<f32>,
        language: &str,
    ) -> Result<Transcript> {
        match self {
            Self::Gguf(model) => {
                crate::dictation::pad_for_parakeet(&mut samples);
                model.transcribe_segments_in(&samples, language)
            }
        }
    }

    /// A complete clip with its native timings, padded exactly as
    /// [`Self::transcribe`] pads it so the text matches an untimed request.
    pub fn transcribe_timed(&mut self, mut samples: Vec<f32>) -> Result<Transcript> {
        match self {
            Self::Gguf(model) => {
                crate::dictation::pad_for_parakeet(&mut samples);
                model.transcribe_timed(&samples)
            }
        }
    }

    /// The finest native timings this backend gives: what the GGUF model's
    /// metadata advertises.
    pub fn timestamps(&self) -> crate::transcription::transcript::TimestampLevel {
        match self {
            Self::Gguf(model) => model.timestamps(),
        }
    }
}

#[cfg(target_os = "macos")]
impl WarmTranscriber {
    /// A warm transcriber already serving `model`, for opt-in harnesses.
    #[cfg(test)]
    pub(crate) fn serving(model: Transcriber) -> Self {
        Self {
            active: Some(model),
        }
    }

    pub fn load() -> Result<Self> {
        Ok(Self {
            active: Some(Transcriber::load()?),
        })
    }

    pub(crate) fn model_id(&self) -> Option<TranscriptionModelId> {
        match &self.active {
            Some(Transcriber::Gguf(model)) => model.model_id(),
            None => None,
        }
    }

    /// The selection of the warm model when it is a GGUF model.
    pub(crate) fn gguf_selection(&self) -> Option<&TranscriptionSelection> {
        match &self.active {
            Some(Transcriber::Gguf(model)) => model.selection(),
            None => None,
        }
    }

    /// Whether the warm model streams with Parakeet's buffered chunk menus,
    /// whose first-word timestamp lags its audio.
    pub(crate) fn streams_buffered_parakeet(&mut self) -> bool {
        match &mut self.active {
            Some(Transcriber::Gguf(model)) => model.streams_buffered_parakeet(),
            None => false,
        }
    }

    /// Stream options of the warm model, when it can stream on its device.
    pub(crate) fn stream_options(&self) -> Option<&transcribe_cpp::StreamOptions> {
        match &self.active {
            Some(Transcriber::Gguf(model)) => model.stream_options(),
            None => None,
        }
    }

    /// Whether the warm model's family can stream on some device.
    pub(crate) fn supports_streaming(&self) -> bool {
        match &self.active {
            Some(Transcriber::Gguf(model)) => model.supports_streaming(),
            None => false,
        }
    }

    /// Re-probes the live stream when Labs › Faster live text or an env
    /// override changed, so the next capture streams with it.
    pub(crate) fn refresh_stream(&mut self) {
        if let Some(Transcriber::Gguf(model)) = &mut self.active {
            model.refresh_stream();
        }
    }

    pub(crate) fn with_stream<R>(
        &mut self,
        stream_options: &transcribe_cpp::StreamOptions,
        cancel: &transcribe_cpp::CancelToken,
        drive: impl FnOnce(&mut transcribe_cpp::Stream<'_>) -> R,
    ) -> transcribe_cpp::Result<R> {
        match &mut self.active {
            Some(Transcriber::Gguf(model)) => model.with_stream(stream_options, cancel, drive),
            None => Err(transcribe_cpp::Error::NotImplemented(
                "the active transcriber cannot stream".into(),
            )),
        }
    }

    /// Brings the loaded model's weights back before a dictation's audio
    /// arrives (see [`Transcriber::prewarm`]); nothing loaded, nothing to warm.
    pub(crate) fn prewarm(&mut self) -> Result<()> {
        self.active.as_mut().map_or(Ok(()), Transcriber::prewarm)
    }

    /// The loaded model, without switching or loading one.
    pub(crate) fn active(&mut self) -> Option<&mut Transcriber> {
        self.active.as_mut()
    }

    pub fn activate(&mut self, selection: &TranscriptionSelection) -> Result<&mut Transcriber> {
        if !self
            .active
            .as_ref()
            .is_some_and(|model| model.matches_selection(selection))
        {
            let candidate = Transcriber::load_selection(selection)?;
            self.active = Some(candidate);
        }
        Ok(self
            .active
            .as_mut()
            .expect("activated transcriber must be available"))
    }
}
