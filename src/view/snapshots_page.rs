//! The 15 snapshots stored in the mixer with the reset tile, and the snapshots
//! kept on this computer.

use crate::lang::{t, tf};
use super::form::{action, input_style, offline_hint, options};
use super::style::{self, BOLD};
use super::top_bar::centered_in;
use crate::extras::{can_edit, Confirm, Extra};
use crate::model::{
    flow8::{FLOW8Controller, SNAPSHOT_COUNT},
    message::InterfaceMessage,
};
use iced::{
    border::Radius,
    widget::{button, column, container, row, scrollable, text, text_input, Column, Space},
    Background, Border, Center, Element, Fill,
};

const GRID_COLS: usize = 4;
const PAGE_WIDTH: f32 = 820.0;

fn extra(message: Extra) -> InterfaceMessage {
    InterfaceMessage::Extra(message)
}

/// Black tile with a grey rim, yellow when selected or under the pointer.
fn tile(selected: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let lit = selected || matches!(status, button::Status::Hovered | button::Status::Pressed);
        let rim = if lit { style::ACCENT_YELLOW } else { iced::Color::from_rgb8(0x66, 0x66, 0x66) };
        button::Style {
            background: Some(Background::Color(style::BLACK)),
            text_color: style::WHITE,
            border: Border { color: rim, width: if selected { 3.0 } else { 2.0 }, radius: Radius::from(3.0) },
            ..button::Style::default()
        }
    }
}

pub fn view_snapshots(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let library = controller.extras.show_library;
    let tabs = options([
        (t("IN THE MIXER"), !library, Some(extra(Extra::ShowLibrary(false)))),
        (t("ON THIS COMPUTER"), library, Some(extra(Extra::ShowLibrary(true)))),
    ]);
    let scope = options(["CH", "FX", "MAIN", "MON", "ROUT"].into_iter().enumerate().map(|(i, name)| {
        (name, controller.extras.global.scope[i], can_edit(controller).then_some(extra(Extra::Scope(i))))
    }));
    let bottom = row![text(t("WHAT TO LOAD")).size(13).font(BOLD).color(style::WHITE), scope].spacing(14).align_y(Center);

    let page = Column::new()
        .push(tabs)
        .push(if library { library_list(controller) } else { mixer_grid(controller) })
        .push(offline_hint(can_edit(controller)))
        .push(bottom)
        .spacing(12)
        .align_x(Center)
        .max_width(PAGE_WIDTH);
    container(page).center_x(Fill).into()
}

fn mixer_grid(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let selected = controller.extras.snapshot;
    let cell = |i: usize| -> Element<'_, InterfaceMessage> {
        if i >= SNAPSHOT_COUNT {
            let armed = controller.reset_armed_at.is_some_and(|t| t.elapsed() < crate::RESET_CONFIRM);
            let (label, size, background, color) = if armed {
                (t("CLICK AGAIN TO RESET"), 13.0, style::MUTE_RED, style::WHITE)
            } else {
                ("RESET", 18.0, style::WHITE, style::STRIP_TEXT)
            };
            let face = container(centered_in(label, size, color)).style(style::bg(background));
            return button(face.width(Fill).height(Fill))
                .on_press(InterfaceMessage::ResetMixer)
                .width(Fill)
                .height(Fill)
                .padding(5)
                .style(tile(false))
                .into();
        }
        let name = controller.snapshot_names.get(i).and_then(|n| n.as_deref()).unwrap_or("");
        let slot = i as u8;
        let loaded = controller.extras.known && controller.extras.global.last_snapshot == slot && !name.is_empty();
        button(column![
            if loaded {
                centered_in(tf("{}  LAST LOADED", &[&format!("{:02}", i + 1)]), 14.0, style::METER_GREEN)
            } else {
                centered_in(format!("{:02}", i + 1), 18.0, style::WHITE)
            },
            container(centered_in(name, 13.0, style::STRIP_TEXT))
                .width(Fill)
                .height(Fill)
                .padding([0, 4])
                .clip(true)
                .style(style::bg(if name.is_empty() { style::STRIP_DARK } else { style::WHITE })),
        ])
        .on_press(extra(Extra::SnapshotPick(slot)))
        .width(Fill)
        .height(Fill)
        .padding(5)
        .style(tile(selected == Some(slot)))
        .into()
    };

    let mut grid = Column::new().spacing(10).height(Fill);
    for start in (0..=SNAPSHOT_COUNT).step_by(GRID_COLS) {
        grid = grid.push(row((start..start + GRID_COLS).map(cell)).spacing(10).height(Fill));
    }
    column![container(grid).max_height(440), mixer_actions(controller)].spacing(12).height(Fill).into()
}

fn mixer_actions(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let Some(slot) = controller.extras.snapshot else {
        return container(text(t("Click a snapshot to load, save, rename or delete it.")).size(13).color(style::DIM_TEXT))
            .height(34)
            .center_x(Fill)
            .center_y(34)
            .into();
    };
    let e = &controller.extras;
    let stored = controller.snapshot_names.get(slot as usize).and_then(|n| n.as_deref());
    let editable = can_edit(controller);
    let when = |allowed: bool, message: InterfaceMessage| allowed.then_some(message);
    let saving = e.is_armed(&Confirm::SnapshotSave(slot));
    let deleting = e.is_armed(&Confirm::SnapshotDelete(slot));
    let typed = e.snapshot_edit.as_deref();
    let renamed = typed.is_some_and(|t| !t.trim().is_empty() && Some(t.trim()) != stored);
    row![
        text(format!("{:02}", slot + 1)).size(18).font(BOLD).color(style::ACCENT_YELLOW),
        text_input(t("Name"), typed.or(stored).unwrap_or(""))
            .on_input(|t| extra(Extra::SnapshotName(t)))
            .size(14)
            .padding(8)
            .width(Fill)
            .style(input_style),
        action(t("LOAD"), when(stored.is_some(), InterfaceMessage::LoadSnapshot(slot)), false, 84.0),
        action(if saving { t("OVERWRITE?") } else { t("SAVE MIX") }, when(editable, extra(Extra::SnapshotSave)), saving, 108.0),
        action(t("RENAME"), when(editable && stored.is_some() && renamed, extra(Extra::SnapshotRename)), false, 90.0),
        action(if deleting { t("SURE?") } else { t("DELETE") }, when(editable && stored.is_some(), extra(Extra::SnapshotDelete)), deleting, 84.0),
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

fn library_list(controller: &FLOW8Controller) -> Element<'_, InterfaceMessage> {
    let e = &controller.extras;
    let editable = can_edit(controller);
    let picked = e.library_pick.as_ref();
    let mut list = Column::new().spacing(4);
    for entry in &e.library.entries {
        let on = picked == Some(&entry.path);
        let (background, color) = if on { (style::ACCENT_YELLOW, style::BLACK) } else { (style::BLACK, style::WHITE) };
        list = list.push(
            button(row![text(&entry.name).size(15).font(BOLD).width(Fill), text(&entry.saved).size(12)].align_y(Center))
                .on_press(extra(Extra::LibraryPick(entry.path.clone())))
                .width(Fill)
                .padding([9, 14])
                .style(style::solid(background, color)),
        );
    }
    if e.library.entries.is_empty() {
        list = list.push(text(t("No snapshots on this computer yet. Type a name and store the present mix.")).size(13).color(style::DIM_TEXT));
    }

    let by_name = e.prefs.library_by_name;
    let top = row![
        container(options([
            (t("BY DATE"), !by_name, Some(extra(Extra::LibrarySort(false)))),
            ("A–Z", by_name, Some(extra(Extra::LibrarySort(true)))),
        ]))
        .width(220),
        Space::new().width(Fill),
        action(t("IMPORT FILE…"), Some(extra(Extra::LibraryImport)), false, 130.0),
    ];

    let loading = picked.is_some_and(|p| e.is_armed(&Confirm::LibraryLoad(p.clone())));
    let deleting = picked.is_some_and(|p| e.is_armed(&Confirm::LibraryDelete(p.clone())));
    let on_pick = |allowed: bool, message: Extra| (allowed && picked.is_some()).then(|| extra(message));
    let named = !e.library_edit.trim().is_empty();
    let actions = row![
        text_input(t("Name"), &e.library_edit)
            .on_input(|t| extra(Extra::LibraryName(t)))
            .size(14)
            .padding(8)
            .width(Fill)
            .style(input_style),
        action(t("STORE MIX"), (editable && named).then(|| extra(Extra::LibraryStore)), false, 104.0),
        action(if loading { t("REPLACE MIX?") } else { t("LOAD") }, on_pick(editable, Extra::LibraryLoad), loading, 118.0),
        action(t("RENAME"), on_pick(named, Extra::LibraryRename), false, 90.0),
        action(if deleting { t("SURE?") } else { t("DELETE") }, on_pick(true, Extra::LibraryDelete), deleting, 84.0),
    ]
    .spacing(8);

    let notice = text(e.notice.as_deref().unwrap_or("")).size(13).color(style::SOFT_TEXT);
    column![top, scrollable(list.width(Fill)).height(Fill), notice, actions].spacing(10).height(Fill).into()
}
