use embassy_executor::{SpawnError, Spawner};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    channel::{Receiver, Sender},
};
use esp_hal::peripherals;
use esp_radio::Controller;
use static_cell::StaticCell;

use crate::{
    events::{SystemEvent, SystemRequest},
    radio::{
        ble::{BleError, BleManager},
        net::{WifiError, WifiManager},
    },
    storage::{CredentialStorage, StorageError, wifi::WifiCredentials},
};

pub mod ble;
pub mod net;

static RADIO_INIT: StaticCell<Controller<'static>> = StaticCell::new();

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum RadioMode {
    Wifi,
    Bluetooth,
}

#[derive(Debug)]
#[non_exhaustive]
pub enum RadioError {
    Initialization(esp_radio::InitializationError),
    WifiCredentials(StorageError),
    Wifi(WifiError),
    Ble(BleError),
}

impl From<esp_radio::InitializationError> for RadioError {
    fn from(value: esp_radio::InitializationError) -> Self {
        Self::Initialization(value)
    }
}

impl From<StorageError> for RadioError {
    fn from(value: StorageError) -> Self {
        Self::WifiCredentials(value)
    }
}

impl From<WifiError> for RadioError {
    fn from(value: WifiError) -> Self {
        Self::Wifi(value)
    }
}

impl From<BleError> for RadioError {
    fn from(value: BleError) -> Self {
        Self::Ble(value)
    }
}

pub struct RadioController {
    wifi_manager: Option<WifiManager>,
    ble_manager: Option<BleManager>,
}

impl RadioController {
    pub fn new<C: CredentialStorage<WifiCredentials>>(
        name: &'static str,
        wifi: peripherals::WIFI<'static>,
        bluetooth: peripherals::BT<'static>,
    ) -> Result<Self, RadioError> {
        log::info!("[radio] initializing");

        let radio_initialization = RADIO_INIT.init(esp_radio::init()?);

        let init_from_env = |wifi: peripherals::WIFI<'static>| match (
            option_env!("WIFI_SSID"),
            option_env!("WIFI_PASSWORD"),
        ) {
            (Some(ssid), Some(password)) => {
                log::info!("[radio] using Wi-Fi credentials from environment variables");
                let credentials = WifiCredentials::new(ssid, password).unwrap();
                C::new().save(&credentials)?;

                Ok::<_, RadioError>(Some(WifiManager::new(
                    wifi,
                    radio_initialization,
                    credentials,
                )?))
            }
            _ => {
                log::info!("[radio] falling back on BLE");
                Ok(None)
            }
        };

        let wifi_manager: Option<WifiManager>;
        match C::new().load() {
            Ok(Some(credentials)) => {
                if credentials.ssid()?.is_empty() || credentials.password()?.is_empty() {
                    log::warn!("[radio] found Wi-Fi credentials, but SSID or password is empty");
                    wifi_manager = init_from_env(wifi)?;
                } else {
                    wifi_manager = Some(WifiManager::new(wifi, radio_initialization, credentials)?);
                }
            }
            Ok(None) => {
                log::info!("[radio] no Wi-Fi credentials found");
                wifi_manager = init_from_env(wifi)?;
            }
            Err(e) => {
                log::warn!("[radio] failed to load Wi-Fi credentials: {e:?}");
                wifi_manager = init_from_env(wifi)?;
            }
        }

        let ble_manager = if wifi_manager.is_none() {
            Some(BleManager::new(name, radio_initialization, bluetooth)?)
        } else {
            None
        };

        Ok(Self {
            wifi_manager,
            ble_manager,
        })
    }

    pub fn run(
        self,
        spawner: &Spawner,
        sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
        receiver: Receiver<'static, CriticalSectionRawMutex, SystemRequest, 10>,
    ) -> Result<RadioMode, SpawnError> {
        let mode = if self.wifi_manager.is_some() {
            RadioMode::Wifi
        } else if self.ble_manager.is_some() {
            RadioMode::Bluetooth
        } else {
            unreachable!()
        };

        log::info!("[radio] starting radio tasks in {mode:?} mode");

        spawner.spawn(run(self.wifi_manager, self.ble_manager, sender, receiver))?;

        Ok(mode)
    }
}

#[embassy_executor::task]
pub async fn run(
    wifi_manager: Option<WifiManager>,
    ble_manager: Option<BleManager>,
    sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
    receiver: Receiver<'static, CriticalSectionRawMutex, SystemRequest, 10>,
) -> ! {
    if let Some(wifi) = wifi_manager {
        wifi.run(sender, receiver).await
    } else if let Some(bluetooth) = ble_manager {
        bluetooth.run(sender).await
    } else {
        unreachable!()
    }
}
