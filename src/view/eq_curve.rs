//! Parametric EQ: every band is a point that is dragged to its frequency and
//! gain. The wheel, or the handles beside the chosen point, change its width.

use super::controls::{eq_off_cover, fineness, held_gain, label, wheel_steps, Held, Pointer, DOUBLE_CLICK};
use super::style;
use super::widgets::format_eq;
use crate::service::ble_protocol as proto;
use iced::{
    mouse,
    widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke},
    Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Peak,
    /// Everything below or above the frequency; these have no width.
    LowShelf,
    HighShelf,
    /// Takes away everything below the frequency and has no gain either.
    LowCut,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub shape: Shape,
    pub hz: u16,
    /// Width as the mixer keeps it, 1..=101.
    pub q: u8,
    /// 0..=127 with 64 = 0 dB.
    pub gain: u8,
    /// Where the frequency can go.
    pub range: (u16, u16),
    pub off: bool,
}

const FLAT: u8 = 64;
const Q_MIN: u8 = 1;
const Q_MAX: u8 = 101;
const LOWEST: f32 = 20.0;
const HIGHEST: f32 = 20_000.0;
const MAX_DB: f32 = 15.0;
const SAMPLE_RATE: f32 = 48_000.0;

fn gain_db(gain: u8) -> f32 {
    (proto::eq_cc_to_byte(gain) as f32 - 127.0) / 127.0 * MAX_DB
}

impl Band {
    /// How much this band changes the frequency `hz`, in decibels. The usual
    /// digital filters; the mixer's own may differ a little.
    fn response(&self, hz: f32) -> f32 {
        let db = gain_db(self.gain);
        if self.off || (db == 0.0 && self.shape != Shape::LowCut) {
            return 0.0;
        }
        let a = 10f32.powf(db / 40.0);
        let turn = std::f32::consts::TAU / SAMPLE_RATE;
        let (sin, cos) = (turn * self.hz as f32).sin_cos();
        let q = if self.shape == Shape::Peak { proto::q_byte_to_value(self.q).max(0.1) } else { std::f32::consts::FRAC_1_SQRT_2 };
        let alpha = sin / (2.0 * q);
        let root = 2.0 * a.sqrt() * alpha;
        let shelf = |cos: f32, side: f32| {
            let (up, down) = (a + 1.0, a - 1.0);
            (
                [a * (up - down * cos + root), side * 2.0 * a * (down - up * cos), a * (up - down * cos - root)],
                [up + down * cos + root, side * -2.0 * (down + up * cos), up + down * cos - root],
            )
        };
        let (b, d) = match self.shape {
            Shape::Peak => ([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a]),
            Shape::LowShelf => shelf(cos, 1.0),
            Shape::LowCut => {
                let up = 1.0 + cos;
                ([up / 2.0, -up, up / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
            }
            // The same filter seen from the other end of the scale.
            Shape::HighShelf => shelf(-cos, -1.0),
        };
        let w = turn * hz;
        let size = |c: [f32; 3]| {
            let re = c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos();
            let im = c[1] * w.sin() + c[2] * (2.0 * w).sin();
            re * re + im * im
        };
        10.0 * (size(b).max(1e-12) / size(d).max(1e-12)).log10()
    }
}

pub struct EqCurve<F> {
    bands: Vec<Band>,
    /// The whole EQ is off: nothing can be dragged.
    off: bool,
    on_change: F,
}

/// `on_change` gets the band and its new frequency, width and gain.
pub fn eq_curve<'a, M: 'a, F>(bands: Vec<Band>, off: bool, on_change: F) -> Element<'a, M>
where
    F: Fn(usize, u16, u8, u8) -> M + 'a,
{
    canvas::Canvas::new(EqCurve { bands, off, on_change }).width(Length::Fill).height(Length::Fill).into()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Grab {
    Point,
    /// A width handle: -1.0 left of the point, 1.0 right of it.
    Width(f32),
}

#[derive(Default)]
pub struct State {
    held: Option<Held>,
    grab: Option<Grab>,
    /// The band last touched; it shows its handles.
    chosen: Option<usize>,
    pressed: Point,
    /// Where the point, or the width as 0.0 ..= 1.0, was when the drag began.
    start: Point,
    start_width: f32,
    start_gain: u8,
    dragging: bool,
    last_click: Option<(usize, Instant)>,
}

const RADIUS: f32 = 13.0;
/// Fingers are not exact.
const REACH: f32 = 30.0;
/// A click that trembles is not a drag.
const DEAD_ZONE: f32 = 4.0;
const HANDLE_GAP: f32 = RADIUS + 17.0;
const HANDLE_REACH: Size = Size::new(24.0, 30.0);

/// 1.0 is the widest. Even steps for the ear, not for the number.
fn q_to_width(q: u8) -> f32 {
    let ln = |q: u8| proto::q_byte_to_value(q.clamp(Q_MIN, Q_MAX)).ln();
    (ln(Q_MAX) - ln(q)) / (ln(Q_MAX) - ln(Q_MIN))
}

fn width_to_q(width: f32) -> u8 {
    let (narrow, wide) = (proto::q_byte_to_value(Q_MAX), proto::q_byte_to_value(Q_MIN));
    let q = narrow * (wide / narrow).powf(width.clamp(0.0, 1.0));
    ((q - wide) * 10.0 + Q_MIN as f32).round().clamp(Q_MIN as f32, Q_MAX as f32) as u8
}

fn hz_to_x(size: Size, hz: f32) -> f32 {
    (hz / LOWEST).ln() / (HIGHEST / LOWEST).ln() * size.width
}

fn x_to_hz(size: Size, x: f32) -> f32 {
    LOWEST * (HIGHEST / LOWEST).powf(x / size.width)
}

fn half_height(size: Size) -> f32 {
    (size.height / 2.0 - RADIUS - 4.0).max(1.0)
}

fn db_to_y(size: Size, db: f32) -> f32 {
    size.height / 2.0 - db / MAX_DB * half_height(size)
}

fn y_to_gain(size: Size, y: f32) -> u8 {
    let part = (size.height / 2.0 - y) / half_height(size);
    // The two halves differ by one step, with 0 dB in the middle.
    let steps = if part < 0.0 { FLAT as f32 } else { (127 - FLAT) as f32 };
    (FLAT as f32 + part.clamp(-1.0, 1.0) * steps).round() as u8
}

fn handle_travel(size: Size) -> f32 {
    (size.width * 0.12).min(110.0)
}

impl<F> EqCurve<F> {
    fn point(&self, size: Size, band: usize) -> Point {
        let b = &self.bands[band];
        Point::new(hz_to_x(size, b.hz as f32), db_to_y(size, gain_db(b.gain)))
    }

    /// The handles of a band that fit into the graph.
    fn handles(&self, size: Size, band: usize) -> impl Iterator<Item = (f32, Point)> {
        let at = self.point(size, band);
        let away = HANDLE_GAP + q_to_width(self.bands[band].q) * handle_travel(size);
        let peak = self.bands[band].shape == Shape::Peak;
        [-1.0, 1.0]
            .into_iter()
            .map(move |side| (side, Point::new(at.x + side * away, at.y)))
            .filter(move |(_, p)| peak && (4.0..=size.width - 4.0).contains(&p.x))
    }

    fn nearest(&self, size: Size, p: Point, chosen: Option<usize>) -> Option<(usize, f32)> {
        (0..self.bands.len())
            .map(|band| (band, self.point(size, band).distance(p)))
            .filter(|(_, d)| *d <= REACH)
            // Of points on top of each other the chosen one is on top.
            .min_by(|a, b| a.1.total_cmp(&b.1).then((chosen != Some(a.0)).cmp(&(chosen != Some(b.0)))))
    }

    fn grab(&self, size: Size, p: Point, chosen: Option<usize>) -> Option<(usize, Grab)> {
        let nearest = self.nearest(size, p, chosen);
        let handle = chosen.filter(|band| *band < self.bands.len()).and_then(|band| {
            self.handles(size, band)
                .find(|(_, h)| (h.x - p.x).abs() <= HANDLE_REACH.width && (h.y - p.y).abs() <= HANDLE_REACH.height)
                .filter(|(_, h)| nearest.is_none_or(|(_, d)| h.distance(p) < d))
                .map(|(side, _)| (band, Grab::Width(side)))
        });
        handle.or(nearest.map(|(band, _)| (band, Grab::Point)))
    }

    fn change<M>(&self, band: usize, hz: u16, q: u8, gain: u8) -> Option<Action<M>>
    where
        F: Fn(usize, u16, u8, u8) -> M,
    {
        let b = &self.bands[band];
        Some(if (hz, q, gain) == (b.hz, b.q, b.gain) {
            Action::capture()
        } else {
            Action::publish((self.on_change)(band, hz, q, gain)).and_capture()
        })
    }
}

impl<M, F> canvas::Program<M> for EqCurve<F>
where
    F: Fn(usize, u16, u8, u8) -> M,
{
    type State = State;

    fn update(&self, state: &mut State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        if self.off {
            *state = State::default();
            return None;
        }
        let size = bounds.size();
        match Pointer::read(state.held, event, bounds, cursor) {
            Some(Pointer::Press(held, p)) => {
                let (band, grab) = self.grab(size, p, state.chosen)?;
                let now = Instant::now();
                let double = grab == Grab::Point
                    && state.last_click.is_some_and(|(b, at)| b == band && now.duration_since(at) < DOUBLE_CLICK);
                state.chosen = Some(band);
                state.last_click = (grab == Grab::Point && !double).then_some((band, now));
                let b = &self.bands[band];
                if double {
                    return self.change(band, b.hz, b.q, FLAT);
                }
                state.held = Some(held);
                state.grab = Some(grab);
                state.pressed = p;
                state.start = self.point(size, band);
                state.start_width = q_to_width(b.q);
                state.start_gain = b.gain;
                state.dragging = false;
                Some(Action::request_redraw().and_capture())
            }
            Some(Pointer::Move(p)) => {
                let band = state.chosen.filter(|b| *b < self.bands.len())?;
                if !state.dragging {
                    if p.distance(state.pressed) < DEAD_ZONE {
                        return Some(Action::capture());
                    }
                    state.dragging = true;
                    state.last_click = None;
                    // Start from here, so that nothing jumps.
                    state.pressed = p;
                }
                let moved = (p - state.pressed) * fineness();
                let b = &self.bands[band];
                match state.grab? {
                    Grab::Point => {
                        let to = state.start + moved;
                        let hz = x_to_hz(size, to.x).round().clamp(b.range.0 as f32, b.range.1 as f32) as u16;
                        // Only sideways: keep what rounding would change.
                        let hz = if moved.x == 0.0 { b.hz } else { hz };
                        if b.shape == Shape::LowCut {
                            return self.change(band, hz, b.q, b.gain);
                        }
                        // Nor does a drag to the side bring a gain close to 0 dB there.
                        let gain = if moved.y.abs() < DEAD_ZONE && held_gain(state.start_gain) == FLAT {
                            state.start_gain
                        } else {
                            held_gain(y_to_gain(size, to.y))
                        };
                        self.change(band, hz, b.q, gain)
                    }
                    Grab::Width(side) => {
                        self.change(band, b.hz, width_to_q(state.start_width + side * moved.x / handle_travel(size)), b.gain)
                    }
                }
            }
            Some(Pointer::Release) => {
                state.held = None;
                state.grab = None;
                Some(Action::request_redraw().and_capture())
            }
            None => match event {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                    let p = cursor.position_in(bounds)?;
                    let band = self.nearest(size, p, state.chosen).map(|(b, _)| b).or(state.chosen).filter(|b| *b < self.bands.len())?;
                    let b = &self.bands[band];
                    if b.shape != Shape::Peak {
                        return None;
                    }
                    state.chosen = Some(band);
                    let step = (b.q as f32 / 12.0).max(1.0);
                    let q = (b.q as f32 + wheel_steps(delta) * step).round().clamp(Q_MIN as f32, Q_MAX as f32) as u8;
                    self.change(band, b.hz, q, b.gain)
                }
                _ => None,
            },
        }
    }

    fn draw(&self, state: &State, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.size();
        let chosen = state.chosen.filter(|b| *b < self.bands.len());
        let shade = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size.height))
            .add_stop(0.0, Color::from_rgb8(0x3E, 0x3E, 0x3E))
            .add_stop(1.0, Color::from_rgb8(0x26, 0x26, 0x24));
        frame.fill_rectangle(Point::ORIGIN, size, canvas::Gradient::Linear(shade));

        // Where the held point can go.
        let narrow = |band: usize| self.bands[band].range != proto::EQ_RANGE;
        if let (Some(band), Some(Grab::Point)) = (chosen.filter(|b| narrow(*b)), state.grab) {
            let (low, high) = self.bands[band].range;
            let (from, to) = (hz_to_x(size, low as f32), hz_to_x(size, high as f32));
            frame.fill_rectangle(Point::new(from, 0.0), Size::new(to - from, size.height), Color { a: 0.08, ..style::ACCENT_YELLOW });
        }

        // Grid.
        let thin = Color { a: 0.10, ..style::WHITE };
        let strong = Color { a: 0.22, ..style::WHITE };
        for decade in [10.0, 100.0, 1000.0, 10_000.0] {
            for n in 1..10 {
                let hz = decade * n as f32;
                if hz <= LOWEST || hz >= HIGHEST {
                    continue;
                }
                let x = hz_to_x(size, hz);
                let color = if n == 1 { strong } else { thin };
                frame.fill_rectangle(Point::new(x - 0.5, 0.0), Size::new(1.0, size.height), color);
                if matches!(n, 1 | 2 | 5) {
                    let caption = if hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") };
                    label(&mut frame, caption, Point::new(x, size.height - 9.0), 11.0, style::DIM_TEXT);
                }
            }
        }
        for db in [-10.0, -5.0, 5.0, 10.0] {
            let y = db_to_y(size, db);
            frame.fill_rectangle(Point::new(0.0, y - 0.5), Size::new(size.width, 1.0), thin);
            if db.abs() > 6.0 {
                label(&mut frame, format!("{db:+}"), Point::new(15.0, y), 11.0, style::DIM_TEXT);
            }
        }
        let zero = db_to_y(size, 0.0);
        frame.fill_rectangle(Point::new(0.0, zero - 0.5), Size::new(size.width, 1.0), Color { a: 0.55, ..style::WHITE });

        // What the chosen band does on its own, and all of them together.
        let trace = |bands: &[Band]| -> Vec<Point> {
            let steps = (size.width / 3.0).ceil().max(1.0) as usize;
            (0..=steps)
                .map(|i| {
                    let x = size.width * i as f32 / steps as f32;
                    let hz = x_to_hz(size, x);
                    let db: f32 = bands.iter().map(|b| b.response(hz)).sum();
                    Point::new(x, db_to_y(size, db).clamp(1.0, size.height - 1.0))
                })
                .collect()
        };
        let area = |points: &[Point]| {
            Path::new(|b| {
                b.move_to(Point::new(0.0, zero));
                points.iter().for_each(|p| b.line_to(*p));
                b.line_to(Point::new(size.width, zero));
                b.close();
            })
        };
        let all = trace(&self.bands);
        frame.fill(&area(&all), Color { a: 0.20, ..style::WHITE });
        if let Some(band) = chosen.filter(|b| self.bands[*b].gain != FLAT || self.bands[*b].shape == Shape::LowCut) {
            frame.fill(&area(&trace(&self.bands[band..=band])), Color { a: 0.28, ..style::ACCENT_YELLOW });
        }
        let line = Path::new(|b| {
            b.move_to(all[0]);
            all[1..].iter().for_each(|p| b.line_to(*p));
        });
        frame.stroke(&line, Stroke::default().with_color(style::OFF_WHITE).with_width(2.0));
        frame.stroke(&Path::rectangle(Point::ORIGIN, size), Stroke::default().with_color(style::BLACK).with_width(2.0));

        // Width handles, under the points.
        if let Some(band) = chosen {
            let at = self.point(size, band);
            for (_, p) in self.handles(size, band) {
                let (from, to) = (p.x.min(at.x), p.x.max(at.x));
                frame.fill_rectangle(Point::new(from, at.y - 1.0), Size::new(to - from, 2.0), style::ACCENT_YELLOW);
                let grip = Path::rounded_rectangle(Point::new(p.x - 4.0, p.y - 13.0), Size::new(8.0, 26.0), 4.0.into());
                frame.fill(&grip, style::ACCENT_YELLOW);
                frame.stroke(&grip, Stroke::default().with_color(style::BLACK).with_width(1.0));
            }
        }

        // The chosen point comes last, on top of the others.
        let mut order: Vec<usize> = (0..self.bands.len()).collect();
        order.sort_by_key(|band| Some(*band) == chosen);
        for band in order {
            let p = self.point(size, band);
            let (fill, ink) = match (self.bands[band].off, Some(band) == chosen) {
                (true, _) => (style::MENU_ITEM, style::UNSYNCED),
                (false, true) => (style::ACCENT_YELLOW, style::BLACK),
                (false, false) => (style::OFF_WHITE, style::BLACK),
            };
            frame.fill(&Path::circle(p, RADIUS + 1.5), Color::from_rgb8(0x18, 0x18, 0x18));
            frame.fill(&Path::circle(p, RADIUS), fill);
            label(&mut frame, (band + 1).to_string(), p, 14.0, ink);
        }

        if self.off {
            eq_off_cover(&mut frame);
        }
        // The values, where neither the hand nor the edge hides them.
        if let (Some(band), Some(_)) = (chosen, state.held) {
            let b = &self.bands[band];
            let mut words = match b.shape {
                Shape::LowCut => format!("{}   {} Hz", crate::lang::t("LOW CUT"), b.hz),
                _ => format!("{} Hz   {}", b.hz, format_eq(b.gain)),
            };
            if b.shape == Shape::Peak {
                words += &format!("   Q {:.1}", proto::q_byte_to_value(b.q));
            }
            let at = self.point(size, band);
            let room = Size::new(words.chars().count() as f32 * 7.6 + 16.0, 24.0);
            let above = at.y - 56.0;
            let y = if above > 2.0 { above } else { at.y + 32.0 };
            let x = (at.x - room.width / 2.0).min(size.width - room.width - 4.0).max(4.0);
            frame.fill(&Path::rounded_rectangle(Point::new(x, y), room, 4.0.into()), Color { a: 0.85, ..style::BLACK });
            label(&mut frame, words, Point::new(x, y) + Vector::new(room.width / 2.0, room.height / 2.0), 14.0, style::WHITE);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.off {
            return mouse::Interaction::default();
        }
        let grab = state.grab.or_else(|| self.grab(bounds.size(), cursor.position_in(bounds)?, state.chosen).map(|(_, g)| g));
        match grab {
            Some(Grab::Width(_)) => mouse::Interaction::ResizingHorizontally,
            Some(Grab::Point) if state.held.is_some() => mouse::Interaction::Grabbing,
            Some(Grab::Point) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::touch::{self, Finger};

    fn band(shape: Shape, hz: u16, gain: u8) -> Band {
        Band { shape, hz, q: 8, gain, range: (20, 18_000), off: false }
    }

    #[test]
    fn the_curve_does_what_the_band_says() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.15;
        for gain in [0, 40, 64, 90, 127] {
            let db = gain_db(gain);
            let peak = band(Shape::Peak, 1000, gain);
            assert!(near(peak.response(1000.0), db));
            assert!(near(peak.response(25.0), 0.0) && near(peak.response(19_000.0), 0.0));
            let low = band(Shape::LowShelf, 200, gain);
            assert!(near(low.response(20.0), db) && near(low.response(200.0), db / 2.0) && near(low.response(5000.0), 0.0));
            let high = band(Shape::HighShelf, 8000, gain);
            assert!(near(high.response(20_000.0), db), "{} {db}", high.response(20_000.0));
            assert!(near(high.response(8000.0), db / 2.0) && near(high.response(100.0), 0.0));
        }
        let cut = band(Shape::LowCut, 100, 64);
        assert!(near(cut.response(100.0), -3.0) && near(cut.response(50.0), -12.3) && near(cut.response(2000.0), 0.0));
        assert_eq!(Band { off: true, ..cut }.response(50.0), 0.0);
        let narrow = Band { q: 60, ..band(Shape::Peak, 1000, 127) };
        assert!(narrow.response(700.0) < band(Shape::Peak, 1000, 127).response(700.0));
    }

    #[test]
    fn scales_lead_back_to_where_they_came_from() {
        let size = Size::new(900.0, 240.0);
        for q in Q_MIN..=Q_MAX {
            assert_eq!(width_to_q(q_to_width(q)), q);
        }
        for gain in 0..=127 {
            assert!(y_to_gain(size, db_to_y(size, gain_db(gain))).abs_diff(gain) <= 1, "{gain}");
        }
        assert_eq!(y_to_gain(size, size.height / 2.0), FLAT);
        assert_eq!((y_to_gain(size, -50.0), y_to_gain(size, 500.0)), (127, 0));
        for hz in [20.0, 63.0, 997.0, 18_000.0] {
            assert!((x_to_hz(size, hz_to_x(size, hz)) / hz - 1.0).abs() < 0.001);
        }
    }

    /// A graph with a shelf at 100 Hz and a peak at 1 kHz, driven by a finger.
    fn play(events: &[(u8, Point)]) -> Vec<(usize, u16, u8, u8)> {
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(900.0, 240.0));
        let mut bands = vec![band(Shape::LowShelf, 100, 64), Band { range: (707, 1414), ..band(Shape::Peak, 1000, 64) }];
        let (mut state, mut sent) = (State::default(), vec![]);
        for (kind, p) in events {
            let position = *p + Vector::new(bounds.x, bounds.y);
            let id = Finger(1);
            let event = Event::Touch(match kind {
                0 => touch::Event::FingerPressed { id, position },
                1 => touch::Event::FingerMoved { id, position },
                _ => touch::Event::FingerLifted { id, position },
            });
            let graph = EqCurve { bands: bands.clone(), off: false, on_change: |band, hz, q, gain| (band, hz, q, gain) };
            let action = canvas::Program::update(&graph, &mut state, &event, bounds, mouse::Cursor::Available(position));
            if let Some(change) = action.and_then(|a| a.into_inner().0) {
                (bands[change.0].hz, bands[change.0].q, bands[change.0].gain) = (change.1, change.2, change.3);
                sent.push(change);
            }
        }
        sent
    }

    #[test]
    fn a_finger_moves_a_point_and_its_width() {
        let size = Size::new(900.0, 240.0);
        let at = Point::new(hz_to_x(size, 1000.0), 120.0);
        let to = |x: f32, y: f32| at + Vector::new(x, y);
        // Beside every point nothing happens.
        assert!(play(&[(0, to(-150.0, 60.0)), (1, to(-100.0, 0.0)), (2, at)]).is_empty());
        // A trembling tap changes nothing, two of them set 0 dB.
        assert!(play(&[(0, at), (1, to(2.0, 1.0)), (2, at)]).is_empty());
        let sent = play(&[(0, at), (1, to(5.0, 0.0)), (1, to(5.0, -60.0)), (2, at)]);
        let &(band, hz, q, gain) = sent.last().unwrap();
        assert_eq!((band, hz, q), (1, 1000, 8));
        assert!(gain > 90);
        let up = [(0, at), (1, to(5.0, 0.0)), (1, to(5.0, -60.0)), (2, at)];
        let twice = [(0, to(0.0, -60.0)), (2, to(0.0, -60.0)), (0, to(0.0, -60.0))];
        assert_eq!(play(&[up.as_slice(), &twice].concat()).last(), Some(&(1, 1000, 8, 64)));
        // Coming back it rests at 0 dB, a little early.
        let sent = play(&[(0, at), (1, to(0.0, -5.0)), (1, to(0.0, -65.0)), (1, to(0.0, -8.0))]);
        assert_eq!(sent.last().unwrap().3, FLAT);
        // Sideways it stops at the end of its range.
        let sent = play(&[(0, at), (1, to(5.0, 0.0)), (1, to(300.0, 0.0))]);
        assert_eq!(sent.last(), Some(&(1, 1414, 8, 64)));
        // The handle appears after a tap; pulling it out makes the band wider.
        let away = HANDLE_GAP + q_to_width(8) * handle_travel(size);
        let sent = play(&[(0, at), (2, at), (0, to(away, 0.0)), (1, to(away + 5.0, 0.0)), (1, to(away + 25.0, 0.0))]);
        let &(band, hz, q, gain) = sent.last().unwrap();
        assert_eq!((band, hz, gain), (1, 1000, 64));
        assert!(q < 8, "{q}");
    }
}
