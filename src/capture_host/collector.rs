//! The capture collector: audio stays independent of transcription work.

use super::*;

/// One capture's audio thread: starts the engine, collects until the sink
/// closes, then, as sealed, stops the capture at once and queues it for the
/// finisher, or cancels it. If the engine cannot start, it removes the
/// bundle and settles the failure; dropping `chunks` closes the sink.
#[expect(clippy::too_many_arguments, reason = "one thread's whole context")]
pub(super) fn collect(
    engine: &dyn CaptureEngine,
    start: anyhow::Result<Start>,
    bundle: &Path,
    chunks: Receiver<CaptureAudio>,
    sealed: Receiver<Seal>,
    jobs: &SyncSender<FinishJob>,
    outcomes: &SharedOutcomes,
    input: &LiveInput,
    silent: bool,
    clip: bool,
    shift_start: bool,
    words_cancel: transcribe_cpp::CancelToken,
) {
    let bundle = bundle.to_path_buf();
    let capture = start.and_then(|start| {
        let t0 = CaptureInstant::from_nanos(start.t0_boot_ns);
        let capture = engine.start(start)?;
        if !clip && let Some(sink) = capture.input() {
            let mods = scrawl_capture::capture::held_modifiers();
            let shift = drawing::await_shift_on_attach(mods, shift_start);
            input.attach(&bundle, sink, t0, shift, outcomes);
        }
        Ok((capture, t0))
    });
    let (capture, t0) = match capture {
        Ok(started) => started,
        Err(error) => {
            let error = format!("{error:#}");
            tracing::error!(error, "could not start the capture");
            drop(chunks);
            remove_bundle(&bundle);
            lock(outcomes).settle(bundle, CaptureEnd::Failed(error));
            return;
        }
    };
    let mut timeline = if clip && !silent {
        Timeline::new_for_clip(t0, bundle.join("audio.wav"))
    } else {
        Timeline::new(t0, bundle.join("audio.wav"))
    };
    if !clip && !silent {
        timeline.roll_words(words_cancel);
    }
    let mut checked = Instant::now();
    loop {
        let chunk = match chunks.recv_timeout(SCREEN_CHECK) {
            Ok(chunk) => Some(chunk),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match chunk {
            Some(CaptureAudio::Samples {
                samples,
                sample_rate,
                captured_through,
            }) => timeline.push(&samples, sample_rate, captured_through),
            Some(CaptureAudio::Gap { from, through }) => timeline.gap(from, through),
            None => {}
        }
        // A screen source that gave up (the portal's picker cancelled) ends
        // the capture, as an engine that never started does: the listener's
        // next reap clears it, so dictation and the shortcut work again.
        if checked.elapsed() >= SCREEN_CHECK {
            checked = Instant::now();
            if let Some(error) = capture.failure() {
                tracing::error!(error, "the capture's screen source failed");
                input.detach(&bundle);
                drop(chunks);
                // Close and remove the partial audio before the bundle is removed.
                timeline.discard();
                capture.cancel();
                remove_bundle(&bundle);
                lock(outcomes).settle(bundle, CaptureEnd::Failed(error));
                return;
            }
        }
    }
    input.detach(&bundle);
    match sealed.recv() {
        Ok(Seal::Finish { through, closed }) => {
            // The screen stops now, not when the finisher gets to it.
            let mut capture = capture.stop();
            // With no microphone there's no audio.wav of silence to keep or
            // transcribe.
            let audio = if silent {
                timeline.discard();
                None
            } else {
                let (audio, words) = timeline.finish_with_words(through, closed);
                if let Some(words) = words {
                    capture.set_transcriber(words);
                }
                Some(audio)
            };
            // Starts are refused while the queue is full, so it has room
            // unless Appa is stopping.
            let job = FinishJob {
                bundle: bundle.clone(),
                capture,
                audio,
            };
            match jobs.try_send(job) {
                Ok(()) => return,
                Err(TrySendError::Full(job) | TrySendError::Disconnected(job)) => {
                    tracing::warn!("no room to write the capture; discarding it");
                    job.capture.cancel();
                }
            }
        }
        Ok(Seal::Cancel) | Err(_) => {
            // Close and remove the partial audio before the bundle is removed.
            timeline.discard();
            capture.cancel();
        }
    }
    lock(outcomes).settle(bundle, CaptureEnd::Cancelled);
}
