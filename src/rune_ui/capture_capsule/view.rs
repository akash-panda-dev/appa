//! The capsule's view: the shell, its item, and their glyphs.
use super::*;

/// The sound for a cue, from the chosen sound set.
pub(super) fn tone(cue: Cue) -> crate::feedback::Tone {
    use crate::feedback::Tone;
    match cue {
        Cue::Start => Tone::CaptureStart,
        Cue::Stop => Tone::CaptureStop,
        Cue::Discarded => Tone::Cancel,
        Cue::Failed => Tone::Error,
    }
}

pub(super) fn view(s: &CapsuleState, cx: &mut Cx<CapsuleState>) -> El {
    s.reduced.set(cx.is_reduced_motion());
    let p = glass::paint(cx.system_dark(), cx.env().scale);
    let capsule = capsule(p, s, cx);
    if s.backdrop {
        return el()
            .size(PANEL_W, PANEL_H)
            .fill(p.k.c.layer_03)
            .child(capsule);
    }
    capsule
}

/// How content comes and goes, all of it together over the walls' move:
/// a blur, a scale toward the capsule's middle, so the pieces shrink and
/// grow as one, and a fade. Reduce Motion keeps the fade alone.
pub(super) fn presence(surface: &Surface, rect: [f32; 4], reduced: bool) -> Transition {
    let t = tuning::get();
    let springs = SpringPair::new(t.content_in, t.content_out);
    if reduced {
        return Transition::opacity().springs(springs);
    }
    let [sx, sy, sw, sh] = surface.shell;
    let [x, y, w, h] = rect;
    let middle = rune::Vec2::new(
        (sx + sw * 0.5 - x) / w.max(1.0),
        (sy + sh * 0.5 - y) / h.max(1.0),
    );
    Transition::scale_anchor(t.content_scale, middle)
        .combined(Transition::blur(t.content_blur))
        .springs(springs)
}

/// The capsule in its `PANEL_W` × `PANEL_H` panel. Its live chips and
/// buttons are its `.hit()` boxes: a click anywhere else on it reaches the
/// app beneath, and hover still comes from the pointer.
pub(super) fn capsule(p: Paint, s: &CapsuleState, cx: &mut Cx<CapsuleState>) -> El {
    let surface = &s.surface;
    let live = &s.live;
    let reduced = cx.is_reduced_motion() || surface.reduced;
    if surface.reduced {
        cx.reduced_motion(true);
    }
    let root = el()
        .key("panel")
        .size(PANEL_W, PANEL_H)
        .child(shell(p, surface, &live.meter));
    // Everything inside is masked by the capsule as it moves: a box on the
    // shell's rect and spring clips to its rounded shape, and the box
    // inside it moves back by the same amount on the same spring, so the
    // content stays where it's laid out while the walls pass over it.
    let [x, y, w, h] = surface.shell;
    let mut inner = el()
        .key("inner")
        .absolute(-x, -y)
        .size(PANEL_W, PANEL_H)
        .motion(surface.shell_motion);
    if let Some(highlight) = &surface.highlight {
        // The lit segment is a button box like every other fill in the line:
        // 2 pt inside its chip, so 6 pt in from the walls on 8 pt corners.
        let [hx, hy, hw, hh] = highlight.rect;
        let inset = surface::BUTTON_INSET;
        inner = inner.child(
            el().key(highlight.key.clone())
                .absolute(hx + inset, hy + inset)
                .size(hw - 2.0 * inset, hh - 2.0 * inset)
                .motion(highlight.motion)
                .trace_name("highlight")
                .radius(ICON_BUTTON_RADIUS)
                .fill(p.k.c.layer_02)
                .box_shadow(rune::Shadow {
                    spread: p.hair,
                    color: p.k.c.border_base,
                    ..Default::default()
                })
                .transition(presence(surface, highlight.rect, reduced)),
        );
    }
    // Content entering over content that leaves crossfades additively,
    // without a midpoint dip. The highlight is a shared background, so it
    // stays outside; nothing inside overlaps at rest.
    let mut content = el()
        .key("content")
        .absolute(0.0, 0.0)
        .size(PANEL_W, PANEL_H)
        .dissolve();
    for shown in &surface.items {
        let transition = presence(surface, shown.rect, reduced);
        content = content.child(item(p, s, shown).transition(transition));
    }
    let clip = el()
        .key("clip")
        .absolute(x, y)
        .size(w, h)
        .motion(surface.shell_motion)
        .clip_rounded(corner(h))
        .on_hover_change(|s: &mut CapsuleState, on, tx| s.hover(on, tx));
    root.child(clip.child(inner.child(content)))
}

pub(super) fn placed(e: El, shown: &Shown) -> El {
    let [x, y, w, h] = shown.rect;
    e.key(shown.key.clone())
        .absolute(x, y)
        .size(w, h)
        .motion(shown.motion)
}

/// The capsule's edge in dark: a hairline lit from above, which the list
/// panel wears too.
pub(super) fn rim(k: &rune_kit::Kit, w: f32, h: f32, radius: f32) -> El {
    el().key("rim")
        .absolute(0.0, 0.0)
        .size(w, h)
        .radius(radius)
        .border_gradient(0.5, k.light(0.12), k.light(0.03))
}

pub(super) fn shell(p: Paint, surface: &Surface, meter: &Meter) -> El {
    let k = p.k;
    let [x, y, w, h] = surface.shell;
    let mut body = el()
        .key("shell")
        .trace_name("shell")
        .absolute(x, y)
        .size(w, h)
        .radius(corner(h));
    let glass = glass::on();
    if glass {
        body = glass::shell(body, glass::lift_for(h));
    } else {
        body = body.fill(k.c.bg_base);
        for shadow in &k.elevation.overlay {
            body = body.box_shadow(*shadow);
        }
    }
    // The glow inside the edge while the shape morphs, stronger at the top.
    body = body.child(
        el().key("glow")
            .absolute(0.0, 0.0)
            .size(w, h)
            .radius(corner(h))
            .box_shadow(rune::Shadow {
                y: 1.5,
                blur: 8.0,
                color: k.alpha(k.c.text_base, if k.dark { 0.10 } else { 0.06 }),
                inset: true,
                ..Default::default()
            })
            .live_opacity(&meter.glow)
            .motion(surface.shell_motion),
    );
    if k.dark && !glass {
        // Dark, a hairline lit from above, as Scrawl's capsule has. Glass
        // carries its own.
        body = body.child(rim(k, w, h, corner(h)).motion(surface.shell_motion));
    }
    body.opacity(if surface.shell_on { 1.0 } else { 0.0 })
        .motion(surface.shell_motion)
        .opacity_motion(surface.shell_fade)
        .role("group")
        .label(tr("Annotate"))
}

pub(super) fn label(content: &str, style: rune::TextStyle, color: Color) -> El {
    text(content).font(style).color(color)
}

pub(super) fn press(id: Id) -> impl Fn(&mut CapsuleState, &mut Tx) + 'static {
    move |s: &mut CapsuleState, tx: &mut Tx| s.click(id, tx)
}

pub(super) fn item(p: Paint, s: &CapsuleState, shown: &Shown) -> El {
    let surface = &s.surface;
    let live = &s.live;
    let c = &p.k.c;
    let id = shown.id;
    let base = placed(row().center(), shown).trace_name(id.trace_key());
    match id {
        Id::Mode(mode) => {
            let fg = if shown.active { p.text() } else { p.muted() };
            // The icon side is trimmed: its ink sits inside its square, so
            // 8 pt before it reads as the 10 pt after the word.
            let mut chip = plain_box(boxed(shown))
                .pl(surface::SEG_PL)
                .pr(surface::SEG_PR)
                .gap(SEG_ICON_GAP)
                .child(mark(id, SEG_ICON, fg))
                .child(label(mode.label(), medium(), fg))
                .press(c.pressed);
            if !shown.active {
                chip = chip.hover(c.hover);
            }
            base.child(chip)
                .role("button")
                .label(mode.label())
                .hit()
                .on_press(press(id))
        }
        // Labs › Unified capture: the pen names the mode it draws in.
        Id::Pen if surface.badge => badge::chip(p, base, shown),
        // The recording's toolbar: the pen, lit with the accent while
        // drawing. Later tools join it, before the divider.
        Id::Pen => {
            let lit = shown.active;
            let ink = if lit { c.bg_base } else { p.muted() };
            let button = icon_button(p, mark(id, 16.0, ink));
            let button = if lit { button.fill(p.accent()) } else { button };
            base.child(
                button
                    .role("button")
                    .label(tr("Draw"))
                    .checked(lit)
                    .help(tr("Draw"))
                    .hit()
                    .on_press(press(id)),
            )
        }
        // Beside the pen: Area, Window, Screen and iPhone on demand, so
        // recording starts at once and another target is one click away.
        Id::Source => base.child(
            icon_button(p, mark(id, 16.0, p.muted()))
                .role("button")
                .label(tr("Source"))
                .help(tr("Source"))
                .hit()
                .on_press(press(id)),
        ),
        // Stop: a filled square, Finish's icon.
        Id::Finish => {
            let side = 10.0;
            let square = Shape::new()
                .view_box(side, side)
                .fill_path(&rounded(0.0, 0.0, side, side, 2.0), p.text());
            base.child(
                icon_button(p, canvas(square).size(side, side))
                    .role("button")
                    .label(tr("Stop"))
                    .help(tr("Stop"))
                    .hit()
                    .on_press(press(id)),
            )
        }
        // Cancel: ✕, which asks before discarding.
        Id::Cancel => base.child(
            icon_button(p, close_glyph(p))
                .role("button")
                .label(tr("Discard"))
                .help(tr("Discard"))
                .hit()
                .on_press(press(id)),
        ),
        Id::Record => {
            let name = tr("Record");
            base.child(
                plain_box(boxed(shown))
                    .fill(c.bg_contrast)
                    .hover(c.contrast_hover)
                    .press(c.contrast_pressed)
                    .child(label(name, medium(), c.text_contrast)),
            )
            .role("button")
            .label(name)
            .hit()
            .on_press(press(id))
        }
        Id::Keep => {
            let name = surface::keep_label();
            base.child(button_box(p, boxed(shown)).child(label(name, medium(), p.muted())))
                .role("button")
                .label(name)
                .hit()
                .on_press(press(id))
        }
        // Destructive, so the danger ink on the neutral chip, never the
        // accent.
        Id::Discard => base
            .child(button_box(p, boxed(shown)).fill(c.layer_02).child(label(
                surface::discard_label(),
                medium(),
                p.danger(),
            )))
            .role("button")
            .label(surface::discard_label())
            .hit()
            .on_press(press(id)),
        Id::Close => base.child(
            button_box(p, BUTTON_H)
                .child(close_glyph(p))
                .role("button")
                .label(tr("Close"))
                .hit()
                .on_press(press(id)),
        ),
        Id::Lead => {
            let lead = placed(el(), shown)
                .trace_name("lead")
                .child(dot(p, &live.meter))
                .child(timer(p, surface, live));
            if surface.metered {
                lead.child(level(p, surface, &live.meter))
            } else {
                lead
            }
        }
        Id::Processing => placed(el(), shown)
            .trace_name("processing")
            .child(spinner(p, &live.meter))
            .child(processing_label(p, &live.meter)),
        Id::Done => {
            let lead = match &surface.pres {
                Pres::Done(done) => done.lead,
                _ => Lead::Check,
            };
            let mut done = placed(el(), shown).trace_name("done").child(glyph(
                p,
                lead,
                live.thumb.as_ref().map(rune::Image::pixels),
            ));
            if !shown.ident.is_empty() {
                done = done.child(
                    row()
                        .center_y()
                        .absolute(done_text_x(lead), 0.0)
                        .h(CHIP_H)
                        .child(label(&shown.ident, done_style(), p.muted())),
                );
            }
            if matches!(&surface.pres, Pres::Done(d) if d.inspect_preview() && d.lead == Lead::Thumbnail)
            {
                return done
                    .radius(surface::CHIP_RADIUS)
                    .hover(c.hover)
                    .press(c.pressed)
                    .role("button")
                    .label(format!("{} · {}", shown.ident, tr("Inspect")))
                    .help(tr("Open the annotation"))
                    .hit()
                    .on_press(press(Id::Inspect));
            }
            done.role("text").label(shown.ident.clone())
        }
        Id::Why => placed(row().center_y(), shown)
            .trace_name("why")
            .child(quiet(p, shown.text(), done_style())),
        // A permission helper's Annotate action: a filled button, as Allow
        // is, its keycaps inside it.
        Id::Ask
            if matches!(
                &surface.pres,
                Pres::Done(Done { ask: Some(ask), ask_keys: true, .. }) if *ask == shown.ident
            ) =>
        {
            let bw = shown.rect[2] - 2.0 * surface::BUTTON_INSET;
            let keys = chord(&surface::shortcut_keycaps());
            base.child(
                button_box(p, bw)
                    .gap(HINT_GAP)
                    .fill(c.layer_02)
                    .child(label(&shown.ident, medium(), p.text()))
                    .child(quiet(p, &keys, medium()).key("ask-keys")),
            )
            .role("button")
            .label(shown.ident.clone())
            .hit()
            .on_press(press(id))
        }
        Id::Ask if shown.active => base
            .child(
                button_box(p, shown.rect[2] - 2.0 * surface::BUTTON_INSET)
                    .fill(c.layer_02)
                    .child(label(&shown.ident, medium(), p.text())),
            )
            .role("button")
            .label(shown.ident.clone())
            .hit()
            .on_press(press(id)),
        Id::Ask => keyed(p, base, boxed(shown), &[], &shown.ident, medium()).on_press(press(id)),
        // The line's one worded action: a filled button the height of the
        // icon buttons beside it, so the three are one row of boxes 6 pt
        // apart and 6 pt in from the walls. The chip around it is its target.
        Id::Paste => base
            .child(
                button_box(p, shown.rect[2] - 2.0 * surface::BUTTON_INSET)
                    .fill(c.layer_02)
                    .child(label(&shown.ident, medium(), p.text())),
            )
            .role("button")
            .label(shown.ident.clone())
            .help(tr("Paste into the current field"))
            .hit()
            .on_press(press(id)),
        Id::Inspect => base.child(
            button_box(p, BUTTON_H)
                .child(mark(id, 16.0, p.muted()))
                .role("button")
                .label(tr("Inspect"))
                .help(tr("Open the annotation"))
                .hit()
                .on_press(press(id)),
        ),
    }
}

/// A chip's label, then its shortcut, if any, as one quiet word, in a
/// button box `w` wide that lights under the pointer.
pub(super) fn keyed(
    p: Paint,
    base: El,
    w: f32,
    keys: &[&str],
    name: &str,
    style: rune::TextStyle,
) -> El {
    let mut chip = button_box(p, w)
        .gap(HINT_GAP)
        .child(label(name, style, p.muted()));
    if !keys.is_empty() {
        chip = chip.child(quiet(p, &chord(keys), style));
    }
    base.child(chip).role("button").label(name.to_owned()).hit()
}

/// Small faint text (a shortcut, a note) beside words in `beside`, on
/// their baseline: centring a smaller line in the same row would lift it.
pub(super) fn quiet(p: Paint, content: &str, beside: rune::TextStyle) -> El {
    label(content, small(), p.faint()).offset(0.0, (beside.size - small().size) * BASELINE_DROP)
}

/// A centred line's baseline sits this many ems below its middle: half
/// the theme face's ascender less its descender (Inter: 0.969, 0.242).
pub(super) const BASELINE_DROP: f32 = 0.364;

/// The finished capsule's check, or its warning: its ink spans 12…20,
/// where the recording dot's does.
pub(super) fn glyph(p: Paint, lead: Lead, thumb: Option<&rune::Pixels>) -> El {
    let glyph = match (lead, thumb) {
        (Lead::Thumbnail, Some(pixels)) => return thumbnail(p, pixels),
        (Lead::Check | Lead::Thumbnail, _) => {
            rune::icon(p.k.glyph.check_small, CHECK).color(p.success())
        }
        (Lead::Warning, _) => {
            rune::icon(&rune_theme_opencode::icons::WARNING_BOLD, CHECK).color(p.k.c.warning.icon)
        }
    };
    glyph.absolute(8.0, (CHIP_H - CHECK) * 0.5)
}

/// The kit's ✕, at the size Appa's icon buttons draw it.
pub(super) fn close_glyph(p: Paint) -> El {
    rune::icon(p.k.glyph.close, 16.0).color(p.muted())
}

/// The capsule's own line marks (the modes, the pen, Paste, Inspect, the
/// warning, the badges) all draw at this stroke in points, the line of the
/// kit's ✕ beside them, whatever their size.
pub(super) const MARK_STROKE: f32 = 0.8;

/// [`MARK_STROKE`] on the 24 × 24 grid of a mark drawn `size` points.
pub(super) fn mark_stroke(size: f32) -> f32 {
    MARK_STROKE * 24.0 / size
}

/// One of the capsule's own line marks, `size` points square.
pub(super) fn mark(id: Id, size: f32, color: Color) -> El {
    canvas(icon(id, mark_stroke(size), color)).size(size, size)
}

pub(super) const CHECK: f32 = 16.0;
/// The finished line's buttons (Paste, Inspect, ✕) are 28 pt tall,
/// 6 pt in from the walls, their corners concentric with the shell's.
pub(super) const BUTTON_H: f32 = CHIP_H - 2.0 * surface::BUTTON_INSET;
pub(super) const ICON_BUTTON_RADIUS: f32 = surface::CHIP_RADIUS - 2.0;

/// One of those buttons, `w` wide, its content centred.
pub(super) fn button_box(p: Paint, w: f32) -> El {
    plain_box(w).hover(p.k.c.hover).press(p.k.c.pressed)
}

/// A button's box with no fill of its own: every fill, hover and lit
/// segment in the line is this one shape, 28 pt tall on 8 pt corners.
pub(super) fn plain_box(w: f32) -> El {
    row()
        .key("box")
        .center()
        .size(w, BUTTON_H)
        .radius(ICON_BUTTON_RADIUS)
}

/// The width of the box inside `shown`'s chip.
pub(super) fn boxed(shown: &Shown) -> f32 {
    shown.rect[2] - 2.0 * surface::BUTTON_INSET
}

/// The capture's first frame, cropped to fill a small rounded card, with a
/// hairline over its edge so a white page still reads on the capsule.
pub(super) fn thumbnail(p: Paint, pixels: &rune::Pixels) -> El {
    el().key("thumb")
        .absolute(THUMB_X, (CHIP_H - THUMB_H) * 0.5)
        .size(THUMB_W, THUMB_H)
        .radius(THUMB_RADIUS)
        .fill(p.k.c.layer_02)
        .pixels_fit(pixels, rune::SurfaceFit::Fill)
        .child(
            el().key("thumb-edge")
                .absolute(0.0, 0.0)
                .size(THUMB_W, THUMB_H)
                .radius(THUMB_RADIUS)
                .border(p.hair, p.k.alpha(p.k.c.text_base, 0.14)),
        )
}

/// The timer in tabular digits, bound to its `LiveText` in a box as wide
/// as the clock.
pub(super) fn timer(p: Paint, surface: &Surface, live: &Animated) -> El {
    row().center_y().absolute(LEAD_TEXT_X, 0.0).h(CHIP_H).child(
        label(&surface.clock, p.clock(), p.text())
            .live_text(&live.clock)
            .w(clock_width(&surface.clock)),
    )
}

/// The microphone's level after the timer: three bars as tall as the
/// recording hears it, dim while it hears nothing.
pub(super) fn level(p: Paint, surface: &Surface, meter: &Meter) -> El {
    let mut bars = el()
        .absolute(LEAD_TEXT_X + clock_width(&surface.clock) + LEVEL_GAP, 0.0)
        .size(LEVEL_W, CHIP_H)
        .live_opacity(&meter.level_ink)
        .a11y_hidden();
    for live in &meter.level_bars {
        let [x, y, w, h] = live.get();
        bars = bars.child(
            el().absolute(x, y)
                .size(w, h)
                .radius(1.0)
                .fill(p.text())
                .live_rect(live),
        );
    }
    bars
}

/// "Processing…", each glyph at its place in the shaped label and lit by
/// the shimmer.
pub(super) fn processing_label(p: Paint, meter: &Meter) -> El {
    let mut glyphs = el()
        .absolute(PROCESSING_TEXT_X, 0.0)
        .h(CHIP_H)
        .w(measure(processing(), medium()))
        .role("text")
        .label(processing());
    for ((c, x, w), live) in processing_glyphs().into_iter().zip(&meter.shimmer) {
        glyphs = glyphs.child(
            row()
                .center_y()
                .absolute(x, 0.0)
                .h(CHIP_H)
                .w(w)
                .child(label(c.encode_utf8(&mut [0; 4]), medium(), p.text()))
                .live_opacity(live),
        );
    }
    glyphs
}

/// The recording dot: a breathing core with a glow, and a ripple ring
/// every 1.6 s.
pub(super) fn dot(p: Paint, meter: &Meter) -> El {
    let red = p.danger();
    let ring = 20.0;
    let core = 8.0;
    el().absolute(0.0, 0.0)
        .size(CHIP_H, CHIP_H)
        .child(
            el().absolute((CHIP_H - ring) * 0.5, (CHIP_H - ring) * 0.5)
                .size(ring, ring)
                .radius(ring * 0.5)
                .fill(p.k.alpha(red, 0.5))
                .live_scale(&meter.ring_scale)
                .live_opacity(&meter.ring_alpha),
        )
        .child(
            el().absolute((CHIP_H - core) * 0.5, (CHIP_H - core) * 0.5)
                .size(core, core)
                .radius(core * 0.5)
                .fill(red)
                .shadow(0.0, 7.0, red.alpha(0.55))
                .live_opacity(&meter.core),
        )
}

/// Eight dots around a 6.2 pt circle with a bright head going round.
pub(super) fn spinner(p: Paint, meter: &Meter) -> El {
    let mut dots = el().absolute(0.0, 0.0).size(CHIP_H, CHIP_H);
    let d = 2.7;
    for (k, live) in meter.spin.iter().enumerate() {
        let angle = k as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_2;
        let (x, y) = (
            CHIP_H * 0.5 + 6.2 * angle.cos(),
            CHIP_H * 0.5 + 6.2 * angle.sin(),
        );
        dots = dots.child(
            el().absolute(x - d * 0.5, y - d * 0.5)
                .size(d, d)
                .radius(d * 0.5)
                .fill(p.text())
                .live_opacity(live),
        );
    }
    dots
}
