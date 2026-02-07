#[derive(Debug, Clone, Copy)]
pub enum RadioEvent {
    WifiStateChanged(WifiStatus),
    BluetoothStateChanged(BluetoothStatus),
    TimeReceived(u64),
}

#[derive(Debug, Clone, Copy)]
pub enum RadioRequest {
    GetTime,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum WifiStatus {
    Enabled,
    Disabled,
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, Copy)]
pub enum BluetoothStatus {
    Enabled,
    Disabled,
    Connected,
    Disconnected,
    Pairing,
}
