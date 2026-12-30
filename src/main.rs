#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod logger;
mod autostart;
mod ble_sync;
mod extras;
mod lang;
mod model;
pub mod service;
mod tray;
mod updates;
mod view;

use view::{
    bus_page::view_bus, channel_page::view_channel,
    eq_page::view_eq, fx_page::view_fx, inputs_page::view_inputs, mixer_page::view_mixer, routing_page::view_routing, sends_page::view_sends,
    settings_page::{view_program, view_settings}, setup_page::view_setup, snapshots_page::view_snapshots,
    stage_page::view_stage, style, top_bar::view_top_bar,
};
use image::load_from_memory;
use service::ble;
use service::midi::{connect_to_device, list_midi_output_devices, send_cc};
use service::midi_mapper::match_midi_command;
use model::{
    flow8::FLOW8Controller,
    message::InterfaceMessage,
    page::{MixTarget, Page},
};

use iced::{
    widget::{column, scrollable},
    window, Element, Fill, Size, Subscription, Task, Theme,
};

fn open_url(url: &str) {
    if cfg!(target_os = "macos") {
        let _ = std::process::Command::new("open").arg(url).spawn();
    } else if cfg!(target_os = "windows") {
        let _ = std::process::Command::new("cmd")
            .args(["/c", "start", "", url])
            .spawn();
    } else {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn clipboard_cmd() -> &'static str {
    if cfg!(target_os = "macos") {
        "pbcopy"
    } else if cfg!(target_os = "windows") {
        "clip"
    } else {
        "xclip"
    }
}

const APPLICATION_NAME: &str = "FLOW Console";
const DEMO_NAME: &str = "FLOW Console (demo)";
const PREFERRED_WIDTH: f32 = 1120.0;
const PREFERRED_HEIGHT: f32 = 680.0;
const MIN_WIDTH: f32 = 900.0;
const MIN_HEIGHT: f32 = 500.0;
static ICON: &[u8] = include_bytes!("../resources/icon.ico");

/// As the window was left, as far as it fits on this screen.
fn initial_window_size(left: Option<[f32; 2]>, (max_w, max_h): (f32, f32)) -> Size {
    let [w, h] = left.unwrap_or([PREFERRED_WIDTH, PREFERRED_HEIGHT]);
    Size::new(w.max(MIN_WIDTH).min(max_w), h.max(MIN_HEIGHT).min(max_h))
}

/// Where the preferences are. The demo has none, unless a folder is given.
fn settings_dir() -> Option<std::path::PathBuf> {
    if demo_requested() {
        std::env::var_os("FLOW8_DIR").map(Into::into)
    } else {
        Some(model::prefs::data_dir())
    }
}

fn screen_size_override() -> Option<(f32, f32)> {
    let val = std::env::var("FLOW8_SCREEN").ok()?;
    let (w, h) = val.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

#[cfg(target_os = "windows")]
fn available_screen_size() -> (f32, f32) {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut Rect, flags: u32) -> i32;
        fn GetDpiForSystem() -> u32;
    }

    const SPI_GETWORKAREA: u32 = 0x0030;
    let mut rect = Rect { left: 0, top: 0, right: 0, bottom: 0 };

    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect, 0) };
    if ok != 0 {
        let dpi = unsafe { GetDpiForSystem() };
        let scale = if dpi >= 96 { dpi as f32 / 96.0 } else { 1.0 };

        let w = (rect.right - rect.left) as f32 / scale;
        let h = (rect.bottom - rect.top) as f32 / scale;

        if w > 100.0 && h > 100.0 {
            return (w - 16.0, h - 40.0);
        }
    }

    (f32::INFINITY, f32::INFINITY)
}

#[cfg(not(target_os = "windows"))]
fn available_screen_size() -> (f32, f32) {
    // Not known; the window manager takes care of it.
    (f32::INFINITY, f32::INFINITY)
}

fn boot() -> FLOW8Controller {
    logger::init();
    let mut controller = FLOW8Controller::new();

    controller.ble_available = ble::is_ble_available();
    if controller.ble_available {
        log!("[APP] BLE adapter detected");
        controller.ble_status = ble::BleStatus::Disconnected;
    } else {
        log!("[APP] No BLE adapter — auto-sync unavailable");
    }

    if demo_requested() {
        log!("[APP] Demo mode: no device connection, simulated meters");
        controller.demo_mode = true;
        controller.current_page = demo_start_page();
        controller.mix_target = match std::env::var("FLOW8_MIX").as_deref() {
            Ok("fx1") => MixTarget::Fx1,
            Ok("fx2") => MixTarget::Fx2,
            Ok("mon1") => MixTarget::Mon1,
            Ok("mon2") => MixTarget::Mon2,
            _ => MixTarget::Main,
        };
        controller.mark_all_synced();
        controller.extras = extras::Extras::demo();
        if let Some(dir) = settings_dir() {
            controller.extras.prefs = model::prefs::Prefs::load(&dir);
        }
        demo_variant(&mut controller);
        controller.ble_status = match std::env::var("FLOW8_PAGE").as_deref() {
            Ok("pairing") => ble::BleStatus::WaitingForPair,
            Ok("searching") => ble::BleStatus::Scanning,
            Ok("notfound") => ble::BleStatus::Error,
            _ => controller.ble_status,
        };
        return controller;
    }

    controller.in_tray = start_hidden();
    controller.extras = extras::Extras::load();
    try_connect_flow8(&mut controller);
    controller
}

/// Demo mode only: FLOW8_VARIANT=edit,parametric,library,… opens a page in one
/// of its other states.
fn demo_variant(controller: &mut FLOW8Controller) {
    use extras::{Extra, Pref};
    for variant in std::env::var("FLOW8_VARIANT").unwrap_or_default().split(',') {
        let message = match variant {
            "edit" => Extra::StageEdit,
            "parametric" => Extra::Toggle(Pref::Parametric),
            "update" => {
                controller.extras.updates.pretend();
                continue;
            }
            "library" => Extra::ShowLibrary(true),
            "snapshot" => Extra::SnapshotPick(0),
            "locked" => Extra::Lock(true),
            "pair" => Extra::Pair(0, true),
            "presets" => Extra::PresetsOpen(true),
            "eqoff" => {
                let ch = service::ble_protocol::OUT_MAIN;
                for (id, gain) in [(0, 90), (ch, 100)] {
                    extras::update(controller, Extra::EqBand(id, 1));
                    controller.extras.prefs.eq_off.iter_mut().for_each(|b| if b.0 == id { b.2 = gain });
                }
                extras::update(controller, Extra::Delay(0, 600));
                Extra::Phase(0)
            }
            "pl" | "de" | "es" | "fr" => Extra::Language(lang::Lang::from_code(variant)),
            "names" => {
                for (ch, name) in [(0, "VOCAL"), (1, "VOCAL 2"), (2, "ACOUSTIC GUITAR"), (4, "KEYBOARD")] {
                    controller.channels[ch].name = name.into();
                }
                controller.channels[1].phantom_pwr.is_on = true;
                Extra::Pair(0, true)
            }
            "sendmute" => {
                for (source, level) in [(0, 150), (1, 170), (4, 120)] {
                    change(controller, InterfaceMessage::Fader { source, output: service::ble_protocol::OUT_FX1, level });
                }
                Extra::SendMute(1, service::ble_protocol::OUT_FX1)
            }
            "bypass" => {
                for id in [2, service::ble_protocol::OUT_MAIN] {
                    extras::update(controller, Extra::EqAll(id));
                }
                continue;
            }
            "naming" => Extra::NameOpen(2),
            "outputs" => {
                controller.extras.global.mon_stereo_link = true;
                Extra::Toggle(Pref::AllOutputs)
            }
            "nomute" => Extra::Toggle(Pref::ShowMute),
            "known" => {
                controller.extras.prefs.connected_before = true;
                continue;
            }
            "exits" => Extra::Toggle(Pref::CloseToTray),
            "nodb" => Extra::Toggle(Pref::Decibel),
            "off" => Extra::Slot(2, service::ble_protocol::ChannelSlot::default()),
            _ => continue,
        };
        extras::update(controller, message);
    }
    let widths = [service::ble_protocol::GEQ_Q; 9];
    controller.extras.geq = [Some((service::ble_protocol::GEQ_FREQS, widths)); 3];
    if std::env::var("FLOW8_VARIANT").is_ok_and(|v| v.contains("curve")) {
        let main = service::ble_protocol::OUT_MAIN;
        let points = [(0, 0, 110, 0, 50), (0, 1, 420, 12, 46), (0, 2, 3200, 9, 84), (0, 3, 11000, 0, 78), (main, 2, 260, 14, 44), (main, 5, 1900, 10, 76), (main, 7, 7000, 12, 82)];
        for (id, band, hz, q, gain) in points {
            extras::update(controller, Extra::EqPoint(id, band, hz, q, gain));
        }
    }
    if std::env::var("FLOW8_VARIANT").is_ok_and(|v| v.contains("lowcut")) {
        extras::update(controller, Extra::LowCutMode(0, true));
        extras::update(controller, Extra::GeqFreq(0, 0, 60));
    }
    controller.extras.global.last_snapshot = 1;
    controller.snapshot_names[0] = Some("KONCERT".into());
    controller.snapshot_names[1] = Some("PRÓBA".into());
}

/// Demo mode only: FLOW8_PAGE=stage | channel:N | bus:N | settings picks the start page.
fn demo_start_page() -> Page {
    let Ok(spec) = std::env::var("FLOW8_PAGE") else {
        return Page::Mixer;
    };
    let (kind, arg) = spec.split_once(':').unwrap_or((spec.as_str(), "0"));
    let n: u8 = arg.parse().unwrap_or(0);
    match kind {
        "stage" => Page::Stage,
        "channel" => Page::Channel(n.min(6)),
        "bus" => Page::Bus(n.min(4)),
        "settings" => Page::Settings,
        "program" => Page::Program,
        "snapshots" => Page::Snapshots,
        "routing" => Page::Routing,
        "inputs" => Page::Inputs,
        "fx" => Page::Fx,
        "eq" => Page::Eq,
        "sends" => Page::Sends,
        _ => Page::Mixer,
    }
}

fn theme(_: &FLOW8Controller, _: window::Id) -> Theme {
    style::FLOW_THEME.clone()
}

fn demo_requested() -> bool {
    std::env::var("FLOW8_DEMO").is_ok_and(|v| v != "0")
}

/// The demo has no tray icon unless FLOW8_TRAY is set, to test it.
fn tray_allowed() -> bool {
    !demo_requested() || std::env::var("FLOW8_TRAY").is_ok()
}

/// Started by Windows after signing in: only the tray icon is shown.
fn start_hidden() -> bool {
    tray_allowed() && std::env::args().any(|a| a == autostart::HIDDEN)
}

/// Keeps the drawing away from OpenGL, which old graphics cards end up with:
/// iced loses every canvas but the last one there. DirectX 12 comes with a
/// software driver, and without any of these the processor draws the window.
fn choose_graphics() {
    const NAME: &str = "WGPU_BACKEND";
    if std::env::var_os(NAME).is_none() {
        std::env::set_var(NAME, if cfg!(windows) { "dx12" } else { "vulkan,metal" });
    }
}

fn main() -> iced::Result {
    choose_graphics();
    let demo = demo_requested();
    let title = if demo { DEMO_NAME } else { APPLICATION_NAME };
    // Only one copy can be connected to the mixer: show the one that runs.
    let _only_copy = if tray_allowed() {
        match tray::only_copy(title, demo) {
            Some(only) => Some(only),
            None => return Ok(()),
        }
    } else {
        None
    };
    let left = settings_dir().map(|dir| model::prefs::Prefs::peek(&dir)).unwrap_or_default();
    let screen = screen_size_override().unwrap_or_else(available_screen_size);
    let image = load_from_memory(ICON).unwrap();
    let icon = window::icon::from_rgba(image.as_bytes().to_vec(), image.width(), image.height()).unwrap();

    let main_window = window::Settings {
        size: initial_window_size(left.window, screen),
        // A window that starts hidden is maximized when it is shown.
        maximized: left.maximized && !start_hidden(),
        min_size: Some(Size::new(MIN_WIDTH, MIN_HEIGHT)),
        resizable: true,
        visible: !start_hidden(),
        icon: Some(icon),
        position: window::Position::Centered,
        // Decided in `update_program`: to the tray or the end.
        exit_on_close_request: false,
        ..Default::default()
    };
    // A daemon can have two windows: the program and the fader above the tray.
    let start = move || {
        let mut controller = boot();
        let (id, open) = window::open(main_window.clone());
        controller.main_window = Some(id);
        (controller, open.map(InterfaceMessage::WindowOpened))
    };
    iced::daemon(start, update_program, view)
        .title(move |c: &FLOW8Controller, id| {
            // The other name keeps the two apart for `tray`.
            if c.main_window == Some(id) { title.to_string() } else { format!("{title}: fader") }
        })
        .theme(theme)
        .style(|_, _| iced::theme::Style { background_color: style::APP_BG, text_color: style::WHITE })
        .subscription(subscription)
        .antialiasing(true)
        .default_font(style::REGULAR)
        .run()
}

fn start_ble_connection(controller: &mut FLOW8Controller) {
    if !controller.ble_available {
        return;
    }
    if controller.ble_status == ble::BleStatus::Scanning
        || controller.ble_status == ble::BleStatus::Connecting
        || controller.ble_status == ble::BleStatus::Authenticating
        || controller.ble_status == ble::BleStatus::Connected
    {
        return;
    }

    // A session thread that is between reconnect attempts just retries now.
    if ble::session_running() {
        ble::retry_now();
        return;
    }
    let (status_tx, status_rx) = std::sync::mpsc::channel();
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    controller.ble_status_receiver = Some(status_rx);
    controller.ble_event_receiver = Some(event_rx);
    controller.ble_status = ble::BleStatus::Scanning;
    ble::start_session(status_tx, event_tx, controller.ble_connection.clone());
}

/// Bluetooth is what the program works with. A USB cable, if there is one, takes
/// over some of the controls and works on its own when Bluetooth does not.
fn try_connect_flow8(controller: &mut FLOW8Controller) {
    if controller.midi_conn.is_none() {
        match list_midi_output_devices().into_iter().find(|d| d.is_flow8) {
            None => log!("[APP] No FLOW 8 on USB; using Bluetooth only"),
            Some(device) => match connect_to_device(device.index) {
                Ok(conn) => {
                    controller.midi_conn = Some(conn);
                }
                Err(e) => log_warn!("[APP] USB MIDI could not be opened: {}", e),
            },
        }
    }
    // Without Bluetooth on this computer there is nothing to wait for.
    if !controller.ble_available && controller.midi_conn.is_some() {
        controller.ble_gate_passed = true;
    }
    start_ble_connection(controller);
}

fn subscription(controller: &FLOW8Controller) -> Subscription<InterfaceMessage> {
    let live = controller.ble_status == ble::BleStatus::Connected;
    let period = if controller.in_tray && controller.tray_fader.is_none() {
        // A click on the icon should not take long.
        if controller.extras.prefs.tray_fader { 50 } else { 100 }
    } else if controller.demo_mode {
        80
    } else if live {
        16
    } else {
        200
    };
    Subscription::batch([
        iced::time::every(std::time::Duration::from_millis(period)).map(|_| InterfaceMessage::Tick),
        window::close_requests().map(InterfaceMessage::CloseRequested),
        window::resize_events().map(|(id, size)| InterfaceMessage::WindowResized(id, size)),
        iced::event::listen_with(left_window),
    ])
}

fn left_window(event: iced::Event, _: iced::event::Status, id: window::Id) -> Option<InterfaceMessage> {
    use iced::keyboard::{key::Named, Event as Keyboard, Key};
    match event {
        iced::Event::Window(window::Event::Unfocused) => Some(InterfaceMessage::WindowLeft(id)),
        iced::Event::Keyboard(Keyboard::KeyPressed { key: Key::Named(Named::Escape), .. }) => Some(InterfaceMessage::WindowLeft(id)),
        _ => None,
    }
}

/// Windows moves the focus around while the fader opens.
const FADER_SETTLES: std::time::Duration = std::time::Duration::from_millis(400);

/// A click on the tray icon: opens the fader, or the program where there can
/// be none. The click that has just closed the fader does not open it again.
fn tray_clicked(controller: &mut FLOW8Controller, anchor: tray::Anchor) -> Task<InterfaceMessage> {
    if !controller.extras.prefs.tray_fader || controller.extras.locked {
        return show_program(controller);
    }
    if controller.tray_fader.is_some() {
        return close_tray_fader(controller);
    }
    if controller.tray_fader_closed.take().is_some_and(|t| t.elapsed() < FADER_SETTLES) {
        return Task::none();
    }
    let prefs = &controller.extras.prefs;
    let room = anchor.room();
    let size = Size::new(view::tray_fader::width(prefs.tray_faders.len()).min(room.0), (prefs.tray_height as f32).min(room.1));
    let (x, y) = anchor.place((size.width, size.height));
    let (id, open) = window::open(window::Settings {
        size,
        position: window::Position::Specific(iced::Point::new(x, y)),
        resizable: false,
        decorations: false,
        level: window::Level::AlwaysOnTop,
        exit_on_close_request: false,
        #[cfg(windows)]
        platform_specific: window::settings::PlatformSpecific {
            skip_taskbar: true,
            undecorated_shadow: true,
            corner_preference: window::settings::platform::CornerPreference::Round,
            ..Default::default()
        },
        ..Default::default()
    });
    controller.tray_fader = Some((id, std::time::Instant::now()));
    open.map(InterfaceMessage::WindowOpened)
}

fn close_tray_fader(controller: &mut FLOW8Controller) -> Task<InterfaceMessage> {
    let Some((id, _)) = controller.tray_fader.take() else { return Task::none() };
    controller.tray_fader_closed = Some(std::time::Instant::now());
    window::close(id)
}

fn show_program(controller: &mut FLOW8Controller) -> Task<InterfaceMessage> {
    let Some(id) = controller.main_window else { return Task::none() };
    let fader = close_tray_fader(controller);
    controller.in_tray = false;
    let maximize = if controller.extras.prefs.maximized { window::maximize(id, true) } else { Task::none() };
    Task::batch([
        fader,
        window::set_mode(id, window::Mode::Windowed),
        window::minimize(id, false),
        maximize,
        window::gain_focus(id),
    ])
}

/// Handles the window and the tray icon; everything else goes to `update`.
fn update_program(controller: &mut FLOW8Controller, message: InterfaceMessage) -> Task<InterfaceMessage> {
    match message {
        InterfaceMessage::CloseRequested(id) | InterfaceMessage::WindowResized(id, _) if controller.main_window != Some(id) => {
            if matches!(message, InterfaceMessage::CloseRequested(_)) { close_tray_fader(controller) } else { Task::none() }
        }
        InterfaceMessage::CloseRequested(id) if controller.tray.is_some() => {
            log!("[APP] Window hidden, still running in the tray");
            save_window(controller);
            controller.in_tray = true;
            window::set_mode(id, window::Mode::Hidden)
        }
        InterfaceMessage::CloseRequested(_) => exit_program(controller),
        InterfaceMessage::WindowResized(id, size) => {
            window::is_maximized(id).map(move |maximized| InterfaceMessage::WindowSize(size, maximized))
        }
        InterfaceMessage::WindowSize(size, maximized) => {
            window_size(controller, size, maximized);
            Task::none()
        }
        InterfaceMessage::WindowOpened(id) if controller.main_window != Some(id) => window::gain_focus(id),
        InterfaceMessage::WindowOpened(_) => Task::none(),
        InterfaceMessage::WindowLeft(id) => match controller.tray_fader {
            Some((fader, opened)) if fader == id && opened.elapsed() > FADER_SETTLES => close_tray_fader(controller),
            _ => Task::none(),
        },
        message => {
            let tick = matches!(message, InterfaceMessage::Tick);
            let typing = matches!(message, InterfaceMessage::Extra(extras::Extra::NameOpen(_)));
            update(controller, message);
            if tick {
                tray_tick(controller)
            } else if typing {
                iced::widget::operation::focus(view::channel_page::NAME_FIELD)
            } else {
                Task::none()
            }
        }
    }
}

/// Remembers the size of the window for the next start.
fn window_size(controller: &mut FLOW8Controller, size: Size, maximized: bool) {
    // A minimized window has no size, and a hidden one is not the user's doing.
    if controller.in_tray || size.width < MIN_WIDTH - 1.0 || size.height < MIN_HEIGHT - 1.0 {
        return;
    }
    let prefs = &mut controller.extras.prefs;
    let before = (prefs.window, prefs.maximized);
    prefs.maximized = maximized;
    // The size to go back to stays while the window fills the screen.
    if !maximized {
        prefs.window = Some([size.width, size.height]);
    }
    if before != (prefs.window, prefs.maximized) {
        controller.window_resized = Some(std::time::Instant::now());
    }
}

fn save_window(controller: &mut FLOW8Controller) {
    if controller.window_resized.take().is_some() {
        controller.extras.prefs.save();
    }
}

/// Shows or removes the tray icon as set in the preferences and does what was
/// picked there.
fn tray_tick(controller: &mut FLOW8Controller) -> Task<InterfaceMessage> {
    use tray::{Tray, TrayEvent};
    // Soon after the last change, in case the program is not closed properly.
    if controller.window_resized.is_some_and(|t| t.elapsed().as_secs() >= 1) {
        save_window(controller);
    }
    if !controller.window_icons_set {
        let title = if controller.demo_mode { DEMO_NAME } else { APPLICATION_NAME };
        controller.window_icons_set = tray::set_window_icons(title);
    }
    if !controller.extras.prefs.close_to_tray {
        controller.tray = None;
        controller.tray_failed = false;
    } else if controller.tray.is_none() && !controller.tray_failed && tray_allowed() {
        controller.tray = Tray::new(controller.demo_mode);
        controller.tray_failed = controller.tray.is_none();
        if controller.tray_failed {
            log_warn!("[APP] No tray icon; closing the window ends the program");
        }
    }
    // Never without both the window and the icon.
    if controller.in_tray && controller.tray.is_none() {
        return show_program(controller);
    }
    let events = controller.tray.as_ref().map(Tray::events).unwrap_or_default();
    if events.contains(&TrayEvent::Exit) {
        return exit_program(controller);
    }
    if events.contains(&TrayEvent::Open) {
        return show_program(controller);
    }
    for event in events {
        if let TrayEvent::Click(anchor) = event {
            return tray_clicked(controller, anchor);
        }
    }
    // When it never got the focus, nothing tells that the user went elsewhere.
    if controller.tray_fader.is_some_and(|(_, opened)| opened.elapsed() > FADER_SETTLES) && !tray::in_front() {
        return close_tray_fader(controller);
    }
    Task::none()
}

fn exit_program(controller: &mut FLOW8Controller) -> Task<InterfaceMessage> {
    log!("[APP] Exit");
    save_window(controller);
    // Takes the icon away at once instead of when the mouse next passes it.
    controller.tray = None;
    iced::exit()
}

/// Right after signing in to Windows, Bluetooth may not be ready yet.
const BLE_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// Time to confirm RESET with a second click.
pub const RESET_CONFIRM: std::time::Duration = std::time::Duration::from_secs(3);

fn update(controller: &mut FLOW8Controller, message: InterfaceMessage) {
    // RESET wipes the mix, so nothing is sent before the second click.
    if matches!(message, InterfaceMessage::ResetMixer) {
        let confirmed = controller.reset_armed_at.take().is_some_and(|t| t.elapsed() < RESET_CONFIRM);
        if !confirmed {
            controller.reset_armed_at = Some(std::time::Instant::now());
            return;
        }
    }
    if extras::eq_locked(controller, &message) {
        return;
    }
    // The other input of a stereo pair, from where both are now.
    let partner = extras::for_partner(controller, &message).filter(|m| !extras::eq_locked(controller, m));
    change(controller, message);
    if let Some(message) = partner {
        change(controller, message);
    }
}

/// Changes one thing here and in the mixer.
fn change(controller: &mut FLOW8Controller, message: InterfaceMessage) {
    if let InterfaceMessage::Fader { source, output, level } = message {
        return move_fader(controller, source, output, level);
    }
    // Live control goes over Bluetooth when a session is up (the mixer
    // confirms each change); everything else, or no BT, uses USB MIDI.
    if !ble_sync::send_over_ble(controller, &message) {
        match_midi_command(&message, &mut controller.midi_conn);
    }
    update_interface(controller, message);
}

/// Bluetooth takes every step of the mixer's faders, USB MIDI only half as many
/// as there are.
fn move_fader(controller: &mut FLOW8Controller, source: u8, output: u8, level: u8) {
    let Some(message) = ble_sync::level_message(source, output, service::ble_protocol::level_byte_to_cc(level)) else { return };
    controller.extras.send_moved(source, output, level);
    if ble_sync::send_level(controller, source, output, level) || controller.demo_mode {
        controller.level_bytes.insert((source, output), level);
    } else {
        controller.level_bytes.remove(&(source, output));
        match_midi_command(&message, &mut controller.midi_conn);
    }
    update_interface(controller, message);
}

fn view(controller: &FLOW8Controller, id: window::Id) -> Element<'_, InterfaceMessage> {
    if controller.tray_fader.is_some_and(|(fader, _)| fader == id) {
        return view::tray_fader::view_tray_fader(controller);
    }
    // Until the Bluetooth link is up (and paired), show the connection
    // screen instead of a mixer that would not reflect the real state.
    if !controller.demo_mode && !controller.ble_gate_passed {
        return view::pairing_page::view_pairing(controller);
    }
    if controller.demo_mode && !matches!(controller.ble_status, ble::BleStatus::Disconnected | ble::BleStatus::Unavailable) {
        return view::pairing_page::view_pairing(controller);
    }

    let content: Element<'_, InterfaceMessage> = match controller.current_page {
        Page::Mixer => column![view_top_bar(controller), view_mixer(controller)].into(),
        Page::Stage if controller.extras.stage.is_some() => {
            column![view::stage_page::edit_bar(), view_stage(controller)].into()
        }
        Page::Stage => column![view_top_bar(controller), view_stage(controller)].into(),
        Page::Channel(ch) => view_channel(controller, ch),
        Page::Bus(idx) => view_bus(controller, idx),
        Page::Settings => view_setup(controller, view_settings(controller)),
        Page::Program => view_setup(controller, view_program(controller)),
        Page::Eq => view_setup(controller, scrollable(view_eq(controller)).height(Fill).into()),
        Page::Sends => view_setup(controller, scrollable(view_sends(controller)).height(Fill).into()),
        Page::Routing => view_setup(controller, view_routing(controller)),
        Page::Inputs => view_setup(controller, view_inputs(controller)),
        Page::Fx => view_setup(controller, scrollable(view_fx(controller)).height(Fill).into()),
        Page::Snapshots => view_setup(controller, view_snapshots(controller)),
    };

    let content = column![].push(controller.extras.updates.news().filter(|_| !controller.extras.locked).map(view::top_bar::update_bar)).push(content);
    let content = iced::widget::container(content).width(Fill).height(Fill).style(style::bg(style::APP_BG));
    iced::widget::Stack::new()
        .push(content)
        .push(controller.extras.locked.then(view::lock::view_lock))
        .into()
}

/// Simulated meter movement for FLOW8_DEMO mode (no hardware needed).
fn animate_demo_meters(controller: &mut FLOW8Controller) {
    let t = controller.tick_counter as f32 * 0.2;
    let wobble = |seed: f32| {
        let v = 0.55 + 0.25 * (t * 1.7 + seed).sin() + 0.12 * (t * 4.3 + seed * 2.1).sin();
        v.clamp(0.0, 1.0)
    };
    let update = |slot: &mut Option<view::controls::MeterReading>, level: f32| {
        let prev = slot.unwrap_or_default();
        let peak = if level >= prev.peak { level } else { (prev.peak - 0.02).max(level) };
        *slot = Some(view::controls::MeterReading { level, peak });
    };
    for (i, ch) in controller.channels.iter().enumerate() {
        let active = !ch.is_muted && ch.channel_strip.level > 0 && i != 3;
        let fader = ch.channel_strip.level as f32 / 127.0;
        let level = if active { wobble(i as f32 * 1.3) * (0.4 + 0.6 * fader) } else { 0.0 };
        update(&mut controller.meters.channels[i], level);
    }
    let main_fader = controller.buses[0].bus_strip.level as f32 / 127.0;
    for (side, slot) in controller.meters.output.iter_mut().enumerate() {
        let level = wobble(10.0 + side as f32 * 0.4) * main_fader;
        update(slot, level);
    }
    for (i, slot) in controller.meters.beside_main.iter_mut().enumerate() {
        update(slot, wobble(20.0 + i as f32 * 1.7) * controller.buses[i + 1].bus_strip.level as f32 / 127.0);
    }
    let step = (t * 0.3) as u8;
    controller.meters.clipped[2] = Some(std::time::Instant::now());
    controller.meters.reduction = std::array::from_fn(|i| if i % 3 == 1 { 1 + (step + i as u8) % 3 } else { 0 });
}

const SNAPSHOT_RESYNC_DELAY_MS: u64 = 500;

fn update_interface(controller: &mut FLOW8Controller, message: InterfaceMessage) {
    if let Some((id, band, gain)) = extras::eq_change(&message) {
        controller.extras.band_gain_changed(id, band, gain);
    }
    match message {
        // Done in `move_fader`.
        InterfaceMessage::Fader { .. } => {}
        InterfaceMessage::NavigateTo(page) => {
            controller.extras.presets_open = false;
            controller.extras.name_edit = None;
            controller.current_page = page;
        }
        InterfaceMessage::Extra(message) => extras::update(controller, message),
        // Handled in `update_program`.
        InterfaceMessage::CloseRequested(_) | InterfaceMessage::WindowLeft(_) | InterfaceMessage::WindowOpened(_) => {}
        InterfaceMessage::WindowResized(..) | InterfaceMessage::WindowSize(..) => {}
        InterfaceMessage::SelectMixTarget(target) => {
            controller.mix_target = target;
            extras::layer_selected(controller);
        }
        InterfaceMessage::SkipPairing => {
            ble::skip_pairing();
            controller.ble_gate_passed = true;
        }
        InterfaceMessage::ToggleBle => match controller.ble_status {
            ble::BleStatus::Connected | ble::BleStatus::Error => {
                if controller.ble_status == ble::BleStatus::Connected {
                    update_interface(controller, InterfaceMessage::Disconnect);
                } else {
                    controller.ble_status = ble::BleStatus::Disconnected;
                    start_ble_connection(controller);
                }
            }
            ble::BleStatus::Disconnected => start_ble_connection(controller),
            // Scanning / connecting in progress, or no adapter: nothing to do.
            _ => {}
        },
        InterfaceMessage::RetryConnection => {
            log!("[APP] Retrying connection...");
            try_connect_flow8(controller);
        }
        InterfaceMessage::Disconnect => {
            log!("[APP] Disconnecting BLE...");
            ble::stop_session();
            ble_sync::disconnect(controller);
            controller.ble_status = ble::BleStatus::Disconnected;
            controller.mark_all_unsynced();
        }

        InterfaceMessage::Mute(ch, _) => {
            let c = &mut controller.channels[ch as usize];
            c.is_muted = !c.is_muted;
        }
        InterfaceMessage::Solo(ch, _) => {
            let c = &mut controller.channels[ch as usize];
            c.is_soloed = !c.is_soloed;
        }
        InterfaceMessage::Gain(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.channel_strip.gain = value;
            c.channel_strip.gain_synced = true;
        }
        InterfaceMessage::Level(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.channel_strip.level = value;
            c.channel_strip.level_synced = true;
        }
        InterfaceMessage::Balance(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.channel_strip.balance = value;
            c.channel_strip.balance_synced = true;
        }
        InterfaceMessage::LowCut(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.channel_strip.low_cut = value;
            c.channel_strip.low_cut_synced = true;
        }
        InterfaceMessage::Compressor(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.channel_strip.compressor = value;
            c.channel_strip.compressor_synced = true;
        }
        InterfaceMessage::PhantomPower(ch) => {
            let now = std::time::Instant::now();
            let c = &mut controller.channels[ch as usize];
            let is_double = c
                .phantom_last_click
                .map(|prev| now.duration_since(prev).as_millis() < 500)
                .unwrap_or(false);
            if is_double {
                c.phantom_pwr.is_on = !c.phantom_pwr.is_on;
                c.phantom_last_click = None;
                let on = c.phantom_pwr.is_on;
                if !ble_sync::send_phantom(controller, ch, on) {
                    if let Some(conn) = controller.midi_conn.as_mut() {
                        send_cc(conn, ch, 12, if on { 127 } else { 0 });
                    }
                }
            } else {
                c.phantom_last_click = Some(now);
            }
        }

        InterfaceMessage::EqLow(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.four_band_eq.low = value;
            c.four_band_eq.low_synced = true;
        }
        InterfaceMessage::EqLowMid(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.four_band_eq.low_mid = value;
            c.four_band_eq.low_mid_synced = true;
        }
        InterfaceMessage::EqHiMid(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.four_band_eq.hi_mid = value;
            c.four_band_eq.hi_mid_synced = true;
        }
        InterfaceMessage::EqHi(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.four_band_eq.hi = value;
            c.four_band_eq.hi_synced = true;
        }

        InterfaceMessage::SendMon1(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.sends.mon1 = value;
            c.sends.mon1_synced = true;
        }
        InterfaceMessage::SendMon2(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.sends.mon2 = value;
            c.sends.mon2_synced = true;
        }
        InterfaceMessage::SendFx1(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.sends.fx1 = value;
            c.sends.fx1_synced = true;
        }
        InterfaceMessage::SendFx2(ch, value) => {
            let c = &mut controller.channels[ch as usize];
            c.sends.fx2 = value;
            c.sends.fx2_synced = true;
        }

        InterfaceMessage::BusLevel(bus_idx, _, value) => {
            let b = &mut controller.buses[bus_idx as usize];
            b.bus_strip.level = value;
            b.bus_strip.level_synced = true;
        }
        InterfaceMessage::BusBalance(bus_idx, _, value) => {
            let b = &mut controller.buses[bus_idx as usize];
            b.bus_strip.balance = value;
            b.bus_strip.balance_synced = true;
        }
        InterfaceMessage::BusLimiter(bus_idx, _, value) => {
            let b = &mut controller.buses[bus_idx as usize];
            b.bus_strip.limiter = value;
            b.bus_strip.limiter_synced = true;
        }
        InterfaceMessage::BusNineBandEq(bus_idx, _, band_index, value) => {
            let eq = &mut controller.buses[bus_idx as usize].nine_band_eq;
            match band_index {
                0 => eq.freq_62_hz = value,
                1 => eq.freq_125_hz = value,
                2 => eq.freq_250_hz = value,
                3 => eq.freq_500_hz = value,
                4 => eq.freq_1_khz = value,
                5 => eq.freq_2_khz = value,
                6 => eq.freq_4_khz = value,
                7 => eq.freq_8_khz = value,
                8 => eq.freq_16_khz = value,
                _ => {}
            }
            if (band_index as usize) < 9 {
                eq.bands_synced[band_index as usize] = true;
            }
        }

        InterfaceMessage::FxPreset(fx_id, value) => {
            let f = &mut controller.fx_slots[fx_id as usize];
            f.preset = value;
            f.preset_synced = true;
        }
        InterfaceMessage::FxParam1(fx_id, value) => {
            let f = &mut controller.fx_slots[fx_id as usize];
            f.param1 = value;
            f.param1_synced = true;
        }
        InterfaceMessage::FxParam2(fx_id, value) => {
            let f = &mut controller.fx_slots[fx_id as usize];
            f.param2 = value;
            f.param2_synced = true;
        }
        InterfaceMessage::FxMute => {
            controller.fx_muted = !controller.fx_muted;
            let muted = controller.fx_muted;
            match controller.midi_conn.as_mut() {
                Some(conn) => send_cc(conn, 15, 1, if muted { 127 } else { 0 }),
                None => ble_sync::send_fx_mute(controller, muted),
            }
        }
        InterfaceMessage::TapTempo => extras::tap_tempo(controller),

        InterfaceMessage::Tick => {
            controller.tick_counter = controller.tick_counter.wrapping_add(1);

            if controller.demo_mode {
                animate_demo_meters(controller);
            } else if !controller.ble_available
                && controller.tick_counter % 25 == 0
                && controller.started.elapsed() < BLE_WAIT
                && ble::is_ble_available()
            {
                log!("[APP] BLE adapter detected");
                controller.ble_available = true;
                controller.ble_status = ble::BleStatus::Disconnected;
                start_ble_connection(controller);
            }

            if let Some(ref ble_rx) = controller.ble_status_receiver {
                while let Ok(status) = ble_rx.try_recv() {
                    controller.ble_status = status;
                    if status == ble::BleStatus::Connected {
                        controller.ble_gate_passed = true;
                        let prefs = &mut controller.extras.prefs;
                        if !prefs.connected_before {
                            prefs.connected_before = true;
                            prefs.save();
                        }
                    }
                    log!("[BLE] Status: {}", status);
                }
            }

            ble_sync::drain_events(controller, &mut |c, m| update_interface(c, m));
            extras::tick(controller);

            if let Some(pending_at) = controller.snapshot_resync_at {
                if pending_at.elapsed().as_millis() >= SNAPSHOT_RESYNC_DELAY_MS as u128 {
                    controller.snapshot_resync_at = None;
                    if !ble_sync::send(controller, service::ble_protocol::get_mixer_state()) {
                        log_warn!("[APP] No Bluetooth: the state after the snapshot is not known");
                    }
                }
            }
        }

        InterfaceMessage::LoadSnapshot(n) => {
            log!("[APP] Loading snapshot {}", n + 1);
            controller.mark_all_unsynced();
            controller.extras.forget_eq_off(None);
            controller.snapshot_resync_at = Some(std::time::Instant::now());
        }
        InterfaceMessage::ResetMixer => {
            log!("[APP] Resetting mixer to default");
            controller.mark_all_unsynced();
            controller.extras.forget_eq_off(None);
            controller.snapshot_resync_at = Some(std::time::Instant::now());
        }

        InterfaceMessage::OpenManual => {
            open_url(concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/MANUAL.md"));
        }
        InterfaceMessage::OpenRepository => {
            open_url(env!("CARGO_PKG_REPOSITORY"));
        }
        InterfaceMessage::OpenDownload => open_url(updates::PAGE),
        InterfaceMessage::OpenOriginal => {
            open_url("https://github.com/abelroes/flow-8-midi");
        }
        InterfaceMessage::CopyDebugLog => {
            let export = logger::export_log();
            if let Ok(mut child) = std::process::Command::new(clipboard_cmd())
                .stdin(std::process::Stdio::piped())
                .spawn()
            {
                if let Some(ref mut stdin) = child.stdin {
                    use std::io::Write;
                    let _ = stdin.write_all(export.as_bytes());
                }
                let _ = child.wait();
                log!("[APP] Debug log copied to clipboard");
            } else {
                log_warn!("[APP] Could not access clipboard");
            }
        }
        InterfaceMessage::SaveDebugLog => {
            let export = logger::export_log();
            let filename = format!(
                "flow8-debug-{}.log",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
            );
            match std::fs::write(&filename, &export) {
                Ok(_) => log!("[APP] Debug log saved to {}", filename),
                Err(e) => log_error!("[APP] Failed to save debug log: {}", e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_needs_a_second_click() {
        let mut controller = FLOW8Controller::new();
        controller.mark_all_synced();
        update(&mut controller, InterfaceMessage::ResetMixer);
        assert!(controller.snapshot_resync_at.is_none(), "the first click only arms");
        update(&mut controller, InterfaceMessage::ResetMixer);
        assert!(controller.snapshot_resync_at.is_some());
        assert!(controller.reset_armed_at.is_none());
    }

    #[test]
    fn a_click_on_the_tray_icon_opens_and_closes_the_fader() {
        let anchor = tray::Anchor { icon: (1600, 1060), area: [0, 0, 1920, 1040], dpi: 96 };
        let mut c = FLOW8Controller::new();
        c.main_window = Some(window::Id::unique());
        c.in_tray = true;
        // Unless it is wanted, the program opens.
        let _ = tray_clicked(&mut c, anchor);
        assert!(!c.in_tray && c.tray_fader.is_none());
        c.in_tray = true;
        c.extras.prefs.tray_fader = true;
        let _ = tray_clicked(&mut c, anchor);
        let (id, _) = c.tray_fader.unwrap();
        // The focus still moves around at first.
        let _ = update_program(&mut c, InterfaceMessage::WindowLeft(id));
        assert!(c.tray_fader.is_some() && c.in_tray);
        c.tray_fader = Some((id, std::time::Instant::now() - 2 * FADER_SETTLES));
        let _ = update_program(&mut c, InterfaceMessage::WindowLeft(id));
        assert!(c.tray_fader.is_none());
        // The same click ends on the icon.
        let _ = tray_clicked(&mut c, anchor);
        assert!(c.tray_fader.is_none());
        let _ = tray_clicked(&mut c, anchor);
        assert!(c.tray_fader.is_some());
        // Two clicks open the program in its place.
        let _ = show_program(&mut c);
        assert!(c.tray_fader.is_none() && !c.in_tray);
        // Nothing gets past the lock.
        c.in_tray = true;
        c.extras.locked = true;
        c.tray_fader_closed = None;
        let _ = tray_clicked(&mut c, anchor);
        assert!(c.tray_fader.is_none() && !c.in_tray);
    }

    #[test]
    fn the_window_opens_as_it_was_left() {
        let screen = (1500.0, 900.0);
        assert_eq!(initial_window_size(None, screen), Size::new(PREFERRED_WIDTH, PREFERRED_HEIGHT));
        assert_eq!(initial_window_size(Some([1300.0, 700.0]), screen), Size::new(1300.0, 700.0));
        assert_eq!(initial_window_size(Some([3000.0, 100.0]), screen), Size::new(1500.0, MIN_HEIGHT));

        let mut c = FLOW8Controller::new();
        window_size(&mut c, Size::new(1200.0, 700.0), false);
        window_size(&mut c, Size::new(1920.0, 1000.0), true);
        window_size(&mut c, Size::ZERO, false);
        let prefs = &c.extras.prefs;
        assert_eq!((prefs.window, prefs.maximized), (Some([1200.0, 700.0]), true));
        assert!(c.window_resized.is_some());
        c.in_tray = true;
        window_size(&mut c, Size::new(1000.0, 600.0), false);
        assert!(c.extras.prefs.maximized);
    }
}
