//! The small window above the tray icon with one or more faders, like the
//! volume of Windows.

use super::controls::{fader, steady_fader};
use super::mixer_page::{cap_color, fader_message, level_text, mute_solo, target_synced, with_dot, BUTTON_OFF, BUTTON_ON_BLUE, BUTTON_ON_DARK};
use super::style::{self, BOLD};
use crate::ble_sync::{bus_for_output, output_for_bus};
use crate::extras::{can_edit, Extra};
use crate::lang::t;
use crate::model::{flow8::FLOW8Controller, message::InterfaceMessage, page::MixTarget};
use crate::service::{ble::BleStatus, ble_protocol as proto};
use iced::{
    widget::{column, container, scrollable, text, Row},
    Center, Color, Element, Fill,
};

/// Bluetooth IDs of a channel and the mix its level goes to, or of an output
/// twice for its own level.
pub type Target = (u8, u8);

const STRIP: f32 = 124.0;
const SINGLE: f32 = 146.0;

/// Width of the window for this many faders.
pub fn width(faders: usize) -> f32 {
    let strips = if faders > 1 { faders as f32 * (STRIP + 1.0) - 1.0 } else { SINGLE };
    strips + 2.0
}

pub const HEIGHTS: std::ops::RangeInclusive<u16> = 260..=900;
pub const HEIGHT_STEP: u16 = 20;

const OUTPUTS: [u8; 6] = [proto::OUT_MAIN, proto::OUT_MON1, proto::OUT_MON2, proto::OUT_FX1, proto::OUT_FX2, proto::OUT_PHONES];
pub const CHANNELS: std::ops::RangeInclusive<u8> = 0..=6;

/// Where a channel can go: everything but the headphones.
pub fn mixes() -> impl Iterator<Item = u8> {
    OUTPUTS.into_iter().take(5)
}

/// The known ones, channel by channel and then the outputs.
pub fn in_order(targets: &[Target]) -> Vec<Target> {
    let sends = CHANNELS.flat_map(|ch| mixes().map(move |mix| (ch, mix)));
    sends.chain(OUTPUTS.map(|id| (id, id))).filter(|target| targets.contains(target)).collect()
}

pub fn source_name(source: u8) -> &'static str {
    match source {
        0 => "1",
        1 => "2",
        2 => "3",
        3 => "4",
        4 => "5/6",
        5 => "7/8",
        6 => "USB/BT",
        proto::OUT_PHONES => t("PHONES"),
        proto::OUT_MON1 => "MON1",
        proto::OUT_MON2 => "MON2",
        proto::OUT_FX1 => "FX1",
        proto::OUT_FX2 => "FX2",
        _ => "MAIN",
    }
}

/// The name the user gave it, or else its number.
pub fn channel_name(controller: &FLOW8Controller, source: u8) -> String {
    match controller.channels.get(source as usize).map(|c| c.name.trim()) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ if source < 6 => format!("{} {}", t("CHANNEL"), source_name(source)),
        _ => source_name(source).to_string(),
    }
}

/// The fader, whether it is muted, and what MUTE does.
type Parts<'a> = (Element<'a, InterfaceMessage>, bool, Option<InterfaceMessage>);

pub fn view_tray_fader(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let targets = &controller.extras.prefs.tray_faders;
    let strip = if targets.len() > 1 { STRIP } else { SINGLE };
    let faders = targets.iter().map(|target| container(one_fader(controller, *target)).width(strip).into());
    let faders = Row::with_children(faders).spacing(1).height(Fill);
    // More than the screen is wide can be scrolled.
    let bar = scrollable::Scrollbar::new().width(6).scroller_width(6);
    container(scrollable(faders).direction(scrollable::Direction::Horizontal(bar)).width(Fill).height(Fill))
        .width(Fill)
        .height(Fill)
        .padding(1)
        .style(|_| container::Style {
            border: iced::Border { color: style::WEDGE_LIGHT, width: 1.0, radius: 0.0.into() },
            ..container::Style::from(style::MASTER_BG)
        })
        .into()
}

/// The tab of the mixer page that shows this mix.
fn tab(output: u8) -> MixTarget {
    MixTarget::TABS.into_iter().find(|tab| output_for_bus(tab.bus_index()) == output).unwrap_or_default()
}

/// Colours of a fader, the same as on the mixer page.
struct Look {
    header: (Color, Color),
    background: Color,
    label: Color,
    cap_line: Color,
    button: Color,
}

fn look((source, output): Target) -> Look {
    let bus = |header, cap_line| Look {
        header: (header, style::WHITE),
        background: style::MASTER_BG,
        label: style::WHITE,
        cap_line,
        button: BUTTON_ON_DARK,
    };
    match source {
        0..=5 => Look {
            header: (style::LABEL_BAND, style::STRIP_TEXT),
            background: if source % 2 == 0 { style::STRIP_LIGHT } else { style::STRIP_DARK },
            label: style::STRIP_TEXT,
            cap_line: cap_color(tab(output)),
            button: BUTTON_OFF,
        },
        6 => Look {
            header: (style::USB_BT_BLUE_DARK, style::WHITE),
            background: style::USB_BT_BLUE,
            label: style::WHITE,
            cap_line: style::USB_BT_LINE,
            button: BUTTON_ON_BLUE,
        },
        proto::OUT_MON1 | proto::OUT_MON2 => bus(style::MON_GREEN_DARK, style::MON_GREEN),
        proto::OUT_FX1 | proto::OUT_FX2 => bus(style::FX_PURPLE_DARK, style::FX_PURPLE),
        _ => bus(style::MASTER_HEADER_BG, style::BLACK),
    }
}

fn one_fader(controller: &FLOW8Controller, target: Target) -> Element<'_, InterfaceMessage> {
    let (source, output) = target;
    let linked = controller.demo_mode || controller.ble_status == BleStatus::Connected || controller.midi_conn.is_some();
    let look = look(target);
    let band = |label: String, size: u32, height: f32, (background, color)| {
        let label = text(label).size(size).font(BOLD).line_height(1.1).color(color).center().wrapping(text::Wrapping::WordOrGlyph);
        container(label).center_x(Fill).center_y(height).padding([0, 4]).clip(true).style(style::bg(background))
    };
    // A channel also tells which mix the fader belongs to.
    let title = if source == output {
        column![band(source_name(source).to_string(), 14, 54.0, look.header)]
    } else {
        let name = channel_name(controller, source);
        let size = if name.chars().count() > 11 { 12 } else { 14 };
        column![band(name, size, 34.0, look.header), band(source_name(output).to_string(), 12, 20.0, self::look((output, output)).header)]
    };

    let body: Element<_> = if linked {
        let (level, muted, mute) = parts(controller, target, &look);
        let level = container(level).height(Fill).padding(iced::Padding { top: 8.0, bottom: 0.0, left: 6.0, right: 6.0 });
        column![level, mute_solo([Some(("MUTE", muted, mute)), None], look.button)].spacing(6).into()
    } else {
        container(text(t("Not connected")).size(14).font(BOLD).color(look.label).align_x(Center)).center(Fill).into()
    };
    let body = container(body)
        .width(Fill)
        .height(Fill)
        .padding(iced::Padding { bottom: 8.0, ..iced::Padding::ZERO })
        .style(style::bg(look.background));
    column![title, body].width(Fill).height(Fill).into()
}

fn parts<'a>(controller: &'a FLOW8Controller, (source, output): Target, look: &Look) -> Parts<'a> {
    let meters = &controller.meters;
    let edit = |message| can_edit(controller).then_some(InterfaceMessage::Extra(message));
    if source == proto::OUT_PHONES {
        let known = controller.extras.phones;
        let shown = known.map_or_else(|| "\u{2013}".to_string(), level_text);
        let level = steady_fader(known.unwrap_or(0), shown, false, |v| InterfaceMessage::Extra(Extra::Phones(v)));
        return (level, controller.extras.phones_before.is_some(), edit(Extra::PhonesMute));
    }
    let draw = |readings, dynamics, synced| {
        let level = controller.level(source, output);
        with_dot(fader(level, fader_message(source, output), level_text(level), look.cap_line, look.label, (readings, dynamics)), synced)
    };
    if let Some((idx, _)) = bus_for_output(source) {
        let bus = &controller.buses[idx as usize];
        // The mixer only reports the outputs it was asked for.
        let (readings, dynamics) = if source == controller.meter_output || (controller.demo_mode && idx == 0) {
            (meters.output[..if idx == 0 { 2 } else { 1 }].to_vec(), meters.dynamics(7))
        } else {
            let beside = idx.saturating_sub(1) as usize;
            (vec![meters.beside_main[beside]], meters.beside_dynamics(beside))
        };
        let level = draw(readings, dynamics, bus.bus_strip.level_synced);
        return (level, bus.is_muted, edit(Extra::OutputMute(idx)));
    }
    let ch = (source as usize).min(controller.channels.len() - 1);
    let channel = &controller.channels[ch];
    let level = draw(vec![meters.channels[ch]], meters.dynamics(ch), target_synced(channel, tab(output)));
    if output == proto::OUT_MAIN {
        return (level, channel.is_muted, Some(InterfaceMessage::Mute(source, channel.is_muted)));
    }
    // Only takes the channel out of this mix.
    let off = controller.level(source, output) == 0 && controller.extras.send_off(source, output).is_some();
    let works = off || controller.level(source, output) > 0;
    (level, off, works.then_some(InterfaceMessage::Extra(Extra::SendMute(source, output))))
}
