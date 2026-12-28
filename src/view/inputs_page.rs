//! Input set-up: what is plugged in, a starting preset and whether it is used.

use crate::lang::t;
use super::form::{action, choice, offline_hint, options, section};
use super::mixer_page::{is_usb_bt, number_label};
use super::style::{self, BOLD};
use crate::extras::{can_edit, input_preset, Extra, INPUT_KINDS, INPUT_PRESETS};
use crate::model::{channels::ChannelType, flow8::FLOW8Controller, message::InterfaceMessage};
use crate::service::ble_protocol::ChannelSlot;
use iced::{
    widget::{column, container, pick_list, row, scrollable, text, Column, Space},
    Center, Element, Fill, Length,
};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Named(u16, &'static str);

impl fmt::Display for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.1)
    }
}

pub fn view_inputs(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let editable = can_edit(controller) && controller.extras.table.is_some();
    let mut list = Column::new().spacing(8).max_width(860).push(offline_hint(can_edit(controller)));
    for i in 0..controller.channels.len() {
        list = list.push(input_row(controller, i, editable));
    }
    list = list.push(
        text(
            t("APPLY sets the gain, low cut, EQ, compressor and pan of the input to the preset's starting values. The condenser preset also switches on 48 V on inputs 1 and 2, every other preset switches it off."),
        )
        .size(12)
        .color(style::DIM_TEXT),
    );
    let pair = |label, which: usize| {
        let on = controller.extras.prefs.pairs[which];
        let message = |v: bool| (v != on).then_some(InterfaceMessage::Extra(Extra::Pair(which, v)));
        choice(label, [(t("SEPARATE"), !on, message(false)), (t("STEREO PAIR"), on, message(true))])
    };
    list = list.push(section(
        t("STEREO PAIRS"),
        vec![
            pair(t("Inputs 1 + 2"), 0),
            pair(t("Inputs 3 + 4"), 1),
            text(t("In a pair the faders, MUTE, SOLO, gain, low cut, compressor and EQ of both inputs move together in this program. Pan stays separate: turn one input to the left and the other to the right."))
                .size(12)
                .color(style::DIM_TEXT)
                .into(),
        ],
    ));
    scrollable(container(list).padding(iced::Padding { right: 14.0, ..iced::Padding::ZERO }).width(Fill)).height(Fill).into()
}

fn input_row(controller: &FLOW8Controller, i: usize, editable: bool) -> Element<'_, InterfaceMessage> {
    let ch = &controller.channels[i];
    let usb = is_usb_bt(ch);
    let slot = controller.extras.slot(i).unwrap_or(ChannelSlot { left: true, right: true, ..Default::default() });
    let number = if usb { "BT/USB".to_string() } else { number_label(ch) };

    // Whether the input is in use; stereo inputs can also be used as mono.
    let state = |name, left, right| {
        let on = (slot.left, slot.right) == (left, right) || (name == t("ACTIVE") && (slot.left || slot.right));
        (name, on, editable.then_some(InterfaceMessage::Extra(Extra::Slot(i, ChannelSlot { left, right, ..slot }))))
    };
    let usage = if matches!(ch.channel_type, ChannelType::Stereo) && !usb {
        options([state(t("OFF"), false, false), state(t("MONO"), true, false), state(t("STEREO"), true, true)])
    } else {
        options([state(t("OFF"), false, false), state(t("ACTIVE"), true, true)])
    };

    let mut head = row![text(number).size(if usb { 14 } else { 22 }).font(BOLD).color(style::WHITE)].spacing(8).align_y(Center);
    if ch.phantom_pwr.is_on {
        head = head.push(
            container(text("48V").size(11).font(BOLD).color(style::WHITE)).padding([1, 5]).style(style::bg(style::PHANTOM_RED)),
        );
    }
    let name = (!ch.name.is_empty()).then(|| text(&ch.name).size(12).color(style::SOFT_TEXT));
    let title = column![head].push(name).spacing(2).width(Length::Fixed(74.0));

    let mut line = row![title, container(usage).width(Fill)].spacing(8).align_y(Center).height(50);
    if !usb {
        let chosen = controller.extras.preset_choice[i];
        // Until something was set up, the mixer's table holds random numbers.
        let stored = input_preset(slot.preset);
        let kind = chosen
            .and_then(input_preset)
            .map(|p| p.kind)
            .or(stored.map(|p| p.kind))
            .or((slot.preset == 0 && (slot.kind as usize) < INPUT_KINDS.len()).then_some(slot.kind));
        let kinds: Vec<Named> = INPUT_KINDS.iter().enumerate().map(|(k, n)| Named(k as u16, t(n))).collect();
        let kind_now = kind.map(|k| Named(k as u16, t(INPUT_KINDS[k as usize])));
        let presets: Vec<Named> =
            INPUT_PRESETS.iter().filter(|p| kind.is_none_or(|k| k == p.kind)).map(|p| Named(p.id, t(p.name))).collect();
        let preset_now = chosen.and_then(input_preset).or(stored).map(|p| Named(p.id, t(p.name)));
        if editable {
            line = line
                .push(
                    pick_list(kinds, kind_now, move |k| {
                        InterfaceMessage::Extra(Extra::Slot(i, ChannelSlot { kind: k.0 as u8, preset: 0, ..slot }))
                    })
                    .placeholder(t("Type"))
                    .width(Length::Fixed(126.0))
                    .text_size(13)
                    .padding([7, 8]),
                )
                .push(
                    pick_list(presets, preset_now, move |p| InterfaceMessage::Extra(Extra::PresetPicked(i, p.0)))
                        .placeholder(t("Preset"))
                        .width(Length::Fixed(126.0))
                        .text_size(13)
                        .padding([7, 8]),
                );
        }
        line = line.push(action(
            t("APPLY"),
            chosen.filter(|_| editable).map(|_| InterfaceMessage::Extra(Extra::PresetApply(i))),
            false,
            70.0,
        ));
    } else {
        line = line.push(Space::new().width(338));
    }
    container(line).padding([6, 14]).width(Fill).style(style::rounded_bg(style::SIDEBAR_BG, 4.0)).into()
}
