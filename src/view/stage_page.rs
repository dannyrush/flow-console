//! Knob-based "stage" view: one big knob per input controlling the level sent
//! to the selected bus, where the user placed it, plus tap tempo, the bus
//! master column and the mode for rearranging the knobs.

use super::controls::{Knob, KnobLook};
use super::icons::{icon, Icon};
use super::mixer_page::{is_usb_bt, level_text, master_column, number_label, phones_column, target_level, target_message, type_label};
use super::style::{self, MASTER_WIDTH, PHONES_WIDTH};
use super::top_bar::{centered, centered_in, TOP_BAR_GAP, TOP_BAR_HEIGHT};
use crate::ble_sync::output_for_bus;
use crate::extras::Extra;
use crate::model::{
    flow8::FLOW8Controller,
    message::InterfaceMessage,
    page::{MixTarget, Page},
    prefs::StageLayout,
};
use iced::{
    border::Radius,
    mouse,
    widget::{
        button,
        canvas::{self, Action, Event, Frame, Geometry, Path, Stroke},
        column, container, pin, responsive, row, Space, Stack,
    },
    Border, Center, Element, Fill, Length, Point, Rectangle, Renderer, Size, Theme,
};

const KNOB_MAX: f32 = 230.0;
/// Pointer travel that makes a click a drag.
const DRAG_START: f32 = 4.0;

/// Knob size for an area: the grid of four by two always fits.
fn knob_size(area: Size) -> f32 {
    (area.width / 4.0 - 10.0).min(area.height / 2.0 - 8.0).clamp(60.0, KNOB_MAX)
}

/// Centre of a knob, kept inside the area.
fn centre(place: [f32; 2], d: f32, area: Size) -> Point {
    let fit = |fraction: f32, room: f32| (fraction * room).clamp(d / 2.0, (room - d / 2.0).max(d / 2.0));
    Point::new(fit(place[0], area.width), fit(place[1], area.height))
}

fn overlapping(layout: &StageLayout, area: Size) -> bool {
    let d = knob_size(area);
    let centres = layout.map(|p| centre(p, d, area));
    (0..centres.len()).any(|a| (0..a).any(|b| centres[a].distance(centres[b]) < d - 2.0))
}

pub fn view_stage(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let editing = controller.extras.stage.is_some();
    let board = container(responsive(move |area| board(controller, area)))
        .padding(12)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style {
            border: Border { color: style::STRIP_DARK, width: 3.0, radius: Radius::from(4.0) },
            ..container::Style::default()
        });
    row![
        container(board).padding(12).width(Fill).height(Fill).style(style::bg(style::STRIP_LIGHT)),
        if editing { align_column() } else { row![master_column(controller), phones_column(controller)].into() }
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Replaces the top bar while the knobs are being arranged.
pub fn edit_bar<'a>() -> Element<'a, InterfaceMessage> {
    column![
        container(centered_in("DRAG ELEMENTS TO REARRANGE. TAP TO EDIT.", 17.0, style::WHITE))
            .width(Fill)
            .height(Length::Fixed(TOP_BAR_HEIGHT))
            .style(style::bg(style::TOPBAR_BG)),
        container(Space::new().height(TOP_BAR_GAP)).width(Fill).style(style::bg(style::APP_BG)),
    ]
    .into()
}

fn align_column<'a>() -> Element<'a, InterfaceMessage> {
    let face = column![icon(Icon::Grid, 54.0, 54.0, style::WHITE), container(centered("GRID ALIGN", 15.0)).height(24)]
        .spacing(10)
        .align_x(Center);
    let align = button(container(face).center(Fill))
        .on_press(InterfaceMessage::Extra(Extra::StageGrid))
        .width(Fill)
        .height(150)
        .padding(0)
        .style(style::ghost(style::MASTER_BG, style::WHITE));
    container(align).width(Length::Fixed(MASTER_WIDTH + PHONES_WIDTH)).center_y(Fill).style(style::bg(style::MASTER_BG)).into()
}

fn board(controller: &FLOW8Controller, area: Size) -> Element<'_, InterfaceMessage> {
    let d = knob_size(area);
    let layout = controller.extras.stage.unwrap_or(controller.extras.prefs.stage_layout);
    let mut layers = Stack::new().width(Fill).height(Fill);
    for (i, place) in layout.into_iter().enumerate() {
        let at = centre(place, d, area);
        let knob = container(knob(controller, i)).width(d).height(d);
        layers = layers.push(pin(knob).x(at.x - d / 2.0).y(at.y - d / 2.0).width(Fill).height(Fill));
    }
    let editing = controller.extras.stage.is_some();
    if editing {
        layers = layers.push(canvas::Canvas::new(Editor { layout, d }).width(Fill).height(Fill));
    }

    // In the corners the default grid leaves free.
    let width = (area.width / 4.0 - d / 2.0 - 8.0).clamp(66.0, 130.0);
    let framed = |label: String, message: Option<InterfaceMessage>, background, rim, color| {
        button(centered(label, 12.0)).on_press_maybe(message).width(width).height(40).padding(0).style(
            move |theme: &Theme, status| {
                let mut s = style::solid(background, color)(theme, status);
                s.border = Border { color: rim, width: 2.0, radius: Radius::from(4.0) };
                s
            },
        )
    };
    // Tap tempo drives FX 2, so it lights up in the effect colours there.
    let fx = matches!(controller.mix_target, MixTarget::Fx1 | MixTarget::Fx2);
    let tap = framed(
        format!("{} BPM", controller.extras.global.fx_tempo),
        (!editing).then_some(InterfaceMessage::TapTempo),
        if fx { style::FX_PURPLE } else { style::MENU_ITEM },
        style::STRIP_TEXT,
        style::WHITE,
    );
    let brown = iced::Color::from_rgb8(0x7A, 0x52, 0x08);
    let done = framed(
        if !editing {
            "EDIT".into()
        } else if overlapping(&layout, area) {
            "OVERLAP".into()
        } else {
            "DONE".into()
        },
        if !editing {
            Some(InterfaceMessage::Extra(Extra::StageEdit))
        } else {
            (!overlapping(&layout, area)).then_some(InterfaceMessage::Extra(Extra::StageDone))
        },
        match (editing, overlapping(&layout, area)) {
            (false, _) => style::ACCENT_YELLOW,
            (true, false) => style::EDIT_GREEN,
            (true, true) => style::MUTE_RED,
        },
        if editing { style::STRIP_TEXT } else { brown },
        style::BLACK,
    );
    let tap = super::widgets::hint(tap, "Tap here in time to set the tempo of FX 2");
    layers
        .push(column![Space::new().height(Fill), row![tap, Space::new().width(Fill), done]])
        .into()
}

fn knob(controller: &FLOW8Controller, i: usize) -> Element<'_, InterfaceMessage> {
    let target = controller.mix_target;
    let ch = &controller.channels[i];
    let (value, _) = target_level(ch, target);
    let exact = controller.exact_level(ch.id, output_for_bus(target.bus_index()), value);
    let usb = is_usb_bt(ch);
    let look = KnobLook {
        disc: if usb { style::USB_BT_BLUE } else { style::PANEL_BG },
        track: style::BLACK,
        detail: if !controller.extras.input_active(i) {
            "INACTIVE".into()
        } else if controller.extras.prefs.show_decibel {
            level_text(value, exact)
        } else {
            String::new()
        },
        foot: if usb { "BT/USB".into() } else { number_label(ch) },
    };
    let name = if ch.name.is_empty() { type_label(ch).to_string() } else { ch.name.clone() };
    Knob::level(value, exact, name, target_message(target, ch.id))
        .look(look)
        .meter(controller.meters.channels[i])
        .reduction(controller.meters.reduction[i])
        .clip(controller.meters.dynamics(i).clip)
        .view(KNOB_MAX)
}

/// Lies over the knobs while they are arranged: drags them and marks them green.
struct Editor {
    layout: StageLayout,
    d: f32,
}

struct Grab {
    knob: usize,
    /// From the pointer to the centre of the knob.
    offset: iced::Vector,
    start: Point,
    moved: bool,
}

impl Editor {
    fn knob_at(&self, p: Point, area: Size) -> Option<usize> {
        // The last one is drawn on top.
        (0..self.layout.len()).rev().find(|&i| centre(self.layout[i], self.d, area).distance(p) <= self.d / 2.0)
    }
}

impl canvas::Program<InterfaceMessage> for Editor {
    type State = Option<Grab>;

    fn update(&self, state: &mut Option<Grab>, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<InterfaceMessage>> {
        let area = bounds.size();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                *state = self.knob_at(p, area).map(|knob| Grab {
                    knob,
                    offset: centre(self.layout[knob], self.d, area) - p,
                    start: p,
                    moved: false,
                });
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let grab = state.as_mut()?;
                let p = cursor.position()? - iced::Vector::new(bounds.x, bounds.y);
                grab.moved |= p.distance(grab.start) > DRAG_START;
                if !grab.moved {
                    return Some(Action::capture());
                }
                let to = p + grab.offset;
                let to = centre([to.x / area.width, to.y / area.height], self.d, area);
                let place = [(to.x / area.width).clamp(0.0, 1.0), (to.y / area.height).clamp(0.0, 1.0)];
                Some(Action::publish(InterfaceMessage::Extra(Extra::StageMove(grab.knob, place))).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let grab = state.take()?;
                Some(if grab.moved {
                    Action::capture()
                } else {
                    Action::publish(InterfaceMessage::NavigateTo(Page::Channel(grab.knob as u8))).and_capture()
                })
            }
            Event::Mouse(mouse::Event::WheelScrolled { .. }) if cursor.is_over(bounds) => Some(Action::capture()),
            _ => None,
        }
    }

    fn draw(&self, _: &Option<Grab>, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for place in self.layout {
            let ring = Path::circle(centre(place, self.d, bounds.size()), self.d / 2.0 - 2.0);
            frame.stroke(&ring, Stroke::default().with_color(style::EDIT_GREEN).with_width(4.0));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &Option<Grab>, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.position_in(bounds).is_some_and(|p| self.knob_at(p, bounds.size()).is_some()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::prefs::STAGE_GRID;

    #[test]
    fn the_grid_never_overlaps() {
        for (w, h) in [(640.0, 370.0), (900.0, 560.0), (1700.0, 880.0), (700.0, 1200.0)] {
            assert!(!overlapping(&STAGE_GRID, Size::new(w, h)), "{w}x{h}");
        }
        let mut layout = STAGE_GRID;
        layout[0] = layout[1];
        assert!(overlapping(&layout, Size::new(900.0, 560.0)));
    }

    #[test]
    fn knobs_stay_inside() {
        let area = Size::new(800.0, 500.0);
        let d = knob_size(area);
        for place in [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            let c = centre(place, d, area);
            assert!(c.x >= d / 2.0 && c.x <= 800.0 - d / 2.0 && c.y >= d / 2.0 && c.y <= 500.0 - d / 2.0);
        }
    }
}
