use super::form::{action, choice, input_style, labelled, offline_hint, section};
use crate::extras::{can_edit, Confirm, Extra, Pref};
use crate::logger;
use crate::updates::{show, State};
use super::style;
use crate::service::{ble::BleStatus, ble_protocol::tag};
use crate::model::{
    flow8::FLOW8Controller,
    message::InterfaceMessage,
};
use iced::{
    widget::{button, column, container, row, scrollable, text, text_input, Column, Space},
    Center, Element, Fill, Length,
};

const VISIBLE_ENTRIES: usize = 200;

pub fn view_settings(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let content = column![
        mixer_section(controller),
        program_section(controller),
        about_section(controller),
        log_section(controller),
    ]
    .spacing(16)
    .width(Fill)
    .padding([0, 10]);

    scrollable(content).height(Fill).into()
}

/// Settings kept in the mixer.
fn mixer_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let e = &controller.extras;
    let g = &e.global;
    let editable = can_edit(controller);
    let setting = |name, tag: u8, v: u8| {
        (name, g.value(tag) == v, editable.then_some(InterfaceMessage::Extra(Extra::Setting(tag, v))))
    };
    // The step between the two is 14 dB, so it takes a second click.
    let output = |label, tag: u8| {
        let armed = e.is_armed(&Confirm::OutputLevel(tag));
        let item = |name, v: u8| {
            let on = g.value(tag) == v;
            let name = if armed && !on { "CLICK AGAIN" } else { name };
            (name, on, (editable && !on).then_some(InterfaceMessage::Extra(Extra::OutputLevel(tag, v))))
        };
        choice(label, [item("+4 dBu", 0), item("-10 dBV", 1)])
    };
    let save = InterfaceMessage::Extra(Extra::DeviceSave);
    let mut name = text_input("Mixer name", e.device_edit.as_deref().unwrap_or(&e.device_name))
        .size(14)
        .padding(8)
        .width(Length::Fixed(260.0))
        .style(input_style);
    if editable {
        name = name.on_input(|t| InterfaceMessage::Extra(Extra::DeviceEdit(t))).on_submit(save.clone());
    }
    let name = row![name, action("SAVE", e.device_edit.as_ref().filter(|_| editable).map(|_| save), false, 80.0)].spacing(10);

    let mut rows: Vec<Element<'_, InterfaceMessage>> = offline_hint(editable).into_iter().collect();
    rows.extend([
        labelled("Mixer name", name),
        choice("Foot switch", [setting("FX MUTE / TAP", tag::FOOT_SNAPSHOT, 0), setting("SNAPSHOT UP / DOWN", tag::FOOT_SNAPSHOT, 1)]),
        output("MAIN output level", tag::MAIN_PAD),
        output("Monitor output level", tag::MON_PAD),
        labelled("MAIN output delay", text(format!("{:.1} ms", e.delay_ms())).size(14)),
    ]);
    section("MIXER", rows)
}

/// How this program behaves.
fn program_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let p = &controller.extras.prefs;
    let switch = |label, which: Pref, value: bool, off, on| {
        let message = |v: bool| (v != value).then_some(InterfaceMessage::Extra(Extra::Toggle(which)));
        choice(label, [(off, !value, message(false)), (on, value, message(true))])
    };
    let mut rows = vec![
        switch("Mixer and app layers", Pref::LayerLink, p.layer_link, "INDEPENDENT", "LAYERS FOLLOW"),
        switch("Show decibels", Pref::Decibel, p.show_decibel, "OFF", "ON"),
        switch("Show MUTE and SOLO", Pref::ShowMute, p.show_mute, "OFF", "ON"),
        switch("Finer sliders", Pref::FinerSliders, p.finer_sliders, "OFF", "ON"),
        switch("Full parametric EQ", Pref::Parametric, p.full_parametric, "OFF", "ON"),
        switch("Turning knobs", Pref::CircularKnobs, p.circular_knobs, "UP / DOWN", "CIRCULAR"),
        switch("Closing the window", Pref::CloseToTray, p.close_to_tray, "EXITS", "HIDES TO TRAY"),
        switch("Look for new versions", Pref::Updates, p.look_for_updates, "OFF", "ONCE A DAY"),
        switch("Keep the screen on", Pref::AlwaysOn, p.always_on, "OFF", "ON"),
    ];
    if cfg!(windows) {
        rows.push(switch("Start with Windows", Pref::Autostart, controller.extras.autostart, "OFF", "IN THE TRAY"));
    }
    section("PROGRAM", rows)
}

/// Small text that opens a page in the browser.
fn link<'a>(label: &'a str, message: InterfaceMessage) -> Element<'a, InterfaceMessage> {
    button(text(label).size(14).color(style::USB_BT_LINE)).on_press(message).padding(0).style(button::text).into()
}

fn version_row(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let own = env!("CARGO_PKG_VERSION");
    let state = controller.extras.updates.state;
    let news = match state {
        State::NotAsked => own.to_string(),
        State::Asking => format!("{own}  ·  looking for a newer one…"),
        State::UpToDate => format!("{own}  ·  up to date"),
        State::Newer(v) => format!("{own}  ·  {} is available", show(v)),
        State::Failed => format!("{own}  ·  could not ask GitHub"),
    };
    let button = if matches!(state, State::Newer(_)) {
        action("DOWNLOAD", Some(InterfaceMessage::OpenDownload), false, 110.0)
    } else {
        action("CHECK NOW", (state != State::Asking).then_some(InterfaceMessage::Extra(Extra::UpdateCheck)), false, 110.0)
    };
    row![button, text(news).size(14).color(style::OFF_WHITE)].spacing(12).align_y(Center).into()
}

fn about_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let plain = |s: &'static str| text(s).size(14).color(style::OFF_WHITE);
    section(
        "ABOUT",
        vec![
            plain("An unofficial desktop controller for the Behringer FLOW 8 mixer.").into(),
            labelled("Version", version_row(controller)),
            labelled("Author of this version", plain("Damian Zbroiński (dannyrush)")),
            labelled("Source code", link(env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://"), InterfaceMessage::OpenRepository)),
            labelled("Original author", plain("Abel Rocha Espinosa")),
            labelled("Original project", link("github.com/abelroes/flow-8-midi", InterfaceMessage::OpenOriginal)),
            labelled("License", plain("GNU GPLv3, no warranty")),
            labelled("Manual", action("OPEN", Some(InterfaceMessage::OpenManual), false, 80.0)),
        ],
    )
}

fn log_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let bluetooth = controller.ble_status == BleStatus::Connected;
    let link = match (bluetooth, controller.midi_conn.is_some()) {
        (true, false) => "Connected: Bluetooth",
        (true, true) => "Connected: Bluetooth and USB",
        (false, true) => "Connected: USB only",
        (false, false) => "Not connected",
    };
    let count = logger::entry_count();
    let mut lines = Column::new().spacing(1);
    if count > VISIBLE_ENTRIES {
        lines = lines.push(text(format!("... ({} earlier entries omitted)", count - VISIBLE_ENTRIES)).size(11));
    }
    for entry in logger::get_recent_entries(VISIBLE_ENTRIES) {
        let color = match entry.level {
            logger::LogLevel::Error => style::METER_RED,
            logger::LogLevel::Warn => style::UNSYNCED,
            _ => style::OFF_WHITE,
        };
        lines = lines.push(text(entry.to_string()).size(11).color(color));
    }
    let system = format!("{link} · {} {} · {count} entries", std::env::consts::OS, std::env::consts::ARCH);
    section(
        "LOG",
        vec![
            container(scrollable(lines).width(Fill).height(Length::Fixed(300.0)))
                .style(style::rounded_bg(style::BLACK, 4.0))
                .padding(8)
                .into(),
            row![
                action("COPY", Some(InterfaceMessage::CopyDebugLog), false, 100.0),
                action("SAVE FILE", Some(InterfaceMessage::SaveDebugLog), false, 100.0),
                Space::new().width(Fill),
                text(system).size(12).color(style::DIM_TEXT),
            ]
            .spacing(8)
            .align_y(Center)
            .into(),
        ],
    )
}
