//! Shown until the mixer is connected: searching, pairing, or what to check
//! when it cannot be found.

use crate::lang::{t, tf};
use super::icons::{icon, Icon};
use super::style::{self, BOLD};
use crate::model::{flow8::FLOW8Controller, message::InterfaceMessage};
use crate::service::ble::BleStatus;
use iced::{
    widget::{button, column, container, row, text, Column, Space},
    Center, Color, Element, Fill,
};

fn wide<'a>(label: &'a str, message: InterfaceMessage, background: Color, color: Color) -> Element<'a, InterfaceMessage> {
    button(text(label).size(16).color(color).width(Fill).center())
        .width(320)
        .padding([12, 16])
        .on_press(message)
        .style(style::solid(background, color))
        .into()
}

fn small<'a>(label: &'a str, message: InterfaceMessage) -> Element<'a, InterfaceMessage> {
    button(text(label).size(13).color(style::SOFT_TEXT).width(Fill).center())
        .width(155)
        .padding([8, 10])
        .on_press(message)
        .style(style::solid(style::PANEL_BG, style::SOFT_TEXT))
        .into()
}

pub fn view_pairing(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let dots = ".".repeat((controller.tick_counter as usize / 3) % 4);
    let (color, title, steps): (_, _, &[&str]) = match controller.ble_status {
        BleStatus::WaitingForPair => (
            style::USB_BT_LINE,
            tf("Waiting for pairing{}", &[&dots]),
            &[
                t("1.  On the FLOW 8, open the menu and turn on PAIR APP."),
                t("2.  Pairing finishes automatically (the mixer allows 60 s)."),
                t("3.  This is needed once; the pairing is remembered."),
            ],
        ),
        BleStatus::Unavailable => (
            style::BT_ERROR,
            t("Bluetooth is not available").into(),
            &[t("Turn on Bluetooth on this computer, then start the program again.")],
        ),
        BleStatus::Error | BleStatus::Disconnected => (
            style::BT_ERROR,
            t("FLOW 8 not found over Bluetooth").into(),
            &[
                t("Check that the mixer is on and close to this computer,"),
                t("and that the FLOW Mix app on your phone is closed."),
                t("The program keeps trying by itself."),
            ],
        ),
        status => (
            style::USB_BT_LINE,
            match status {
                BleStatus::Scanning => tf("Searching for FLOW 8{}", &[&dots]),
                BleStatus::Authenticating => tf("Signing in to FLOW 8{}", &[&dots]),
                _ => tf("Connecting to FLOW 8{}", &[&dots]),
            },
            &[t("Make sure the mixer is on and the FLOW Mix app on your phone is closed.")],
        ),
    };

    // Someone new does not know that the mixer has to let this computer in.
    let first_time = matches!(controller.ble_status, BleStatus::Error | BleStatus::Disconnected)
        || controller.ble_status == BleStatus::Scanning && !controller.extras.prefs.connected_before;

    let steps = Column::with_children(steps.iter().map(|s| text(t(s)).size(16).color(style::OFF_WHITE).into()))
        .spacing(8)
        .align_x(Center);
    let mut content = column![
        icon(Icon::Bluetooth, 64.0, 64.0, color),
        text(title).size(26).font(BOLD).color(style::WHITE),
        Space::new().height(4),
        steps,
    ]
    .spacing(10)
    .align_x(Center);
    if first_time {
        content = content.push(Space::new().height(4)).push(
            container(
                column![
                    text(t("FIRST TIME WITH THIS COMPUTER?")).size(14).font(BOLD).color(style::ACCENT_YELLOW),
                    text(t("Open the menu on the FLOW 8 and turn on PAIR APP.")).size(16).color(style::OFF_WHITE),
                    text(t("The rest happens by itself. This is needed once.")).size(16).color(style::OFF_WHITE),
                ]
                .spacing(8)
                .align_x(Center),
            )
            .padding([14, 24])
            .style(style::rounded_bg(style::PANEL_BG, 4.0)),
        );
    }
    content = content.push(Space::new().height(12));

    let failed = matches!(controller.ble_status, BleStatus::Error | BleStatus::Disconnected);
    if failed {
        content = content.push(wide(t("TRY NOW"), InterfaceMessage::RetryConnection, style::ACCENT_YELLOW, style::STRIP_TEXT));
    }
    if controller.midi_conn.is_some() {
        content = content.push(wide(t("Skip: USB only, no meters"), InterfaceMessage::SkipPairing, style::PANEL_BG, style::WHITE));
    }
    if failed || controller.ble_status == BleStatus::Unavailable {
        content = content.push(
            row![
                small(t("Copy log"), InterfaceMessage::CopyDebugLog),
                small(t("Save log"), InterfaceMessage::SaveDebugLog)
            ]
            .spacing(10),
        );
    }

    container(content)
        .center_x(Fill)
        .center_y(Fill)
        .style(style::bg(style::APP_BG))
        .into()
}
