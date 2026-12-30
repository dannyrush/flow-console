//! Main fader view styled after the FLOW 8 mobile app: one strip per input
//! (label band, black header with number and pan wedge, grey fader area with
//! scale and meter) and the selected bus master on the right.

use super::icons::{icon, Icon};
use super::controls::{fader, pan_wedge, steady_fader};
use super::style::{self, BOLD, MASTER_WIDTH, PHONES_WIDTH, STRIP_HEADER_AREA, STRIP_HEADER_BAND};
use super::top_bar::{centered, tab_color, tip_box};
use crate::ble_sync::output_for_bus;
use crate::extras::{can_edit, phones_solo, Extra};
use crate::lang::{t, tf};
use crate::service::ble_protocol::{level_byte_to_cc, level_byte_to_db};
use crate::model::{
    channels::{AudioConnection, Channel},
    flow8::FLOW8Controller,
    message::InterfaceMessage,
    page::{MixTarget, Page},
};
use crate::view::widgets::{format_pan, hint};
use iced::{
    widget::{button, column, container, responsive, row, text, tooltip, tooltip::Position, Column, Space},
    Center, Color, Element, Fill, Length,
};

pub fn view_mixer(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    responsive(move |area| {
        let outputs = Outputs::new(controller, area.width);
        mixer(controller, outputs)
    })
    .into()
}

/// The faders of MON1, MON2, FX1 and FX2 that slide out between MAIN and PHONES.
pub struct Outputs {
    pub open: bool,
    /// Width of each of them, and of the master next to them.
    pub strip: f32,
    pub master: f32,
}

impl Outputs {
    /// For a window of this width; the top bar asks too, so that the headers line up.
    pub fn new(controller: &FLOW8Controller, width: f32) -> Self {
        let open = controller.outputs_open();
        let master = if open && width < 1150.0 { 116.0 } else { MASTER_WIDTH };
        // As wide as the seven channels, but not wider than MAIN.
        let strip = if open { ((width - master - PHONES_WIDTH) / 11.0).min(MASTER_WIDTH).floor() } else { 0.0 };
        Self { open, strip, master }
    }
}

fn mixer(controller: &FLOW8Controller, outputs: Outputs) -> Element<'_, InterfaceMessage> {
    let strips: Vec<Element<_>> = controller
        .channels
        .iter()
        .enumerate()
        .map(|(i, c)| channel_strip(controller, c, i))
        .collect();

    row![
        iced::widget::Row::with_children(strips).width(Fill).height(Fill),
        master_column(controller, outputs.master),
    ]
    .extend(MixTarget::BESIDE_MAIN.into_iter().filter(|_| outputs.open).map(|t| output_strip(controller, t, outputs.strip)))
    .push(phones_column(controller))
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

/// Whether the level of a channel on the selected bus is known.
pub fn target_synced(channel: &Channel, target: MixTarget) -> bool {
    let s = &channel.sends;
    match target {
        MixTarget::Main => channel.channel_strip.level_synced,
        MixTarget::Mon1 => s.mon1_synced,
        MixTarget::Mon2 => s.mon2_synced,
        MixTarget::Fx1 => s.fx1_synced,
        MixTarget::Fx2 => s.fx2_synced,
    }
}

/// Moves the fader of a channel, or of an output when it is its own source.
pub fn fader_message(source: u8, output: u8) -> impl Fn(u8) -> InterfaceMessage {
    move |level| InterfaceMessage::Fader { source, output, level }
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
pub(super) fn cap_color(target: MixTarget) -> Color {
    match target {
        MixTarget::Main => style::BLACK,
        _ => tab_color(target),
    }
}

/// A byte of the mixer's level scale in decibels.
pub fn level_text(level: u8) -> String {
    if level_byte_to_cc(level) == 0 {
        t("OFF").to_string()
    } else {
        // Not "-0.0" just below 0 dB.
        format!("{:.1} dB", (level_byte_to_db(level) * 10.0).round() / 10.0 + 0.0)
    }
}

/// The level under a fader, unless switched off in the preferences.
fn shown_level(controller: &FLOW8Controller, level: u8) -> String {
    if controller.extras.prefs.show_decibel {
        level_text(level)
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
            tip_box(t("Not synced with the mixer yet").to_string()),
            Position::Top,
        )
        .into()
    }
}

/// A fader with the dot of `unsynced_dot` in its lower left corner.
pub(super) fn with_dot(fader: Element<'_, InterfaceMessage>, synced: bool) -> Element<'_, InterfaceMessage> {
    let mut layers = iced::widget::Stack::new().push(fader);
    if !synced {
        layers = layers.push(container(unsynced_dot(false)).align_bottom(Fill));
    }
    layers.into()
}

fn channel_strip<'a>(
    controller: &'a FLOW8Controller,
    channel: &'a Channel,
    index: usize,
) -> Element<'a, InterfaceMessage> {
    let usb = is_usb_bt(channel);
    let target = controller.mix_target;
    let ch = channel.id;

    // ── Band with the name, or else the type of the input (opens the channel view) ──
    let band_bg = if usb { style::USB_BT_BLUE } else { style::LABEL_BAND };
    let band_fg = if usb { style::WHITE } else { style::STRIP_TEXT };
    let name = channel.name.trim();
    let face: Element<_> = if !name.is_empty() {
        // Long names take two lines, and no word is broken in a narrow window.
        let word = name.split_whitespace().map(|w| w.chars().count()).max().unwrap_or(0);
        let size = match (word, name.chars().count()) {
            (11.., _) => 11,
            (8.., _) | (_, 11..) => 13,
            _ => 16,
        };
        let name = text(name).size(size).font(BOLD).line_height(1.1).center().wrapping(text::Wrapping::WordOrGlyph);
        container(name).center(Fill).padding([0, 4]).clip(true).into()
    } else if usb {
        container(icon(Icon::UsbBluetooth, 76.0, 24.0, style::WHITE)).center(Fill).into()
    } else {
        centered(type_label(channel), 16.0)
    };
    let band = button(face)
        .on_press(InterfaceMessage::NavigateTo(Page::Channel(ch)))
        .width(Fill)
        .height(STRIP_HEADER_BAND)
        .padding(0)
        .style(style::square(band_bg, band_fg));
    let band = tooltip(band, tip_box(t("Open channel (gain, EQ, comp…)").to_string()), Position::Bottom);

    // ── Black header: pan wedge and marks ──
    let header_bg = if usb { style::USB_BT_BLUE_DARK } else { style::BLACK };
    let mut info = row![].spacing(4).align_y(Center).height(15);
    if channel.phantom_pwr.is_on {
        info = info.push(
            container(text("48V").size(10).font(BOLD).color(style::WHITE))
                .padding([0, 4])
                .style(style::bg(style::PHANTOM_RED)),
        );
    }
    if channel.phase {
        info = info.push(text("\u{00D8}").size(13).font(BOLD).color(style::ACCENT_YELLOW));
    }
    if let Some(other) = controller.extras.partner(ch) {
        info = info.push(text(format!("{}+{}", ch.min(other) + 1, ch.max(other) + 1)).size(11).font(BOLD).color(style::ACCENT_YELLOW));
    }

    let strip = &channel.channel_strip;
    let pan = tooltip(
        pan_wedge(
            strip.balance,
            move |v| InterfaceMessage::Balance(ch, v),
            Color::TRANSPARENT,
            if usb { style::PAN_GREY } else { pan_colors(target) },
            38.0,
        ),
        tip_box(if target == MixTarget::Main {
            tf("Pan {}", &[&format_pan(strip.balance)])
        } else {
            tf("Channel pan {} (same on every tab)", &[&format_pan(strip.balance)])
        }),
        Position::Bottom,
    );
    if !strip.balance_synced {
        info = info.push(unsynced_dot(false));
    }
    if !controller.extras.input_active(index) {
        info = info.push(text(t("INACTIVE")).size(11).font(BOLD).color(style::UNSYNCED));
    }

    // The wedge stays in the middle; the marks use the free edge below it.
    let marks = container(info).center_x(Fill).align_bottom(Fill);
    let header = container(iced::widget::stack![container(pan).center(Fill), marks])
        .width(Fill)
        .height(Length::Fixed(STRIP_HEADER_AREA))
        .padding([1, 4])
        .style(style::bg(header_bg));

    // ── Fader area ──
    let synced = target_synced(channel, target);
    let output = output_for_bus(target.bus_index());
    let level = controller.level(ch, output);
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
    let shade = if usb { BUTTON_ON_BLUE } else { BUTTON_OFF };

    // The number is in the corner above the scale, where the fader is empty.
    let number = if usb { String::new() } else { number_label(channel) };
    let number = container(text(number).size(20).font(BOLD).color(text_color)).padding([4, 7]);

    let fader_area = container(
        column![iced::widget::stack![
            container(with_dot(
                fader(
                    level,
                    fader_message(ch, output),
                    shown_level(controller, level),
                    cap_line,
                    text_color,
                    (vec![meter], controller.meters.dynamics(index)),
                ),
                synced && channel.mute_synced && channel.solo_synced,
            ))
            .height(Fill)
            .padding(iced::Padding { top: 12.0, bottom: 0.0, left: 7.0, right: 7.0 }),
            number,
        ]]
        .push(controller.extras.prefs.show_mute.then(|| {
            if matches!(target, MixTarget::Fx1 | MixTarget::Fx2) {
                // Only this effect of the channel, not the channel itself.
                let off = level == 0 && controller.extras.send_off(ch, output).is_some();
                let message = (level > 0 || off).then_some(InterfaceMessage::Extra(Extra::SendMute(ch, output)));
                return hint(mute_solo([Some(("MUTE FX", off, message)), None], shade), t("Mutes this effect on the channel, not the channel itself"));
            }
            mute_solo([
                Some(("MUTE", channel.is_muted, Some(InterfaceMessage::Mute(ch, channel.is_muted)))),
                Some(("SOLO", channel.is_soloed, Some(InterfaceMessage::Solo(ch, channel.is_soloed)))),
            ], shade)
        }))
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

/// Two buttons of the same size, one below the other, filling the strip. One
/// without a message is dimmed.
pub(super) fn mute_solo<'a>(buttons: [Option<(&'a str, bool, Option<InterfaceMessage>)>; 2], off: Color) -> Element<'a, InterfaceMessage> {
    let looks = [(style::MUTE_RED, style::WHITE), (style::SOLO_YELLOW, style::BLACK)];
    let mut column = Column::new().spacing(BUTTON_GAP).padding([0, 7]).width(Fill);
    for (item, (color, text_color)) in buttons.into_iter().zip(looks) {
        column = column.push(item.map(|(label, on, message)| {
            let look = match (on, &message) {
                (true, _) => (color, text_color),
                (false, Some(_)) => (off, style::WHITE),
                (false, None) => (off, style::STRIP_DARK),
            };
            strip_button(label, message, look)
        }));
    }
    column.into()
}

/// A button that is off is a lighter shade of what it stands on; on the grey
/// channels a dark one.
pub(super) const BUTTON_OFF: Color = Color::from_rgb8(0x55, 0x55, 0x55);
pub(super) const BUTTON_ON_BLUE: Color = Color::from_rgb8(0x30, 0x54, 0xA6);
pub(super) const BUTTON_ON_DARK: Color = Color::from_rgb8(0x36, 0x38, 0x40);

fn strip_button<'a>(
    label: impl text::IntoFragment<'a>,
    message: Option<InterfaceMessage>,
    (background, color): (Color, Color),
) -> Element<'a, InterfaceMessage> {
    button(centered(label, 13.0))
        .on_press_maybe(message)
        .width(Fill)
        .height(BUTTON_HEIGHT)
        .padding(0)
        .style(style::solid(background, color))
        .into()
}

/// Below the fader of FX 2, the only effect with a tempo; only the delays and
/// echoes among its presets use it.
fn tap_button(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let works = controller.fx_slots[1].preset < 12;
    let color = if works { style::WHITE } else { style::STRIP_DARK };
    let label = format!("TAP \u{00B7} {} BPM", controller.extras.global.fx_tempo);
    let tap = strip_button(label, works.then_some(InterfaceMessage::TapTempo), (BUTTON_ON_DARK, color));
    let tap = hint(tap, t("Tap repeatedly to set FX2 tempo.\nOnly works with delay/echo presets (1-12)."));
    container(tap).padding([0, 7]).width(Fill).into()
}

/// The PHONES knob of the mixer, at the right edge with every output.
pub fn phones_column(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let known = controller.extras.phones;
    let shown = known.map_or_else(|| "\u{2013}".to_string(), level_text);
    let top = container(icon(Icon::Phones, 54.0, 54.0, style::WHITE))
        .center_x(Fill)
        .center_y(Length::Fixed(STRIP_HEADER_BAND + STRIP_HEADER_AREA))
        .style(style::bg(style::MASTER_HEADER_BG));
    let body = column![
        container(steady_fader(known.unwrap_or(0), shown, true, |v| InterfaceMessage::Extra(Extra::Phones(v))))
            .height(Fill)
            .padding(iced::Padding { top: 12.0, bottom: 0.0, left: 6.0, right: 4.0 }),
    ]
    .push(controller.extras.prefs.show_mute.then(|| {
        let when = |message| can_edit(controller).then_some(InterfaceMessage::Extra(message));
        let muted = controller.extras.phones_before.is_some();
        hint(
            mute_solo([
                Some(("MUTE", muted, when(Extra::PhonesMute))),
                Some(("SOLO", phones_solo(controller), when(Extra::PhonesSolo))),
            ], BUTTON_ON_DARK),
            t("SOLO mutes MAIN, MON1 and MON2, so that only the headphones play."),
        )
    }))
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

/// One of the other outputs, next to MAIN.
fn output_strip(controller: &FLOW8Controller, target: MixTarget, width: f32) -> Element<'_, InterfaceMessage> {
    let bus = &controller.buses[target.bus_index() as usize];
    let output = output_for_bus(bus.index);
    let level = controller.level(output, output);
    let fx = matches!(target, MixTarget::Fx1 | MixTarget::Fx2);
    let (background, color) = if fx { (style::FX_PURPLE_DARK, style::FX_PURPLE) } else { (style::MON_GREEN_DARK, style::MON_GREEN) };
    let mut face = column![icon(if fx { Icon::Fx } else { Icon::Speaker }, 46.0, 30.0, color)].spacing(10).align_x(Center);
    if fx {
        let name = controller.fx_slots[(bus.index - 3) as usize].preset_info().name;
        face = face.push(text(name).size(12).font(BOLD).color(style::WHITE).align_x(Center));
    }
    let top = button(container(face).center(Fill))
        .on_press(InterfaceMessage::NavigateTo(Page::Bus(bus.index)))
        .width(Fill)
        .height(Length::Fixed(STRIP_HEADER_BAND + STRIP_HEADER_AREA))
        .padding(0)
        .style(style::square(background, style::WHITE));

    let beside = target.bus_index() as usize - 1;
    let meters = (vec![controller.meters.beside_main[beside]], controller.meters.beside_dynamics(beside));
    let level_fader = fader(level, fader_message(output, output), shown_level(controller, level), color, style::WHITE, meters);
    let body = column![container(with_dot(level_fader, bus.bus_strip.level_synced))
        .height(Fill)
        .padding(iced::Padding { top: 12.0, bottom: 0.0, left: 7.0, right: 7.0 })]
    .push(controller.extras.prefs.show_mute.then(|| {
        let when = |message| can_edit(controller).then_some(InterfaceMessage::Extra(message));
        let solo = (!fx).then(|| ("SOLO", bus.is_soloed, when(Extra::OutputSolo(bus.index))));
        column![mute_solo([Some(("MUTE", bus.is_muted, when(Extra::OutputMute(bus.index)))), solo], BUTTON_ON_DARK)]
            // The faders of the effects end where the others do.
            .push(fx.then(|| Space::new().height(BUTTON_HEIGHT + BUTTON_GAP)))
    }))
    .align_x(Center)
    .spacing(6)
    .padding(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO });
    row![
        container(Space::new().width(2).height(Fill)).style(style::bg(style::APP_BG)),
        column![top, container(body).width(Fill).height(Fill).style(style::bg(style::MASTER_BG))].width(Fill),
    ]
    .width(Length::Fixed(width))
    .height(Fill)
    .into()
}

/// The selected bus output on the right side (shared with the stage view).
pub fn master_column(controller: &FLOW8Controller, width: f32) -> Element<'_, InterfaceMessage> {
    let target = controller.mix_target;
    let bus = &controller.buses[target.bus_index() as usize];
    let (bus_idx, bus_id) = (bus.index, bus.id);
    let output = output_for_bus(target.bus_index());
    let level = controller.level(output, output);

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
            tip_box(tf("Balance {}", &[&format_pan(bus.bus_strip.balance)])),
            Position::Bottom,
        ))
        .padding([0, 12])
        .center_y(Fill)
        .into(),
        MixTarget::Mon1 | MixTarget::Mon2 => logo(Icon::Speaker, 72.0, style::MON_GREEN_DARK, style::MON_GREEN).into(),
        MixTarget::Fx1 | MixTarget::Fx2 => {
            let name = controller.fx_slots[(bus_idx - 3) as usize].preset_info().name;
            let face = column![
                icon(Icon::Fx, 80.0, 40.0, style::FX_PURPLE),
                text(name.to_uppercase()).size(18).font(BOLD).color(style::WHITE).wrapping(text::Wrapping::None),
            ]
            .spacing(12)
            .align_x(Center);
            button(container(face).center(Fill))
                .on_press(InterfaceMessage::NavigateTo(Page::Bus(bus_idx)))
                .width(Fill)
                .height(Fill)
                .padding(0)
                .style(style::square(style::FX_PURPLE_DARK, style::WHITE))
                .into()
        }
    };
    let top = container(top)
        .width(Fill)
        .height(Length::Fixed(STRIP_HEADER_BAND + STRIP_HEADER_AREA))
        .style(style::bg(style::MASTER_HEADER_BG));

    let bars = if target == MixTarget::Main { 2 } else { 1 };
    let meters = controller.meters.output[..bars].to_vec();

    let body = Column::new()
        .push(
            container(with_dot(
                fader(
                    level,
                    fader_message(output, output),
                    shown_level(controller, level),
                    cap_color(target),
                    style::WHITE,
                    (meters, controller.meters.dynamics(7)),
                ),
                bus.bus_strip.level_synced && (!bus.has_balance() || bus.bus_strip.balance_synced),
            ))
            .height(Fill)
            .padding(iced::Padding { top: 12.0, bottom: 0.0, left: 12.0, right: 12.0 }),
        )
        .push(controller.extras.prefs.show_mute.then(|| {
            let when = |message| can_edit(controller).then_some(InterfaceMessage::Extra(message));
            // The effects can only be muted.
            let solo = bus.has_limiter().then(|| ("SOLO", bus.is_soloed, when(Extra::OutputSolo(bus_idx))));
            mute_solo([Some(("MUTE", bus.is_muted, when(Extra::OutputMute(bus_idx)))), solo], BUTTON_ON_DARK)
        }))
        .push((controller.extras.prefs.show_mute && target == MixTarget::Fx2).then(|| tap_button(controller)))
        .align_x(Center)
        .spacing(6)
        .padding(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO });

    column![
        top,
        container(body).width(Fill).height(Fill).style(style::bg(style::MASTER_BG))
    ]
    .width(Length::Fixed(width))
    .height(Fill)
    .into()
}
