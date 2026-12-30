use core::fmt;

use crate::lang::t;
use super::channels::{BusIdx, ChannelId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Main fader view (all channels + selected bus master).
    Mixer,
    /// Knob-based performance view.
    Stage,
    /// Detail view of one input channel (gain, low cut, comp, 4-band EQ).
    Channel(ChannelId),
    /// Detail view of one output bus (limiter, 9-band EQ).
    Bus(BusIdx),
    // Pages reachable from the setup menu (gear icon).
    Snapshots,
    Routing,
    Inputs,
    Fx,
    Eq,
    Sends,
    /// Settings kept in the mixer.
    Settings,
    /// Settings of this program.
    Program,
}

impl Page {
    /// Pages listed in the setup side menu.
    pub const SETUP_PAGES: [Page; 8] =
        [Page::Snapshots, Page::Routing, Page::Inputs, Page::Fx, Page::Eq, Page::Sends, Page::Settings, Page::Program];

    pub fn is_setup_page(&self) -> bool {
        Self::SETUP_PAGES.contains(self)
    }
}

impl fmt::Display for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match *self {
            Page::Mixer => "MIXER",
            Page::Stage => "STAGE",
            Page::Channel(_) => t("CHANNEL"),
            Page::Bus(_) => t("BUS"),
            Page::Snapshots => t("MIXER SNAPSHOTS"),
            Page::Routing => t("ROUTING"),
            Page::Inputs => t("CONFIGURE INPUTS"),
            Page::Fx => t("FX SETTINGS"),
            Page::Eq => t("EQ OVERVIEW"),
            Page::Sends => t("SENDS OVERVIEW"),
            Page::Settings => t("MIXER SETTINGS"),
            Page::Program => t("PROGRAM"),
        };
        write!(f, "{}", text)
    }
}

/// Which bus the channel faders currently control (the coloured tabs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MixTarget {
    #[default]
    Main,
    Mon1,
    Mon2,
    Fx1,
    Fx2,
}

impl MixTarget {
    /// The outputs that can stand next to MAIN.
    pub const BESIDE_MAIN: [MixTarget; 4] = [MixTarget::Mon1, MixTarget::Mon2, MixTarget::Fx1, MixTarget::Fx2];
    pub const TABS: [MixTarget; 5] = [MixTarget::Fx1, MixTarget::Fx2, MixTarget::Mon1, MixTarget::Mon2, MixTarget::Main];

    /// Index into `FLOW8Controller::buses`.
    pub fn bus_index(&self) -> BusIdx {
        match self {
            MixTarget::Main => 0,
            MixTarget::Mon1 => 1,
            MixTarget::Mon2 => 2,
            MixTarget::Fx1 => 3,
            MixTarget::Fx2 => 4,
        }
    }

    pub fn tab_label(&self) -> &'static str {
        match self {
            MixTarget::Main => "MAIN",
            MixTarget::Mon1 => "MON1",
            MixTarget::Mon2 => "MON2",
            MixTarget::Fx1 => "FX1",
            MixTarget::Fx2 => "FX2",
        }
    }

    pub fn master_label(&self) -> &'static str {
        match self {
            MixTarget::Main => "MAIN OUT",
            MixTarget::Mon1 => "MONITOR 1",
            MixTarget::Mon2 => "MONITOR 2",
            MixTarget::Fx1 => t("EFFECT 1"),
            MixTarget::Fx2 => t("EFFECT 2"),
        }
    }
}
