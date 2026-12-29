//! Visual style modelled on the look of the FLOW 8 mobile app:
//! flat dark-grey surfaces, light-grey channel strips, black header areas,
//! a yellow accent for the active mode and coloured bus tabs.

use iced::{
    border::Radius,
    theme::Palette,
    widget::{button, container},
    Background, Border, Color, Shadow, Theme,
};
use std::sync::LazyLock;

/// Bold UI font used for labels, tabs and channel numbers.
///
/// Bahnschrift ships with Windows and is close to the mobile app's typeface;
/// other systems fall back to their own sans-serif.
pub const BOLD: iced::Font = iced::Font {
    family: iced::font::Family::Name("Bahnschrift"),
    // The text engine only finds this font under its normal weight; at UI
    // sizes that is already as sturdy as the mobile app's lettering.
    weight: iced::font::Weight::Normal,
    ..iced::Font::DEFAULT
};
pub const REGULAR: iced::Font = BOLD;
/// Bahnschrift sits this much (of its size) above the middle of its line.
pub const FONT_DROP: f32 = if cfg!(target_os = "windows") { 0.1 } else { 0.0 };

/// Width of the master (bus output) column; shared by the top bar so the
/// "MAIN OUT" header lines up with the master fader below it.
pub const MASTER_WIDTH: f32 = 164.0;
/// Headphone column at the right edge.
pub const PHONES_WIDTH: f32 = 112.0;
/// Height of the label band + black header area above the faders.
pub const STRIP_HEADER_BAND: f32 = 44.0;
pub const STRIP_HEADER_AREA: f32 = 70.0;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: 1.0,
    }
}

// ── Palette ───────────────────────────────────────────────────────────
pub const APP_BG: Color = rgb(0x1C, 0x1D, 0x22);
pub const TOPBAR_BG: Color = rgb(0x30, 0x30, 0x2C);
pub const PANEL_BG: Color = rgb(0x30, 0x30, 0x2C);
pub const SIDEBAR_BG: Color = rgb(0x1C, 0x1D, 0x22);
pub const BLACK: Color = rgb(0x00, 0x00, 0x00);
pub const WHITE: Color = rgb(0xFF, 0xFF, 0xFF);
pub const OFF_WHITE: Color = rgb(0xEE, 0xEE, 0xEE);
pub const LABEL_BAND: Color = rgb(0xFF, 0xFF, 0xFF);
pub const STRIP_LIGHT: Color = rgb(0xBB, 0xBB, 0xBB);
pub const STRIP_DARK: Color = rgb(0xAA, 0xAA, 0xAA);
pub const STRIP_TEXT: Color = rgb(0x2A, 0x2A, 0x2A);
pub const DIM_TEXT: Color = rgb(0x9A, 0x9A, 0x9A);
pub const WEDGE_LIGHT: Color = rgb(0x4A, 0x4A, 0x4A);
/// Wedge and marker colours of the pan control, per kind of bus.
pub const PAN_GREY: (Color, Color) = (WEDGE_LIGHT, WHITE);
pub const PAN_MASTER: (Color, Color) = (rgb(0x66, 0x66, 0x66), WHITE);
pub const PAN_FX: (Color, Color) = (FX_PURPLE_DARK, rgb(0xFF, 0x66, 0xFF));
pub const PAN_MON: (Color, Color) = (MON_GREEN_DARK, rgb(0x00, 0xFF, 0x66));
pub const TICK_MINOR: Color = rgb(0x8A, 0x8A, 0x84);
pub const BRACKET: Color = rgb(0xAA, 0xAA, 0xAA);
pub const SOFT_TEXT: Color = rgb(0xC4, 0xC4, 0xC4);
pub const MENU_ITEM: Color = rgb(0x4A, 0x4A, 0x4A);
pub const MENU_LINE: Color = rgb(0xEE, 0xE8, 0xD8);
pub const FX_PURPLE_DARK: Color = rgb(0x7F, 0x2F, 0xAF);
pub const MON_GREEN_DARK: Color = rgb(0x00, 0x3D, 0x00);
pub const USB_BT_LINE: Color = rgb(0x00, 0xA2, 0xFF);
pub const USB_BT_BLUE: Color = rgb(0x15, 0x38, 0x87);
pub const USB_BT_BLUE_DARK: Color = rgb(0x07, 0x18, 0x45);
pub const MASTER_BG: Color = rgb(0x1C, 0x1D, 0x22);
pub const MASTER_HEADER_BG: Color = rgb(0x28, 0x28, 0x27);
pub const ACCENT_YELLOW: Color = rgb(0xFB, 0xB8, 0x1E);
pub const FX_PURPLE: Color = rgb(0xA8, 0x3E, 0xE9);
pub const MON_GREEN: Color = rgb(0x00, 0xC0, 0x3F);
pub const BT_BLUE: Color = rgb(0x15, 0x38, 0x87);
pub const BT_GREY: Color = rgb(0x55, 0x58, 0x5E);
pub const BT_BUSY: Color = rgb(0xE0, 0xA0, 0x20);
pub const BT_ERROR: Color = rgb(0xC8, 0x3A, 0x3A);
pub const MUTE_RED: Color = rgb(0xE5, 0x3B, 0x3B);
pub const SOLO_YELLOW: Color = rgb(0xF5, 0xC5, 0x18);
pub const PHANTOM_RED: Color = rgb(0xD8, 0x2E, 0x2E);
pub const METER_GREEN: Color = rgb(0x2E, 0xD3, 0x5A);
pub const METER_YELLOW: Color = rgb(0xF2, 0xC9, 0x1C);
/// The line that shows a working compressor or limiter.
pub const REDUCTION: Color = rgb(0xFF, 0xE0, 0x2E);
pub const METER_RED: Color = rgb(0xF0, 0x3A, 0x2E);
/// Rims and the DONE button while the STAGE is being arranged.
pub const EDIT_GREEN: Color = rgb(0x7E, 0xD3, 0x21);
pub const UNSYNCED: Color = rgb(0xFF, 0xB3, 0x26);

/// For the standard iced widgets, so that they match the rest.
pub static FLOW_THEME: LazyLock<Theme> = LazyLock::new(|| {
    Theme::custom(
        "FLOW".to_string(),
        Palette {
            background: PANEL_BG,
            text: WHITE,
            primary: ACCENT_YELLOW,
            success: MON_GREEN,
            warning: ACCENT_YELLOW,
            danger: MUTE_RED,
        },
    )
});

// ── Containers ────────────────────────────────────────────────────────
pub fn bg(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// Filled box with rounded corners.
pub fn rounded_bg(color: Color, radius: impl Into<Radius>) -> impl Fn(&Theme) -> container::Style {
    let radius = radius.into();
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border { radius, ..Border::default() },
        ..container::Style::default()
    }
}

// ── Buttons ───────────────────────────────────────────────────────────
fn flat(background: Color, text: Color, border: Option<Color>, status: button::Status) -> button::Style {
    let background = match status {
        // White cannot get any lighter.
        button::Status::Hovered if background.r.min(background.g).min(background.b) > 0.9 => lighten(background, -0.16),
        button::Status::Hovered => lighten(background, 0.08),
        button::Status::Pressed => darken(background, 0.08),
        _ => background,
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: text,
        border: Border {
            color: border.unwrap_or(Color::TRANSPARENT),
            width: if border.is_some() { 2.0 } else { 0.0 },
            radius: Radius::from(4.0),
        },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Solid flat button (e.g. the active MIXER mode, a selected bus tab).
pub fn solid(background: Color, text: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| flat(background, text, None, status)
}

/// Text-only button sitting on a coloured surface (e.g. an inactive bus tab).
pub fn ghost(surface: Color, text: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let mut s = flat(surface, text, None, status);
        if matches!(status, button::Status::Active) {
            s.background = None;
        }
        s
    }
}

/// Outlined toggle like MUTE / SOLO in the channel detail view.
pub fn toggle(on: bool, on_color: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        if on {
            flat(on_color, BLACK, Some(on_color), status)
        } else {
            let mut s = flat(PANEL_BG, DIM_TEXT, Some(DIM_TEXT), status);
            if matches!(status, button::Status::Active) {
                s.background = None;
            }
            s
        }
    }
}

/// Flat button without rounded corners (menu rows, header cells).
pub fn square(background: Color, text: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let mut s = flat(background, text, None, status);
        s.border.radius = Radius::from(0.0);
        s
    }
}

/// The BACK column, which gets darker under the pointer.
pub fn sidebar(_: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => rgb(0x0E, 0x0E, 0x10),
        button::Status::Pressed => BLACK,
        _ => SIDEBAR_BG,
    };
    let mut s = flat(background, WHITE, None, button::Status::Active);
    s.border.radius = Radius::from(0.0);
    s
}

/// Round Bluetooth button.
pub fn round(background: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let mut s = flat(background, WHITE, None, status);
        s.border.radius = Radius::from(100.0);
        s.shadow = Shadow {
            color: Color { a: 0.5, ..BLACK },
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 4.0,
        };
        s
    }
}

pub fn lighten(c: Color, amount: f32) -> Color {
    Color {
        r: (c.r + amount).min(1.0),
        g: (c.g + amount).min(1.0),
        b: (c.b + amount).min(1.0),
        a: c.a,
    }
}

pub fn darken(c: Color, amount: f32) -> Color {
    Color {
        r: (c.r - amount).max(0.0),
        g: (c.g - amount).max(0.0),
        b: (c.b - amount).max(0.0),
        a: c.a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_of_every_colour_react_to_the_pointer() {
        for color in [LABEL_BAND, STRIP_LIGHT, USB_BT_BLUE, SIDEBAR_BG, MON_GREEN, ACCENT_YELLOW] {
            let look = |status| square(color, BLACK)(&Theme::Dark, status).background;
            assert_ne!(look(button::Status::Hovered), look(button::Status::Active), "{color:?}");
        }
    }
}
