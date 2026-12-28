//! Main fader view styled after the FLOW 8 mobile app: one strip per input
//! (label band, black header with number and pan wedge, grey fader area with
//! scale and meter) and the selected bus master on the right.

use super::icons::{icon, Icon};
use super::controls::{fader, pan_wedge, steady_fader};
use super::style::{self, BOLD, MASTER_WIDTH, PHONES_WIDTH, STRIP_HEADER_AREA, STRIP_HEADER_BAND};
use super::top_bar::{centered, centered_in, tab_color, tip_box};
use crate::ble_sync::output_for_bus;
use crate::extras::Extra;
use crate::service::ble_protocol::{level_byte_to_cc, level_byte_to_db};
use crate::model::{
    channels::{AudioConnection, Channel},
    flow8::FLOW8Controller,
    message::InterfaceMessage,
    page::{MixTarget, Page},
};
use crate::view::widgets::{format_level, format_pan};
use iced::{
    widget::{button, column, container, row, text, tooltip, tooltip::Position, Column, Space},
    Center, Color, Element, Fill, Length,
};

pub fn view_mixer(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let strips: Vec<Element<_>> = controller
        .channels
        .iter()
        .enumerate()
        .map(|(i, c)| channel_strip(controller, c, i))
        .collect();

    row![
        iced::widget::Row::with_children(strips).width(Fill).height(Fill),
        master_column(controller),
        phones_column(controller),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// Physical type label shown in the light band at the top of each strip.
pub fn type_label(channel: &Channel) -> &'static str {
    match channel.audio_connection {
        AudioConnection::Xlr => "MIC",
        AudioConnection::ComboXlr => "COMBO",
        AudioConnection::Line => "LINE",
        AudioConnection::UsbBt => "",
    }
}

/// Channel number as printed on the mixer ("1", "5/6", …).
pub fn number_label(channel: &Channel) -> String {
    match channel.id {
        0..=3 => format!("{}", channel.id + 1),
        4 => "5/6".to_string(),
        5 => "7/8".to_string(),
        _ => "USB|BT".to_string(),
    }
}

pub fn is_usb_bt(channel: &Channel) -> bool {
    matches!(channel.audio_connection, AudioConnection::UsbBt)
}

/// Value and synced flag of the fader for the currently selected bus.
pub fn target_level(channel: &Channel, target: MixTarget) -> (u8, bool) {
    let s = &channel.sends;
    match target {
        MixTarget::Main => (channel.channel_strip.level, channel.channel_strip.level_synced),
        MixTarget::Mon1 => (s.mon1, s.mon1_synced),
        MixTarget::Mon2 => (s.mon2, s.mon2_synced),
        MixTarget::Fx1 => (s.fx1, s.fx1_synced),
        MixTarget::Fx2 => (s.fx2, s.fx2_synced),
    }
}

pub fn target_message(target: MixTarget, ch: u8) -> impl Fn(u8) -> InterfaceMessage {
    move |v| match target {
        MixTarget::Main => InterfaceMessage::Level(ch, v),
        MixTarget::Mon1 => InterfaceMessage::SendMon1(ch, v),
        MixTarget::Mon2 => InterfaceMessage::SendMon2(ch, v),
        MixTarget::Fx1 => InterfaceMessage::SendFx1(ch, v),
        MixTarget::Fx2 => InterfaceMessage::SendFx2(ch, v),
    }
}

/// Colours of the pan control while the given bus is selected.
fn pan_colors(target: MixTarget) -> (Color, Color) {
    match target {
        MixTarget::Main => style::PAN_GREY,
        MixTarget::Mon1 | MixTarget::Mon2 => style::PAN_MON,
        MixTarget::Fx1 | MixTarget::Fx2 => style::PAN_FX,
    }
}

/// Colour of the line on the fader caps for the given bus.
fn cap_color(target: MixTarget) -> Color {
    match target {
        MixTarget::Main => style::BLACK,
        _ => tab_color(target),
    }
}

/// Level text under a fader, from the mixer's exact value when known.
pub fn level_text(value: u8, exact: Option<u8>) -> String {
    match exact {
        Some(b) if value > 0 => format!("{:.1} dB", level_byte_to_db(b)),
        _ => format_level(value),
    }
}

/// The level under a fader, unless switched off in the preferences.
fn shown_level(controller: &FLOW8Controller, value: u8, exact: Option<u8>) -> String {
    if controller.extras.prefs.show_decibel {
        level_text(value, exact)
    } else {
        String::new()
    }
}

fn unsynced_dot<'a>(synced: bool) -> Element<'a, InterfaceMessage> {
    if synced {
        Space::new().width(8).into()
    } else {
        tooltip(
            text("\u{25CF}").size(10).color(style::UNSYNCED),
            tip_box("Not synced with the mixer yet".to_string()),
            Position::Top,
        )
        .into()
    }
}

fn channel_strip<'a>(
    controller: &'a FLOW8Controller,
    channel: &'a Channel,
    index: usize,
) -> Element<'a, InterfaceMessage> {
    let usb = is_usb_bt(channel);
    let target = controller.mix_target;
    let ch = channel.id;

    // ── Label band (opens the channel view) ──
    let band_bg = if usb { style::USB_BT_BLUE } else { style::LABEL_BAND };
    let band_fg = if usb { style::WHITE } else { style::STRIP_TEXT };
    let band = button(centered(type_label(channel), 13.0))
        .on_press(InterfaceMessage::NavigateTo(Page::Channel(ch)))
        .width(Fill)
        .height(STRIP_HEADER_BAND)
        .padding(0)
        .style(style::square(band_bg, band_fg));

    // ── Black header: number (opens the channel view), name, pan wedge ──
    let header_bg = if usb { style::USB_BT_BLUE_DARK } else { style::BLACK };
    let face: Element<_> = if usb {
        container(icon(Icon::UsbBluetooth, 76.0, 24.0, style::WHITE)).center(Fill).into()
    } else {
        centered_in(number_label(channel), 28.0, tab_color(target))
    };
    let number = button(face)
        .on_press(InterfaceMessage::NavigateTo(Page::Channel(ch)))
        .width(Fill)
        .height(34)
        .padding(0)
        .style(style::ghost(header_bg, style::WHITE));
    let number = tooltip(number, tip_box("Open channel (gain, EQ, comp…)".to_string()), Position::Bottom);

    let mut info = row![].spacing(4).align_y(Center).height(16);
    if channel.phantom_pwr.is_on {
        info = info.push(
            container(text("48V").size(10).font(BOLD).color(style::WHITE))
                .padding([0, 4])
                .style(style::bg(style::PHANTOM_RED)),
        );
    }
    if !channel.name.is_empty() {
        info = info.push(text(&channel.name).size(12).color(style::DIM_TEXT));
    }

    let strip = &channel.channel_strip;
    let pan = tooltip(
        pan_wedge(
            strip.balance,
            move |v| InterfaceMessage::Balance(ch, v),
            Color::TRANSPARENT,
            if usb { style::PAN_GREY } else { pan_colors(target) },
            24.0,
        ),
        tip_box(if target == MixTarget::Main {
            format!("Pan {}", format_pan(strip.balance))
        } else {
            format!("Channel pan {} (same on every tab)", format_pan(strip.balance))
        }),
        Position::Bottom,
    );
    if !strip.balance_synced {
        info = info.push(unsynced_dot(false));
    }
    if !controller.extras.input_active(index) {
        info = info.push(text("INACTIVE").size(11).font(BOLD).color(style::UNSYNCED));
    }

    let header = container(column![number, pan, container(info).center_x(Fill)].spacing(3).align_x(Center))
        .width(Fill)
        .height(Length::Fixed(STRIP_HEADER_AREA))
        .padding([4, 4])
        .style(style::bg(header_bg));

    // ── Fader area ──
    let (value, synced) = target_level(channel, target);
    let exact = controller.exact_level(ch, output_for_bus(target.bus_index()), value);
    let meter = controller.meters.channels.get(index).copied().flatten();
    let cap_line = if usb { style::USB_BT_LINE } else { cap_color(target) };
    let fader_bg = if usb {
        style::USB_BT_BLUE
    } else if index % 2 == 0 {
        style::STRIP_LIGHT
    } else {
        style::STRIP_DARK
    };
    let text_color = if usb { style::WHITE } else { style::STRIP_TEXT };

    let fader_area = container(
        column![
            container(fader(value, exact, target_message(target, ch), cap_line, style::WHITE, text_color, (vec![meter], controller.meters.dynamics(index))))
                .height(Fill)
                .padding([12, 7]),
            row![unsynced_dot(synced && channel.mute_synced && channel.solo_synced), text(shown_level(controller, value, exact)).size(12).font(BOLD).color(text_color)]
                .spacing(2)
                .align_y(Center),
        ]
        .push(controller.extras.prefs.show_mute.then(|| mute_solo(channel)))
        .align_x(Center)
        .spacing(6)
        .padding(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO }),
    )
    .width(Fill)
    .height(Fill)
    .style(style::bg(fader_bg));

    column![band, header, fader_area].width(Fill).height(Fill).into()
}

const BUTTON_HEIGHT: f32 = 30.0;
const BUTTON_GAP: f32 = 6.0;

/// Room below every fader, the same in all columns so that their scales line up.
fn below_fader(controller: &FLOW8Controller) -> f32 {
    if controller.extras.prefs.show_mute {
        2.0 * BUTTON_HEIGHT + BUTTON_GAP
    } else {
        BUTTON_HEIGHT
    }
}

/// Two buttons of the same size, one below the other, filling the strip.
fn mute_solo(channel: &Channel) -> Element<'_, InterfaceMessage> {
    let off = Color::from_rgb8(0x55, 0x55, 0x55);
    let toggle = |label, message, on: bool, color, text_color| {
        button(centered(label, 13.0))
            .on_press(message)
            .width(Fill)
            .height(BUTTON_HEIGHT)
            .padding(0)
            .style(if on { style::solid(color, text_color) } else { style::solid(off, style::WHITE) })
    };
    column![
        toggle("MUTE", InterfaceMessage::Mute(channel.id, channel.is_muted), channel.is_muted, style::MUTE_RED, style::WHITE),
        toggle("SOLO", InterfaceMessage::Solo(channel.id, channel.is_soloed), channel.is_soloed, style::SOLO_YELLOW, style::BLACK),
    ]
    .spacing(BUTTON_GAP)
    .padding([0, 7])
    .width(Fill)
    .into()
}

/// The selected bus output on the right side (shared with the stage view).
/// The PHONES knob of the mixer, at the right edge with every output.
pub fn phones_column(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let known = controller.extras.phones;
    let shown = known.map_or_else(|| "\u{2013}".to_string(), |b| level_text(level_byte_to_cc(b), Some(b)));
    let top = container(icon(Icon::Phones, 54.0, 54.0, style::WHITE))
        .center_x(Fill)
        .center_y(Length::Fixed(STRIP_HEADER_BAND + STRIP_HEADER_AREA))
        .style(style::bg(style::MASTER_HEADER_BG));
    let body = column![
        container(steady_fader(known.unwrap_or(0), |v| InterfaceMessage::Extra(Extra::Phones(v))))
            .height(Fill)
            .padding(iced::Padding { top: 12.0, bottom: 12.0, left: 6.0, right: 4.0 }),
        text(shown).size(12).font(BOLD).color(style::WHITE),
        Space::new().height(below_fader(controller)),
    ]
    .align_x(Center)
    .spacing(6)
    .padding(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO });
    row![
        container(Space::new().width(2).height(Fill)).style(style::bg(style::APP_BG)),
        column![top, container(body).width(Fill).height(Fill).style(style::bg(style::MASTER_BG))].width(Fill),
    ]
    .width(Length::Fixed(PHONES_WIDTH))
    .height(Fill)
    .into()
}

pub fn master_column(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let target = controller.mix_target;
    let bus = &controller.buses[target.bus_index() as usize];
    let (bus_idx, bus_id) = (bus.index, bus.id);
    let output = output_for_bus(target.bus_index());
    let exact = controller.exact_level(output, output, bus.bus_strip.level);

    let detail = InterfaceMessage::NavigateTo(Page::Bus(bus_idx));
    let logo = |kind, height: f32, background, color| {
        button(container(icon(kind, height * 1.7, height, color)).center(Fill))
            .on_press(InterfaceMessage::NavigateTo(Page::Bus(bus_idx)))
            .width(Fill)
            .height(Fill)
            .padding(0)
            .style(style::square(background, color))
    };
    let top: Element<_> = match target {
        MixTarget::Main => container(tooltip(
            pan_wedge(
                bus.bus_strip.balance,
                move |v| InterfaceMessage::BusBalance(bus_idx, bus_id, v),
                Color::TRANSPARENT,
                style::PAN_MASTER,
                36.0,
            ),
            tip_box(format!("Balance {}", format_pan(bus.bus_strip.balance))),
            Position::Bottom,
        ))
        .padding([0, 12])
        .center_y(Fill)
        .into(),
        MixTarget::Mon1 | MixTarget::Mon2 => logo(Icon::Speaker, 72.0, style::MON_GREEN_DARK, style::MON_GREEN).into(),
        MixTarget::Fx1 | MixTarget::Fx2 => logo(Icon::Fx, 52.0, style::FX_PURPLE_DARK, style::FX_PURPLE).into(),
    };
    let top = container(top)
        .width(Fill)
        .height(Length::Fixed(STRIP_HEADER_BAND + STRIP_HEADER_AREA))
        .style(style::bg(style::MASTER_HEADER_BG));

    let bars = if target == MixTarget::Main { 2 } else { 1 };
    let meters = controller.meters.output[..bars].to_vec();

    let detail_btn = button(centered(
        if matches!(target, MixTarget::Fx1 | MixTarget::Fx2) { "FX SETTINGS" } else { "EQ / LIMITER" },
        13.0,
    ))
    .on_press(detail)
    .width(Fill)
    .height(below_fader(controller))
    .padding(0)
    .style(style::solid(style::MENU_ITEM, style::WHITE));

    let body = Column::new()
        .push(
            container(fader(
                bus.bus_strip.level,
                exact,
                move |v| InterfaceMessage::BusLevel(bus_idx, bus_id, v),
                cap_color(target),
                style::WHITE,
                style::WHITE,
                (meters, controller.meters.dynamics(7)),
            ))
            .height(Fill)
            .padding([12, 12]),
        )
        .push(
            row![
                unsynced_dot(bus.bus_strip.level_synced && (!bus.has_balance() || bus.bus_strip.balance_synced)),
                text(shown_level(controller, bus.bus_strip.level, exact)).size(12).font(BOLD).color(style::WHITE)
            ]
            .spacing(2)
            .align_y(Center),
        )
        .push(container(detail_btn).padding([0, 12]))
        .align_x(Center)
        .spacing(6)
        .padding(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO });

    column![
        top,
        container(body).width(Fill).height(Fill).style(style::bg(style::MASTER_BG))
    ]
    .width(Length::Fixed(MASTER_WIDTH))
    .height(Fill)
    .into()
}
