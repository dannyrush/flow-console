use super::form::{action, choice, input_style, labelled, offline_hint, options, section};
use crate::lang::{t, tf};
use crate::extras::{can_edit, Confirm, Extra, Pref};
use crate::logger;
use crate::lang::Lang;
use crate::updates::{show, State};
use super::style;
use super::tray_fader::{channel_name, mixes, source_name, Target, CHANNELS, HEIGHTS, HEIGHT_STEP};
use crate::service::{ble::BleStatus, ble_protocol::{tag, OUT_PHONES}};
use crate::model::{
    flow8::FLOW8Controller,
    message::InterfaceMessage,
};
use iced::{
    widget::{button, container, row, scrollable, slider, text, text_input, Column, Space},
    Center, Element, Fill, Length,
};

const VISIBLE_ENTRIES: usize = 200;

/// Settings kept in the mixer.
pub fn view_settings(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    page(vec![mixer_section(controller)])
}

/// Everything about this program.
pub fn view_program(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    page(vec![program_section(controller), window_section(controller), about_section(controller), log_section(controller)])
}

fn page(sections: Vec<Element<'_, InterfaceMessage>>) -> Element<'_, InterfaceMessage> {
    scrollable(Column::with_children(sections).spacing(16).width(Fill).padding([0, 10])).height(Fill).into()
}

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

fn switch<'a>(label: &'a str, which: Pref, value: bool, off: &'a str, on: &'a str) -> Element<'a, InterfaceMessage> {
    let message = |v: bool| (v != value).then_some(InterfaceMessage::Extra(Extra::Toggle(which)));
    choice(label, [(off, !value, message(false)), (on, value, message(true))])
}

/// How this program behaves.
fn program_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let p = &controller.extras.prefs;
    let languages = Lang::ALL.map(|l| (l.name(), p.language == l, (p.language != l).then_some(InterfaceMessage::Extra(Extra::Language(l)))));
    let rows = vec![
        choice(t("Language"), languages),
        switch(t("Mixer and app layers"), Pref::LayerLink, p.layer_link, t("INDEPENDENT"), t("LAYERS FOLLOW")),
        switch(t("Show decibels"), Pref::Decibel, p.show_decibel, t("OFF"), t("ON")),
        switch(t("Show MUTE and SOLO"), Pref::ShowMute, p.show_mute, t("OFF"), t("ON")),
        switch(t("Finer sliders"), Pref::FinerSliders, p.finer_sliders, t("OFF"), t("ON")),
        switch(t("Full parametric EQ"), Pref::Parametric, p.full_parametric, t("OFF"), t("ON")),
        switch(t("Turning knobs"), Pref::CircularKnobs, p.circular_knobs, t("UP / DOWN"), t("CIRCULAR")),
        switch(t("Look for new versions"), Pref::Updates, p.look_for_updates, t("OFF"), t("ONCE A DAY")),
        switch(t("Keep the screen on"), Pref::AlwaysOn, p.always_on, t("OFF"), t("ON")),
    ];
    section(t("PROGRAM"), rows)
}

/// The window, the icon next to the clock and its faders.
fn window_section(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let p = &controller.extras.prefs;
    let mut rows = vec![switch(t("Closing the window"), Pref::CloseToTray, p.close_to_tray, t("EXITS"), t("HIDES TO TRAY"))];
    if cfg!(windows) {
        rows.push(switch(t("Start with Windows"), Pref::Autostart, controller.extras.autostart, t("OFF"), t("IN THE TRAY")));
        rows.push(switch(t("Click on the tray icon"), Pref::TrayFader, p.tray_fader, t("OPENS THE PROGRAM"), t("SHOWS FADERS")));
        if p.tray_fader {
            rows.extend(tray_fader_rows(controller));
        }
    }
    section(t("WINDOW AND TRAY ICON"), rows)
}

fn tray_fader_rows(controller: &FLOW8Controller) -> Vec<Element<'_, InterfaceMessage>> {
    let p = &controller.extras.prefs;
    let height = slider(HEIGHTS, p.tray_height, |v| InterfaceMessage::Extra(Extra::TrayHeight(v))).step(HEIGHT_STEP).width(Fill);
    let height = row![height, text(format!("{} px", p.tray_height)).size(14).font(style::BOLD).color(style::WHITE).width(60)]
        .spacing(12)
        .align_y(Center);
    let pick = |target: Target| {
        let on = p.tray_faders.contains(&target);
        let last = on && p.tray_faders.len() == 1;
        (source_name(target.1), on, (!last).then_some(InterfaceMessage::Extra(Extra::TrayPick(target))))
    };
    let hint = t("Pick any number of faders: the volume of an output, or how loud a channel is in MAIN, a monitor or an effect.");
    let (_, phones, change) = pick((OUT_PHONES, OUT_PHONES));
    let mut rows = vec![
        labelled(t("Height of these faders"), container(height).max_width(460)),
        text(hint).size(13).color(style::SOFT_TEXT).into(),
        labelled(t("Volume of the outputs"), options(mixes().map(|id| pick((id, id))))),
        choice(t("PHONES"), [(t("OFF"), !phones, change.clone().filter(|_| phones)), (t("ON"), phones, change.filter(|_| !phones))]),
    ];
    rows.extend(CHANNELS.map(|ch| labelled(channel_name(controller, ch), options(mixes().map(|mix| pick((ch, mix)))))));
    rows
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
