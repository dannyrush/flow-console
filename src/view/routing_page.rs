//! Routing: headphones, monitors, USB and effect returns.

use crate::lang::t;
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
            t("PHONES"),
            vec![
                pair(t("Source"), tag::PHONES_USE_MON, "MAIN", "MON 1/2"),
                pair(t("Taken from"), tag::PHONES_POST, t("PRE FADER"), t("POST FADER")),
            ],
        ))
        .push(section(
            t("MONITOR OUT 1/2"),
            vec![
                pair(t("Channels sent"), tag::MON_POST, t("PRE FADER"), t("POST FADER")),
                pair(t("Stereo link"), tag::MON_STEREO_LINK, t("OFF"), t("ON")),
            ],
        ))
        .push(section(t("BT/USB CHANNEL"), vec![pair(t("BT/USB play"), tag::PHONES_ONLY, t("MAIN MIX"), t("PHONES ONLY"))]))
        .push(section(
            t("USB AUDIO"),
            vec![
                pair(t("USB mode"), tag::USB_STREAMING, t("RECORDING"), "STREAMING"),
                pair(t("Channel 5/6 plays"), tag::CH56_USB12, t("INPUT 5/6"), "USB 1/2"),
                pair(t("Channel 7/8 plays"), tag::CH78_USB34, t("INPUT 7/8"), "USB 3/4"),
                choice(t("Monitor out plays"), [monitor_feed("MON MIX", 0), monitor_feed("USB 1/2", 1), monitor_feed("USB 3/4", 2)]),
            ],
        ))
        .push(section(t("EFFECTS TO"), vec![effect("FX 1", 0), effect("FX 2", 1)]))
        .spacing(16)
        .max_width(760);
    scrollable(iced::widget::container(content).padding(iced::Padding { right: 14.0, ..iced::Padding::ZERO }).width(Fill))
        .height(Fill)
        .into()
}
