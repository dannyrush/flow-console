//! Output bus detail view (Main / Mon1 / Mon2): level, limiter, balance and
//! the 9-band graphic EQ.

use crate::lang::t;
use super::channel_page::{
    back_sidebar, band_captions, band_values, compare_button, dragged_curve, even_row, knob_cell, outline_button,
    outline_button_maybe, parametric_button, reset_button, short_hz, small_button, BUTTON_HEIGHT, KNOB_MAX,
};
use super::controls::{eq_graph, Knob, KnobLook, KnobScale};
use super::eq_curve::{Band, Shape};
use super::icons::{bracket, icon, side_text, Bracket, Icon};
use super::mixer_page::{fader_message, level_text};
use super::top_bar::centered;
use super::style::{self, BOLD};
use crate::model::{
    channels::{Bus, BusType, FxSlot},
    flow8::FLOW8Controller,
    message::InterfaceMessage,
    page::Page,
};
use crate::ble_sync::output_for_bus;
use crate::extras::{can_edit, Confirm, Extra, LOW_CUT_START, MAX_DELAY};
use crate::service::ble_protocol as proto;
use crate::view::widgets::{format_limiter, format_pan, format_percent, hint};
use iced::{
    widget::{button, column, container, row, responsive, scrollable, slider, text, Space},
    Center, Element, Fill, Length, Size,
};

/// Limiter range is -30..0 dB; 127 = 0 dB (limiter off).
const LIMITER_OFF_CC: u8 = 127;

pub fn view_bus(controller: &FLOW8Controller, idx: u8) -> Element<'_, InterfaceMessage> {
    let Some(bus) = controller.buses.get(idx as usize) else {
        return back_sidebar(Page::Mixer);
    };
    if bus.bus_type == BusType::Fx {
        let slot = &controller.fx_slots[(bus.index - 3) as usize];
        return row![back_sidebar(Page::Mixer), fx_panel(controller, bus, slot)]
            .width(Fill)
            .height(Fill)
            .into();
    }
    row![back_sidebar(Page::Mixer), output_panel(controller, bus)]
        .width(Fill)
        .height(Fill)
        .into()
}

fn level_knob<'a>(controller: &FLOW8Controller, bus: &Bus) -> Element<'a, InterfaceMessage> {
    let output = output_for_bus(bus.index);
    let level = controller.level(output, output);
    Knob::level(level, level_text(level), fader_message(output, output))
        .meter(controller.meters.output[0])
        .clip(controller.meters.dynamics(7).clip)
        .view(KNOB_MAX)
}

/// FX engine page: preset list, the two effect parameters, FX mute and tap
/// tempo (per the FLOW 8 manual: PARAM 1 = 0..100 %, PARAM 2 = A/B switch,
/// MUTE mutes both FX engines, TAP only works for FX 2 delay/echo presets 1-12).
fn fx_panel<'a>(controller: &'a FLOW8Controller, bus: &'a Bus, slot: &'a FxSlot) -> Element<'a, InterfaceMessage> {
    let fx = slot.id;
    let info = slot.preset_info();

    let mut presets = iced::widget::Column::new().spacing(2);
    for (i, p) in slot.presets().iter().enumerate() {
        let active = slot.preset as usize == i;
        let btn = button(
            row![
                text(format!("{:>2}", i + 1)).size(13).font(BOLD).width(28),
                text(p.name).size(13).font(BOLD)
            ]
            .align_y(Center),
        )
        .on_press(InterfaceMessage::FxPreset(fx, i as u8))
        .width(Fill)
        .padding([5, 10]);
        presets = presets.push(if active {
            btn.style(style::solid(style::FX_PURPLE, style::BLACK))
        } else {
            btn.style(style::solid(style::BLACK, style::WHITE))
        });
    }
    let presets = container(scrollable(presets).height(Fill))
        .width(Length::Fixed(230.0))
        .height(Fill);

    let level = container(knob_cell(t("LEVEL"), bus.bus_strip.level_synced, true, level_knob(controller, bus))).height(170);
    let param1 = container(knob_cell(
        info.param1_label,
        slot.param1_synced,
        true,
        Knob::new(slot.param1, 0..=100, 50, format_percent(slot.param1), move |v| InterfaceMessage::FxParam1(fx, v)).view(KNOB_MAX),
    ))
    .height(170);

    let on = slot.param2_is_on();
    let param2_btn = |label: &'static str, value: u8, selected: bool| {
        button(centered(label, 14.0))
            .on_press(InterfaceMessage::FxParam2(fx, value))
            .width(Fill)
            .height(38)
            .padding(0)
            .style(style::toggle(selected, style::FX_PURPLE))
    };
    let param2 = column![
        text(t("PARAMETER 2")).size(14).font(BOLD).color(style::WHITE),
        row![param2_btn(info.param2_off, 0, !on), param2_btn(info.param2_on, 127, on)].spacing(10),
    ]
    .spacing(8)
    .align_x(Center)
    .width(Length::Fixed(320.0));

    // Tap tempo is only meaningful for FX 2 delay/echo presets 1-12.
    let mut actions = row![outline_button("FX MUTE", InterfaceMessage::FxMute, controller.fx_muted, style::MUTE_RED)].spacing(12);
    if fx == 1 && slot.preset < 12 {
        actions = actions.push(outline_button("TAP", InterfaceMessage::TapTempo, false, style::ACCENT_YELLOW));
    }

    let heading = row![
        text(info.name).size(30).font(BOLD).color(style::FX_PURPLE),
        Space::new().width(Fill),
        text(title(bus)).size(30).font(BOLD).color(style::WHITE),
    ]
    .align_y(Center);
    let controls = column![
        heading,
        row![level, param1].spacing(20),
        param2,
        actions,
        text(t("FX MUTE mutes both FX engines (FX 1 and FX 2).")).size(11).color(style::DIM_TEXT),
    ]
    .spacing(24)
    .align_x(Center)
    .width(Fill);

    container(row![presets, bracket(Bracket::Right, Length::Fixed(12.0), Fill), controls].spacing(18))
        .padding([22, 24])
        .width(Fill)
        .height(Fill)
        .style(style::bg(style::PANEL_BG))
        .into()
}

fn title(bus: &Bus) -> String {
    match bus.bus_type {
        BusType::Main => "MAIN".into(),
        BusType::Monitor => format!("MONITOR {}", bus.index),
        BusType::Fx if bus.index == 3 => t("EFFECT 1").into(),
        BusType::Fx => t("EFFECT 2").into(),
    }
}

/// Frequency and width of each band of an output, one row of knobs each.
fn parametric_rows<'a>(controller: &FLOW8Controller, bus: u8, freqs: [u16; 9], qs: [u8; 9]) -> Element<'a, InterfaceMessage> {
    let editable = can_edit(controller) && !controller.extras.eq_bypassed(output_for_bus(bus));
    let low_cut = controller.extras.low_cut(bus).is_some();
    let look = |foot: &str| KnobLook { track: style::MENU_ITEM, foot: foot.into(), ..KnobLook::default() };
    let cell = |knob: Element<'a, InterfaceMessage>| container(knob).center_x(Fill).into();
    let freq = (0..9usize).map(|band| {
        let cut = band == 0 && low_cut;
        let range = if cut { proto::LOW_CUT_RANGE } else { proto::EQ_RANGE };
        let start = proto::freq_to_position(range, if cut { LOW_CUT_START } else { proto::GEQ_FREQS[band] });
        let turned = move |v| InterfaceMessage::Extra(Extra::GeqFreq(bus, band, v));
        let knob = Knob::new(proto::freq_to_position(range, freqs[band]), 0..=127, start, short_hz(freqs[band]), turned);
        cell(knob.look(look("Hz")).enabled(editable).view(66.0))
    });
    let width = (0..9usize).map(|band| {
        let q = qs[band].clamp(1, 101);
        let turned = move |v| InterfaceMessage::Extra(Extra::GeqQ(bus, band, v));
        let knob = Knob::new(q, 1..=101, proto::GEQ_Q, if band == 0 && low_cut { "\u{2013}".into() } else { format!("{:.1}", proto::q_byte_to_value(q)) }, turned);
        cell(knob.look(look("Q")).enabled(editable && !(band == 0 && low_cut)).view(66.0))
    });
    column![even_row(freq).height(66), even_row(width).height(66)].spacing(4).into()
}

const SAMPLES_PER_MS: f32 = 48.0;
/// How far sound travels in a millisecond.
const METRES_PER_MS: f32 = 0.343;

/// Delay of the output in steps of 0.1 ms, for loudspeakers further away.
fn delay_row<'a>(controller: &FLOW8Controller, bus: &Bus) -> Element<'a, InterfaceMessage> {
    let idx = bus.index;
    let ms = bus.delay as f32 / SAMPLES_PER_MS;
    let step = (ms * 10.0).round();
    let last = (MAX_DELAY as f32 / SAMPLES_PER_MS * 10.0).round();
    let set = move |step: f32| InterfaceMessage::Extra(Extra::Delay(idx, (step * SAMPLES_PER_MS / 10.0).round() as u32));
    let editable = can_edit(controller);
    let nudge = |label, to: f32| {
        let allowed = editable && (0.0..=last).contains(&to);
        small_button(label, allowed.then(|| set(to)), style::MENU_ITEM, style::WHITE, BUTTON_HEIGHT)
    };
    let control: Element<_> = if editable {
        slider(0.0..=last, step.min(last), set).step(1.0f32).width(Fill).into()
    } else {
        Space::new().width(Fill).into()
    };
    row![
        text(t("DELAY")).size(13).font(BOLD).color(style::WHITE),
        nudge("\u{2013}", step - 1.0),
        control,
        nudge("+", step + 1.0),
        column![
            text(format!("{ms:.1} ms")).size(14).font(BOLD).color(style::WHITE),
            text(format!("{:.1} m", ms * METRES_PER_MS)).size(12).color(style::SOFT_TEXT),
        ]
        .width(Length::Fixed(62.0)),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

/// The frequency under the first band; a click makes the band a low cut and
/// a point again.
fn first_band_mode<'a>(bus: u8, hz: u16, low_cut: bool, off: bool) -> Element<'a, InterfaceMessage> {
    let (sign, background, ink) = if low_cut {
        (Icon::LowCut, style::ACCENT_YELLOW, style::BLACK)
    } else {
        (Icon::Peak, style::MENU_ITEM, style::WHITE)
    };
    let face = row![icon(sign, 16.0, 16.0, ink), text(format!("{hz} Hz")).size(14).font(BOLD).wrapping(text::Wrapping::None)]
        .spacing(5)
        .align_y(Center);
    let mode = button(face)
        .on_press_maybe((!off).then_some(InterfaceMessage::Extra(Extra::LowCutMode(bus, !low_cut))))
        .padding([2, 7])
        .style(style::solid(background, ink));
    let tip = if low_cut { t("Band 1 is a low cut. Click to make it a normal band") } else { t("Click to make band 1 a low cut, 20 to 600 Hz") };
    container(hint(mode, tip)).center_x(Fill).into()
}

/// Below this height the knobs leave their room to the curve, which can do the same.
const KNOBS_FROM: f32 = 400.0;

fn eq_panel<'a>(controller: &'a FLOW8Controller, bus: &'a Bus, size: Size) -> Element<'a, InterfaceMessage> {
    let (bus_idx, bus_id, output) = (bus.index, bus.id, output_for_bus(bus.index));
    let eq = &bus.nine_band_eq;
    let values = eq.gains().to_vec();
    let known = controller.extras.geq.get(bus_idx as usize).copied().flatten();
    let mut freqs = known.map_or(proto::GEQ_FREQS, |(freqs, _)| freqs);
    let low_cut = controller.extras.low_cut(bus_idx);
    freqs[0] = low_cut.unwrap_or(freqs[0]);
    let parametric = known.filter(|_| controller.extras.prefs.full_parametric && can_edit(controller));
    let shown = band_values(controller, output, &values, &eq.bands_synced);
    let off = controller.extras.eq_bypassed(output);
    let graph = match parametric {
        Some((_, qs)) => {
            let points = (0..9).map(|i| Band {
                shape: if i == 0 && low_cut.is_some() { Shape::LowCut } else { Shape::Peak },
                hz: freqs[i],
                q: qs[i],
                gain: values[i],
                range: if i == 0 && low_cut.is_some() { proto::LOW_CUT_RANGE } else { proto::EQ_RANGE },
                off: controller.extras.band_off(output, i as u8).is_some(),
            });
            dragged_curve(output, points.collect(), off)
        }
        None => {
            let mut values = values;
            if let Some(hz) = low_cut {
                values[0] = proto::freq_to_position(proto::LOW_CUT_RANGE, hz);
            }
            eq_graph(values, off, low_cut.is_some(), move |band, v| {
                if band == 0 && low_cut.is_some() {
                    return InterfaceMessage::Extra(Extra::GeqFreq(bus_idx, 0, v));
                }
                InterfaceMessage::BusNineBandEq(bus_idx, bus_id, band as u8, v)
            })
        }
    };
    let mut captions = band_captions(&freqs, parametric.is_some());
    let captions = if known.is_some() && can_edit(controller) {
        captions.next();
        even_row(std::iter::once(first_band_mode(bus_idx, freqs[0], low_cut.is_some(), off)).chain(captions))
    } else {
        even_row(captions)
    }
    .align_y(Center);
    let button = |content| container(content).width(Length::Fixed(108.0));
    let bands = column![shown, container(graph).width(Fill).height(Fill), captions]
        .push(parametric.filter(|_| size.height >= KNOBS_FROM).map(|(_, q)| parametric_rows(controller, bus_idx, freqs, q)))
        .push(
            row![
                container(delay_row(controller, bus)).width(Fill),
                button(reset_button(controller, t("RESET DELAY"), Confirm::DelayReset(bus_idx), Extra::DelayReset(bus_idx), bus.delay > 0)),
                container(Space::new()).width(2).height(BUTTON_HEIGHT).style(style::bg(style::MENU_ITEM)),
                button(compare_button(controller, output)),
                button(parametric_button(controller)),
                button(reset_button(controller, t("RESET EQ"), Confirm::GeqReset(bus_idx), Extra::GeqReset(bus_idx), true)),
            ]
            .spacing(8)
            .align_y(Center),
        )
        .spacing(6)
        .width(Fill);
    row![
        bracket(Bracket::Left(t("9 BAND EQ")), Length::Fixed(22.0), Fill),
        bands,
        bracket(Bracket::Right, Length::Fixed(12.0), Fill)
    ]
    .spacing(10)
    .height(Fill)
    .into()
}

fn output_panel<'a>(controller: &'a FLOW8Controller, bus: &'a Bus) -> Element<'a, InterfaceMessage> {
    let (bus_idx, bus_id) = (bus.index, bus.id);
    let s = &bus.bus_strip;
    let dial = |knob: Element<'a, InterfaceMessage>, synced: bool| -> Element<'a, InterfaceMessage> {
        let dot = text(if synced { "" } else { "\u{25CF}" }).size(10).color(style::UNSYNCED);
        row![container(knob).width(136).height(136), dot].into()
    };

    // ── Top row: level, balance, name, limiter ──
    let mut top = row![
        bracket(Bracket::Left(""), Length::Fixed(12.0), Fill),
        side_text(t("LEVEL"), false, Fill),
        dial(level_knob(controller, bus), s.level_synced),
    ]
    .spacing(8)
    .align_y(Center)
    .height(Length::Fixed(140.0));
    if bus.has_balance() {
        let balance = Knob::new(s.balance, 0..=127, 64, format_pan(s.balance), move |v| InterfaceMessage::BusBalance(bus_idx, bus_id, v))
            .scale(KnobScale::Centred);
        top = top.push(side_text(t("BALANCE"), false, Fill)).push(dial(balance.view(KNOB_MAX), s.balance_synced));
    }
    let when = |message| can_edit(controller).then_some(InterfaceMessage::Extra(message));
    top = top.push(
        column![
            text(title(bus)).size(36).font(BOLD).color(style::WHITE).wrapping(text::Wrapping::None),
            row![
                outline_button_maybe("MUTE", when(Extra::OutputMute(bus_idx)), bus.is_muted, style::MUTE_RED),
                outline_button_maybe("SOLO", when(Extra::OutputSolo(bus_idx)), bus.is_soloed, style::SOLO_YELLOW),
            ]
            .spacing(8),
        ]
        .spacing(10)
        .align_x(Center)
        .width(Fill),
    );
    if bus.has_limiter() {
        let limiter = Knob::new(s.limiter, 0..=127, LIMITER_OFF_CC, format_limiter(s.limiter), move |v| {
            InterfaceMessage::BusLimiter(bus_idx, bus_id, v)
        });
        top = top.push(dial(limiter.reduction(controller.meters.reduction[7]).view(KNOB_MAX), s.limiter_synced)).push(side_text("LIMITER", true, Fill));
    }
    top = top.push(bracket(Bracket::Right, Length::Fixed(12.0), Fill));

    // The lower part depends on the room there is.
    let content: Element<_> = if bus.has_nine_band_eq() {
        responsive(move |size| eq_panel(controller, bus, size)).into()
    } else {
        Space::new().into()
    };

    container(column![container(top).padding(iced::Padding { left: 10.0, ..iced::Padding::ZERO }), content].spacing(22))
        .padding([22, 18])
        .width(Fill)
        .height(Fill)
        .style(style::bg(style::PANEL_BG))
        .into()
}
