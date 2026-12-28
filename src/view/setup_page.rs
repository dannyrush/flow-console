//! Setup menu (gear icon): side menu with snapshots, FX, overviews and
//! preferences; the selected page is shown on the right.

use crate::lang::t;
use super::icons::{icon, Icon};
use super::style::{self, BOLD};
use super::top_bar::{centered_in, TOP_BAR_HEIGHT};
use crate::model::{flow8::FLOW8Controller, message::InterfaceMessage, page::Page};
use iced::{
    widget::{button, column, container, row, text, Column, Space},
    Center, Element, Fill, Length,
};

const MENU_WIDTH: f32 = 210.0;

pub fn view_setup<'a>(controller: &'a FLOW8Controller, content: Element<'a, InterfaceMessage>) -> Element<'a, InterfaceMessage> {
    let header = row![
        text(t("SETUP")).size(15).font(BOLD).color(style::WHITE).width(Fill),
        button(container(icon(Icon::Close, 20.0, 20.0, style::WHITE)).center(Fill))
            .on_press(InterfaceMessage::NavigateTo(Page::Mixer))
            .width(38)
            .height(38)
            .padding(0)
            .style(style::ghost(style::SIDEBAR_BG, style::WHITE)),
    ]
    .align_y(Center)
    .height(Length::Fixed(TOP_BAR_HEIGHT))
    .padding([0, 14]);

    let line = || container(Space::new().height(1)).width(Fill).style(style::bg(style::MENU_LINE));
    let mut menu = Column::new().push(line());
    for page in Page::SETUP_PAGES {
        let (background, color) = if controller.current_page == page {
            (style::ACCENT_YELLOW, style::STRIP_TEXT)
        } else {
            (style::MENU_ITEM, style::WHITE)
        };
        menu = menu.push(
            button(container(text(page.to_string()).size(14).font(BOLD))
                .center_y(Fill)
                .padding(iced::Padding { top: 28.0 * style::FONT_DROP, ..iced::Padding::ZERO }))
                .on_press(InterfaceMessage::NavigateTo(page))
                .width(Fill)
                .height(42)
                .padding([0, 14])
                .style(style::square(background, color)),
        );
        menu = menu.push(line());
    }

    let side = column![
        container(header).style(style::bg(style::SIDEBAR_BG)),
        container(menu).width(Fill).height(Fill).style(style::bg(style::MENU_ITEM)),
    ]
    .width(Length::Fixed(MENU_WIDTH));

    let title = controller.current_page.to_string();
    row![
        side,
        column![
            container(centered_in(title, 15.0, style::WHITE))
                .width(Fill)
                .height(Length::Fixed(TOP_BAR_HEIGHT))
                .style(style::bg(style::SIDEBAR_BG)),
            container(content).padding(18).width(Fill).height(Fill).style(style::bg(style::PANEL_BG)),
        ],
    ]
    .width(Fill)
    .height(Fill)
    .into()
}
