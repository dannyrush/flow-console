//! Routing: headphones, monitors, USB and effect returns.

use super::form::{choice, offline_hint, section};
use crate::extras::{can_edit, Extra};
use crate::model::{flow8::FLOW8Controller, message::InterfaceMessage};
use crate::service::ble_protocol::tag;
use iced::{widget::{scrollable, Column}, Element, Fill};

pub fn view_routing(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let editable = can_edit(controller);
    let g = &controller.extras.global;
    // Both values of a setting, side by side.
    let pair = |label, tag: u8, off, on| {
        let now = g.value(tag);
        let item = |name, v: u8| (name, now == v, editable.then_some(InterfaceMessage::Extra(Extra::Setting(tag, v))));
        choice(label, [item(off, 0), item(on, 1)])
    };
    let monitor_feed = |name, v: u8| {
        (name, g.mon_routing == v, editable.then_some(InterfaceMessage::Extra(Extra::Setting(tag::MON_ROUTING, v))))
    };
    let effect = |label, slot: usize| {
        let routes = controller.extras.fx[slot].routes;
        choice(
            label,
            ["MAIN", "MON 1", "MON 2"].into_iter().enumerate().map(move |(i, name)| {
                (name, routes[i], editable.then_some(InterfaceMessage::Extra(Extra::FxRoute(slot, i))))
            }),
        )
    };

    let content = Column::new()
        .push(offline_hint(editable))
        .push(section(
            "PHONES",
            vec![
                pair("Source", tag::PHONES_USE_MON, "MAIN", "MON 1/2"),
                pair("Taken from", tag::PHONES_POST, "PRE FADER", "POST FADER"),
            ],
        ))
        .push(section(
            "MONITOR OUT 1/2",
            vec![
                pair("Channels sent", tag::MON_POST, "PRE FADER", "POST FADER"),
                pair("Stereo link", tag::MON_STEREO_LINK, "OFF", "ON"),
            ],
        ))
        .push(section("BT/USB CHANNEL", vec![pair("BT/USB play", tag::PHONES_ONLY, "MAIN MIX", "PHONES ONLY")]))
        .push(section(
            "USB AUDIO",
            vec![
                pair("USB mode", tag::USB_STREAMING, "RECORDING", "STREAMING"),
                pair("Channel 5/6 plays", tag::CH56_USB12, "INPUT 5/6", "USB 1/2"),
                pair("Channel 7/8 plays", tag::CH78_USB34, "INPUT 7/8", "USB 3/4"),
                choice("Monitor out plays", [monitor_feed("MON MIX", 0), monitor_feed("USB 1/2", 1), monitor_feed("USB 3/4", 2)]),
            ],
        ))
        .push(section("EFFECTS TO", vec![effect("FX 1", 0), effect("FX 2", 1)]))
        .spacing(16)
        .max_width(760);
    scrollable(iced::widget::container(content).padding(iced::Padding { right: 14.0, ..iced::Padding::ZERO }).width(Fill))
        .height(Fill)
        .into()
}
