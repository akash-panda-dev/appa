//! The Annotate pane (macOS, Linux, and Windows): Scrawl's captures inside
//! The shortcut and recording permissions, what happens after an annotation,
//! optional agent setup, recording options, and a fold with the walkthrough.
//! Scrawl keeps its own shortcut until "Use Hex for annotations" asks it to quit.

#[cfg(not(target_os = "macos"))]
pub(super) mod folder;
pub(super) mod routing_rules;
mod setup;

use crate::rune_ui::lists::row_button;
use rune::{El, Tx, col, row};
use scrawl_capture::retention::{Policy, Preset};

use super::controls::{
    ButtonKind, CardRow, Choice, Paint, card, folder_label, folding, icon_row, icon_toggle_row,
    nested, note, page, section, segmented, segmented_tx, select, setting_row,
    step_row,
};
use super::general::keys_button;
use super::icons::{CLOCK, FOLDER, KEYBOARD, WAVE};
use super::lists::permission_control;
use super::platform::{PlatformRequest, ScrawlRequest, ScrawlView};
use super::settings::cancel_capture;
use super::sidebar::SCRAWL_ICON;
use super::{Menu, Pane, ShortcutTarget, Ui};
use crate::app_settings::{AppSettings, CaptureTranscriber};
use crate::desktop::i18n::{tr, tr_fill};
use crate::desktop::onboarding::{PermissionAction, PermissionKind};

/// The switch's second line: the whole gesture with the bound shortcut while
/// on and a shortcut is bound, else what Annotate does.
fn description(ui: &Ui, enabled: bool) -> String {
    if enabled && ui.records_shortcuts() {
        let separator = if cfg!(target_os = "macos") { "" } else { "+" };
        tr_fill(
            "Tap {}, talk and draw. Tap again and it's copied.",
            &ui.settings.capture.hotkey.keycaps().join(separator),
        )
    } else {
        tr("Record your screen, draw on it, and talk over it").into()
    }
}

/// Turns Annotate on or off; turning it on fails while its shortcut
/// collides with another, and leaves the shortcuts as they are.
fn set_enabled(settings: &mut AppSettings, enabled: bool) -> Result<(), &'static str> {
    if enabled {
        // Judged as it will be, not as it is: a shortcut the capture
        // shortcuts only reserve while Annotate is on (the Screenshots
        // record shortcut among them) must still count.
        let mut candidate = settings.clone();
        candidate.capture.enabled = true;
        if super::settings::conflicts(
            &candidate,
            ShortcutTarget::Capture,
            &candidate.capture.hotkey,
        ) {
            return Err(tr(
                "This shortcut is already in use. Choose another to turn on Annotate.",
            ));
        }
    }
    settings.capture.enabled = enabled;
    Ok(())
}

pub(super) fn toggle(ui: &mut Ui) {
    if crate::policy::Policy::current().locks(crate::policy::Lock::Annotate) {
        return;
    }
    cancel_capture(ui);
    let enabled = !ui.settings.capture.enabled;
    let mut candidate = ui.drafted();
    let error = match set_enabled(&mut candidate, enabled) {
        Ok(()) if ui.commit(candidate) => None,
        Ok(()) => ui.error.clone(),
        Err(error) => Some(error.to_string()),
    };
    if let Some(view) = ui.platform.scrawl.as_mut() {
        view.enable_error = error;
    }
}

fn transcriber_description(transcriber: CaptureTranscriber) -> &'static str {
    match transcriber {
        CaptureTranscriber::Parakeet => tr("Uses Hex's dictation model"),
        CaptureTranscriber::Apple => tr("Apple's speech recognizer"),
    }
}

/// What the Keep menu calls `policy`: one of Scrawl's presets, or the days
/// imported from Scrawl.
fn retention_label(policy: Policy) -> String {
    match Preset::ALL
        .into_iter()
        .find(|preset| preset.policy() == policy)
    {
        Some(Preset::Week) => tr("Video for 7 days").into(),
        Some(Preset::Month) => tr("Video for 30 days").into(),
        Some(Preset::Forever) => tr("Forever").into(),
        None => match policy.media_days {
            Some(days) => tr_fill("Video for {} days", &days.to_string()),
            None => tr("Forever").into(),
        },
    }
}

/// The non-obvious half of retention: the dropdown already names video days,
/// so the caption only notes how long the annotation itself lasts.
fn retention_description(policy: Policy) -> Option<String> {
    match (policy.media_days, policy.bundle_days) {
        (_, Some(days)) => Some(tr_fill("Annotations for {} days", &days.to_string())),
        (Some(_), None) => Some(tr("Annotations stay until you remove them").into()),
        (None, None) => None,
    }
}

/// The steps in order: one shortcut taps to start and stop and is held to
/// draw. The Shortcut row above them shows its keys. `brief` keeps each
/// step to what fits one line of the setup screen's narrow card.
fn how_it_works_steps(p: Paint, brief: bool) -> Vec<El> {
    // Wayland tells Hex nothing of Shift outside its own windows.
    let draw_how = if cfg!(not(target_os = "linux")) && !brief {
        tr(
            "While it records, hold the shortcut and move the pointer. No click needed. Shift draws too.",
        )
    } else {
        tr("While it records, hold the shortcut and move the pointer. No click needed.")
    };
    let copied = tr("Tap the shortcut again: the annotation is copied, ready to paste");
    let stop_how = if brief {
        format!("{copied}.")
    } else {
        // What stopping does, then what to do with it.
        format!(
            "{copied}. {}.",
            tr("Paste it anywhere, or click Send to… on the capsule to pick a session"),
        )
    };
    vec![
        step_row(
            p,
            "how-start",
            1,
            tr("Start"),
            Some(tr("Tap the shortcut to start recording. Talk as you go.")),
            None,
        ),
        step_row(p, "how-draw", 2, tr("Draw"), Some(draw_how), None),
        step_row(p, "how-stop", 3, tr("Stop"), Some(&stop_how), None),
    ]
}

/// Setup teaches the gesture. Leave the same walkthrough in reach once set up.
fn how_it_works(ui: &Ui, p: Paint) -> El {
    let pane = Pane::Annotate;
    col()
        .key("how")
        .gap(super::METRICS.label_gap)
        .child(super::general::disclosure_toggle(
            ui,
            p,
            pane,
            tr("How it works"),
        ))
        .children(
            super::general::advanced_open(ui, pane)
                .then(|| card(p, "steps", how_it_works_steps(p, false))),
        )
}

fn scrawl_request(ui: &mut Ui, request: ScrawlRequest) {
    ui.ask(PlatformRequest::Scrawl(request));
}

/// macOS's host opens the chooser and saves the pick; elsewhere the window
/// does.
fn choose_folder(ui: &mut Ui) {
    #[cfg(target_os = "macos")]
    scrawl_request(ui, ScrawlRequest::ChooseFolder);
    #[cfg(not(target_os = "macos"))]
    folder::choose(ui);
}

/// While Scrawl's own app runs it keeps the shortcut; only this card's
/// button asks it to quit.
fn scrawl_running(p: Paint, view: &ScrawlView) -> El {
    let description = if view.quitting_scrawl {
        tr("Waiting for Scrawl to quit…")
    } else {
        tr("Hex leaves the Annotate shortcut to Scrawl until you switch")
    };
    card(
        p,
        "scrawl-running",
        vec![setting_row(
            p,
            "scrawl-running-row",
            tr("Scrawl is running"),
            Some(description),
            row_button(
                p,
                "use-hex-for-captures",
                tr("Use Hex for annotations"),
                ButtonKind::Primary,
                |ui: &mut Ui, _| scrawl_request(ui, ScrawlRequest::QuitScrawl),
            ),
        )],
    )
}

/// The switch, Screen Recording while Annotate can't record yet, and the
/// shortcut (or desktop command on Linux without a shortcuts portal).
fn top_rows(ui: &Ui, p: Paint, view: &ScrawlView) -> Vec<CardRow> {
    let enabled = ui.settings.capture.enabled;
    let switch = if crate::policy::Policy::current().locks(crate::policy::Lock::Annotate) {
        super::controls::managed_row(p, "capture-enabled", Some(&SCRAWL_ICON), tr("Annotate"))
    } else {
        icon_toggle_row(
            p,
            "capture-enabled",
            &SCRAWL_ICON,
            tr("Annotate"),
            description(ui, enabled).as_str(),
            enabled,
            toggle,
        )
    };
    let mut rows = vec![
        switch.into(),
        folding(
            "capture-error-fold",
            view.enable_error.as_ref().map(|error| {
                note(
                    "capture-error",
                    &format!("{} {error}", tr("Could not update Annotate:")),
                    p.danger(),
                )
            }),
        ),
        folding("screen-recording-fold", screen_recording_row(ui, p, view)),
    ];
    // Without a shortcuts portal nothing registers the key: the row says
    // which command to bind in the desktop's own keyboard settings.
    if !ui.records_shortcuts() {
        if enabled {
            rows.push(
                note(
                    "no-portal",
                    tr(
                        "Your desktop has no shortcuts portal. Bind this command in its keyboard settings.",
                    ),
                    p.muted(),
                )
                .into(),
            );
            rows.push(
                super::settings::command_row(
                    p,
                    "capture-command",
                    tr("Annotate"),
                    tr("Start and stop an annotation"),
                    &["hex annotate toggle"],
                )
                .into(),
            );
        }
        return rows;
    }
    rows.push(
        icon_row(
            p,
            "capture-shortcut",
            &KEYBOARD,
            tr("Shortcut"),
            enabled.then(|| tr("Hold while recording to draw")),
            keys_button(ui, p, ShortcutTarget::Capture),
        )
        .into(),
    );
    rows
}

/// Screen Recording, only while Annotate is on and can't record the screen.
/// Linux asks through the desktop's screen-cast portal when a capture
/// starts, so it has none.
fn screen_recording_row(ui: &Ui, p: Paint, view: &ScrawlView) -> Option<El> {
    if !ui.settings.capture.enabled || !cfg!(target_os = "macos") {
        return None;
    }
    if view.screen_needs_restart {
        // macOS lets a running app use the grant only after it relaunches.
        return Some(nested(setting_row(
            p,
            "screen-recording",
            tr("Screen Recording"),
            Some(tr("Turns on when Hex restarts")),
            row_button(
                p,
                "screen-recording-restart",
                tr("Restart Hex"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| ui.ask(PlatformRequest::Permission(PermissionAction::Restart)),
            ),
        )));
    }
    if view.screen_recording {
        return None;
    }
    let stale = ui.platform.stale(PermissionKind::ScreenRecording);
    Some(nested(setting_row(
        p,
        "screen-recording",
        tr("Screen Recording"),
        Some(if stale {
            tr("An older Hex entry can keep this off")
        } else {
            tr("Hex can't see your screen yet")
        }),
        permission_control(
            p,
            "screen-recording-allow",
            ui.platform
                .control_for(PermissionKind::ScreenRecording, false),
            ButtonKind::Secondary,
            move |ui: &mut Ui| {
                let action = if stale {
                    PermissionAction::ResetAndPrompt(PermissionKind::ScreenRecording)
                } else {
                    PermissionAction::ShowGuide(PermissionKind::ScreenRecording)
                };
                ui.ask(PlatformRequest::Permission(action))
            },
        ),
    )))
}

/// Keep, then the folder.
fn after_rows(ui: &Ui, p: Paint, view: &ScrawlView, layer: &mut Vec<El>) -> Vec<El> {
    let policy = ui.settings.capture.retention();
    let mut choices: Vec<Choice> = Preset::ALL
        .into_iter()
        .map(|preset| Choice {
            label: retention_label(preset.policy()),
            detail: None,
            selected: preset.policy() == policy,
            choose: Box::new(move |ui: &mut Ui| {
                ui.open = None;
                ui.update(|settings| settings.capture.set_retention(preset.policy()));
            }),
        })
        .collect();
    if !choices.iter().any(|choice| choice.selected) {
        choices.push(Choice {
            label: retention_label(policy),
            detail: None,
            selected: true,
            choose: Box::new(|ui: &mut Ui| ui.open = None),
        });
    }
    let kept = retention_description(policy);
    let folder = folder_label(&ui.settings.capture.captures_dir());
    let mut rows = vec![
        routing_rules::settings_row(ui, p),
        icon_row(
            p,
            "capture-retention",
            &CLOCK,
            tr("Keep"),
            kept.as_deref(),
            select(
                p,
                "capture-retention-menu",
                tr("Keep"),
                &retention_label(policy),
                ui.open == Some(Menu::CaptureRetention),
                choices,
                |ui: &mut Ui| {
                    ui.open =
                        (ui.open != Some(Menu::CaptureRetention)).then_some(Menu::CaptureRetention);
                },
                layer,
            ),
        ),
        icon_row(
            p,
            "capture-folder",
            &FOLDER,
            tr("Folder"),
            Some(folder.as_str()),
            row()
                .key("controls")
                .gap(8.0)
                .center_y()
                .child(super::list_detail::quiet_action(
                    p,
                    "reveal-capture-folder",
                    &rune_theme_opencode::icons::OUTLINE_ARROW_UP_RIGHT,
                    None,
                    tr("Reveal"),
                    None,
                    |ui: &mut Ui, _| scrawl_request(ui, ScrawlRequest::RevealFolder),
                ))
                .child(row_button(
                    p,
                    "choose-capture-folder",
                    tr("Change"),
                    ButtonKind::Secondary,
                    |ui: &mut Ui, _| choose_folder(ui),
                )),
        ),
    ];
    if let Some(error) = &view.folder_error {
        rows.push(note("capture-folder-error", error, p.danger()));
    }
    rows
}

/// The transcriber, showing Hex in screen recordings for demos, and the
/// replay Lab: settings most people never change. macOS only.
fn more_rows(ui: &Ui, p: Paint) -> Vec<El> {
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut rows = vec![transcriber_row(ui, p), recordings_row(ui, p)];
    #[cfg(target_os = "macos")]
    if crate::labs::Feature::AnnotateReplay.on_this_os()
        && crate::labs::Feature::AnnotateReplay.on(&ui.settings)
    {
        let mut control = row()
            .key("capture-replay-shortcut-control")
            .gap(4.0)
            .center_y()
            .child(keys_button(ui, p, ShortcutTarget::CaptureReplay));
        if ui.settings.capture.replay_hotkey.is_some() {
            control = control.child(super::controls::icon_button(
                p,
                "clear-capture-replay-shortcut",
                &rune_theme_opencode::icons::TRASH,
                tr("Clear shortcut"),
                |ui: &mut Ui| {
                    ui.update(|settings| settings.capture.replay_hotkey = None);
                },
            ));
        }
        use super::lists::{Tone, tone_tag};
        rows.push(super::controls::icon_row_tagged(
            p,
            "capture-replay-shortcut",
            &super::icons::REFRESH,
            tr("Replay last 15 s"),
            Some(tone_tag(p, "lab", tr("Lab"), Tone::Accent)),
            Some(tr("Press to save. Hold to narrate.")),
            control,
        ));
    }
    rows
}

/// Lets screen recordings, captures included, show Hex's overlays.
fn recordings_row(ui: &Ui, p: Paint) -> El {
    icon_toggle_row(
        p,
        "capture-show-in-recordings",
        &rune_kit::glyphs::EYE,
        tr("Show Hex in screen recordings"),
        tr("Include the capsule, ink, and HUD"),
        ui.settings.capture.show_overlays_in_recordings,
        |ui: &mut Ui| {
            ui.update(|settings| {
                settings.capture.show_overlays_in_recordings =
                    !settings.capture.show_overlays_in_recordings;
            });
        },
    )
}

fn transcriber_row(ui: &Ui, p: Paint) -> El {
    let transcriber = ui.settings.capture.transcriber;
    let selected = CaptureTranscriber::ALL
        .iter()
        .position(|choice| *choice == transcriber)
        .unwrap_or(0);
    icon_row(
        p,
        "capture-transcriber",
        &WAVE,
        tr("Transcriber"),
        Some(transcriber_description(transcriber)),
        segmented(
            p,
            "capture-transcriber-choice",
            // The first choice runs whichever speech model General selects,
            // so it is named for that, not for one model.
            &[tr("Dictation model"), "Apple"],
            selected,
            |ui: &mut Ui, index| {
                let transcriber = CaptureTranscriber::ALL[index];
                ui.update(|settings| settings.capture.transcriber = transcriber);
            },
        ),
    )
}

/// What the Annotate pane shows, picked in its header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Annotations,
    Settings,
}

/// Whether the Annotations/Captures tab is reachable beside Settings.
pub(super) fn has_list(ui: &Ui) -> bool {
    ui.settings.capture.enabled || ui.settings.labs.screenshots
}

/// Whether the pane shows its setup screen, which names itself: no pane
/// header sits above it. A managed Annotate shows its locked row instead.
pub(super) fn setup_shown(ui: &Ui) -> bool {
    !has_list(ui) && !crate::policy::Policy::current().locks(crate::policy::Lock::Annotate)
}

/// Polls the Annotations/Captures list only while its tab is visible.
pub(super) fn poll_list(ui: &mut Ui) -> bool {
    let visible = ui.pane == Pane::Annotate
        && ui.captures.view == View::Annotations
        && has_list(ui)
        && !ui.labs_open;
    #[cfg(not(target_os = "macos"))]
    let chosen = folder::poll(ui);
    #[cfg(target_os = "macos")]
    let chosen = false;
    ui.captures.poll(visible) | chosen
}

/// The header's `Annotations | Settings` switch (or `Captures | Settings`
/// while Labs › Screenshots is on), beside the title as in Meetings; hidden
/// while Annotate and Screenshots are both off.
pub(super) fn view_switch(ui: &Ui, p: Paint) -> Option<El> {
    if !has_list(ui) {
        return None;
    }
    let list_label = if ui.settings.labs.screenshots {
        tr("Captures")
    } else {
        tr("Annotations")
    };
    let views = [list_label, tr("Settings")];
    let selected = match ui.captures.view {
        View::Annotations => 0,
        View::Settings => 1,
    };
    Some(segmented_tx(
        p,
        "annotate-view",
        &views,
        selected,
        |ui: &mut Ui, index: usize, tx: &mut Tx| {
            select_view(
                ui,
                if index == 0 {
                    View::Annotations
                } else {
                    View::Settings
                },
                tx,
            );
        },
    ))
}

pub(super) fn select_view(ui: &mut Ui, view: View, tx: &mut Tx) {
    if ui.captures.view != view {
        tx.settle();
        ui.leave_pane();
        ui.captures.view = view;
    }
}

/// The pane header's actions: the annotations' search while their list shows.
pub(super) fn header_actions(ui: &Ui, p: Paint) -> Vec<El> {
    if has_list(ui) && ui.captures.view == View::Annotations {
        super::captures::search_field(ui, p).into_iter().collect()
    } else {
        Vec::new()
    }
}

pub(super) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    if has_list(ui) && ui.captures.view == View::Annotations {
        return super::captures::pane(ui, p);
    }
    let view = ui.platform.scrawl.clone().unwrap_or_default();
    let enabled = ui.settings.capture.enabled;
    // Off, the setup screen stands in for the settings, as Meetings' does.
    // A managed Annotate has nothing to turn on, so its locked row shows.
    if !enabled && !crate::policy::Policy::current().locks(crate::policy::Lock::Annotate) {
        return setup::setup(ui, p, &view);
    }
    let mut content = page("content").child(card(p, "enable", top_rows(ui, p, &view)));
    if !enabled {
        return super::scroll_body(p.k, "annotate-settings-scroll", content);
    }
    if view.scrawl_running {
        content = content.child(scrawl_running(p, &view));
    }
    content = content.child(section(
        p,
        "after",
        tr("After an annotation"),
        after_rows(ui, p, &view, layer),
    ));
    // Apple's speech recognizer, keeping Hex out of recordings, and replay
    // are macOS's; Linux and Windows transcribe with Hex's model.
    if cfg!(target_os = "macos") {
        content = content.child(section(p, "advanced", tr("Recording"), more_rows(ui, p)));
    }
    super::scroll_body(
        p.k,
        "annotate-settings-scroll",
        content.child(how_it_works(ui, p)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn captures_default_on_and_refuse_a_shortcut_in_use() {
        let settings = AppSettings::default();
        assert!(settings.capture.enabled);
        let mut taken = AppSettings::default();
        taken.capture.hotkey = taken.dictation_hotkey.clone();
        let before = serde_json::to_value(&taken).unwrap();
        assert!(
            set_enabled(&mut taken, true)
                .unwrap_err()
                .contains("already in use")
        );
        assert_eq!(serde_json::to_value(&taken).unwrap(), before);
        // Turning captures off always works.
        set_enabled(&mut taken, false).unwrap();
    }

    /// A record shortcut saved while Annotate was off holds its key: giving
    /// Annotate the same chord and turning it on is refused, since the
    /// Screenshots record shortcut would otherwise go dead and Annotate's
    /// whole-screen recording would take the chord.
    #[cfg(target_os = "macos")]
    #[test]
    fn annotate_will_not_take_a_saved_record_shortcut() {
        let record = crate::app_settings::HotkeyBinding {
            modifiers: crate::app_settings::HotkeyModifiers {
                command: Some(crate::app_settings::ModifierSide::Either),
                shift: Some(crate::app_settings::ModifierSide::Either),
                ..Default::default()
            },
            key: Some(crate::app_settings::HotkeyKey::named("r")),
        };
        let mut settings = AppSettings::default();
        settings.capture.enabled = false;
        settings.labs.screenshots = true;
        settings.screenshots.record_hotkey = Some(record.clone());
        settings.capture.hotkey = record;
        let before = serde_json::to_value(&settings).unwrap();
        assert!(
            set_enabled(&mut settings, true)
                .unwrap_err()
                .contains("already in use")
        );
        assert_eq!(serde_json::to_value(&settings).unwrap(), before);

        // With the Lab off, every Mac's saved record shortcut doesn't hold
        // the key, and turning the Lab on lets the record shortcut go.
        settings.labs.screenshots = false;
        set_enabled(&mut settings, true).unwrap();
        assert!(settings.capture.enabled);
        crate::labs::Feature::Screenshots.set(&mut settings, true);
        assert_eq!(settings.screenshots.record_hotkey, None);
        assert!(settings.capture.enabled);
    }

    /// The Scrawl pane drawn from `scene`, laid out headlessly.
    fn pane(scene: &str) -> rune::Runtime<Ui> {
        use crate::rune_ui::{SCENES, Service};
        let mut state = Ui::with(AppSettings::default(), Service::Fixture(Vec::new()));
        let (_, apply) = SCENES.iter().find(|(name, _)| *name == scene).unwrap();
        apply(&mut state);
        render(state, (980.0, 760.0))
    }

    fn render(state: Ui, size: (f32, f32)) -> rune::Runtime<Ui> {
        let env = rune::Env {
            system_dark: true,
            scale: 1.0,
        };
        let text =
            rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
        let mut rt =
            crate::rune_ui::offscreen::runtime(state, crate::rune_ui::view, size, env, text);
        rt.settle_all();
        rt.frame(0.0);
        rt
    }

    /// The text shown, without the recorder's invisible sizing faces.
    fn texts(rt: &rune::Runtime<Ui>) -> Vec<String> {
        rt.elements()
            .into_iter()
            .filter(|e| !e.path.contains("/faces/size"))
            .filter_map(|e| e.text)
            .collect()
    }

    fn tap(rt: &mut rune::Runtime<Ui>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
    }

    fn asked(rt: &rune::Runtime<Ui>) -> &[PlatformRequest] {
        match &rt.state.host {
            crate::rune_ui::platform::PlatformHost::Fixture(sent) => sent,
            _ => panic!("scenes record platform requests"),
        }
    }

    #[cfg(target_os = "macos")]
    const ALLOW: &str = "screen-recording-allow";

    #[cfg(target_os = "macos")]
    #[test]
    fn granted_screen_recording_hides_its_row() {
        let rt = pane("mac-scrawl");
        assert!(rt.find("screen-recording").is_none());
        assert!(rt.find(ALLOW).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn screen_recording_allow_opens_the_permission_guide() {
        let mut rt = pane("mac-scrawl-permission");
        tap(&mut rt, ALLOW);
        assert_eq!(
            asked(&rt),
            [PlatformRequest::Permission(PermissionAction::ShowGuide(
                PermissionKind::ScreenRecording
            ))]
        );
        assert!(
            rt.find(&format!("{ALLOW}-control/mark/dot")).is_some(),
            "waits with a dot"
        );
        // The fixture grants on the second ask.
        tap(&mut rt, ALLOW);
        assert!(rt.state.platform.scrawl.as_ref().unwrap().screen_recording);
        rt.settle_all();
        rt.frame(0.0);
        assert!(rt.find(ALLOW).is_none(), "the row folds away once granted");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn rare_settings_always_show() {
        let rt = pane("mac-scrawl");
        assert!(rt.find("capture-transcriber").is_some());
        assert!(rt.find("capture-show-in-recordings").is_some());
    }

    #[test]
    fn how_it_works_is_available_after_setup() {
        let mut rt = pane("mac-scrawl");
        assert!(rt.find("how-start").is_none());
        tap(&mut rt, "advanced-toggle");
        assert!(rt.find("how-start").is_some());
        assert!(rt.find("how-draw").is_some());
        assert!(rt.find("how-stop").is_some());
        assert!(rt.find("how-pen").is_none());
    }

    #[test]
    fn off_shows_the_setup_screen() {
        let mut rt = pane("mac-scrawl-off");
        assert!(rt.find("annotate-setup").is_some());
        // The setup screen names itself: no header stands above it.
        assert!(rt.find("pane-header").is_none());
        assert!(rt.find("capture-enabled").is_none());
        assert!(rt.find("capture-shortcut").is_some());
        assert!(rt.find("how-start").is_some());
        assert!(rt.find("after").is_none());
        assert!(rt.find("advanced").is_none());
        tap(&mut rt, "capture-turn-on");
        assert!(rt.state.settings.capture.enabled);
        assert!(rt.find("annotate-setup").is_none());
        assert!(rt.find("capture-enabled").is_some());
        assert!(rt.find("pane-header").is_some());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_grant_this_hex_cant_use_yet_offers_a_restart() {
        let mut rt = pane("mac-scrawl-restart");
        assert!(
            rt.find(ALLOW).is_none(),
            "no Allow over a switch already on"
        );
        tap(&mut rt, "screen-recording-restart");
        assert_eq!(
            asked(&rt),
            [PlatformRequest::Permission(PermissionAction::Restart)]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn stale_screen_recording_offers_fix_it_and_resets_permission() {
        let mut rt = pane("mac-scrawl-permission");
        rt.state
            .platform
            .note_stale(PermissionKind::ScreenRecording);
        rt.invalidate();
        rt.settle_all();
        rt.frame(0.0);
        assert!(
            rt.find(&format!("{ALLOW}-control/mark/dot")).is_some(),
            "stale keeps the waiting dot"
        );
        tap(&mut rt, ALLOW);
        assert_eq!(
            asked(&rt),
            [PlatformRequest::Permission(
                PermissionAction::ResetAndPrompt(PermissionKind::ScreenRecording)
            )]
        );
        assert!(!rt.state.platform.stale(PermissionKind::ScreenRecording));
    }

    #[test]
    fn opening_the_pane_reads_screen_recording_again() {
        let mut rt = pane("mac-scrawl");
        tap(&mut rt, "nav-general");
        tap(&mut rt, "nav-labs");
        tap(&mut rt, "nav-annotate");
        assert_eq!(
            asked(&rt),
            [PlatformRequest::Scrawl(ScrawlRequest::Refresh)]
        );
    }

    #[test]
    fn retention_names_presets_and_imported_days() {
        assert_eq!(retention_label(Preset::Week.policy()), "Video for 7 days");
        assert_eq!(retention_label(Preset::Forever.policy()), "Forever");
        assert_eq!(retention_description(Preset::Forever.policy()), None);
        let imported = Policy {
            media_days: Some(3),
            bundle_days: Some(30),
        };
        assert_eq!(retention_label(imported), "Video for 3 days");
        assert_eq!(
            retention_description(imported).as_deref(),
            Some("Annotations for 30 days")
        );
        let video_only = Policy {
            media_days: Some(3),
            bundle_days: None,
        };
        assert_eq!(
            retention_description(video_only).as_deref(),
            Some("Annotations stay until you remove them")
        );
    }

    #[test]
    fn annotate_tabs_switch_between_annotations_and_settings() {
        let mut rt = pane("mac-annotate");
        assert!(rt.find("nav-annotate").is_some());
        assert!(rt.find("nav-captures").is_none());
        assert!(rt.find("annotate-view").is_some());
        assert!(rt.find("captures-list").is_some());
        assert!(rt.find("capture-enabled").is_none());
        assert!(texts(&rt).iter().any(|t| t == "Annotations"));
        assert!(texts(&rt).iter().any(|t| t == "Settings"));

        tap(&mut rt, "annotate-view/segment1");
        assert_eq!(rt.state.captures.view, View::Settings);
        assert!(rt.find("capture-enabled").is_some());
        assert!(rt.find("captures-list").is_none());

        tap(&mut rt, "annotate-view/segment0");
        assert_eq!(rt.state.captures.view, View::Annotations);
        assert!(rt.find("captures-list").is_some());

        // With Labs › Screenshots on, the same Annotate item labels the tab
        // Captures without adding a separate sidebar row.
        let shots = pane("captures");
        assert!(shots.find("nav-annotate").is_some());
        assert!(shots.find("nav-captures").is_none());
        assert!(shots.find("annotate-view").is_some());
        assert!(shots.find("captures-list").is_some());
        assert!(texts(&shots).iter().any(|t| t == "Captures"));

        // Off (and Screenshots off): the header switch hides so the setup screen shows.
        let off = pane("mac-scrawl-off");
        assert!(off.find("annotate-view").is_none());
        assert!(off.find("capture-turn-on").is_some());
    }
}
