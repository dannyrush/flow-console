//! Channel detail view: gain, low cut, balance, compressor and level knobs on
//! the left; mute/solo, channel number, name and the 4-band EQ on the right.

use crate::lang::t;
use super::controls::{eq_graph, pan_wedge, Knob, KnobLook};
use super::form::{action, input_style};
use super::icons::{bracket, icon, Bracket, Icon};
use super::mixer_page::{is_usb_bt, fader_message, level_text, number_label, target_synced, type_label};
use super::style::{self, BOLD};
use super::top_bar::{centered, centered_in};
use crate::ble_sync::output_for_bus;
use crate::extras::{back_page, can_edit, Confirm, Extra};
use crate::service::ble_protocol as proto;
use crate::model::{channels::{Channel, FourBandEQ}, flow8::FLOW8Controller, message::InterfaceMessage, page::{MixTarget, Page}};
use crate::view::widgets::{format_comp, format_eq, format_gain, format_lowcut, format_pan, hint};
use iced::{
    widget::{button, column, container, row, scrollable, stack, text, text_input, Column, Space},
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
                text(t("BACK")).size(15).font(BOLD).color(style::WHITE)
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

/// The same, but it cannot be used without a message.
pub fn outline_button_maybe<'a>(
    label: &'a str,
    message: Option<InterfaceMessage>,
    on: bool,
    color: Color,
) -> Element<'a, InterfaceMessage> {
    button(centered(label, 14.0)).on_press_maybe(message).width(96).height(38).padding(0).style(style::toggle(on, color)).into()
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
    let output = output_for_bus(target.bus_index());
    let sent = controller.level(ch, output);
    let level = Knob::level(sent, level_text(sent), fader_message(ch, output));
    let level_title = match target {
        MixTarget::Main => t("LEVEL"),
        MixTarget::Mon1 => t("LEVEL MON1"),
        MixTarget::Mon2 => t("LEVEL MON2"),
        MixTarget::Fx1 => t("LEVEL FX1"),
        MixTarget::Fx2 => t("LEVEL FX2"),
    };

    let balance = column![
        text(t("BALANCE")).size(14).font(BOLD).color(style::WHITE),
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
            knob_cell(t("LOW CUT"), s.low_cut_synced || !has_pre, has_pre, low_cut.enabled(has_pre).view(KNOB_MAX)),
        ]
        .spacing(16)
        .height(KNOB_ROW),
        Space::new().height(Fill),
        balance,
        Space::new().height(Fill),
        row![
            knob_cell("COMP", s.compressor_synced || !has_pre, has_pre, comp.enabled(has_pre).reduction(controller.meters.reduction[ch as usize]).view(KNOB_MAX)),
            knob_cell(level_title, target_synced(channel, target), true, level.view(KNOB_MAX)),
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
    let mut second = row![].spacing(12);
    if channel.has_phantom() {
        let awaiting = channel
            .phantom_last_click
            .map(|t| t.elapsed().as_millis() < 500)
            .unwrap_or(false);
        second = second.push(hint(
            outline_button(
                if awaiting { t("AGAIN") } else { "48 V" },
                InterfaceMessage::PhantomPower(ch),
                channel.phantom_pwr.is_on || awaiting,
                style::PHANTOM_RED,
            ),
            t("Double-click to toggle"),
        ));
    }
    second = second.push(hint(
        outline_button_maybe(
            t("Ø PHASE"),
            can_edit(controller).then_some(InterfaceMessage::Extra(Extra::Phase(ch))),
            channel.phase,
            style::ACCENT_YELLOW,
        ),
        t("Turns the signal upside down, for example for the second microphone on a drum"),
    ));
    buttons = buttons.push(second);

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

    let values = eq.gains();
    let synced = [eq.low_synced, eq.low_mid_synced, eq.hi_mid_synced, eq.hi_synced];
    let graph = eq_graph(values.to_vec(), move |band, v| match band {
        0 => InterfaceMessage::EqLow(ch, v),
        1 => InterfaceMessage::EqLowMid(ch, v),
        2 => InterfaceMessage::EqHiMid(ch, v),
        _ => InterfaceMessage::EqHi(ch, v),
    });

    let bands = column![
        band_values(controller, ch, &values, &synced),
        container(graph).height(Fill).width(Fill),
        even_row(eq.freqs.iter().map(|f| band_label(format!("{f} Hz")))),
    ]
    .push(controller.extras.prefs.full_parametric.then(|| parametric_row(controller, channel)))
    .spacing(6)
    .padding(iced::Padding { top: 24.0, bottom: 4.0, left: 0.0, right: 0.0 });

    let body: Element<_> = if controller.extras.presets_open {
        presets_panel(controller, ch)
    } else {
        column![
            stack![bracket(Bracket::Around(t("4 BAND EQ")), Fill, Fill), bands].height(Fill),
            text(t("Drag a point to change a band · double-click resets it to 0 dB · click a number to switch the band off"))
                .size(11)
                .color(style::DIM_TEXT),
            row![
                small_button(t("MY SETTINGS…"), Some(InterfaceMessage::Extra(Extra::PresetsOpen(true))), style::ACCENT_YELLOW, style::BLACK, 130.0),
                Space::new().width(Fill),
                compare_button(controller, ch),
                reset_eq_button(controller, Confirm::PeqReset(ch), Extra::PeqReset(ch)),
            ]
            .spacing(8)
            .align_y(Center),
        ]
        .spacing(8)
        .height(Fill)
        .into()
    };

    container(
        column![header, body]
        .spacing(12),
    )
    .padding([22, 24])
    .width(Fill)
    .height(Fill)
    .style(style::bg(style::PANEL_BG))
    .into()
}

/// The user's own channel settings: stored from this channel or loaded onto it.
fn presets_panel(controller: &FLOW8Controller, ch: u8) -> Element<'_, InterfaceMessage> {
    let e = &controller.extras;
    let extra = InterfaceMessage::Extra;
    let picked = e.preset_pick.as_deref();
    let mut list = Column::new().spacing(4);
    for preset in &e.presets.list {
        let on = picked == Some(preset.name.as_str());
        let (background, color) = if on { (style::ACCENT_YELLOW, style::BLACK) } else { (style::BLACK, style::WHITE) };
        list = list.push(
            button(text(&preset.name).size(15).font(BOLD))
                .on_press(extra(Extra::PresetPick(preset.name.clone())))
                .width(Fill)
                .padding([9, 14])
                .style(style::solid(background, color)),
        );
    }
    if e.presets.list.is_empty() {
        list = list.push(text(t("Nothing stored yet. Set up this channel, type a name and store it.")).size(13).color(style::DIM_TEXT));
    }
    let typed = e.preset_edit.trim().to_string();
    let replacing = e.is_armed(&Confirm::PresetReplace(typed.clone()));
    let loading = picked.is_some_and(|p| e.is_armed(&Confirm::PresetLoad(ch, p.into())));
    let deleting = picked.is_some_and(|p| e.is_armed(&Confirm::PresetDelete(p.into())));
    let when = |allowed: bool, message: Extra| allowed.then(|| extra(message));
    let actions = row![
        action(if replacing { t("OVERWRITE?") } else { t("STORE") }, when(!typed.is_empty(), Extra::PresetStore(ch)), replacing, 104.0),
        action(if loading { t("CLICK AGAIN") } else { t("LOAD") }, when(picked.is_some() && can_edit(controller), Extra::PresetLoad(ch)), loading, 116.0),
        action(if deleting { t("SURE?") } else { t("DELETE") }, when(picked.is_some(), Extra::PresetDelete), deleting, 84.0),
        Space::new().width(Fill),
        action(t("CLOSE"), Some(extra(Extra::PresetsOpen(false))), false, 110.0),
    ]
    .spacing(8);
    column![
        text(t("MY CHANNEL SETTINGS")).size(15).font(BOLD).color(style::ACCENT_YELLOW),
        scrollable(list.width(Fill)).height(Fill),
        text(e.preset_notice.as_deref().unwrap_or(t("Gain, low cut, compressor and EQ. Fader, pan, 48 V and name stay as they are.")))
            .size(12)
            .color(style::SOFT_TEXT),
        text_input(t("Name"), &e.preset_edit)
            .on_input(move |typed| extra(Extra::PresetName(typed)))
            .on_submit(extra(Extra::PresetStore(ch)))
            .size(14)
            .padding(8)
            .style(input_style),
        actions,
    ]
    .spacing(10)
    .height(Fill)
    .into()
}

/// The channel name; typing changes it, ENTER or SAVE sends it to the mixer.
fn name_editor<'a>(controller: &'a FLOW8Controller, channel: &'a Channel) -> Element<'a, InterfaceMessage> {
    let ch = channel.id;
    let edited = controller.extras.name_edit.as_ref().filter(|(c, _)| *c == ch).map(|(_, text)| text.as_str());
    let editable = can_edit(controller);
    let save = InterfaceMessage::Extra(Extra::NameSave(ch));
    let mut input = text_input(t("NAME"), edited.unwrap_or(&channel.name))
        .size(14)
        .padding(6)
        .align_x(Center)
        .style(input_style);
    if editable {
        input = input.on_input(move |t| InterfaceMessage::Extra(Extra::NameEdit(ch, t))).on_submit(save.clone());
    }
    let below: Element<_> = if edited.is_some() {
        action(t("SAVE"), Some(save), false, 70.0)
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
    let (label, color) = if armed { (t("CLICK AGAIN"), style::MUTE_RED) } else { (t("RESET EQ"), style::MENU_ITEM) };
    small_button(label, can_edit(controller).then_some(InterfaceMessage::Extra(message)), color, style::WHITE, 104.0)
}

pub fn small_button<'a>(
    label: &'a str,
    message: Option<InterfaceMessage>,
    background: Color,
    color: Color,
    width: f32,
) -> Element<'a, InterfaceMessage> {
    button(centered(label, 11.0))
        .on_press_maybe(message)
        .width(width)
        .height(26)
        .padding(0)
        .style(style::solid(background, color))
        .into()
}

/// Switches the whole EQ of a channel or output off and back, to compare.
pub fn compare_button<'a>(controller: &FLOW8Controller, id: u8) -> Element<'a, InterfaceMessage> {
    let off = controller.extras.any_band_off(id);
    let (label, color) = if off { (t("EQ IS OFF"), style::MUTE_RED) } else { (t("EQ IS ON"), style::MENU_ITEM) };
    let message = InterfaceMessage::Extra(Extra::EqAll(id));
    hint(small_button(label, Some(message), color, style::WHITE, 116.0), t("Switches the EQ off and back on, to compare"))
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

/// The gain of each band, above its column of the EQ graph. A click switches
/// the band off; its gain stays in brackets and comes back with the next one.
pub fn band_values<'a>(controller: &FLOW8Controller, id: u8, values: &[u8], synced: &[bool]) -> Element<'a, InterfaceMessage> {
    even_row(values.iter().zip(synced).enumerate().map(|(band, (v, synced))| {
        let band = band as u8;
        let off = controller.extras.band_off(id, band);
        let (label, color) = match off {
            Some(gain) => (format!("{} ({})", t("OFF"), format_eq(gain).trim_end_matches(" dB")), style::UNSYNCED),
            None => (format_eq(*v), style::WHITE),
        };
        let mut r = row![].spacing(4).align_y(Center);
        if !synced {
            r = r.push(text("\u{25CF}").size(9).color(style::UNSYNCED));
        }
        let size = if off.is_some() { 12 } else { 14 };
        r = r.push(text(label).size(size).font(BOLD).color(color).wrapping(text::Wrapping::None));
        let switch = button(r)
            .on_press(InterfaceMessage::Extra(Extra::EqBand(id, band)))
            .padding([2, 6])
            .style(style::solid(style::SIDEBAR_BG, color));
        container(switch).center_x(Fill).into()
    }))
    .into()
}

pub fn band_label<'a>(label: String) -> Element<'a, InterfaceMessage> {
    text(label).size(14).font(BOLD).color(style::WHITE).width(Fill).center().into()
}

pub fn even_row<'a>(items: impl Iterator<Item = Element<'a, InterfaceMessage>>) -> iced::widget::Row<'a, InterfaceMessage> {
    iced::widget::Row::with_children(items.collect::<Vec<_>>()).width(Fill)
}
