use super::icons::{icon, Icon};
use crate::lang::{t, tf};
use super::mixer_page::Outputs;
use super::style::{self, BOLD, PHONES_WIDTH};
use crate::model::{
    flow8::FLOW8Controller,
    message::InterfaceMessage,
    page::{MixTarget, Page},
};
use crate::extras::{Extra, Pref};
use crate::service::ble::BleStatus;
use iced::{
    widget::{button, column, container, responsive, row, text, tooltip, tooltip::Position, Space},
    Center, Color, Element, Fill, Length,
};

pub const TOP_BAR_HEIGHT: f32 = 50.0;
/// Dark line between the bar and the strips below it.
pub const TOP_BAR_GAP: f32 = 4.0;
const MODE_WIDTH: f32 = 74.0;

pub fn tab_color(target: MixTarget) -> Color {
    match target {
        MixTarget::Fx1 | MixTarget::Fx2 => style::FX_PURPLE,
        MixTarget::Mon1 | MixTarget::Mon2 => style::MON_GREEN,
        MixTarget::Main => style::WHITE,
    }
}

/// A caption centred both ways, for buttons of a fixed size.
/// Takes the colour of the button unless `centered_in` gives one.
pub fn centered<'a>(label: impl text::IntoFragment<'a>, size: f32) -> Element<'a, InterfaceMessage> {
    drop_center(text(label), size)
}

pub fn centered_in<'a>(label: impl text::IntoFragment<'a>, size: f32, color: Color) -> Element<'a, InterfaceMessage> {
    drop_center(text(label).color(color), size)
}

fn drop_center(label: iced::widget::Text<'_>, size: f32) -> Element<'_, InterfaceMessage> {
    container(label.size(size).font(BOLD).wrapping(text::Wrapping::None))
        .center(Fill)
        .padding(iced::Padding { top: size * 2.0 * style::FONT_DROP, ..iced::Padding::ZERO })
        .into()
}

pub fn view_top_bar(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let bar = responsive(move |area| top_bar(controller, area.width));
    container(bar).height(Length::Fixed(TOP_BAR_HEIGHT + TOP_BAR_GAP)).into()
}

fn top_bar(controller: &FLOW8Controller, width: f32) -> Element<'_, InterfaceMessage> {
    let outputs = Outputs::new(controller, width);
    let gear = button(container(icon(Icon::Gear, 26.0, 26.0, style::WHITE)).center(Fill))
        .on_press(InterfaceMessage::NavigateTo(Page::Snapshots))
        .width(56)
        .height(Fill)
        .padding(0)
        .style(style::square(style::SIDEBAR_BG, style::WHITE));

    let lock = button(container(icon(Icon::Lock, 17.0, 17.0, style::WHITE)).center(Fill))
        .on_press(InterfaceMessage::Extra(Extra::Lock(true)))
        .width(30)
        .height(30)
        .padding(0)
        .style(style::round(style::BT_GREY));
    let lock = tooltip(lock, tip_box(t("Lock the screen").to_string()), Position::Bottom);

    // Only MAIN has room for the other outputs.
    let ready = controller.current_page == Page::Mixer && controller.mix_target == MixTarget::Main;
    let ink = match (ready, outputs.open) {
        (false, _) => style::DIM_TEXT,
        (true, false) => style::WHITE,
        (true, true) => style::BLACK,
    };
    let slide = button(container(icon(Icon::Faders, 17.0, 17.0, ink)).center(Fill))
        .on_press_maybe(ready.then_some(InterfaceMessage::Extra(Extra::Toggle(Pref::AllOutputs))))
        .width(30)
        .height(30)
        .padding(0)
        .style(style::round(if outputs.open { style::ACCENT_YELLOW } else { style::BT_GREY }));
    let slide_tip = if outputs.open { t("Hide MON1, MON2, FX1 and FX2") } else { t("Show the faders of MON1, MON2, FX1 and FX2 next to MAIN") };
    let slide = tooltip(slide, tip_box(slide_tip.to_string()), Position::Bottom);

    let left = row![bt_button(controller), mode_switch(controller), lock, slide]
        .spacing(8)
        .align_y(Center)
        .height(Fill)
        .padding([0, 14]);

    // Five tabs of exactly the same size.
    let mut tabs = row![].spacing(4).height(Fill).padding([7, 8]);
    // With the other outputs open in a small window, their headers do the same.
    let crowded = outputs.open && width - outputs.master - 4.0 * outputs.strip - PHONES_WIDTH < 580.0;
    for target in MixTarget::TABS.into_iter().filter(|_| !crowded) {
        let selected = controller.mix_target == target;
        let color = tab_color(target);
        let tab = button(centered(target.tab_label(), 15.0))
            .on_press(InterfaceMessage::SelectMixTarget(target))
            .width(Length::FillPortion(1))
            .height(Fill)
            .padding(0);
        tabs = tabs.push(if selected {
            tab.style(style::solid(style::BLACK, color))
        } else {
            tab.style(style::ghost(style::TOPBAR_BG, color))
        });
    }

    // The way to the EQ, limiter or effect of this output.
    let output = controller.buses[controller.mix_target.bus_index() as usize].index;
    let master_header = button(centered(controller.mix_target.master_label(), 17.0))
        .on_press(InterfaceMessage::NavigateTo(Page::Bus(output)))
        .width(Length::Fixed(outputs.master))
        .height(Fill)
        .padding(0)
        .style(style::square(tab_color(controller.mix_target), style::STRIP_TEXT));
    let opens = match controller.mix_target {
        MixTarget::Fx1 | MixTarget::Fx2 => t("Open the effect settings"),
        _ => t("Open EQ and limiter"),
    };
    let master_header = tooltip(master_header, tip_box(opens.to_string()), Position::Bottom);
    let phones_header = container(centered_in(t("PHONES"), 17.0, style::WHITE))
        .width(Length::Fixed(PHONES_WIDTH))
        .height(Fill)
        .style(style::bg(style::MENU_ITEM));

    column![
        row![
            gear,
            container(row![left, container(tabs).width(Fill).height(Fill)])
                .width(Fill)
                .height(Fill)
                .style(style::bg(style::TOPBAR_BG)),
            master_header,
        ]
        .extend(MixTarget::BESIDE_MAIN.into_iter().filter(|_| outputs.open).map(|target| {
            button(centered(target.tab_label(), 15.0))
                .on_press(InterfaceMessage::SelectMixTarget(target))
                .width(Length::Fixed(outputs.strip))
                .height(Fill)
                .padding(0)
                .style(style::square(style::SIDEBAR_BG, tab_color(target)))
                .into()
        }))
        .push(phones_header)
        .height(Length::Fixed(TOP_BAR_HEIGHT)),
        container(Space::new().height(TOP_BAR_GAP)).width(Fill).style(style::bg(style::APP_BG)),
    ]
    .into()
}

/// Tells about a newer version, above everything else.
pub fn update_bar<'a>(version: [u32; 3]) -> Element<'a, InterfaceMessage> {
    let item = |label, message, background, color| {
        button(centered(label, 12.0)).on_press(message).width(110).height(24).padding(0).style(style::solid(background, color))
    };
    let news = tf("FLOW Console {} is available", &[&crate::updates::show(version)]);
    container(
        row![
            text(news).size(14).font(BOLD).color(style::BLACK).width(Fill),
            item(t("DOWNLOAD"), InterfaceMessage::OpenDownload, style::BLACK, style::WHITE),
            item(t("LATER"), InterfaceMessage::Extra(Extra::UpdateLater), style::MENU_ITEM, style::WHITE),
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([5, 14])
    .width(Fill)
    .style(style::bg(style::ACCENT_YELLOW))
    .into()
}

fn mode_switch(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let item = |page: Page, name: &'static str| {
        let active = controller.current_page == page;
        let btn = button(centered(name, 15.0))
            .on_press(InterfaceMessage::NavigateTo(page))
            .width(Length::Fixed(MODE_WIDTH))
            .height(Fill)
            .padding(0);
        if active {
            btn.style(style::solid(style::ACCENT_YELLOW, style::BLACK))
        } else {
            btn.style(style::ghost(style::BLACK, style::DIM_TEXT))
        }
    };
    container(row![item(Page::Mixer, "MIXER"), item(Page::Stage, "STAGE")])
        .height(Length::Fixed(32.0))
        .style(style::rounded_bg(style::BLACK, 4.0))
        .into()
}

fn bt_button(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let busy = matches!(
        controller.ble_status,
        BleStatus::Scanning | BleStatus::Connecting | BleStatus::Authenticating | BleStatus::WaitingForPair
    );
    let color = match controller.ble_status {
        BleStatus::Connected => style::BT_BLUE,
        BleStatus::Error => style::BT_ERROR,
        _ if busy => {
            if controller.tick_counter % 5 < 3 {
                style::BT_BUSY
            } else {
                style::BT_GREY
            }
        }
        _ => style::BT_GREY,
    };

    let tip = match controller.ble_status {
        BleStatus::Connected => t("Bluetooth connected — click to disconnect"),
        BleStatus::Scanning => t("Scanning for FLOW 8 LE…"),
        BleStatus::Connecting => t("Connecting to FLOW 8 LE…"),
        BleStatus::Authenticating => t("Authenticating…"),
        BleStatus::WaitingForPair => t("Waiting for PAIR APP on the mixer…"),
        BleStatus::Error => t("Bluetooth error — click to retry"),
        BleStatus::Disconnected => t("Bluetooth disconnected — click to connect"),
        BleStatus::Unavailable => t("No Bluetooth adapter found"),
    };

    let mut btn = button(container(icon(Icon::Bluetooth, 20.0, 20.0, style::WHITE)).center(Fill))
        .width(30)
        .height(30)
        .padding(0)
        .style(style::round(color));
    if controller.ble_status != BleStatus::Unavailable {
        btn = btn.on_press(InterfaceMessage::ToggleBle);
    }

    tooltip(btn, tip_box(tip.to_string()), Position::Bottom).gap(6).into()
}

pub fn tip_box<'a>(content: String) -> Element<'a, InterfaceMessage> {
    container(text(content).size(12).color(style::WHITE))
        .padding(8)
        .style(style::bg(Color::from_rgb8(0x10, 0x10, 0x10)))
        .into()
}
