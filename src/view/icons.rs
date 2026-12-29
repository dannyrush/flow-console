//! Line icons and frame lines drawn like the ones in the FLOW 8 mobile app.

use super::style;
use iced::{
    alignment, mouse,
    widget::canvas::{self, Frame, Geometry, LineCap, LineJoin, Path, Stroke},
    Color, Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Icon {
    Gear,
    Bluetooth,
    /// The USB trident, a divider and the Bluetooth rune.
    UsbBluetooth,
    Speaker,
    /// Headphones.
    Phones,
    Fx,
    Back,
    Close,
    Pencil,
    /// A bump, for a normal EQ band, and the slope of a low cut.
    Peak,
    LowCut,
    /// Three faders, for the outputs that stand next to MAIN.
    Faders,
    /// A closed padlock.
    Lock,
    /// Nine squares.
    Grid,
}

struct IconCanvas {
    icon: Icon,
    color: Color,
}

pub fn icon<'a, M: 'a>(icon: Icon, width: f32, height: f32, color: Color) -> Element<'a, M> {
    canvas::Canvas::new(IconCanvas { icon, color })
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

fn polyline(points: &[(f32, f32)], at: impl Fn(f32, f32) -> Point) -> Path {
    Path::new(|b| {
        for (i, (x, y)) in points.iter().enumerate() {
            if i == 0 {
                b.move_to(at(*x, *y));
            } else {
                b.line_to(at(*x, *y));
            }
        }
    })
}

/// Bluetooth rune centred on `c`, `h` tall.
fn bluetooth(frame: &mut Frame, c: Point, h: f32, color: Color, width: f32) {
    let at = |x: f32, y: f32| Point::new(c.x + x * h, c.y + y * h);
    let rune = polyline(
        &[(-0.27, -0.25), (0.27, 0.25), (0.0, 0.5), (0.0, -0.5), (0.27, -0.25), (-0.27, 0.25)],
        at,
    );
    frame.stroke(
        &rune,
        Stroke::default().with_color(color).with_width(width).with_line_join(LineJoin::Round).with_line_cap(LineCap::Round),
    );
}

/// USB trident centred on `c`, `h` tall.
fn usb(frame: &mut Frame, c: Point, h: f32, color: Color, width: f32) {
    let at = |x: f32, y: f32| Point::new(c.x + x * h, c.y + y * h);
    let stroke = Stroke::default().with_color(color).with_width(width).with_line_join(LineJoin::Round);
    frame.stroke(&polyline(&[(0.0, 0.4), (0.0, -0.36)], at), stroke);
    frame.stroke(&polyline(&[(0.0, 0.24), (-0.24, 0.08), (-0.24, -0.08)], at), stroke);
    frame.stroke(&polyline(&[(0.0, 0.12), (0.24, -0.02), (0.24, -0.18)], at), stroke);
    frame.fill(&Path::circle(at(0.0, 0.41), h * 0.095), color);
    frame.fill(&Path::circle(at(-0.24, -0.1), h * 0.075), color);
    frame.fill_rectangle(at(0.17, -0.27), Size::new(h * 0.14, h * 0.14), color);
    frame.fill(&polyline(&[(0.0, -0.52), (0.1, -0.33), (-0.1, -0.33)], at), color);
}

impl<M> canvas::Program<M> for IconCanvas {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = frame.center();
        let (w, h) = (bounds.width, bounds.height);
        let s = w.min(h);
        let at = |x: f32, y: f32| Point::new(c.x + x * s, c.y + y * s);
        let line = |width: f32| {
            Stroke::default()
                .with_color(self.color)
                .with_width(width)
                .with_line_join(LineJoin::Round)
                .with_line_cap(LineCap::Round)
        };
        match self.icon {
            Icon::Grid => {
                for i in 0..9 {
                    let (col, row) = ((i % 3) as f32, (i / 3) as f32);
                    let side = s * 0.26;
                    let corner = at(-0.5 + col * 0.37, -0.5 + row * 0.37);
                    frame.fill_rectangle(corner, Size::new(side, side), self.color);
                }
            }
            Icon::Lock => {
                let shackle = Path::new(|b| {
                    b.move_to(at(-0.2, 0.0));
                    b.line_to(at(-0.2, -0.2));
                    b.arc(canvas::path::Arc {
                        center: at(0.0, -0.2),
                        radius: s * 0.2,
                        start_angle: iced::Radians(std::f32::consts::PI),
                        end_angle: iced::Radians(std::f32::consts::TAU),
                    });
                    b.line_to(at(0.2, 0.0));
                });
                frame.stroke(&shackle, line(s * 0.1));
                frame.fill(&Path::rounded_rectangle(at(-0.36, -0.03), Size::new(s * 0.72, s * 0.5), (s * 0.07).into()), self.color);
            }
            Icon::Gear => {
                let teeth = 8;
                let outline = Path::new(|b| {
                    let step = std::f32::consts::TAU / teeth as f32;
                    for i in 0..teeth {
                        let a = i as f32 * step;
                        for (j, (da, r)) in [(-0.33, 0.37), (-0.2, 0.49), (0.2, 0.49), (0.33, 0.37)].iter().enumerate() {
                            let t = a + da * step;
                            let p = at(t.cos() * r, t.sin() * r);
                            if i == 0 && j == 0 {
                                b.move_to(p);
                            } else {
                                b.line_to(p);
                            }
                        }
                    }
                    b.close();
                });
                frame.fill(&outline, self.color);
                frame.fill(&Path::circle(c, s * 0.24), style::SIDEBAR_BG);
            }
            Icon::Bluetooth => bluetooth(&mut frame, c, s * 0.9, self.color, (s * 0.09).max(1.4)),
            Icon::UsbBluetooth => {
                let size = h * 0.92;
                let width = (h * 0.07).max(1.4);
                let gap = (w * 0.32).min(h * 1.15);
                usb(&mut frame, Point::new(c.x - gap, c.y), size, self.color, width);
                frame.fill_rectangle(Point::new(c.x - 1.0, c.y - size / 2.0), Size::new(2.0, size), self.color);
                bluetooth(&mut frame, Point::new(c.x + gap, c.y), size, self.color, width);
            }
            Icon::Speaker => {
                let size = Size::new(h * 0.64, h * 0.96);
                let top_left = Point::new(c.x - size.width / 2.0, c.y - size.height / 2.0);
                frame.stroke(&Path::rounded_rectangle(top_left, size, (h * 0.05).into()), line(h * 0.05));
                frame.stroke(&Path::circle(Point::new(c.x, c.y - h * 0.26), h * 0.07), line(h * 0.045));
                let woofer = Point::new(c.x, c.y + h * 0.13);
                frame.stroke(&Path::circle(woofer, h * 0.2), line(h * 0.05));
                frame.stroke(&Path::circle(woofer, h * 0.05), line(h * 0.045));
            }
            Icon::Phones => {
                // Headband with an ear cup at each end.
                let r = h * 0.36;
                let band = Path::new(|b| {
                    b.move_to(Point::new(c.x - r, c.y + h * 0.16));
                    b.arc(canvas::path::Arc {
                        center: Point::new(c.x, c.y - h * 0.02),
                        radius: r,
                        start_angle: iced::Radians(std::f32::consts::PI),
                        end_angle: iced::Radians(std::f32::consts::TAU),
                    });
                    b.line_to(Point::new(c.x + r, c.y + h * 0.16));
                });
                frame.stroke(&band, line(h * 0.06));
                let cup = Size::new(h * 0.18, h * 0.34);
                for x in [c.x - r - h * 0.05, c.x + r + h * 0.05 - cup.width] {
                    let path = Path::rounded_rectangle(Point::new(x, c.y + h * 0.08), cup, (h * 0.06).into());
                    frame.fill(&path, self.color);
                }
            }
            Icon::Fx => {
                let at = |x: f32, y: f32| Point::new(c.x + x * h, c.y + y * h);
                let bold = Stroke::default().with_color(self.color).with_width(h * 0.13).with_line_join(LineJoin::Round);
                frame.stroke(&polyline(&[(-0.68, -0.12), (-0.6, -0.36), (-0.42, -0.43), (0.12, -0.43), (0.62, 0.5)], at), bold);
                frame.stroke(&polyline(&[(-0.4, 0.5), (-0.4, 0.03), (-0.02, 0.03)], at), bold);
                frame.stroke(&polyline(&[(0.6, -0.5), (0.42, -0.16)], at), bold);
                frame.stroke(&polyline(&[(0.24, 0.17), (0.06, 0.5)], at), bold);
            }
            Icon::Back => frame.stroke(&polyline(&[(0.18, -0.42), (-0.18, 0.0), (0.18, 0.42)], at), line(s * 0.1)),
            Icon::Pencil => {
                let shaft = polyline(&[(-0.42, 0.42), (-0.34, 0.14), (0.22, -0.42), (0.42, -0.22), (-0.14, 0.34), (-0.42, 0.42)], at);
                frame.stroke(&shaft, line(s * 0.08));
                frame.stroke(&polyline(&[(0.08, -0.28), (0.28, -0.08)], at), line(s * 0.08));
            }
            Icon::Peak => {
                let bump = [(-0.48, 0.25), (-0.28, 0.2), (-0.12, -0.12), (0.0, -0.3), (0.12, -0.12), (0.28, 0.2), (0.48, 0.25)];
                frame.stroke(&polyline(&bump, at), line(s * 0.1));
            }
            Icon::LowCut => {
                let slope = [(-0.48, 0.35), (-0.28, 0.0), (-0.12, -0.18), (0.06, -0.25), (0.48, -0.25)];
                frame.stroke(&polyline(&slope, at), line(s * 0.1));
            }
            Icon::Faders => {
                for (x, y) in [(-0.34, 0.16), (0.0, -0.18), (0.34, 0.06)] {
                    frame.stroke(&polyline(&[(x, -0.44), (x, 0.44)], at), line(s * 0.07));
                    frame.stroke(&polyline(&[(x - 0.12, y), (x + 0.12, y)], at), line(s * 0.18));
                }
            }
            Icon::Close => {
                frame.stroke(&polyline(&[(-0.4, -0.4), (0.4, 0.4)], at), line(s * 0.11));
                frame.stroke(&polyline(&[(0.4, -0.4), (-0.4, 0.4)], at), line(s * 0.11));
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Text rotated by a quarter turn, like the LEVEL / LIMITER captions.
struct SideText {
    content: String,
    clockwise: bool,
    size: f32,
}

pub fn side_text<'a, M: 'a>(content: &str, clockwise: bool, height: Length) -> Element<'a, M> {
    canvas::Canvas::new(SideText { content: content.to_string(), clockwise, size: 14.0 })
        .width(Length::Fixed(20.0))
        .height(height)
        .into()
}

fn rotated_text(frame: &mut Frame, content: &str, at: Point, clockwise: bool, size: f32) {
    frame.with_save(|frame| {
        frame.translate(Vector::new(at.x, at.y));
        let quarter = std::f32::consts::FRAC_PI_2;
        frame.rotate(if clockwise { quarter } else { -quarter });
        frame.fill_text(canvas::Text {
            content: content.to_string(),
            position: Point::new(0.0, size * style::FONT_DROP),
            color: style::WHITE,
            size: Pixels(size),
            font: style::BOLD,
            align_x: alignment::Horizontal::Center.into(),
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    });
}

impl<M> canvas::Program<M> for SideText {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let c = frame.center();
        rotated_text(&mut frame, &self.content, c, self.clockwise, self.size);
        vec![frame.into_geometry()]
    }
}

/// Thin grey brackets that group controls on the detail pages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bracket {
    /// `[`, optionally interrupted by a rotated caption.
    Left(&'static str),
    /// `]`
    Right,
    /// Line across the top with a caption and corners at all four ends.
    Around(&'static str),
}

pub fn bracket<'a, M: 'a>(kind: Bracket, width: Length, height: Length) -> Element<'a, M> {
    canvas::Canvas::new(kind).width(width).height(height).into()
}

const BRACKET_LINE: f32 = 2.0;
const BRACKET_ARM: f32 = 10.0;

impl<M> canvas::Program<M> for Bracket {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let color = style::BRACKET;
        let mut bar = |x: f32, y: f32, bw: f32, bh: f32| {
            frame.fill_rectangle(Point::new(x, y), Size::new(bw.max(0.0), bh.max(0.0)), color);
        };
        match self {
            Bracket::Left(caption) => {
                let x = w - BRACKET_ARM;
                bar(x, 0.0, BRACKET_ARM, BRACKET_LINE);
                bar(x, h - BRACKET_LINE, BRACKET_ARM, BRACKET_LINE);
                if caption.is_empty() {
                    bar(x, 0.0, BRACKET_LINE, h);
                } else {
                    let half = caption.chars().count() as f32 * 4.6 + 8.0;
                    bar(x, 0.0, BRACKET_LINE, h / 2.0 - half);
                    bar(x, h / 2.0 + half, BRACKET_LINE, h / 2.0 - half);
                    rotated_text(&mut frame, caption, Point::new(x, h / 2.0), false, 14.0);
                }
            }
            Bracket::Right => {
                let x = BRACKET_ARM - BRACKET_LINE;
                bar(0.0, 0.0, BRACKET_ARM, BRACKET_LINE);
                bar(0.0, h - BRACKET_LINE, BRACKET_ARM, BRACKET_LINE);
                bar(x, 0.0, BRACKET_LINE, h);
            }
            Bracket::Around(caption) => {
                let y = 9.0;
                let half = caption.chars().count() as f32 * 4.6 + 12.0;
                bar(0.0, y, w / 2.0 - half, BRACKET_LINE);
                bar(w / 2.0 + half, y, w / 2.0 - half, BRACKET_LINE);
                for x in [0.0, w - BRACKET_LINE] {
                    bar(x, y, BRACKET_LINE, BRACKET_ARM);
                    bar(x, h - BRACKET_ARM, BRACKET_LINE, BRACKET_ARM);
                }
                bar(0.0, h - BRACKET_LINE, BRACKET_ARM, BRACKET_LINE);
                bar(w - BRACKET_ARM, h - BRACKET_LINE, BRACKET_ARM, BRACKET_LINE);
                frame.fill_text(canvas::Text {
                    content: caption.to_string(),
                    position: Point::new(w / 2.0, y + 1.0 + 15.0 * style::FONT_DROP),
                    color: style::WHITE,
                    size: Pixels(15.0),
                    font: style::BOLD,
                    align_x: alignment::Horizontal::Center.into(),
                    align_y: alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }
}
