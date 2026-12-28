//! The locked screen: everything stays visible and moving, but nothing reacts
//! until the yellow field at the top left is held for a moment.

use super::controls::{Held, Pointer};
use super::style;
use super::top_bar::TOP_BAR_HEIGHT;
use crate::extras::Extra;
use crate::lang::t;
use crate::model::message::InterfaceMessage;
use iced::{
    alignment, mouse,
    widget::canvas::{self, Action, Event, Frame, Geometry, Path},
    Element, Fill, Pixels, Point, Rectangle, Renderer, Size, Theme,
};
use std::time::{Duration, Instant};

/// Long enough that brushing over the screen does not unlock it.
const HOLD: Duration = Duration::from_millis(900);
const FIELD: Size = Size::new(290.0, TOP_BAR_HEIGHT);

struct Lock;

#[derive(Default)]
struct Hold(Option<(Held, Instant)>);

pub fn view_lock<'a>() -> Element<'a, InterfaceMessage> {
    canvas::Canvas::new(Lock).width(Fill).height(Fill).into()
}

impl canvas::Program<InterfaceMessage> for Lock {
    type State = Hold;

    fn update(&self, state: &mut Hold, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<InterfaceMessage>> {
        match Pointer::read(state.0.map(|(held, _)| held), event, bounds, cursor) {
            Some(Pointer::Press(held, p)) if Rectangle::new(Point::ORIGIN, FIELD).contains(p) => {
                state.0 = Some((held, Instant::now()));
                return Some(Action::request_redraw().and_capture());
            }
            Some(Pointer::Release) => {
                state.0 = None;
                return Some(Action::request_redraw().and_capture());
            }
            _ => {}
        }
        match (event, state.0) {
            (Event::Window(iced::window::Event::RedrawRequested(_)), Some((_, since))) => Some(if since.elapsed() >= HOLD {
                state.0 = None;
                Action::publish(InterfaceMessage::Extra(Extra::Lock(false)))
            } else {
                Action::request_redraw()
            }),
            (Event::Mouse(_) | Event::Touch(_), _) => Some(Action::capture()),
            _ => None,
        }
    }

    fn draw(&self, state: &Hold, renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill(&Path::rectangle(Point::ORIGIN, FIELD), style::ACCENT_YELLOW);
        if let Some((_, since)) = state.0 {
            let share = (since.elapsed().as_secs_f32() / HOLD.as_secs_f32()).min(1.0);
            frame.fill(&Path::rectangle(Point::ORIGIN, Size::new(FIELD.width * share, FIELD.height)), style::EDIT_GREEN);
        }
        // Under the field the frame shows that the screen is locked.
        for (at, size) in [
            (Point::new(0.0, bounds.height - 3.0), Size::new(bounds.width, 3.0)),
            (Point::ORIGIN, Size::new(bounds.width, 3.0)),
            (Point::ORIGIN, Size::new(3.0, bounds.height)),
            (Point::new(bounds.width - 3.0, 0.0), Size::new(3.0, bounds.height)),
        ] {
            frame.fill_rectangle(at, size, style::ACCENT_YELLOW);
        }
        frame.fill_text(canvas::Text {
            content: t("LOCKED · HOLD TO UNLOCK").to_string(),
            position: Point::new(FIELD.width / 2.0, FIELD.height / 2.0 + 15.0 * style::FONT_DROP),
            color: style::BLACK,
            size: Pixels(15.0),
            font: style::BOLD,
            align_x: alignment::Horizontal::Center.into(),
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        });
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Hold, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        // Anything but `None` also keeps the pointer away from what is below.
        if cursor.position_in(bounds).is_some_and(|p| Rectangle::new(Point::ORIGIN, FIELD).contains(p)) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Idle
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::touch::{self, Finger};

    #[test]
    fn only_holding_the_field_unlocks() {
        let bounds = Rectangle::new(Point::ORIGIN, Size::new(900.0, 530.0));
        let mut state = Hold::default();
        let send = |event: Event, state: &mut Hold| {
            let cursor = mouse::Cursor::Available(Point::new(10.0, 10.0));
            canvas::Program::update(&Lock, state, &event, bounds, cursor).map(|a| a.into_inner())
        };
        let press = |x, y| Event::Touch(touch::Event::FingerPressed { id: Finger(1), position: Point::new(x, y) });
        let frame = || Event::Window(iced::window::Event::RedrawRequested(Instant::now()));
        // Elsewhere the touch is swallowed.
        let (message, _, status) = send(press(500.0, 300.0), &mut state).unwrap();
        assert!(message.is_none() && status == iced::event::Status::Captured && state.0.is_none());
        // A tap on the field is not enough.
        send(press(100.0, 20.0), &mut state);
        assert!(send(frame(), &mut state).unwrap().0.is_none());
        send(Event::Touch(touch::Event::FingerLifted { id: Finger(1), position: Point::new(100.0, 20.0) }), &mut state);
        assert!(state.0.is_none());
        send(press(100.0, 20.0), &mut state);
        state.0 = state.0.map(|(held, _)| (held, Instant::now() - HOLD));
        assert!(matches!(send(frame(), &mut state).unwrap().0, Some(InterfaceMessage::Extra(Extra::Lock(false)))));
    }
}
