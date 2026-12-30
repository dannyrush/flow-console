use crate::extras::Extra;

use super::channels::{BusId, BusIdx, ChannelId, FxSlotId};
use super::page::{MixTarget, Page};

#[derive(Debug, Clone)]
pub enum InterfaceMessage {
    NavigateTo(Page),
    CloseRequested(iced::window::Id),
    WindowResized(iced::window::Id, iced::Size),
    /// The size of the window and whether it fills the screen.
    WindowSize(iced::Size, bool),
    /// A window has lost the keyboard, or ESC was pressed in it.
    WindowLeft(iced::window::Id),
    /// A new window is there.
    WindowOpened(iced::window::Id),
    SelectMixTarget(MixTarget),
    ToggleBle,
    SkipPairing,
    RetryConnection,
    Disconnect,

    Mute(ChannelId, bool),
    Solo(ChannelId, bool),
    Gain(ChannelId, u8),
    Level(ChannelId, u8),
    Balance(ChannelId, u8),
    LowCut(ChannelId, u8),
    Compressor(ChannelId, u8),
    PhantomPower(ChannelId),

    EqLow(ChannelId, u8),
    EqLowMid(ChannelId, u8),
    EqHiMid(ChannelId, u8),
    EqHi(ChannelId, u8),

    SendMon1(ChannelId, u8),
    SendMon2(ChannelId, u8),
    SendFx1(ChannelId, u8),
    SendFx2(ChannelId, u8),

    /// Moves a fader to a byte of the mixer's level scale. An output's own
    /// fader has the output (Bluetooth ID) as its source.
    Fader { source: u8, output: u8, level: u8 },
    BusLevel(BusIdx, BusId, u8),
    BusBalance(BusIdx, BusId, u8),
    BusLimiter(BusIdx, BusId, u8),
    BusNineBandEq(BusIdx, BusId, u8, u8),

    FxPreset(FxSlotId, u8),
    FxParam1(FxSlotId, u8),
    FxParam2(FxSlotId, u8),
    FxMute,
    TapTempo,

    LoadSnapshot(u8),
    ResetMixer,

    /// Snapshots, routing, inputs, STAGE layout and preferences.
    Extra(Extra),

    OpenManual,
    OpenRepository,
    /// The page of the latest release.
    OpenDownload,
    OpenOriginal,
    CopyDebugLog,
    SaveDebugLog,
    Tick,
}
