//! Custom-drawn controls in the style of the FLOW 8 mobile app:
//! a long-throw fader with tick scale and level meter, a rotary knob,
//! the "bow-tie" pan/balance wedge and an interactive band EQ graph.
//!
//! All controls share the same interaction model:
//! * click / drag to set the value (grabbing a fader cap keeps its offset),
//!   with the mouse or a finger; several fingers can move several controls,
//! * mouse wheel for fine steps,
//! * double-click to reset to the default value.

use super::style;
use crate::service::ble_protocol::LEVEL_0_DB;
use iced::{
    alignment,
    mouse::{self, ScrollDelta},
    touch::{self, Finger},
    widget::canvas::{self, path::Arc, Action, Event, Frame, Geometry, LineCap, Path, Stroke},
    Color, Element, Length, Pixels, Point, Radians, Rectangle, Renderer, Size, Theme,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const DOUBLE_CLICK: Duration = Duration::from_millis(350);

/// What the compressor (or limiter) of a channel does and whether it is too loud.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Dynamics {
    /// How hard the signal is turned down: 0 … 3.
    pub reduction: u8,
    /// The signal reached 0 dB a moment ago.
    pub clip: bool,
}

/// A meter reading normalised to 0.0 ..= 1.0 (1.0 = clip).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeterReading {
    pub level: f32,
    pub peak: f32,
}

/// What holds a control.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Held {
    Mouse,
    Finger(Finger),
}

/// What the mouse or a finger does to a control; points count from its corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    Press(Held, Point),
    Move(Point),
    Release,
}

impl Pointer {
    /// Only the mouse or the finger that holds the control moves and releases it.
    pub fn read(held: Option<Held>, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Self> {
        let local = |p: Point| Point::new(p.x - bounds.x, p.y - bounds.y);
        match *event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                Some(Self::Press(Held::Mouse, cursor.position_in(bounds)?))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if held == Some(Held::Mouse) => {
                Some(Self::Move(local(cursor.position()?)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if held == Some(Held::Mouse) => Some(Self::Release),
            Event::Touch(touch::Event::FingerPressed { id, position }) if held.is_none() => {
                // The cursor is only where the last finger is, but it is not
                // available at all under something that covers the control.
                cursor.position()?;
                bounds.contains(position).then(|| Self::Press(Held::Finger(id), local(position)))
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) if held == Some(Held::Finger(id)) => {
                Some(Self::Move(local(position)))
            }
            Event::Touch(touch::Event::FingerLifted { id, .. } | touch::Event::FingerLost { id, .. })
                if held == Some(Held::Finger(id)) =>
            {
                Some(Self::Release)
            }
            _ => None,
        }
    }
}

/// Travel after which a press is a drag and not half of a double click.
const DRAGGED: f32 = 6.0;

#[derive(Default)]
pub struct DragState {
    held: Option<Held>,
    pressed: Point,
    grab_offset: f32,
    start_pos: f32,
    start_value: f32,
    band: usize,
    last_click: Option<Instant>,
    cap: CapGlide,
    /// Last pointer angle around a knob.
    angle: f32,
}

/// Smooths a fader cap between the positions reported by the mixer (one every
/// ~60 ms). Short enough not to be felt as lag.
const CAP_GLIDE_SECS: f32 = 0.022;

#[derive(Default)]
struct CapGlide {
    shown: Option<f32>,
    last_frame: Option<Instant>,
}

impl CapGlide {
    /// Advances to the frame at `now`. Returns true while still moving.
    fn step(&mut self, target: f32, now: Instant) -> bool {
        let from = self.shown.unwrap_or(target);
        // The first frame after a rest has no previous frame to measure from.
        let dt = self
            .last_frame
            .map_or(1.0 / 60.0, |t| now.saturating_duration_since(t).as_secs_f32());
        let next = from + (target - from) * (1.0 - (-dt / CAP_GLIDE_SECS).exp());
        let moving = (target - next).abs() > 0.05;
        self.shown = Some(if moving { next } else { target });
        self.last_frame = moving.then_some(now);
        moving
    }

    fn snap(&mut self, target: f32) {
        self.shown = Some(target);
        self.last_frame = None;
    }
}

impl DragState {
    fn pointer(&mut self, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Pointer> {
        let pointer = Pointer::read(self.held, event, bounds, cursor)?;
        match pointer {
            Pointer::Press(held, p) => {
                self.held = Some(held);
                self.pressed = p;
            }
            // Two quick drags must not reset the value.
            Pointer::Move(p) if p.distance(self.pressed) > DRAGGED => self.last_click = None,
            Pointer::Move(_) => {}
            Pointer::Release => self.held = None,
        }
        Some(pointer)
    }

    /// Registers a click and returns true when it completes a double-click.
    fn click(&mut self) -> bool {
        let now = Instant::now();
        let double = self
            .last_click
            .map(|t| now.duration_since(t) < DOUBLE_CLICK)
            .unwrap_or(false);
        self.last_click = if double { None } else { Some(now) };
        double
    }
}

/// Pointer travel counts this much with "finer sliders" on.
const FINE: f32 = 0.25;
static FINER: AtomicBool = AtomicBool::new(false);
static CIRCULAR: AtomicBool = AtomicBool::new(false);

/// How dragging works on every fader and knob, from the preferences.
pub fn set_gestures(finer: bool, circular: bool) {
    FINER.store(finer, Ordering::Relaxed);
    CIRCULAR.store(circular, Ordering::Relaxed);
}

pub fn fineness() -> f32 {
    if FINER.load(Ordering::Relaxed) {
        FINE
    } else {
        1.0
    }
}

/// Part of a knob's sweep between two pointer angles, the short way round.
fn sweep_between(from: f32, to: f32) -> f32 {
    let half = std::f32::consts::PI;
    let turn = (to - from + half).rem_euclid(2.0 * half) - half;
    turn / KNOB_SWEEP.to_radians()
}

pub fn wheel_steps(delta: &ScrollDelta) -> f32 {
    match delta {
        ScrollDelta::Lines { y, .. } => y.signum(),
        ScrollDelta::Pixels { y, .. } => {
            if y.abs() < 1.0 {
                0.0
            } else {
                y.signum()
            }
        }
    }
}

fn clamp_u8(v: f32, min: u8, max: u8) -> u8 {
    v.round().clamp(min as f32, max as f32) as u8
}

pub fn label(frame: &mut Frame, content: impl Into<String>, at: Point, size: f32, color: Color) {
    frame.fill_text(canvas::Text {
        content: content.into(),
        position: Point::new(at.x, at.y + size * style::FONT_DROP),
        color,
        size: Pixels(size),
        font: style::BOLD,
        align_x: alignment::Horizontal::Center.into(),
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

// ══════════════════════════════════════════════════════════════════════
// Fader
// ══════════════════════════════════════════════════════════════════════

/// Fader travel, in the mixer's own level bytes: the position of a physical
/// fader is proportional to them, so -10 dB (128) is half way up.
const TRAVEL: f32 = 255.0;

/// While dragging, 0 dB holds the cap this many steps (0.16 dB) to each side.
const HOLD: f32 = 2.5;
/// One notch of the wheel, about half a decibel.
const WHEEL_STEP: f32 = 3.0;

/// A dragged level: the finest step of the mixer, with a light hold at 0 dB.
pub fn held_level(position: f32) -> u8 {
    let unity = LEVEL_0_DB as f32;
    if (position - unity).abs() <= HOLD { LEVEL_0_DB } else { position.round().clamp(0.0, TRAVEL) as u8 }
}

/// The level after turning the wheel, which never passes 0 dB without a stop.
fn wheeled_level(from: u8, steps: f32) -> u8 {
    let to = (from as f32 + steps * WHEEL_STEP).clamp(0.0, TRAVEL) as u8;
    let passes = (from < LEVEL_0_DB && to > LEVEL_0_DB) || (from > LEVEL_0_DB && to < LEVEL_0_DB);
    if passes { LEVEL_0_DB } else { to }
}

/// Numbers of the scale, as on the X Air mixers, whose faders have the same
/// travel: 0 dB at three quarters, -10 dB half way, -30 dB at one quarter.
const SCALE: [(i8, &str); 11] = [
    (10, "10"), (5, "5"), (0, "0"), (-5, "-5"), (-10, "-10"), (-20, "-20"), (-30, "-30"), (-40, "-40"), (-50, "-50"),
    (-60, "-60"), (SILENCE, "-\u{221E}"),
];
/// Stands for the lower end of the scale.
const SILENCE: i8 = i8::MIN;
/// Lines of the scale from the first level down to the second, that many
/// decibels apart.
const SCALE_STEPS: [(i8, i8, usize); 3] = [(10, -10, 1), (-10, -30, 2), (-30, -60, 5)];

/// Position of a line of the scale along the travel.
fn scale_position(db: i8) -> f32 {
    let db = db as f32;
    // The mixer's scale in one piece per slope.
    match db {
        _ if db >= -10.0 => LEVEL_0_DB as f32 + db * 6.4,
        _ if db >= -30.0 => 127.5 + (db + 10.0) * 3.19,
        _ if db >= -60.0 => 64.0 + (db + 30.0) * 1.6,
        _ => 0.0,
    }
}

pub struct Fader<F> {
    /// Position of the cap on the mixer's level scale.
    level: u8,
    default: u8,
    on_change: F,
    cap_line: Color,
    tick_color: Color,
    label_color: Color,
    meters: Vec<Option<MeterReading>>,
    /// A thin line next to the meter and a lamp above it.
    dynamics: Dynamics,
    /// Clicks never move the cap, it only follows a drag or the wheel.
    steady: bool,
    /// Its travel is that of a wider output next to it.
    beside_output: bool,
    /// The level, written below the track.
    caption: String,
}

/// Long-throw fader for a byte of the mixer's level scale. The meters are one
/// bar per entry (1 = mono, 2 = stereo) and what happens to the signal.
pub fn fader<'a, M: 'a, F>(
    level: u8,
    on_change: F,
    caption: String,
    cap_line: Color,
    label_color: Color,
    (meters, dynamics): (Vec<Option<MeterReading>>, Dynamics),
) -> Element<'a, M>
where
    F: Fn(u8) -> M + 'a,
{
    canvas::Canvas::new(Fader {
        level,
        default: LEVEL_0_DB,
        on_change,
        cap_line,
        tick_color: style::WHITE,
        label_color,
        meters,
        dynamics,
        steady: false,
        beside_output: false,
        caption,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn steady<F>(level: u8, on_change: F) -> Fader<F> {
    Fader {
        level,
        default: level,
        on_change,
        cap_line: style::BLACK,
        tick_color: style::WHITE,
        label_color: style::WHITE,
        meters: Vec::new(),
        dynamics: Dynamics::default(),
        steady: true,
        beside_output: true,
        caption: String::new(),
    }
}

/// Fader for the headphones: a click or double click must never make them
/// suddenly loud.
pub fn steady_fader<'a, M: 'a, F>(level: u8, caption: String, beside_output: bool, on_change: F) -> Element<'a, M>
where
    F: Fn(u8) -> M + 'a,
{
    canvas::Canvas::new(Fader { caption, beside_output, ..steady(level, on_change) }).width(Length::Fill).height(Length::Fill).into()
}

struct FaderGeometry {
    track_x: f32,
    top: f32,
    bottom: f32,
    cap: Size,
    /// Length of a scale line on each side of the track.
    tick_len: f32,
    /// Whether the scale numbers fit to the left of the lines.
    labels: bool,
    meter_x: f32,
    meter_w: f32,
}

/// Room for the thin line of the compressor next to the meter.
const REDUCTION_ROOM: f32 = 6.0;
/// Part of the meter height the line fills at most.
const REDUCTION_SHARE: f32 = 0.5;
const TICK_GAP: f32 = 6.0;
const LABEL_ROOM: f32 = 21.0;
/// Height of the level below the track.
const CAPTION_ROOM: f32 = 22.0;
/// Half the width of the longest one.
const CAPTION_HALF: f32 = 27.0;

impl<F> Fader<F> {
    fn geometry(&self, bounds: Size) -> FaderGeometry {
        let meter_w = (bounds.width * 0.07).clamp(7.0, 10.0);
        let meters = self.meters.len().max(1) as f32;
        let meter_block = meter_w * meters + (meters - 1.0) * 2.0;
        let meter_x = bounds.width - meter_block;
        let cap_w = (bounds.width * 0.34).clamp(24.0, 46.0);
        let cap = Size::new(cap_w, (cap_w * 1.55).min(bounds.height * 0.22));
        let tick_len = cap_w * 0.72;
        let half = TICK_GAP + tick_len;
        let labels = meter_x >= 2.0 * half + LABEL_ROOM + REDUCTION_ROOM;
        // Centred in the strip unless the numbers or the meter need the room.
        let (left, right) = if labels { (LABEL_ROOM, meter_x - REDUCTION_ROOM) } else { (0.0, meter_x - 4.0) };
        // The headphone fader has a smaller cap than the output next to it,
        // but the same travel, so that their scales line up.
        let tallest = if self.beside_output { Size::new(46.0, (46.0 * 1.55f32).min(bounds.height * 0.22)) } else { cap };
        let margin = tallest.height / 2.0 + 2.0;
        FaderGeometry {
            track_x: (bounds.width / 2.0).min(right - half).max(left + half),
            top: margin,
            bottom: bounds.height - self.caption_room() - margin,
            cap,
            tick_len,
            labels,
            meter_x,
            meter_w,
        }
    }

    fn caption_room(&self) -> f32 {
        if self.caption.is_empty() {
            0.0
        } else {
            CAPTION_ROOM
        }
    }

    fn position_to_y(&self, g: &FaderGeometry, position: f32) -> f32 {
        g.bottom - (position / TRAVEL) * (g.bottom - g.top)
    }

    fn y_to_position(&self, g: &FaderGeometry, y: f32) -> f32 {
        ((g.bottom - y) / (g.bottom - g.top) * TRAVEL).clamp(0.0, TRAVEL)
    }
}

impl<M, F> canvas::Program<M> for Fader<F>
where
    F: Fn(u8) -> M,
{
    type State = DragState;

    fn update(
        &self,
        state: &mut DragState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        let g = self.geometry(bounds.size());
        match state.pointer(event, bounds, cursor) {
            Some(Pointer::Press(_, p)) => {
                if p.y > bounds.height - self.caption_room() {
                    // The number is not a part of the fader.
                    state.held = None;
                    return None;
                }
                if state.click() && !self.steady {
                    state.held = None;
                    return Some(Action::publish((self.on_change)(self.default)).and_capture());
                }
                let cap_y = self.position_to_y(&g, state.cap.shown.unwrap_or(self.level as f32));
                state.grab_offset = if (p.y - cap_y).abs() <= g.cap.height / 2.0 {
                    p.y - cap_y
                } else {
                    0.0
                };
                if self.steady || fineness() < 1.0 {
                    // No jump: the cap moves slowly from where it is.
                    state.start_pos = p.y;
                    state.start_value = self.level as f32;
                    return Some(Action::capture());
                }
                let position = self.y_to_position(&g, p.y - state.grab_offset);
                let v = held_level(position);
                state.cap.snap(if v == LEVEL_0_DB { v as f32 } else { position });
                Some(if v != self.level {
                    Action::publish((self.on_change)(v)).and_capture()
                } else {
                    Action::capture()
                })
            }
            Some(Pointer::Move(Point { y, .. })) => {
                // The cap follows the pointer exactly, also between two values.
                let position = if self.steady || fineness() < 1.0 {
                    let travel = (state.start_pos - y) / (g.bottom - g.top) * TRAVEL;
                    (state.start_value + travel * fineness()).clamp(0.0, TRAVEL)
                } else {
                    self.y_to_position(&g, y - state.grab_offset)
                };
                let v = held_level(position);
                state.cap.snap(if v == LEVEL_0_DB { v as f32 } else { position });
                Some(if v != self.level {
                    Action::publish((self.on_change)(v)).and_capture()
                } else {
                    Action::request_redraw().and_capture()
                })
            }
            Some(Pointer::Release) => Some(Action::capture()),
            None => match event {
                Event::Window(iced::window::Event::RedrawRequested(now)) if state.held.is_none() => {
                    state.cap.step(self.level as f32, *now).then(Action::request_redraw)
                }
                Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                    let v = wheeled_level(self.level, wheel_steps(delta));
                    (v != self.level).then(|| Action::publish((self.on_change)(v)).and_capture())
                }
                _ => None,
            },
        }
    }

    fn draw(
        &self,
        state: &DragState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let g = self.geometry(bounds.size());

        // Scale lines on both sides of the track.
        let mut line = |position: f32, color: Color, h: f32| {
            let y = self.position_to_y(&g, position);
            for x in [g.track_x - TICK_GAP - g.tick_len, g.track_x + TICK_GAP] {
                frame.fill_rectangle(Point::new(x, y - h / 2.0), Size::new(g.tick_len, h), color);
            }
        };
        for (from, to, step) in SCALE_STEPS {
            for db in (to..=from).step_by(step) {
                line(scale_position(db), style::TICK_MINOR, 1.0);
            }
        }
        for (db, _) in SCALE {
            line(scale_position(db), self.tick_color, 2.0);
        }

        // Track.
        let track = Path::line(Point::new(g.track_x, g.top - 10.0), Point::new(g.track_x, g.bottom + 10.0));
        frame.stroke(
            &track,
            Stroke::default()
                .with_color(style::BLACK)
                .with_width(5.0)
                .with_line_cap(LineCap::Round),
        );

        // Cap: grey upper half, white lower half, coloured line on the value.
        let cy = self.position_to_y(&g, state.cap.shown.unwrap_or(self.level as f32));
        let top_left = Point::new(g.track_x - g.cap.width / 2.0, cy - g.cap.height / 2.0);
        let mut band = |y: f32, h: f32, color: Color| {
            frame.fill_rectangle(Point::new(top_left.x, y), Size::new(g.cap.width, h), color);
        };
        band(top_left.y, g.cap.height / 2.0, Color::from_rgb8(0xE4, 0xE4, 0xE4));
        band(top_left.y, 2.0, Color::from_rgb8(0xD2, 0xD2, 0xD2));
        band(cy, g.cap.height / 2.0, Color::from_rgb8(0xFA, 0xFA, 0xFA));
        band(top_left.y + g.cap.height - 3.0, 3.0, style::TICK_MINOR);
        band(cy - 2.5, 1.5, style::TICK_MINOR);
        band(cy - 1.0, 3.0, self.cap_line);

        // Scale numbers, as many as have room above each other.
        if g.labels {
            const SIZE: f32 = 10.5;
            let right = g.track_x - TICK_GAP - g.tick_len - 3.0;
            let mut last = f32::NEG_INFINITY;
            for (db, name) in SCALE {
                let y = self.position_to_y(&g, scale_position(db));
                // The end of the scale always has its number.
                if y - last < SIZE || (db == -60 && g.bottom - y < SIZE) {
                    continue;
                }
                last = y;
                frame.fill_text(canvas::Text {
                    content: name.to_string(),
                    position: Point::new(right, y + SIZE * style::FONT_DROP),
                    color: self.label_color,
                    size: Pixels(SIZE),
                    font: style::BOLD,
                    align_x: alignment::Horizontal::Right.into(),
                    align_y: alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        }

        if !self.caption.is_empty() {
            // In a very narrow strip the number stands without its unit.
            let tight = bounds.width < 2.0 * CAPTION_HALF;
            let caption = if tight { self.caption.trim_end_matches(" dB") } else { self.caption.as_str() };
            let x = if tight { g.track_x } else { g.track_x.max(CAPTION_HALF) };
            label(&mut frame, caption, Point::new(x, bounds.height - CAPTION_ROOM / 2.0), 12.0, self.label_color);
        }

        // Meter bar(s).
        const LAMP: f32 = 11.0;
        let top = g.top - 14.0;
        for (i, reading) in self.meters.iter().enumerate() {
            let x = g.meter_x + i as f32 * (g.meter_w + 2.0);
            let size = Size::new(g.meter_w, g.bottom + 14.0 - top - LAMP);
            draw_meter(&mut frame, Rectangle::new(Point::new(x, top + LAMP), size), *reading);
        }
        if !self.meters.is_empty() {
            let lamp = Path::rounded_rectangle(Point::new(g.meter_x, top), Size::new(bounds.width - g.meter_x, LAMP - 3.0), 2.0.into());
            frame.fill(&lamp, if self.dynamics.clip { style::METER_RED } else { style::BLACK });
            // From the top down, the way the signal is turned down.
            let height = (g.bottom + 14.0 - top - LAMP) * REDUCTION_SHARE * self.dynamics.reduction.min(3) as f32 / 3.0;
            let line = Point::new(g.meter_x - REDUCTION_ROOM, top + LAMP);
            frame.fill_rectangle(line, Size::new(3.0, height), style::REDUCTION);
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &DragState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.held.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

fn draw_meter(frame: &mut Frame, r: Rectangle, reading: Option<MeterReading>) {
    let bg = Path::rounded_rectangle(r.position(), r.size(), 2.0.into());
    frame.fill(&bg, style::BLACK);
    let Some(m) = reading else { return };

    let inner = Rectangle::new(
        Point::new(r.x + 1.5, r.y + 1.5),
        Size::new(r.width - 3.0, r.height - 3.0),
    );
    // 30 segments as in the mobile app: 18 green, 11 yellow, the last one red.
    const SEGMENTS: usize = 30;
    let gap = if inner.height >= 180.0 { 2.0 } else { 1.0 };
    let pitch = (inner.height + gap) / SEGMENTS as f32;
    let peak = ((m.peak * SEGMENTS as f32 + 0.5) as usize).min(SEGMENTS);
    for i in 0..SEGMENTS {
        let lit = (i as f32 + 0.5) / SEGMENTS as f32 <= m.level;
        if !lit && i + 1 != peak {
            continue;
        }
        let color = match i {
            0..=17 => style::METER_GREEN,
            18..=28 => style::METER_YELLOW,
            _ => style::METER_RED,
        };
        let bottom = inner.y + inner.height - i as f32 * pitch;
        frame.fill_rectangle(Point::new(inner.x, bottom - pitch + gap), Size::new(inner.width, pitch - gap), color);
    }
}

// ══════════════════════════════════════════════════════════════════════
// Pan / balance wedge
// ══════════════════════════════════════════════════════════════════════

pub struct PanWedge<F> {
    value: u8,
    on_change: F,
    background: Color,
    wedge: Color,
    marker: Color,
}

pub fn pan_wedge<'a, M: 'a, F>(
    value: u8,
    on_change: F,
    background: Color,
    (wedge, marker): (Color, Color),
    height: f32,
) -> Element<'a, M>
where
    F: Fn(u8) -> M + 'a,
{
    canvas::Canvas::new(PanWedge { value, on_change, background, wedge, marker })
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

const PAN_PAD: f32 = 8.0;

impl<F> PanWedge<F> {
    fn x_to_value(&self, width: f32, x: f32) -> u8 {
        let t = (x - PAN_PAD) / (width - 2.0 * PAN_PAD);
        clamp_u8(t * 127.0, 0, 127)
    }
}

impl<M, F> canvas::Program<M> for PanWedge<F>
where
    F: Fn(u8) -> M,
{
    type State = DragState;

    fn update(&self, state: &mut DragState, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let publish = |v: u8| {
            Some(if v != self.value {
                Action::publish((self.on_change)(v)).and_capture()
            } else {
                Action::capture()
            })
        };
        match state.pointer(event, bounds, cursor) {
            Some(Pointer::Press(_, p)) => {
                if state.click() {
                    state.held = None;
                    return publish(64);
                }
                publish(self.x_to_value(bounds.width, p.x))
            }
            Some(Pointer::Move(p)) => {
                publish(self.x_to_value(bounds.width, p.x))
            }
            Some(Pointer::Release) => Some(Action::capture()),
            None => match event {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                    let v = clamp_u8(self.value as f32 + wheel_steps(delta) * 2.0, 0, 127);
                    (v != self.value).then(|| Action::publish((self.on_change)(v)).and_capture())
                }
                _ => None,
            },
        }
    }

    fn draw(&self, _state: &DragState, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        if self.background.a > 0.0 {
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), self.background);
        }
        let cx = w / 2.0;
        let cy = h / 2.0;
        let outer = h * 0.4;
        let inner = h * 0.16;
        let left = Path::new(|b| {
            b.move_to(Point::new(PAN_PAD, cy - outer));
            b.line_to(Point::new(cx, cy - inner));
            b.line_to(Point::new(cx, cy + inner));
            b.line_to(Point::new(PAN_PAD, cy + outer));
            b.close();
        });
        let right = Path::new(|b| {
            b.move_to(Point::new(w - PAN_PAD, cy - outer));
            b.line_to(Point::new(cx, cy - inner));
            b.line_to(Point::new(cx, cy + inner));
            b.line_to(Point::new(w - PAN_PAD, cy + outer));
            b.close();
        });
        frame.fill(&left, self.wedge);
        frame.fill(&right, self.wedge);

        let x = PAN_PAD + (self.value as f32 / 127.0) * (w - 2.0 * PAN_PAD);
        frame.fill_rectangle(Point::new(x - 1.5, cy - h * 0.46), Size::new(3.0, h * 0.92), self.marker);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &DragState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.held.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }
}

// ══════════════════════════════════════════════════════════════════════
// Rotary knob
// ══════════════════════════════════════════════════════════════════════

/// How the value maps to the ring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KnobScale {
    /// Evenly over the range.
    Linear,
    /// Evenly, but drawn from the centre outwards (balance).
    Centred,
    /// A byte of the mixer's level scale, turned like its faders.
    Level,
}

/// Colours and captions of a knob.
#[derive(Debug, Clone)]
pub struct KnobLook {
    pub disc: Color,
    pub track: Color,
    /// Second, smaller line in the middle.
    pub detail: String,
    /// Caption in the gap at the bottom.
    pub foot: String,
}

impl Default for KnobLook {
    fn default() -> Self {
        Self { disc: style::BLACK, track: style::PANEL_BG, detail: String::new(), foot: String::new() }
    }
}

pub struct Knob<F> {
    value: u8,
    min: u8,
    max: u8,
    default: u8,
    label: String,
    on_change: F,
    enabled: bool,
    scale: KnobScale,
    look: KnobLook,
    meter: Option<MeterReading>,
    dynamics: Dynamics,
}

impl<F> Knob<F> {
    pub fn new(value: u8, range: std::ops::RangeInclusive<u8>, default: u8, label: String, on_change: F) -> Self {
        Self {
            value,
            min: *range.start(),
            max: *range.end(),
            default,
            label,
            on_change,
            enabled: true,
            scale: KnobScale::Linear,
            look: KnobLook::default(),
            meter: None,
            dynamics: Dynamics::default(),
        }
    }

    /// A level knob, on the same scale as the faders.
    pub fn level(level: u8, label: String, on_change: F) -> Self {
        Self::new(level, 0..=255, LEVEL_0_DB, label, on_change).scale(KnobScale::Level)
    }

    pub fn scale(mut self, scale: KnobScale) -> Self {
        self.scale = scale;
        self
    }

    pub fn look(mut self, look: KnobLook) -> Self {
        self.look = look;
        self
    }

    /// Shows the signal inside the ring.
    pub fn meter(mut self, meter: Option<MeterReading>) -> Self {
        self.meter = meter;
        self
    }

    /// A thin line that grows from the end of the ring while the compressor or
    /// limiter works.
    pub fn reduction(mut self, reduction: u8) -> Self {
        self.dynamics.reduction = reduction;
        self
    }

    /// Red lamp while the signal is too loud.
    pub fn clip(mut self, clip: bool) -> Self {
        self.dynamics.clip = clip;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Fills its cell; the knob itself is as large as fits, up to `max_size`.
    pub fn view<'a, M: 'a>(self, max_size: f32) -> Element<'a, M>
    where
        F: Fn(u8) -> M + 'a,
    {
        iced::widget::container(canvas::Canvas::new(self).width(Length::Fill).height(Length::Fill))
            .max_width(max_size)
            .max_height(max_size)
            .into()
    }

    /// Turn of the knob, 0.0 ..= 1.0.
    fn turn(&self) -> f32 {
        (self.value.clamp(self.min, self.max) - self.min) as f32 / (self.max - self.min).max(1) as f32
    }

    fn value_at(&self, turn: f32) -> u8 {
        let turn = turn.clamp(0.0, 1.0);
        match self.scale {
            KnobScale::Level => held_level(turn * TRAVEL),
            _ => clamp_u8(self.min as f32 + turn * (self.max - self.min) as f32, self.min, self.max),
        }
    }
}

const KNOB_START: f32 = 112.5;
const KNOB_SWEEP: f32 = 315.0;

impl<M, F> canvas::Program<M> for Knob<F>
where
    F: Fn(u8) -> M,
{
    type State = DragState;

    fn update(&self, state: &mut DragState, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        if !self.enabled {
            return None;
        }
        let publish = |v: u8| {
            Some(if v != self.value {
                Action::publish((self.on_change)(v)).and_capture()
            } else {
                Action::capture()
            })
        };
        match state.pointer(event, bounds, cursor) {
            Some(Pointer::Press(_, p)) => {
                if state.click() {
                    state.held = None;
                    return publish(self.default);
                }
                state.start_pos = p.y;
                state.start_value = self.turn();
                state.angle = (p.y - bounds.height / 2.0).atan2(p.x - bounds.width / 2.0);
                Some(Action::capture())
            }
            Some(Pointer::Move(p)) => {
                if CIRCULAR.load(Ordering::Relaxed) {
                    let angle = (p.y - bounds.height / 2.0).atan2(p.x - bounds.width / 2.0);
                    let turn = state.start_value + sweep_between(state.angle, angle) * fineness();
                    state.start_value = turn.clamp(0.0, 1.0);
                    state.angle = angle;
                    return publish(self.value_at(state.start_value));
                }
                let dy = state.start_pos - p.y;
                publish(self.value_at(state.start_value + dy / 180.0 * fineness()))
            }
            Some(Pointer::Release) => Some(Action::capture()),
            None => match event {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                    let steps = wheel_steps(delta);
                    let v = match self.scale {
                        KnobScale::Level => wheeled_level(self.value, steps),
                        _ => clamp_u8(self.value as f32 + steps, self.min, self.max),
                    };
                    (v != self.value).then(|| Action::publish((self.on_change)(v)).and_capture())
                }
                _ => None,
            },
        }
    }

    fn draw(&self, _state: &DragState, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = frame.center();
        let r = bounds.width.min(bounds.height) / 2.0 - 1.0;
        let ring_w = r * 0.25;
        let ring_r = r * 0.95 - ring_w / 2.0;

        frame.fill(&Path::circle(c, r), self.look.disc);
        let mut arc_at = |radius: f32, width: f32, from: f32, to: f32, color: Color| {
            let path = Path::new(|b| {
                b.arc(Arc {
                    center: c,
                    radius,
                    start_angle: Radians((KNOB_START + KNOB_SWEEP * from).to_radians()),
                    end_angle: Radians((KNOB_START + KNOB_SWEEP * to).to_radians()),
                })
            });
            frame.stroke(&path, Stroke::default().with_color(color).with_width(width));
        };
        let mut arc = |from, to, color| arc_at(ring_r, ring_w, from, to, color);
        arc(0.0, 1.0, self.look.track);
        if self.enabled {
            let turn = self.turn();
            let (from, to) = match self.scale {
                KnobScale::Centred => (turn.min(0.5), turn.max(0.5)),
                _ => (0.0, turn),
            };
            if to - from > 0.005 {
                arc(from, to, style::WHITE);
            }
        }
        if let Some(m) = self.meter {
            let radius = ring_r - ring_w / 2.0 - r * 0.06;
            for (from, to, color) in [(0.0, 0.6, style::METER_GREEN), (0.6, 0.967, style::METER_YELLOW), (0.967, 1.0, style::METER_RED)] {
                if m.level > from + 0.005 {
                    arc_at(radius, r * 0.07, from, m.level.min(to), color);
                }
            }
        }
        if self.dynamics.reduction > 0 {
            let share = REDUCTION_SHARE * self.dynamics.reduction.min(3) as f32 / 3.0;
            arc_at(ring_r - ring_w / 2.0 - r * 0.14, r * 0.04, 1.0 - share, 1.0, style::REDUCTION);
        }
        if self.dynamics.clip {
            frame.fill(&Path::circle(Point::new(c.x, c.y - r * 0.42), (r * 0.08).max(3.5)), style::METER_RED);
        }

        let size = (r * 0.26).clamp(11.0, 18.0);
        let text_color = if self.enabled { style::WHITE } else { style::DIM_TEXT };
        if self.look.detail.is_empty() {
            label(&mut frame, self.label.clone(), c, size, text_color);
        } else {
            label(&mut frame, self.label.clone(), Point::new(c.x, c.y - size * 0.55), size, text_color);
            label(&mut frame, self.look.detail.clone(), Point::new(c.x, c.y + size * 0.65), (size * 0.8).max(10.0), style::SOFT_TEXT);
        }
        if !self.look.foot.is_empty() {
            let fit = if self.look.foot.len() > 4 { 0.15 } else { 0.2 };
            label(&mut frame, self.look.foot.clone(), Point::new(c.x, c.y + r * 0.86), (r * fit).clamp(9.0, 16.0), text_color);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &DragState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if !self.enabled {
            mouse::Interaction::default()
        } else if state.held.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::ResizingVertically
        } else {
            mouse::Interaction::default()
        }
    }
}

// ══════════════════════════════════════════════════════════════════════
// Band EQ graph
// ══════════════════════════════════════════════════════════════════════

pub struct EqGraph<F> {
    values: Vec<u8>,
    /// The whole EQ is off: nothing can be dragged.
    off: bool,
    /// The first column moves the frequency of a low cut, lowest at the bottom.
    low_cut: bool,
    on_change: F,
}

/// Interactive EQ: one column per band, values 0..=127 with 64 = flat.
pub fn eq_graph<'a, M: 'a, F>(values: Vec<u8>, off: bool, low_cut: bool, on_change: F) -> Element<'a, M>
where
    F: Fn(usize, u8) -> M + 'a,
{
    canvas::Canvas::new(EqGraph { values, off, low_cut, on_change })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

const EQ_FLAT: u8 = 64;
/// Dims the graph of an EQ that is switched off, and says so.
pub fn eq_off_cover(frame: &mut Frame) {
    let size = frame.size();
    frame.fill_rectangle(Point::ORIGIN, size, Color { a: 0.55, ..style::PANEL_BG });
    label(frame, crate::lang::t("EQ IS OFF"), Point::new(size.width / 2.0, size.height * 0.25), 20.0, style::MUTE_RED);
}

/// While dragging, 0 dB holds a band this many steps (0.5 dB) to each side.
const EQ_HOLD: u8 = 2;

/// A dragged gain, with a light hold at 0 dB like the faders have.
pub fn held_gain(gain: u8) -> u8 {
    if gain.abs_diff(EQ_FLAT) <= EQ_HOLD { EQ_FLAT } else { gain }
}

impl<F> EqGraph<F> {
    fn node_radius(&self, size: Size) -> f32 {
        let col_w = size.width / self.values.len() as f32;
        (col_w * 0.16).clamp(9.0, 14.0)
    }
    fn top_bottom(&self, size: Size) -> (f32, f32) {
        let r = self.node_radius(size);
        (r + 6.0, size.height - r - 6.0)
    }
    fn value_to_y(&self, size: Size, v: f32) -> f32 {
        let (top, bottom) = self.top_bottom(size);
        bottom - (v / 127.0) * (bottom - top)
    }
    fn y_to_value(&self, size: Size, y: f32) -> u8 {
        let (top, bottom) = self.top_bottom(size);
        clamp_u8((bottom - y) / (bottom - top) * 127.0, 0, 127)
    }
    fn band_at(&self, size: Size, x: f32) -> usize {
        let n = self.values.len();
        ((x / size.width * n as f32).floor().max(0.0) as usize).min(n - 1)
    }
}

impl<M, F> canvas::Program<M> for EqGraph<F>
where
    F: Fn(usize, u8) -> M,
{
    type State = DragState;

    fn update(&self, state: &mut DragState, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        if self.off {
            state.held = None;
            return None;
        }
        let size = bounds.size();
        let held_gain = |band: usize, v: u8| if self.low_cut && band == 0 { v } else { held_gain(v) };
        let publish = |band: usize, v: u8| {
            Some(if v != self.values[band] {
                Action::publish((self.on_change)(band, v)).and_capture()
            } else {
                Action::capture()
            })
        };
        match state.pointer(event, bounds, cursor) {
            Some(Pointer::Press(_, p)) => {
                let band = self.band_at(size, p.x);
                if state.click() && state.band == band && !(self.low_cut && band == 0) {
                    state.held = None;
                    return publish(band, EQ_FLAT);
                }
                state.band = band;
                let node_y = self.value_to_y(size, self.values[band] as f32);
                if (p.y - node_y).abs() <= self.node_radius(size) {
                    // Only held: a gain close to 0 dB does not change yet.
                    state.grab_offset = p.y - node_y;
                    return Some(Action::capture());
                }
                state.grab_offset = 0.0;
                publish(band, held_gain(band, self.y_to_value(size, p.y)))
            }
            Some(Pointer::Move(p)) => {
                publish(state.band, held_gain(state.band, self.y_to_value(size, p.y - state.grab_offset)))
            }
            Some(Pointer::Release) => Some(Action::capture()),
            None => match event {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                    let p = cursor.position_in(bounds)?;
                    let band = self.band_at(size, p.x);
                    let v = clamp_u8(self.values[band] as f32 + wheel_steps(delta), 0, 127);
                    (v != self.values[band]).then(|| Action::publish((self.on_change)(band, v)).and_capture())
                }
                _ => None,
            },
        }
    }

    fn draw(&self, _state: &DragState, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.size();
        let n = self.values.len();
        let col_w = size.width / n as f32;
        let zero_y = self.value_to_y(size, EQ_FLAT as f32);

        // Background, fading from light to dark.
        let shade = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size.height))
            .add_stop(0.0, Color::from_rgb8(0x4A, 0x4A, 0x4A))
            .add_stop(1.0, style::PANEL_BG);
        frame.fill_rectangle(Point::ORIGIN, size, canvas::Gradient::Linear(shade));

        // Dotted centre lines.
        let (top, bottom) = self.top_bottom(size);
        for i in 0..n {
            let x = col_w * (i as f32 + 0.5);
            let mut y = top;
            while y <= bottom {
                frame.fill_rectangle(Point::new(x - 1.5, y - 3.0), Size::new(3.0, 6.0), Color::from_rgb8(0xAA, 0xAA, 0xAA));
                y += (bottom - top) / 10.0;
            }
        }

        // Curve through the nodes, flat towards the edges.
        let pts: Vec<Point> = self
            .values
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let v = if self.low_cut && i == 0 { EQ_FLAT } else { *v };
                Point::new(col_w * (i as f32 + 0.5), self.value_to_y(size, v as f32))
            })
            .collect();
        let curve = |b: &mut canvas::path::Builder| {
            b.line_to(Point::new(0.0, pts[0].y));
            b.line_to(pts[0]);
            for w in pts.windows(2) {
                let mid = (w[1].x - w[0].x) / 2.0;
                b.bezier_curve_to(Point::new(w[0].x + mid, w[0].y), Point::new(w[1].x - mid, w[1].y), w[1]);
            }
            b.line_to(Point::new(size.width, pts[n - 1].y));
        };
        let area = Path::new(|b| {
            b.move_to(Point::new(0.0, zero_y));
            curve(b);
            b.line_to(Point::new(size.width, zero_y));
            b.close();
        });
        frame.fill(&area, Color::from_rgba8(0xC8, 0xC8, 0xC8, 0.35));
        let line = Path::new(|b| {
            b.move_to(Point::new(0.0, pts[0].y));
            curve(b);
        });
        frame.stroke(&line, Stroke::default().with_color(Color::from_rgb8(0xE0, 0xE0, 0xE0)).with_width(2.0));

        // 0 dB reference line.
        frame.fill_rectangle(Point::new(0.0, zero_y - 1.0), Size::new(size.width, 2.0), style::WHITE);

        // Column separators and frame.
        for i in 1..n {
            let x = col_w * i as f32;
            frame.fill_rectangle(Point::new(x - 0.5, 0.0), Size::new(1.0, size.height), style::BLACK);
        }
        frame.stroke(
            &Path::rectangle(Point::ORIGIN, size),
            Stroke::default().with_color(style::BLACK).with_width(2.0),
        );

        // Nodes.
        let r = self.node_radius(size);
        for (i, p) in pts.iter().enumerate() {
            if self.low_cut && i == 0 {
                let p = Point::new(p.x, self.value_to_y(size, self.values[0] as f32));
                frame.fill(&Path::circle(p, r + 1.5), Color::from_rgb8(0x20, 0x20, 0x20));
                frame.fill(&Path::circle(p, r), style::ACCENT_YELLOW);
                continue;
            }
            frame.fill(&Path::circle(*p, r + 1.5), Color::from_rgb8(0x20, 0x20, 0x20));
            frame.fill(&Path::circle(*p, r), Color::from_rgb8(0xFA, 0xFA, 0xFA));
            let upper = Path::new(|b| {
                b.arc(Arc { center: *p, radius: r, start_angle: Radians(std::f32::consts::PI), end_angle: Radians(std::f32::consts::TAU) });
                b.close();
            });
            frame.fill(&upper, Color::from_rgb8(0xE4, 0xE4, 0xE4));
            frame.fill_rectangle(Point::new(p.x - r, p.y - 0.75), Size::new(r * 2.0, 1.5), Color::from_rgb8(0x70, 0x70, 0x70));
        }
        if self.off {
            eq_off_cover(&mut frame);
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &DragState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.off {
            mouse::Interaction::default()
        } else if state.held.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fader_travel_matches_the_mixer() {
        let f = Fader {
            level: 0,
            default: LEVEL_0_DB,
            on_change: |_: u8| (),
            cap_line: Color::BLACK,
            tick_color: Color::WHITE,
            label_color: Color::WHITE,
            meters: vec![None],
            dynamics: Dynamics::default(),
            steady: false,
            beside_output: false,
            caption: String::new(),
        };
        let g = f.geometry(Size::new(120.0, 400.0));
        let middle = (g.top + g.bottom) / 2.0;
        // Half way up is -10 dB, the top is +10 dB, the bottom is off.
        assert!((f.position_to_y(&g, 128.0) - middle).abs() < 1.0);
        let db = |y| crate::service::ble_protocol::level_byte_to_db(f.y_to_position(&g, y).round() as u8);
        assert!((db(middle) + 10.0).abs() < 0.2);
        assert_eq!(db(g.top), 10.0);
        assert_eq!(db(g.bottom), -144.0);
    }

    #[test]
    fn cap_glides_smoothly_and_settles_quickly() {
        let start = Instant::now();
        let mut cap = CapGlide::default();
        assert!(!cap.step(0.0, start));
        // A jump after a long rest must not be shown in one frame.
        let mut now = start + Duration::from_secs(5);
        assert!(cap.step(100.0, now));
        let first = cap.shown.unwrap();
        assert!(first > 30.0 && first < 70.0, "{first}");
        let mut previous = first;
        for _ in 0..3 {
            now += Duration::from_micros(16_667);
            cap.step(100.0, now);
            let shown = cap.shown.unwrap();
            assert!(shown > previous && shown <= 100.0);
            previous = shown;
        }
        assert!(previous > 93.0, "after four frames: {previous}");
        for _ in 0..10 {
            now += Duration::from_micros(16_667);
            cap.step(100.0, now);
        }
        assert_eq!(cap.shown, Some(100.0));
        assert!(cap.last_frame.is_none());
    }

    #[test]
    fn level_knob_turns_like_the_fader() {
        let knob = Knob::level(LEVEL_0_DB, String::new(), |_: u8| ());
        // 0 dB is three quarters of the way round, as in the mobile app.
        assert!((knob.turn() - 0.75).abs() < 0.01);
        assert_eq!(knob.value_at(0.75), LEVEL_0_DB);
        assert_eq!(knob.value_at(0.0), 0);
        assert_eq!(knob.value_at(2.0), 255);
    }

    #[test]
    fn clicking_the_headphone_fader_never_changes_the_level() {
        let fader = steady(114, |v| v);
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(112.0, 400.0));
        let mut state = DragState::default();
        let at = |y: f32| mouse::Cursor::Available(Point::new(56.0, y));
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        // A double click close to +10 dB, then a drag of one pixel.
        for _ in 0..2 {
            let action = canvas::Program::update(&fader, &mut state, &press, bounds, at(40.0)).unwrap();
            assert_eq!(action.into_inner().0, None);
        }
        let moved = Event::Mouse(mouse::Event::CursorMoved { position: Point::new(56.0, 39.0) });
        let action = canvas::Program::update(&fader, &mut state, &moved, bounds, at(39.0)).unwrap();
        assert!(action.into_inner().0.is_none_or(|v| v.abs_diff(fader.level) <= 1));
    }

    #[test]
    fn every_finger_moves_its_own_fader() {
        type Update = Option<Action<u8>>;
        let fader = || Fader { steady: false, ..steady(64, |v| v) };
        let bounds = |x: f32| Rectangle::new(Point::new(x, 50.0), Size::new(112.0, 400.0));
        let (left, right) = (fader(), fader());
        let (mut a, mut b) = (DragState::default(), DragState::default());
        // Both fingers arrive together: the cursor is where the last one is.
        let cursor = mouse::Cursor::Available(Point::new(260.0, 300.0));
        let mut both = |event: touch::Event| -> (Update, Update) {
            let event = Event::Touch(event);
            (
                canvas::Program::update(&left, &mut a, &event, bounds(0.0), cursor),
                canvas::Program::update(&right, &mut b, &event, bounds(200.0), cursor),
            )
        };
        let sent = |u: Update| u.and_then(|a| a.into_inner().0);
        let (one, two) = (Finger(1), Finger(2));

        let (l, r) = both(touch::Event::FingerPressed { id: one, position: Point::new(56.0, 400.0) });
        assert!(l.is_some() && r.is_none());
        let (l, r) = both(touch::Event::FingerPressed { id: two, position: Point::new(256.0, 300.0) });
        assert!(l.is_none() && r.is_some());
        // Moves only its own fader, also when it slides over the other one.
        let (l, r) = both(touch::Event::FingerMoved { id: one, position: Point::new(256.0, 50.0) });
        assert_eq!(sent(l), Some(255));
        assert!(r.is_none());
        let (l, r) = both(touch::Event::FingerMoved { id: two, position: Point::new(256.0, 450.0) });
        assert!(l.is_none());
        assert_eq!(sent(r), Some(0));
        // A finger that was lifted no longer moves anything.
        let (l, r) = both(touch::Event::FingerLifted { id: one, position: Point::new(56.0, 50.0) });
        assert!(l.is_some() && r.is_none());
        let (l, _) = both(touch::Event::FingerMoved { id: one, position: Point::new(56.0, 200.0) });
        assert!(l.is_none());
    }

    #[test]
    fn a_band_rests_at_0_db() {
        assert_eq!([61, 62, 64, 66, 67].map(held_gain), [61, 64, 64, 64, 67]);
        // A click on a point just beside 0 dB leaves it there.
        let graph = EqGraph { values: vec![65], off: false, low_cut: false, on_change: |_, v| v };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(100.0, 200.0));
        let y = graph.value_to_y(bounds.size(), 65.0);
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let cursor = mouse::Cursor::Available(Point::new(50.0, y));
        let action = canvas::Program::update(&graph, &mut DragState::default(), &press, bounds, cursor);
        assert_eq!(action.unwrap().into_inner().0, None);
    }

    #[test]
    fn clicking_the_number_does_not_move_the_fader() {
        let fader = Fader { steady: false, caption: "0.0 dB".into(), ..steady(191, |v| v) };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(112.0, 400.0));
        let mut state = DragState::default();
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let at = |y: f32| mouse::Cursor::Available(Point::new(56.0, y));
        assert!(canvas::Program::update(&fader, &mut state, &press, bounds, at(390.0)).is_none());
        assert!(state.held.is_none());
        assert!(canvas::Program::update(&fader, &mut state, &press, bounds, at(300.0)).is_some());
    }

    #[test]
    fn fingers_do_not_reach_covered_controls_or_reset_by_accident() {
        let fader = Fader { steady: false, default: 99, ..steady(64, |v| v) };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(112.0, 400.0));
        let mut state = DragState::default();
        let at = |y: f32| Point::new(56.0, y);
        let mut touch = |event, cursor| {
            canvas::Program::update(&fader, &mut state, &Event::Touch(event), bounds, cursor).and_then(|a: Action<u8>| a.into_inner().0)
        };
        let here = mouse::Cursor::Available(at(100.0));
        let id = Finger(7);
        assert_eq!(touch(touch::Event::FingerPressed { id, position: at(100.0) }, mouse::Cursor::Unavailable), None);
        assert_eq!(touch(touch::Event::FingerMoved { id, position: at(0.0) }, here), None);
        // Two quick drags: the second one must not jump to the default.
        for y in [100.0, 150.0] {
            assert_ne!(touch(touch::Event::FingerPressed { id, position: at(y) }, here), Some(99));
            touch(touch::Event::FingerMoved { id, position: at(y + 50.0) }, here);
            touch(touch::Event::FingerLifted { id, position: at(y + 50.0) }, here);
        }
        // A double tap does.
        touch(touch::Event::FingerPressed { id, position: at(300.0) }, here);
        touch(touch::Event::FingerLifted { id, position: at(300.0) }, here);
        assert_eq!(touch(touch::Event::FingerPressed { id, position: at(300.0) }, here), Some(99));
    }

    #[test]
    fn a_drag_stops_at_every_step_and_holds_at_0_db() {
        let fader = |level| Fader { steady: false, ..steady(level, |v| v) };
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(112.0, 560.0));
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let mut state = DragState::default();
        let cap = |level: u8| { let f = fader(level); let g = f.geometry(bounds.size()); f.position_to_y(&g, level as f32) };
        let start = cap(150);
        canvas::Program::update(&fader(150), &mut state, &press, bounds, mouse::Cursor::Available(Point::new(56.0, start)));
        // Pulled up pixel by pixel: every step comes, except next to 0 dB.
        let (mut now, mut seen) = (150u8, Vec::new());
        let mut y = start;
        while y > cap(220) {
            y -= 1.0;
            let at = Point::new(56.0, y);
            let moved = Event::Mouse(mouse::Event::CursorMoved { position: at });
            let action = canvas::Program::update(&fader(now), &mut state, &moved, bounds, mouse::Cursor::Available(at));
            if let Some(v) = action.and_then(|a: Action<u8>| a.into_inner().0) {
                now = v;
                seen.push(v);
            }
        }
        let expected: Vec<u8> = (151..=220).filter(|v| !matches!(v, 189 | 190 | 192 | 193)).collect();
        assert!(seen.len() > 60);
        assert_eq!(seen, expected[..seen.len()]);
        // The wheel stops at 0 dB too.
        assert_eq!([wheeled_level(190, 1.0), wheeled_level(192, -1.0), wheeled_level(191, 1.0), wheeled_level(1, -1.0)], [191, 191, 194, 0]);
    }

    #[test]
    fn circular_gesture_follows_the_ring() {
        let full = KNOB_SWEEP.to_radians();
        assert!((sweep_between(0.0, 0.5) - 0.5 / full).abs() < 1e-5);
        // Across the point where angles jump from +180 to -180 degrees.
        assert!((sweep_between(3.1, -3.1) - 0.0831853 / full).abs() < 1e-4);
    }

    #[test]
    fn the_scale_shows_what_the_mixer_sets() {
        let lines = SCALE_STEPS.into_iter().flat_map(|(from, to, step)| (to..=from).step_by(step));
        for db in lines.chain(SCALE.map(|(db, _)| db)) {
            let shown = crate::service::ble_protocol::level_byte_to_db(scale_position(db).round() as u8);
            assert!(if db == SILENCE { shown <= -144.0 } else { (shown - db as f32).abs() < 0.5 }, "{db}: {shown}");
        }
        assert_eq!(scale_position(0).round() as u8, LEVEL_0_DB);
    }
}
