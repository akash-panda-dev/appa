//! The capsule's states at rest (goldens, and `HEX_CAPSULE_SNAPS` stills)
//! and its changes played frame by frame (motion checks, and with
//! `HEX_CAPSULE_MOTION` the frames and motion-lint traces).

use std::sync::Arc;
#[cfg(target_os = "macos")]
use std::sync::Mutex;

use rune::Runtime;
use rune::text::TextSystem;
use scrawl_capture::capture::Stage;

use super::flow::{Failure, Flow, Grant, Input, Mode, Pres};
use super::surface::{Id, PANEL_H, PANEL_W, TOP};
use super::{CapsuleState, view};
#[cfg(target_os = "macos")]
use super::{flow::Action, poll, trace_channels};
use crate::capture_host::{AskedBy, CaptureNeed};

/// What a script does at a moment.
#[derive(Clone, Debug)]
enum Beat {
    In(Input),
    Click(Id),
}

use Beat::{Click, In};

/// `pres` after `beats`, each a second apart, read just after the last.
fn after(beats: &[Beat]) -> Pres {
    let mut flow = Flow::new();
    let mut now = 0.0;
    for beat in beats {
        now += 1.0;
        match beat {
            In(input) => {
                flow.input(input.clone(), now);
            }
            Click(id) => {
                flow.click(*id, now);
            }
        }
    }
    flow.pres(now)
}

fn failed() -> Input {
    Input::Failed(
        Failure::Save,
        Some("writing the capture: the window closed".into()),
    )
}

/// The way to the picker in `mode`, as Scrawl has it: the shortcut's
/// recording, its Window chip, then the picker's own mode chip.
fn picking(mode: Mode) -> Vec<Beat> {
    let mut beats = vec![
        In(Input::Phone(mode == Mode::Iphone)),
        In(Input::Stage(Stage::Recording)),
        Click(Id::Source),
        Click(Id::Mode(Mode::Window)),
    ];
    if mode != Mode::Window {
        beats.push(Click(Id::Mode(mode)));
    }
    beats
}

fn processing() -> Beat {
    In(Input::Stage(Stage::Transcribing))
}

/// Every state the capsule rests in, by name.
fn stills() -> Vec<(&'static str, Pres)> {
    let written = || {
        In(Input::Written {
            bundle: "example.scrawl".into(),
        })
    };
    vec![
        ("picker-area", after(&picking(Mode::Area))),
        ("picker-window", after(&picking(Mode::Window))),
        ("picker-screen", after(&picking(Mode::Screen))),
        ("picker-iphone", after(&picking(Mode::Iphone))),
        ("recording", after(&[In(Input::Stage(Stage::Recording))])),
        (
            "recording-discard",
            after(&[In(Input::Stage(Stage::Recording)), Click(Id::Cancel)]),
        ),
        (
            "recording-chips",
            after(&[In(Input::Stage(Stage::Recording)), Click(Id::Source)]),
        ),
        (
            "recording-chips-iphone",
            after(&[
                In(Input::Phone(true)),
                In(Input::Stage(Stage::Recording)),
                Click(Id::Source),
            ]),
        ),
        ("processing", after(&[processing()])),
        ("saved", after(&[written()])),
        ("audio-only", {
            let Pres::Done(mut done) = after(&[written()]) else {
                unreachable!()
            };
            done.no_frame = true;
            Pres::Done(done)
        }),
        ("copy-failed", after(&[In(Input::CopyFailed), written()])),
        ("failed", after(&[In(failed())])),
        (
            "failed-start",
            after(&[In(Input::Failed(
                Failure::Start,
                Some("Screen Recording is off".into()),
            ))]),
        ),
        (
            "nothing-heard",
            after(&[In(Input::NothingHeard), processing(), written()]),
        ),
        ("recording-drawing", {
            let mut flow = Flow::new();
            flow.input(Input::Stage(Stage::Recording), 0.0);
            flow.input(Input::Drawing(true), 0.5);
            flow.pres(1.0)
        }),
        (
            "permission",
            after(&[In(Input::NeedsPermission(
                CaptureNeed::ScreenRecording,
                AskedBy::Capture,
            ))]),
        ),
        (
            "permission-asked",
            after(&[
                In(Input::NeedsPermission(
                    CaptureNeed::ScreenRecording,
                    AskedBy::Capture,
                )),
                Click(Id::Ask),
            ]),
        ),
        ("permission-restart", permission(Grant::Restart)),
        ("permission-ready", permission(Grant::Ready)),
        (
            "permission-microphone",
            after(&[In(Input::NeedsPermission(
                CaptureNeed::Microphone,
                AskedBy::Capture,
            ))]),
        ),
    ]
}

/// The permission helper for Screen Recording once its grant is `grant`.
fn permission(grant: Grant) -> Pres {
    after(&[
        In(Input::NeedsPermission(
            CaptureNeed::ScreenRecording,
            AskedBy::Capture,
        )),
        In(Input::Permission(CaptureNeed::ScreenRecording, grant)),
    ])
}

fn text() -> TextSystem {
    TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES)
}

fn env(dark: bool) -> rune::Env {
    rune::Env {
        system_dark: dark,
        scale: 2.0,
    }
}

/// A synthetic marked card, independent of any screen or settings.
fn thumb() -> Option<rune::Image> {
    static IMAGES: std::sync::OnceLock<rune::ImageCache> = std::sync::OnceLock::new();
    let images = IMAGES.get_or_init(|| rune::ImageCache::new(Arc::new(|| {})));
    let image = images.load(include_bytes!("../../../tests/fixtures/annotation-card.png").to_vec());
    image.wait().ok()?;
    // Decoding marks the image ready a moment before its pixels hold it.
    while image.pixels().size() == (0, 0) {
        std::thread::yield_now();
    }
    Some(image)
}

/// `pres` at rest.
fn runtime(pres: Pres, dark: bool) -> Runtime<CapsuleState> {
    let state = CapsuleState::still(pres, "0:07", thumb());
    let mut rt =
        crate::rune_ui::offscreen::runtime(state, view, (PANEL_W, PANEL_H), env(dark), text());
    rt.settle_all();
    rt.frame(0.0);
    rt
}

/// Live element keys, without their generations.
#[cfg(target_os = "macos")]
fn keys(rt: &Runtime<CapsuleState>) -> Vec<String> {
    rt.elements()
        .iter()
        .filter(|e| !e.exiting)
        .filter_map(|e| e.key.as_deref())
        .map(|key| key.split('#').next().unwrap_or(key).to_owned())
        .collect()
}

#[test]
#[cfg(target_os = "macos")] // Includes the Mac's picker modes.
fn every_state_draws_its_pieces() {
    let expect: &[(&str, &[&str])] = &[
        (
            "picker-area",
            &["chip:Area", "chip:Window", "chip:Screen", "close"],
        ),
        ("picker-window", &["chip:Window", "close"]),
        ("picker-screen", &["record", "close"]),
        ("picker-iphone", &["chip:iPhone", "record", "close"]),
        ("recording", &["lead", "cancel", "finish"]),
        ("recording-discard", &["lead", "keep", "discard"]),
        (
            "recording-chips",
            &["lead", "chip:Area", "chip:Screen", "close"],
        ),
        (
            "recording-chips-iphone",
            &["lead", "chip:Area", "chip:Screen", "chip:iPhone", "close"],
        ),
        ("processing", &["processing"]),
        ("saved", &["done", "paste", "close"]),
        ("failed", &["done", "close"]),
    ];
    // Paste and Inspect are for a written capture.
    let without: &[(&str, &[&str])] = &[
        ("recording-discard", &["cancel", "finish"]),
        ("failed", &["paste", "inspect"]),
        ("failed-start", &["paste", "inspect"]),
    ];
    let all = stills();
    for (name, pieces) in expect {
        let pres = all
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, p)| p.clone())
            .unwrap();
        let rt = runtime(pres, false);
        let keys = keys(&rt);
        for piece in *pieces {
            assert!(
                keys.iter().any(|k| k == piece),
                "{name} has no {piece}: {keys:?}"
            );
        }
        assert!(keys.iter().any(|k| k == "shell"), "{name} has no shell");
    }
    for (name, pieces) in without {
        let pres = all
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, p)| p.clone())
            .unwrap();
        let keys = keys(&runtime(pres, false));
        for piece in *pieces {
            assert!(!keys.iter().any(|k| k == piece), "{name} has {piece}");
        }
    }
    let rt = runtime(Pres::Hidden, false);
    let elements = rt.elements();
    let shell = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("shell"))
        .unwrap();
    assert!(shell.opacity < 0.01, "hidden shows its shell");
}

#[test]
fn the_widest_states_fit_the_panel() {
    let chips = [
        In(Input::Phone(true)),
        In(Input::Stage(Stage::Recording)),
        Click(Id::Source),
    ];
    let saved = [In(Input::Written {
        bundle: "long.scrawl".into(),
    })];
    for pres in [after(&saved), after(&chips)] {
        let (shell, items) = super::surface::layout(&pres, "10:00:00");
        assert!(
            shell[0] >= 0.0 && shell[0] + shell[2] <= PANEL_W,
            "{shell:?} for {pres:?}"
        );
        if let Pres::Done(done) = &pres
            && done.paste
        {
            let paste = items.iter().find(|i| i.id == Id::Paste).unwrap();
            let close = items.iter().find(|i| i.id == Id::Close).unwrap();
            assert!(paste.rect[0] + paste.rect[2] < close.rect[0]);
            assert!(paste.rect[2] >= 44.0);
        }
    }
}

#[test]
fn the_annotation_toolbar_names_the_local_action() {
    super::surface::FIXTURE_SHORTCUT.set(true);
    let pres = after(&[In(Input::Written {
        bundle: "example.scrawl".into(),
    })]);
    let rt = runtime(pres, true);
    let elements = rt.elements();
    for label in ["Paste", "Close"] {
        assert!(
            elements
                .iter()
                .any(|e| e.role == "button" && e.label.as_deref() == Some(label)),
            "missing {label}"
        );
    }
}

/// The ready line's Paste and ✕ are one row of 28 pt boxes, and Paste's
/// target stays the whole chip around its fill.
#[test]
fn the_ready_line_keeps_its_edges() {
    use super::surface::CHIP_H;
    let still = |name: &str| {
        let pres = stills().into_iter().find(|(n, _)| *n == name).unwrap().1;
        runtime(pres, true)
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.26;
    // The fill is smaller than what takes the click.
    let rt_saved = still("saved");
    let elements_saved = rt_saved.elements();
    let [x, y, w, h] = elements_saved
        .iter()
        .find(|e| e.key.as_deref().and_then(|k| k.split('#').next()) == Some("paste"))
        .unwrap()
        .rect;
    assert!(near(h, CHIP_H) && w >= 44.0);
    assert!(
        rt_saved
            .hit_regions()
            .iter()
            .any(|r| near(r[0], x) && near(r[1], y) && near(r[2], x + w) && near(r[3], y + h)),
        "Paste's chip isn't a hit region: {:?}",
        rt_saved.hit_regions()
    );

    // Folded, the words, Paste and ✕ keep 16 pt between them.
    let rt = still("saved");
    let elements = rt.elements();
    let mut found = [[0.0; 4]; 4];
    for e in &elements {
        let slot = match (e.key.as_deref(), e.text.as_deref()) {
            (Some("shell"), _) => 0,
            (Some("thumb"), _) => 1,
            (_, Some("Annotation copied")) => 2,
            (Some("box"), _) if e.path.contains("paste") => 3,
            _ => continue,
        };
        found[slot] = e.rect;
    }
    let [shell, thumb, words, fill] = found;
    assert!(near(words[0] - (thumb[0] + thumb[2]), 8.0), "{found:?}");
    assert!(near(fill[0] - (words[0] + words[2]), 16.0), "{found:?}");
    let right = shell[0] + shell[2];
    assert!(
        near(right - (fill[0] + fill[2]), 6.0 + 28.0 + 6.0),
        "{found:?}"
    );
}

/// Every fill in the line is one shape: a 28 pt box 6 pt in from the top and
/// bottom walls, whether it is a button, a hover, the lit mode or a half of
/// the split chip. A chip-sized fill (32 pt, 4 pt in) beside them reads as a
/// second, bigger kind of button.
#[test]
fn every_fill_in_the_line_is_the_same_28_pt_box() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.26;
    let mut seen = 0;
    for (name, pres) in stills() {
        let rt = runtime(pres, true);
        let elements = rt.elements();
        let bare = |e: &rune::ElementInfo| {
            e.key
                .as_deref()
                .map(|k| k.split('#').next().unwrap_or(k).to_owned())
        };
        let Some(shell) = elements
            .iter()
            .find(|e| bare(e).as_deref() == Some("shell"))
            .map(|e| e.rect)
        else {
            continue;
        };
        for e in elements.iter().filter(|e| !e.exiting) {
            let key = bare(e).unwrap_or_default();
            if !matches!(key.as_str(), "box" | "send" | "more" | "highlight") {
                continue;
            }
            if !e.path.contains("content") && key != "highlight" {
                continue;
            }
            let [_, y, _, h] = e.rect;
            assert!(
                near(h, 28.0) && near(y - shell[1], 6.0),
                "{name}: {key} is {h} tall, {} under the wall",
                y - shell[1]
            );
            seen += 1;
        }
    }
    assert!(seen > 60, "only {seen} boxes drawn across the stills");
}

/// The recording's pen, source, stop and ✕ are one even row of boxes 6 pt
/// apart, the last 6 pt from the wall, and so are the picker's.
#[test]
fn the_tools_keep_their_spacing() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.26;
    let still = |name: &str| {
        let pres = stills().into_iter().find(|(n, _)| *n == name).unwrap().1;
        runtime(pres, true)
    };
    let bare = |e: &rune::ElementInfo| {
        e.key
            .as_deref()
            .map(|k| k.split('#').next().unwrap_or(k).to_owned())
            .unwrap_or_default()
    };

    let rt = still("recording");
    let elements = rt.elements();
    let shell = elements.iter().find(|e| bare(e) == "shell").unwrap().rect;
    let boxes: Vec<[f32; 4]> = ["pen", "source", "finish", "cancel"]
        .iter()
        .map(|chip| {
            elements
                .iter()
                .find(|e| bare(e) == "box" && e.path.contains(chip))
                .unwrap_or_else(|| panic!("no box in {chip}"))
                .rect
        })
        .collect();
    for pair in boxes.windows(2) {
        let gap = pair[1][0] - (pair[0][0] + pair[0][2]);
        assert!(near(gap, 6.0), "tools {gap} apart");
    }
    let last = boxes[3];
    assert!(near(shell[0] + shell[2] - (last[0] + last[2]), 6.0));

    // The picker's lit mode, Record and ✕ keep the same step.
    let rt = still("picker-screen");
    let elements = rt.elements();
    let shell = elements.iter().find(|e| bare(e) == "shell").unwrap().rect;
    let lit = elements
        .iter()
        .find(|e| bare(e) == "highlight")
        .unwrap()
        .rect;
    let boxed = |chip: &str| {
        elements
            .iter()
            .find(|e| bare(e) == "box" && e.path.contains(chip))
            .unwrap_or_else(|| panic!("no box in {chip}"))
            .rect
    };
    let (record, close) = (boxed("record"), boxed("close"));
    assert!(near(record[0] - (lit[0] + lit[2]), 6.0));
    assert!(near(close[0] - (record[0] + record[2]), 6.0));
    assert!(near(shell[0] + shell[2] - (close[0] + close[2]), 6.0));

}

/// The preview nests in the capsule's left corners: the 28 × 20 card clears
/// the left, top and bottom walls by the same 10 pt, so its 4 pt corners
/// turn about the centres the shell's 14 pt corners do. Its hairline, and
/// the chip that lights under it when it opens the capture, turn about them
/// too. Read from the drawn elements, in both appearances.
#[test]
fn the_preview_nests_in_the_capsules_left_corners() {
    use super::surface::{
        CHIP_RADIUS, DONE_TEXT_X, ISLAND_INSET, SHELL_RADIUS, THUMB_H, THUMB_RADIUS, THUMB_W,
    };
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    // A rounded rect's top-left and bottom-left corner centres.
    let centres = |[x, y, _, h]: [f32; 4], r: f32| [[x + r, y + r], [x + r, y + h - r]];
    for (name, dark) in [("saved", true), ("saved", false)] {
        let pres = stills().into_iter().find(|(n, _)| *n == name).unwrap().1;
        let rt = runtime(pres, dark);
        let elements = rt.elements();
        let drawn = |key: &str| {
            let e = elements
                .iter()
                .find(|e| e.key.as_deref().and_then(|k| k.split('#').next()) == Some(key))
                .unwrap_or_else(|| panic!("{name}: no {key}"));
            (e.rect, e.radius)
        };
        let (shell, shell_r) = drawn("shell");
        let (thumb, thumb_r) = drawn("thumb");
        let (edge, edge_r) = drawn("thumb-edge");
        assert!(near(shell_r, SHELL_RADIUS) && near(thumb_r, THUMB_RADIUS));
        assert!(near(thumb[2], THUMB_W) && near(thumb[3], THUMB_H) && near(thumb_r, 4.0));
        assert!(
            near(edge_r, thumb_r) && edge.iter().zip(thumb).all(|(a, b)| near(*a, b)),
            "{name}: the hairline at {edge:?}, the preview at {thumb:?}"
        );

        let left = thumb[0] - shell[0];
        let top = thumb[1] - shell[1];
        let bottom = shell[1] + shell[3] - (thumb[1] + thumb[3]);
        assert!(
            near(left, top) && near(top, bottom) && near(left, SHELL_RADIUS - THUMB_RADIUS),
            "{name}: the preview clears the walls by {left}, {top}, {bottom}"
        );
        let (outer, inner) = (centres(shell, shell_r), centres(thumb, thumb_r));
        for (outer, inner) in outer.iter().zip(inner) {
            assert!(
                near(outer[0], inner[0]) && near(outer[1], inner[1]),
                "{name}: the shell turns about {outer:?}, the preview about {inner:?}"
            );
        }
        // Folded, the preview opens the capture: its chip is concentric too,
        // and still starts at the row's inset, so its target is whole.
        if name == "saved" {
            let (chip, chip_r) = drawn("done");
            assert!(near(chip_r, CHIP_RADIUS) && near(chip[0] - shell[0], ISLAND_INSET));
            for (outer, inner) in outer.iter().zip(centres(chip, chip_r)) {
                assert!(
                    near(outer[0], inner[0]) && near(outer[1], inner[1]),
                    "{name}: the shell turns about {outer:?}, the chip about {inner:?}"
                );
            }
            assert!(
                rt.hit_regions()
                    .iter()
                    .any(|r| near(r[0], chip[0]) && near(r[2], chip[0] + chip[2])),
                "{name}: the preview's chip isn't a hit region"
            );
        }
    }

    // Without a frame there is no card: the check and its label stay put.
    let pres = stills().into_iter().find(|(n, _)| *n == "audio-only");
    let rt = runtime(pres.unwrap().1, true);
    let elements = rt.elements();
    assert!(!elements.iter().any(|e| e.key.as_deref() == Some("thumb")));
    let shell = elements.iter().find(|e| e.key.as_deref() == Some("shell"));
    // The lead reads its label too; the words themselves are drawn last.
    let words = elements
        .iter()
        .rfind(|e| e.text.as_deref() == Some("Annotation copied"));
    let (shell, words) = (shell.unwrap().rect, words.unwrap().rect);
    assert!(near(words[0] - shell[0], ISLAND_INSET + DONE_TEXT_X));
}

/// Keycaps, as Settings draws a shortcut, are only for the permission
/// helper's Annotate button.
#[test]
fn the_capsule_draws_keycaps_only_on_its_shortcut_ask() {
    for (name, pres) in stills() {
        let rt = runtime(pres, false);
        for e in rt.elements() {
            let keycap = e
                .key
                .as_deref()
                .is_some_and(|k| k == "keys" || k.starts_with("keycap"));
            assert!(
                !keycap
                    || e.path.contains("ask-keys"),
                "{name}: {} is a keycap",
                e.path
            );
        }
    }
}

/// `HEX_CAPSULE_RENDERS=<folder>` draws a recording that shows its
/// microphone's level, quiet and speaking, light and dark. No golden checks
/// it; the plain recording's golden covers the capsule without one.
#[test]
#[ignore = "writes stills only when asked"]
fn renders_the_recording_level() {
    let Some(folder) = std::env::var_os("HEX_CAPSULE_RENDERS") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    let Ok(gpu) = rune::render::Gpu::try_new(rune::render::Gpu::instance(), None) else {
        eprintln!("skipping the level stills: no GPU adapter");
        return;
    };
    let (_, pres) = stills()
        .into_iter()
        .find(|(name, _)| *name == "recording")
        .unwrap();
    for (name, level) in [("quiet", 0.0), ("speaking", 0.8)] {
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let state = CapsuleState::still(pres.clone(), "0:07", None).hearing(level);
            let mut rt = crate::rune_ui::offscreen::runtime(
                state,
                view,
                (PANEL_W, PANEL_H),
                env(dark),
                text(),
            );
            rt.settle_all();
            rt.frame(0.0);
            let (w, h, pixels) = draw(&gpu, &mut rt, TOP + 40.0 + 36.0);
            let path = folder.join(format!("capsule-level-{name}-{theme}.png"));
            rune::render::write_png(&path, w, h, &pixels).unwrap();
        }
    }
}

/// Labs › Unified capture: an Annotate recording's pen as the pill that
/// names its mode ([`super::badge`]), resting and drawing, against
/// `tests/golden/capture-capsule-recording-annotate*.png`.
/// `HEX_UPDATE_GOLDENS=1` rewrites them. Without a GPU adapter it skips.
#[test]
#[cfg(target_os = "macos")]
fn the_annotate_pill_goldens() {
    super::surface::FIXTURE_SHORTCUT.set(true);
    let Ok(gpu) = rune::render::Gpu::try_new(rune::render::Gpu::instance(), None) else {
        eprintln!("skipping the Annotate pill's goldens: no GPU adapter");
        return;
    };
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut misses = Vec::new();
    for (name, from) in [
        ("recording-annotate", "recording"),
        ("recording-annotate-drawing", "recording-drawing"),
    ] {
        let (_, pres) = stills().into_iter().find(|(n, _)| *n == from).unwrap();
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let mut state = CapsuleState::still(pres.clone(), "0:07", None);
            let shown = state.surface.pres.clone();
            state.surface.badge = true;
            state.surface = std::mem::take(&mut state.surface).settled(shown);
            let mut rt = crate::rune_ui::offscreen::runtime(
                state,
                view,
                (PANEL_W, PANEL_H),
                env(dark),
                text(),
            );
            rt.settle_all();
            rt.frame(0.0);
            assert!(
                rt.elements()
                    .iter()
                    .any(|e| e.text.as_deref() == Some("Annotate")),
                "{name}: the pill names its mode"
            );
            let (w, h, pixels) = draw(&gpu, &mut rt, TOP + 40.0 + 36.0);
            let file = format!("capture-capsule-{name}-{theme}");
            let path = folder.join(format!("{file}.png"));
            if let Err(miss) =
                crate::rune_ui::offscreen::compare_golden(&file, &path, w, h, &pixels)
            {
                misses.push(miss);
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}
/// Pixels of the panel's top `height` points, at 2×.
fn render(gpu: &rune::render::Gpu, pres: Pres, dark: bool) -> (u32, u32, Vec<u8>) {
    let (shell, _) = super::surface::layout_at(&pres, "0:00", false, false);
    let height = (shell[1] + shell[3] + 36.0).max(TOP + 40.0 + 36.0);
    draw(gpu, &mut runtime(pres, dark), height)
}

/// Pixels of `rt`'s panel's top `height` points, at 2×.
fn draw(
    gpu: &rune::render::Gpu,
    rt: &mut Runtime<CapsuleState>,
    height: f32,
) -> (u32, u32, Vec<u8>) {
    let (w, h) = ((PANEL_W * 2.0) as u32, (PANEL_H * 2.0) as u32);
    let mut renderer = crate::rune_ui::offscreen::renderer(&gpu.device);
    let target = crate::rune_ui::offscreen::target(&gpu.device, w, h);
    renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
    renderer.prepare(
        &gpu.device,
        &gpu.queue,
        &mut rt.text.atlas,
        &rt.instances,
        (w, h),
    );
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.draw(&mut encoder, &target.view, rt.clear_color());
    target.copy(&mut encoder);
    gpu.queue.submit([encoder.finish()]);
    let full = target.read(&gpu.device);
    let crop = ((height * 2.0).ceil() as u32).min(h);
    (w, crop, full[..(4 * w * crop) as usize].to_vec())
}

/// The goldens' states: one of each kind of capsule.
#[cfg(target_os = "macos")]
const GOLDENS: &[&str] = &[
    "picker-area",
    "picker-window",
    "recording",
    "recording-discard",
    "recording-chips",
    "recording-chips-iphone",
    "recording-drawing",
    "picker-iphone",
    "processing",
    "saved",
    "copy-failed",
    "permission",
    "permission-restart",
    "permission-ready",
];

// The two ready surfaces also run on the Linux golden runner. Vulkan's
// glyph coverage differs from Metal's; do not replace the Mac references.
#[cfg(target_os = "linux")]
const GOLDENS: &[&str] = &["saved"];

/// States against `tests/golden/capture-capsule-*.png`;
/// `HEX_UPDATE_GOLDENS=1` rewrites them. Without a GPU adapter they skip.
#[test]
fn capture_capsule_goldens() {
    super::surface::FIXTURE_SHORTCUT.set(true);
    let Ok(gpu) = rune::render::Gpu::try_new(rune::render::Gpu::instance(), None) else {
        eprintln!("skipping capture capsule goldens: no GPU adapter");
        return;
    };
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    #[cfg(target_os = "linux")]
    let folder = folder.join("linux");
    let mut misses = Vec::new();
    for (name, pres) in stills().into_iter().filter(|(n, _)| GOLDENS.contains(n)) {
        for dark in [false, true] {
            let theme = if dark { "dark" } else { "light" };
            let file = format!("capture-capsule-{name}-{theme}");
            let path = folder.join(format!("{file}.png"));
            let (w, h, pixels) = render(&gpu, pres.clone(), dark);
            if let Err(miss) =
                crate::rune_ui::offscreen::compare_golden(&file, &path, w, h, &pixels)
            {
                misses.push(miss);
            }
        }
    }
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

/// `HEX_CAPSULE_SNAPS=<folder>` writes every state, light and dark;
/// `HEX_CAPSULE_LANGUAGE=de` (any interface language code) in that language.
#[test]
fn capture_capsule_snapshots() {
    super::surface::FIXTURE_SHORTCUT.set(true);
    let Some(folder) = std::env::var_os("HEX_CAPSULE_SNAPS") else {
        return;
    };
    if let Ok(language) = std::env::var("HEX_CAPSULE_LANGUAGE") {
        crate::desktop::i18n::apply(Some(&language));
    }
    let Ok(gpu) = rune::render::Gpu::try_new(rune::render::Gpu::instance(), None) else {
        eprintln!("skipping capture capsule snapshots: no GPU adapter");
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    std::fs::create_dir_all(&folder).unwrap();
    for (name, pres) in stills() {
        for dark in [false, true] {
            let (w, h, pixels) = render(&gpu, pres.clone(), dark);
            let theme = if dark { "dark" } else { "light" };
            let path = folder.join(format!("{name}-{theme}.png"));
            rune::render::write_png(&path, w, h, &pixels).unwrap();
        }
    }
}

#[cfg(target_os = "macos")]
include!("tests/motion.rs");
