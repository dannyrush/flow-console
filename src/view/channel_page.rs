//! Channel detail view: gain, low cut, balance, compressor and level knobs on
//! the left; mute/solo, channel number, name and the 4-band EQ on the right.

use super::controls::{eq_graph, pan_wedge, Knob, KnobLook};
use super::form::{action, input_style};
use super::icons::{bracket, icon, Bracket, Icon};
use super::mixer_page::{is_usb_bt, level_text, number_label, target_level, target_message, type_label};
use super::style::{self, BOLD};
use super::top_bar::{centered, centered_in};
use crate::ble_sync::output_for_bus;
use crate::extras::{back_page, can_edit, Confirm, Extra};
use crate::service::ble_protocol as proto;
use crate::model::{channels::{Channel, FourBandEQ}, flow8::FLOW8Controller, message::InterfaceMessage, page::{MixTarget, Page}};
use crate::view::widgets::{format_comp, format_eq, format_gain, format_lowcut, format_pan};
use iced::{
    widget::{button, column, container, row, stack, text, text_input, Space},
    Center, Color, Element, Fill, Length,
};

/// Largest knob on the detail pages.
pub const KNOB_MAX: f32 = 140.0;
/// CC value for 0 dB gain on the -20..+60 dB scale.
const GAIN_UNITY_CC: u8 = 32;
const LEFT_WIDTH: f32 = 330.0;
/// Caption and knob.
const KNOB_ROW: f32 = 160.0;

pub fn back_sidebar<'a>(target: Page) -> Element<'a, InterfaceMessage> {
    button(
        container(
            column![
                icon(Icon::Back, 34.0, 34.0, style::WHITE),
                text("BACK").size(15).font(BOLD).color(style::WHITE)
            ]
            .spacing(8)
            .align_x(Center),
        )
        .center(Fill),
    )
    .on_press(InterfaceMessage::NavigateTo(target))
    .width(Length::Fixed(80.0))
    .height(Fill)
    .style(style::square(style::SIDEBAR_BG, style::WHITE))
    .into()
}

/// A caption above a control; the control fills the rest of the cell.
pub fn knob_cell<'a>(
    title: &'a str,
    synced: bool,
    enabled: bool,
    control: Element<'a, InterfaceMessage>,
) -> Element<'a, InterfaceMessage> {
    let mut label = row![].spacing(4).align_y(Center);
    if !synced {
        label = label.push(text("\u{25CF}").size(10).color(style::UNSYNCED));
    }
    label = label.push(text(title).size(14).font(BOLD).color(if enabled { style::WHITE } else { style::DIM_TEXT }));
    column![label, container(control).center_x(Fill).align_top(Fill)]
        .align_x(Center)
        .spacing(6)
        .width(Fill)
        .height(Fill)
        .into()
}

/// Outlined button like MUTE / SOLO, always the same size.
pub fn outline_button<'a>(
    label: &'a str,
    message: InterfaceMessage,
    on: bool,
    color: Color,
) -> Element<'a, InterfaceMessage> {
    button(centered(label, 14.0))
        .on_press(message)
        .width(96)
        .height(38)
        .padding(0)
        .style(style::toggle(on, color))
        .into()
}

pub fn view_channel(controller: &FLOW8Controller, ch: u8) -> Element<'_, InterfaceMessage> {
    let Some(channel) = controller.channels.get(ch as usize) else {
        return back_sidebar(Page::Mixer);
    };
    row![back_sidebar(back_page(controller)), left_panel(controller, channel), right_panel(controller, channel)]
        .width(Fill)
        .height(Fill)
        .into()
}

fn left_panel<'a>(controller: &'a FLOW8Controller, channel: &'a Channel) -> Element<'a, InterfaceMessage> {
    let s = &channel.channel_strip;
    let ch = channel.id;
    let has_pre = !is_usb_bt(channel);
    let value = |label: String| if has_pre { label } else { String::new() };

    let gain = Knob::new(s.gain, 0..=127, GAIN_UNITY_CC, value(format_gain(s.gain)), move |v| InterfaceMessage::Gain(ch, v));
    let low_cut = Knob::new(s.low_cut, 0..=127, 0, value(format_lowcut(s.low_cut)), move |v| InterfaceMessage::LowCut(ch, v));
    let comp = Knob::new(s.compressor, 0..=100, 0, value(format_comp(s.compressor)), move |v| InterfaceMessage::Compressor(ch, v));
    // Only the level belongs to the tab the channel was opened from, as in the
    // mobile app; everything else is the channel's own.
    let target = controller.mix_target;
    let (sent, sent_synced) = target_level(channel, target);
    let exact = controller.exact_level(ch, output_for_bus(target.bus_index()), sent);
    let level = Knob::level(sent, exact, level_text(sent, exact), target_message(target, ch));
    let level_title = match target {
        MixTarget::Main => "LEVEL",
        MixTarget::Mon1 => "LEVEL MON1",
        MixTarget::Mon2 => "LEVEL MON2",
        MixTarget::Fx1 => "LEVEL FX1",
        MixTarget::Fx2 => "LEVEL FX2",
    };

    let balance = column![
        text("BALANCE").size(14).font(BOLD).color(style::WHITE),
        container(pan_wedge(s.balance, move |v| InterfaceMessage::Balance(ch, v), style::BLACK, style::PAN_GREY, 48.0))
            .style(style::bg(style::BLACK))
            .padding([6, 8]),
        text(format_pan(s.balance)).size(12).color(if s.balance_synced { style::DIM_TEXT } else { style::UNSYNCED }),
    ]
    .spacing(6)
    .align_x(Center);

    let controls = column![
        row![
            knob_cell("GAIN", s.gain_synced || !has_pre, has_pre, gain.enabled(has_pre).meter(controller.meters.channels[ch as usize]).clip(controller.meters.dynamics(ch as usize).clip).view(KNOB_MAX)),
            knob_cell("LOW CUT", s.low_cut_synced || !has_pre, has_pre, low_cut.enabled(has_pre).view(KNOB_MAX)),
        ]
        .spacing(16)
        .height(KNOB_ROW),
        Space::new().height(Fill),
        balance,
        Space::new().height(Fill),
        row![
            knob_cell("COMP", s.compressor_synced || !has_pre, has_pre, comp.enabled(has_pre).reduction(controller.meters.reduction[ch as usize]).view(KNOB_MAX)),
            knob_cell(level_title, sent_synced, true, level.view(KNOB_MAX)),
        ]
        .spacing(16)
        .height(KNOB_ROW),
    ]
    .height(Fill);

    container(
        row![
            container(container(controls).max_height(540)).width(Fill).center_y(Fill),
            bracket(Bracket::Right, Length::Fixed(12.0), Fill),
        ]
        .spacing(12),
    )
    .width(Length::Fixed(LEFT_WIDTH))
    .height(Fill)
    .padding(iced::Padding { top: 22.0, bottom: 22.0, left: 18.0, right: 0.0 })
    .style(style::bg(style::PANEL_BG))
    .into()
}

fn right_panel<'a>(controller: &'a FLOW8Controller, channel: &'a Channel) -> Element<'a, InterfaceMessage> {
    let ch = channel.id;
    let eq = &channel.four_band_eq;
    let usb = is_usb_bt(channel);

    let mut buttons = column![row![
        outline_button("MUTE", InterfaceMessage::Mute(ch, channel.is_muted), channel.is_muted, style::MUTE_RED),
        outline_button("SOLO", InterfaceMessage::Solo(ch, channel.is_soloed), channel.is_soloed, style::SOLO_YELLOW),
    ]
    .spacing(12)]
    .spacing(14);
    if channel.has_phantom() {
        let awaiting = channel
            .phantom_last_click
            .map(|t| t.elapsed().as_millis() < 500)
            .unwrap_or(false);
        buttons = buttons.push(
            row![
                outline_button(
                    if awaiting { "AGAIN" } else { "48 V" },
                    InterfaceMessage::PhantomPower(ch),
                    channel.phantom_pwr.is_on || awaiting,
                    style::PHANTOM_RED,
                ),
                bracket(Bracket::Right, Length::Fixed(12.0), Length::Fixed(34.0)),
                text("DOUBLE-CLICK\nTO TOGGLE").size(10).font(BOLD).color(style::WHITE).center(),
            ]
            .spacing(10)
            .align_y(Center),
        );
    }

    let digits = |s: String, size: f32| text(s).size(size).font(BOLD).color(style::WHITE).line_height(1.0);
    let number: Element<_> = if usb {
        Space::new().into()
    } else {
        match number_label(channel).split_once('/') {
            Some((a, b)) => column![
                digits(a.to_string(), 44.0),
                container(Space::new().height(3)).width(90).style(style::bg(style::APP_BG)),
                digits(b.to_string(), 44.0),
            ]
            .spacing(6)
            .align_x(Center)
            .into(),
            None => digits(number_label(channel), 64.0).into(),
        }
    };

    let (band_bg, box_bg) = if usb { (style::USB_BT_BLUE, style::USB_BT_BLUE_DARK) } else { (style::WHITE, style::BLACK) };
    let badge: Element<_> = if usb {
        icon(Icon::UsbBluetooth, 100.0, 40.0, style::WHITE)
    } else {
        name_editor(controller, channel)
    };
    let name_box = column![
        container(centered_in(type_label(channel), 14.0, style::STRIP_TEXT))
            .width(Fill)
            .height(Length::Fixed(22.0))
            .style(style::bg(band_bg)),
        container(badge).center(Fill).padding(4).style(style::bg(box_bg)),
    ]
    .width(Length::Fixed(130.0))
    .height(Length::Fixed(110.0));

    let header = row![
        container(buttons).align_top(Fill),
        container(number).center(Fill),
        container(name_box).align_top(Fill)
    ]
    .height(Length::Fixed(118.0));

    let values = [eq.low, eq.low_mid, eq.hi_mid, eq.hi];
    let synced = [eq.low_synced, eq.low_mid_synced, eq.hi_mid_synced, eq.hi_synced];
    let graph = eq_graph(values.to_vec(), move |band, v| match band {
        0 => InterfaceMessage::EqLow(ch, v),
        1 => InterfaceMessage::EqLowMid(ch, v),
        2 => InterfaceMessage::EqHiMid(ch, v),
        _ => InterfaceMessage::EqHi(ch, v),
    });

    let bands = column![
        band_values(&values, &synced),
        container(graph).height(Fill).width(Fill),
        even_row(eq.freqs.iter().map(|f| band_label(format!("{f} Hz")))),
    ]
    .push(controller.extras.prefs.full_parametric.then(|| parametric_row(controller, channel)))
    .spacing(6)
    .padding(iced::Padding { top: 24.0, bottom: 4.0, left: 0.0, right: 0.0 });

    container(
        column![
            header,
            stack![bracket(Bracket::Around("4 BAND EQ"), Fill, Fill), bands].height(Fill),
            row![
                text("Drag a point to change a band · double-click resets it to 0 dB · mouse wheel for fine steps")
                    .size(11)
                    .color(style::DIM_TEXT)
                    .width(Fill),
                reset_eq_button(controller, Confirm::PeqReset(ch), Extra::PeqReset(ch)),
            ]
            .align_y(Center),
        ]
        .spacing(12),
    )
    .padding([22, 24])
    .width(Fill)
    .height(Fill)
    .style(style::bg(style::PANEL_BG))
    .into()
}

/// The channel name; typing changes it, ENTER or SAVE sends it to the mixer.
fn name_editor<'a>(controller: &'a FLOW8Controller, channel: &'a Channel) -> Element<'a, InterfaceMessage> {
    let ch = channel.id;
    let edited = controller.extras.name_edit.as_ref().filter(|(c, _)| *c == ch).map(|(_, text)| text.as_str());
    let editable = can_edit(controller);
    let save = InterfaceMessage::Extra(Extra::NameSave(ch));
    let mut input = text_input("NAME", edited.unwrap_or(&channel.name))
        .size(14)
        .padding(6)
        .align_x(Center)
        .style(input_style);
    if editable {
        input = input.on_input(move |t| InterfaceMessage::Extra(Extra::NameEdit(ch, t))).on_submit(save.clone());
    }
    let below: Element<_> = if edited.is_some() {
        action("SAVE", Some(save), false, 70.0)
    } else {
        Space::new().height(0).into()
    };
    column![input, below].spacing(6).align_x(Center).into()
}

/// Frequency and width of each band. The outer two are shelves without a width.
pub fn short_hz(hz: u16) -> String {
    if hz >= 1000 { format!("{:.1}k", hz as f32 / 1000.0) } else { hz.to_string() }
}

/// RESET EQ, which needs a second click. Bluetooth has to be connected.
pub fn reset_eq_button<'a>(controller: &FLOW8Controller, confirm: Confirm, message: Extra) -> Element<'a, InterfaceMessage> {
    let armed = controller.extras.is_armed(&confirm);
    let (label, color) = if armed { ("CLICK AGAIN", style::MUTE_RED) } else { ("RESET EQ", style::MENU_ITEM) };
    button(centered(label, 11.0))
        .on_press_maybe(can_edit(controller).then_some(InterfaceMessage::Extra(message)))
        .width(96)
        .height(24)
        .padding(0)
        .style(style::solid(color, style::WHITE))
        .into()
}

fn parametric_row<'a>(controller: &'a FLOW8Controller, channel: &'a Channel) -> Element<'a, InterfaceMessage> {
    let ch = channel.id;
    let editable = can_edit(controller);
    let eq = &channel.four_band_eq;
    let look = |foot: &str| KnobLook { track: style::MENU_ITEM, foot: foot.into(), ..KnobLook::default() };
    let bands = (0..4usize).map(|band| {
        let hz = eq.freqs[band];
        let position = proto::freq_to_position(proto::PEQ_RANGES[band], hz);
        let default = proto::freq_to_position(proto::PEQ_RANGES[band], FourBandEQ::default().freqs[band]);
        let freq = Knob::new(position, 0..=127, default, short_hz(hz), move |v| InterfaceMessage::Extra(Extra::PeqFreq(ch, band, v)))
            .look(look("Hz"))
            .enabled(editable)
            .view(84.0);
        let mut cell = row![freq].spacing(6);
        if band == 1 || band == 2 {
            let q = eq.qs[band].clamp(1, 101);
            let label = format!("{:.1}", proto::q_byte_to_value(q));
            cell = cell.push(
                Knob::new(q, 1..=101, 6, label, move |v| InterfaceMessage::Extra(Extra::PeqQ(ch, band, v)))
                    .look(look("Q"))
                    .enabled(editable)
                    .view(84.0),
            );
        }
        container(cell).center_x(Fill).into()
    });
    even_row(bands).height(84).into()
}

/// The gain of each band, above its column of the EQ graph.
pub fn band_values<'a>(values: &[u8], synced: &[bool]) -> Element<'a, InterfaceMessage> {
    even_row(values.iter().zip(synced).map(|(v, synced)| {
        let mut r = row![].spacing(4).align_y(Center);
        if !synced {
            r = r.push(text("\u{25CF}").size(9).color(style::UNSYNCED));
        }
        container(r.push(text(format_eq(*v)).size(14).font(BOLD).color(style::WHITE)))
            .center_x(Fill)
            .into()
    }))
    .into()
}

pub fn band_label<'a>(label: String) -> Element<'a, InterfaceMessage> {
    text(label).size(14).font(BOLD).color(style::WHITE).width(Fill).center().into()
}

pub fn even_row<'a>(items: impl Iterator<Item = Element<'a, InterfaceMessage>>) -> iced::widget::Row<'a, InterfaceMessage> {
    iced::widget::Row::with_children(items.collect::<Vec<_>>()).width(Fill)
}
