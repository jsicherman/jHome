use crate::{
    events::radio::{BluetoothStatus, WifiStatus},
    radio::RadioMode,
};

pub struct BoardState {
    pub radio_state: RadioState,
    pub touch_state: TouchState,
}

impl BoardState {
    pub fn new(radio_mode: RadioMode) -> Self {
        Self {
            radio_state: RadioState::new(radio_mode),
            touch_state: TouchState::default(),
        }
    }
}

#[derive(Default)]
pub struct TouchState {
    pub responding_to_touches: bool,
}

pub struct RadioState {
    pub wifi_connected: bool,
    pub bluetooth_connected: bool,
    pub wifi_enabled: bool,
    pub bluetooth_enabled: bool,
    pub bluetooth_pairing: bool,
}

impl RadioState {
    pub fn new(mode: RadioMode) -> Self {
        Self {
            wifi_connected: false,
            bluetooth_connected: false,
            bluetooth_pairing: false,
            wifi_enabled: mode == RadioMode::Wifi,
            bluetooth_enabled: mode == RadioMode::Bluetooth,
        }
    }

    pub fn set_wifi_status(&mut self, status: WifiStatus) {
        match status {
            WifiStatus::Enabled => self.wifi_enabled = true,
            WifiStatus::Disabled => self.wifi_enabled = false,
            WifiStatus::Connected => self.wifi_connected = true,
            WifiStatus::Disconnected => self.wifi_connected = false,
        }
    }

    pub fn set_bluetooth_status(&mut self, status: BluetoothStatus) {
        match status {
            BluetoothStatus::Enabled => self.bluetooth_enabled = true,
            BluetoothStatus::Disabled => self.bluetooth_enabled = false,
            BluetoothStatus::Connected => {
                self.bluetooth_connected = true;
                self.bluetooth_pairing = false;
            }
            BluetoothStatus::Disconnected => self.bluetooth_connected = false,
            BluetoothStatus::Pairing => self.bluetooth_pairing = true,
        }
    }
}
