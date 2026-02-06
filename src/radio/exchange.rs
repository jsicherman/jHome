use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};

pub(crate) static RADIO_CHANNEL: Channel<CriticalSectionRawMutex, RadioHostbound, 10> =
    Channel::new();

#[derive(Debug, Clone, Copy)]
pub struct RadioHostbound {
    action: HostboundAction,
}

impl RadioHostbound {
    pub fn new(action: HostboundAction) -> Self {
        Self { action }
    }

    pub fn action(&self) -> HostboundAction {
        self.action
    }
}

#[derive(Debug, Clone, Copy)]
pub enum HostboundAction {
    GetTime,
}

#[derive(Debug, Clone, Copy)]
pub struct RadioClientbound {
    action: ClientboundAction,
}

impl RadioClientbound {
    pub fn action(&self) -> ClientboundAction {
        self.action
    }

    pub fn new(action: ClientboundAction) -> Self {
        Self { action }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum ClientboundAction {
    BluetoothEnabled,
    BluetoothConnected,
    BluetoothDisconnected,
    ReceivedTime { timestamp: u64 },
    WifiEnabled,
    WifiDisabled,
    WifiConnected,
    WifiDisconnected,
}
