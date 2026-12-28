use super::form::{action, choice, input_style, labelled, offline_hint, section};
use crate::lang::{t, tf};
use crate::extras::{can_edit, Confirm, Extra, Pref};
use crate::logger;
use crate::lang::Lang;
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
            let name = if armed && !on { t("CLICK AGAIN") } else { name };
            (name, on, (editable && !on).then_some(InterfaceMessage::Extra(Extra::OutputLevel(tag, v))))
        };
        choice(label, [item("+4 dBu", 0), item("-10 dBV", 1)])
    };
    let save = InterfaceMessage::Extra(Extra::DeviceSave);
    let mut name = text_input(t("Mixer name"), e.device_edit.as_deref().unwrap_or(&e.device_name))
        .size(14)
        .padding(8)
        .width(Length::Fixed(260.0))
        .style(input_style);
    if editable {
        name = name.on_input(|t| InterfaceMessage::Extra(Extra::DeviceEdit(t))).on_submit(save.clone());
    }
    let name = row![name, action(t("SAVE"), e.device_edit.as_ref().filter(|_| editable).map(|_| save), false, 80.0)].spacing(10);

    let mut rows: Vec<Element<'_, InterfaceMessage>> = offline_hint(editable).into_iter().collect();
    rows.extend([
        labelled(t("Mixer name"), name),
        choice(t("Foot switch"), [setting("FX MUTE / TAP", tag::FOOT_SNAPSHOT, 0), setting(t("SNAPSHOT UP / DOWN"), tag::FOOT_SNAPSHOT, 1)]),
        output(t("MAIN output level"), tag::MAIN_PAD),
        output(t("Monitor output level"), tag::MON_PAD),
    ]);
    section(t("MIXER"), rows)
}

/// How this program behaves.
fn program_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let p = &controller.extras.prefs;
    let switch = |label, which: Pref, value: bool, off, on| {
        let message = |v: bool| (v != value).then_some(InterfaceMessage::Extra(Extra::Toggle(which)));
        choice(label, [(off, !value, message(false)), (on, value, message(true))])
    };
    let languages = Lang::ALL.map(|l| (l.name(), p.language == l, (p.language != l).then_some(InterfaceMessage::Extra(Extra::Language(l)))));
    let mut rows = vec![
        choice(t("Language"), languages),
        switch(t("Mixer and app layers"), Pref::LayerLink, p.layer_link, t("INDEPENDENT"), t("LAYERS FOLLOW")),
        switch(t("Show decibels"), Pref::Decibel, p.show_decibel, t("OFF"), t("ON")),
        switch(t("Show MUTE and SOLO"), Pref::ShowMute, p.show_mute, t("OFF"), t("ON")),
        switch(t("Finer sliders"), Pref::FinerSliders, p.finer_sliders, t("OFF"), t("ON")),
        switch(t("Full parametric EQ"), Pref::Parametric, p.full_parametric, t("OFF"), t("ON")),
        switch(t("Turning knobs"), Pref::CircularKnobs, p.circular_knobs, t("UP / DOWN"), t("CIRCULAR")),
        switch(t("Closing the window"), Pref::CloseToTray, p.close_to_tray, t("EXITS"), t("HIDES TO TRAY")),
        switch(t("Look for new versions"), Pref::Updates, p.look_for_updates, t("OFF"), t("ONCE A DAY")),
        switch(t("Keep the screen on"), Pref::AlwaysOn, p.always_on, t("OFF"), t("ON")),
    ];
    if cfg!(windows) {
        rows.push(switch(t("Start with Windows"), Pref::Autostart, controller.extras.autostart, t("OFF"), t("IN THE TRAY")));
    }
    section(t("PROGRAM"), rows)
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
        State::Asking => tf("{}  ·  looking for a newer one…", &[&own]),
        State::UpToDate => tf("{}  ·  up to date", &[&own]),
        State::Newer(v) => tf("{}  ·  {} is available", &[&own, &show(v)]),
        State::Failed => tf("{}  ·  could not ask GitHub", &[&own]),
    };
    let button = if matches!(state, State::Newer(_)) {
        action(t("DOWNLOAD"), Some(InterfaceMessage::OpenDownload), false, 110.0)
    } else {
        action(t("CHECK NOW"), (state != State::Asking).then_some(InterfaceMessage::Extra(Extra::UpdateCheck)), false, 110.0)
    };
    row![button, text(news).size(14).color(style::OFF_WHITE)].spacing(12).align_y(Center).into()
}

fn about_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let plain = |s: &'static str| text(s).size(14).color(style::OFF_WHITE);
    section(
        t("ABOUT"),
        vec![
            plain(t("An unofficial desktop controller for the Behringer FLOW 8 mixer.")).into(),
            labelled(t("Version"), version_row(controller)),
            labelled(t("Author of this version"), plain("Damian Zbroiński (dannyrush)")),
            labelled(t("Source code"), link(env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://"), InterfaceMessage::OpenRepository)),
            labelled(t("Original author"), plain("Abel Rocha Espinosa")),
            labelled(t("Original project"), link("github.com/abelroes/flow-8-midi", InterfaceMessage::OpenOriginal)),
            labelled(t("License"), plain(t("GNU GPLv3, no warranty"))),
            labelled(t("Manual"), action(t("OPEN"), Some(InterfaceMessage::OpenManual), false, 80.0)),
        ],
    )
}

fn log_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let bluetooth = controller.ble_status == BleStatus::Connected;
    let link = match (bluetooth, controller.midi_conn.is_some()) {
        (true, false) => t("Connected: Bluetooth"),
        (true, true) => t("Connected: Bluetooth and USB"),
        (false, true) => t("Connected: USB only"),
        (false, false) => t("Not connected"),
    };
    let count = logger::entry_count();
    let mut lines = Column::new().spacing(1);
    if count > VISIBLE_ENTRIES {
        lines = lines.push(text(tf("... ({} earlier entries omitted)", &[&(count - VISIBLE_ENTRIES)])).size(11));
    }
    for entry in logger::get_recent_entries(VISIBLE_ENTRIES) {
        let color = match entry.level {
            logger::LogLevel::Error => style::METER_RED,
            logger::LogLevel::Warn => style::UNSYNCED,
            _ => style::OFF_WHITE,
        };
        lines = lines.push(text(entry.to_string()).size(11).color(color));
    }
    let system = tf("{} · {} {} · {} entries", &[&link, &std::env::consts::OS, &std::env::consts::ARCH, &count]);
    section(
        t("LOG"),
        vec![
            container(scrollable(lines).width(Fill).height(Length::Fixed(300.0)))
                .style(style::rounded_bg(style::BLACK, 4.0))
                .padding(8)
                .into(),
            row![
                action(t("COPY"), Some(InterfaceMessage::CopyDebugLog), false, 100.0),
                action(t("SAVE FILE"), Some(InterfaceMessage::SaveDebugLog), false, 100.0),
                Space::new().width(Fill),
                text(system).size(12).color(style::DIM_TEXT),
            ]
            .spacing(8)
            .align_y(Center)
            .into(),
        ],
    )
}
