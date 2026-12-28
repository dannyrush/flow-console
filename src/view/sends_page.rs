use crate::model::{
    channels::Channel,
    flow8::FLOW8Controller,
    message::InterfaceMessage,
};
use crate::service::ble_protocol::{OUT_FX1, OUT_FX2, OUT_MON1, OUT_MON2};
use crate::view::{controls::held_level, mixer_page::{fader_message, level_text}, widgets::{sync_dot, v_slider}};
use iced::{
    widget::{column, container, row, text, Column, Row, Space},
    Center, Element, Fill,
};

const SEND_FADER_HEIGHT: f32 = 250.0;

pub fn view_sends(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let children: Vec<Element<InterfaceMessage>> = controller
        .channels
        .iter()
        .map(|c| build_channel_sends(controller, c))
        .collect();

    Row::with_children(children)
        .spacing(2)
        .width(Fill)
        .height(Fill)
        .padding([0, 8])
        .into()
}

fn build_channel_sends<'a>(controller: &FLOW8Controller, channel: &'a Channel) -> Element<'a, InterfaceMessage> {
    let ch_id = channel.id;
    let send = |label, output, synced| send_fader(label, controller.level(ch_id, output), synced, fader_message(ch_id, output));
    let sends = &channel.sends;

    let mon_group = column![
        row![
            send("1", OUT_MON1, sends.mon1_synced),
            send("2", OUT_MON2, sends.mon2_synced),
        ]
        .spacing(10)
        .align_y(iced::Alignment::End),
        text("Monitor").size(10),
    ]
    .align_x(Center)
    .spacing(4);

    let fx_group = column![
        row![
            send("1", OUT_FX1, sends.fx1_synced),
            send("2", OUT_FX2, sends.fx2_synced),
        ]
        .spacing(10)
        .align_y(iced::Alignment::End),
        text("FX").size(10),
    ]
    .align_x(Center)
    .spacing(4);

    let mut header: Column<'a, InterfaceMessage> = column![text(channel.display_label()).size(13)]
        .align_x(Center);
    if !channel.name.is_empty() {
        header = header.push(text(&channel.name).size(11));
    }

    let content = column![
        header,
        Space::new().height(8),
        row![mon_group, Space::new().width(12), fx_group]
            .align_y(iced::Alignment::End),
    ]
    .align_x(Center)
    .spacing(2)
    .padding([8, 6])
    .width(Fill);

    container(content)
        .style(super::style::rounded_bg(super::style::SIDEBAR_BG, 4.0))
        .width(Fill)
        .padding(2)
        .into()
}

fn send_fader<'a, F>(
    label: &'a str,
    value: u8,
    is_synced: bool,
    on_change: F,
) -> Column<'a, InterfaceMessage>
where
    F: Fn(u8) -> InterfaceMessage + 'a,
{
    column![
        sync_dot(is_synced),
        v_slider(0..=255, value, SEND_FADER_HEIGHT, move |v| on_change(held_level(v as f32)), level_text(value)),
        text(label).size(11),
    ]
    .align_x(Center)
    .spacing(4)
}
