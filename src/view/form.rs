//! Rows of labelled choices, used by the routing, input and preference pages.

use crate::lang::t;
use super::style::{self, BOLD};
use super::top_bar::centered;
use crate::model::message::InterfaceMessage;
use iced::{
    border::Radius,
    widget::{button, column, container, row, text, text_input, Column},
    Background, Border, Center, Element, Fill, Length, Theme,
};

pub const BUTTON_HEIGHT: f32 = 34.0;
const LABEL_WIDTH: f32 = 190.0;

/// A titled block of rows.
pub fn section<'a>(title: &'a str, rows: Vec<Element<'a, InterfaceMessage>>) -> Element<'a, InterfaceMessage> {
    column![
        text(title).size(15).font(BOLD).color(style::ACCENT_YELLOW),
        container(Column::with_children(rows).spacing(10))
            .width(Fill)
            .padding(14)
            .style(style::rounded_bg(style::SIDEBAR_BG, 4.0)),
    ]
    .spacing(6)
    .width(Fill)
    .into()
}

pub fn labelled<'a>(label: impl text::IntoFragment<'a>, control: impl Into<Element<'a, InterfaceMessage>>) -> Element<'a, InterfaceMessage> {
    row![
        text(label).size(14).font(BOLD).color(style::WHITE).width(Length::Fixed(LABEL_WIDTH)),
        container(control).width(Fill)
    ]
    .spacing(10)
    .align_y(Center)
    .into()
}

/// One of several values, or independent switches, as equal buttons.
/// Without a message the button cannot be used.
pub fn options<'a>(items: impl IntoIterator<Item = (&'a str, bool, Option<InterfaceMessage>)>) -> Element<'a, InterfaceMessage> {
    let mut r = row![].spacing(8);
    for (label, on, message) in items {
        r = r.push(
            button(centered(label, 13.0))
                .on_press_maybe(message)
                .width(Length::FillPortion(1))
                .height(BUTTON_HEIGHT)
                .padding(0)
                .style(style::toggle(on, style::ACCENT_YELLOW)),
        );
    }
    container(r).max_width(460).into()
}

pub fn choice<'a>(label: &'a str, items: impl IntoIterator<Item = (&'a str, bool, Option<InterfaceMessage>)>) -> Element<'a, InterfaceMessage> {
    labelled(label, options(items))
}

/// Solid button of a fixed size for an action.
pub fn action<'a>(label: impl text::IntoFragment<'a>, message: Option<InterfaceMessage>, armed: bool, width: f32) -> Element<'a, InterfaceMessage> {
    let (background, color) = match (&message, armed) {
        (_, true) => (style::MUTE_RED, style::WHITE),
        (Some(_), _) => (style::MENU_ITEM, style::WHITE),
        (None, _) => (style::PANEL_BG, style::DIM_TEXT),
    };
    button(centered(label, 13.0))
        .on_press_maybe(message)
        .width(Length::Fixed(width))
        .height(BUTTON_HEIGHT)
        .padding(0)
        .style(style::solid(background, color))
        .into()
}

pub fn input_style(_: &Theme, status: text_input::Status) -> text_input::Style {
    let rim = match status {
        text_input::Status::Focused { .. } => style::ACCENT_YELLOW,
        text_input::Status::Hovered => style::WHITE,
        _ => style::DIM_TEXT,
    };
    text_input::Style {
        background: Background::Color(style::BLACK),
        border: Border { color: rim, width: 1.0, radius: Radius::from(3.0) },
        icon: style::WHITE,
        placeholder: style::DIM_TEXT,
        value: style::WHITE,
        selection: style::USB_BT_LINE,
    }
}

/// Shown on pages that need the Bluetooth link while it is not there.
pub fn offline_hint<'a>(can_edit: bool) -> Option<Element<'a, InterfaceMessage>> {
    (!can_edit).then(|| {
        text(t("Connect the mixer over Bluetooth to change these settings.")).size(13).color(style::UNSYNCED).into()
    })
}
