use alloc::string::ToString;
use embassy_futures::join::join;
use embassy_net::{Config, Runner, StackResources};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    channel::{Receiver, Sender},
};
use esp_hal::peripherals;
use esp_radio::{
    Controller,
    wifi::{ClientConfig, ModeConfig, WifiController, WifiDevice},
};
use static_cell::StaticCell;

use crate::{
    events::{
        SystemEvent, SystemRequest,
        radio::{RadioEvent, RadioRequest, WifiStatus},
    },
    radio::net::ntp::NtpClient,
    storage::{StorageError, wifi::WifiCredentials},
};

mod ntp;

static NET_RES_INIT: StaticCell<StackResources<3>> = StaticCell::new();

#[derive(Debug)]
#[non_exhaustive]
pub enum WifiError {
    Initialization(esp_radio::InitializationError),
    Wifi(esp_radio::wifi::WifiError),
    Credentials(StorageError),
}

impl From<esp_radio::InitializationError> for WifiError {
    fn from(value: esp_radio::InitializationError) -> Self {
        Self::Initialization(value)
    }
}

impl From<esp_radio::wifi::WifiError> for WifiError {
    fn from(value: esp_radio::wifi::WifiError) -> Self {
        Self::Wifi(value)
    }
}

impl From<StorageError> for WifiError {
    fn from(value: StorageError) -> Self {
        Self::Credentials(value)
    }
}

pub struct WifiManager {
    stack: embassy_net::Stack<'static>,
    runner: Runner<'static, WifiDevice<'static>>,
    controller: WifiController<'static>,
}

impl WifiManager {
    pub fn new(
        wifi: peripherals::WIFI<'static>,
        controller: &'static Controller<'static>,
        credentials: WifiCredentials,
    ) -> Result<Self, WifiError> {
        log::info!("[radio] initializing Wi-Fi manager");

        let (mut controller, interfaces) =
            esp_radio::wifi::new(controller, wifi, Default::default())?;
        let net_resources = NET_RES_INIT.init(StackResources::new());
        let (stack, runner) = embassy_net::new(
            interfaces.sta,
            Config::dhcpv4(Default::default()),
            net_resources,
            0,
        );

        controller.set_config(&ModeConfig::Client(
            ClientConfig::default()
                .with_ssid(credentials.ssid()?.to_string())
                .with_password(credentials.password()?.to_string()),
        ))?;

        Ok(Self {
            stack,
            runner,
            controller,
        })
    }

    pub async fn run(
        mut self,
        sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
        receiver: Receiver<'static, CriticalSectionRawMutex, SystemRequest, 10>,
    ) -> ! {
        let _ = sender
            .send(SystemEvent::Radio(RadioEvent::WifiStateChanged(
                WifiStatus::Enabled,
            )))
            .await;

        match self.controller.start_async().await {
            Ok(_) => {
                log::info!("[radio] Wi-Fi started successfully");
            }
            Err(e) => {
                log::error!("[radio] Failed to start Wi-Fi: {e:?}");
                let _ = sender
                    .send(SystemEvent::Radio(RadioEvent::WifiStateChanged(
                        WifiStatus::Disabled,
                    )))
                    .await;
            }
        }

        match self.controller.connect_async().await {
            Ok(()) => {
                log::info!("[radio] Wi-Fi connected successfully");
                let _ = sender
                    .send(SystemEvent::Radio(RadioEvent::WifiStateChanged(
                        WifiStatus::Connected,
                    )))
                    .await;
            }
            Err(e) => {
                log::error!("[radio] Wi-Fi connection failed: {e:?}");
                let _ = sender
                    .send(SystemEvent::Radio(RadioEvent::WifiStateChanged(
                        WifiStatus::Disabled,
                    )))
                    .await;
            }
        }

        join(
            self.runner.run(),
            Self::main_loop(self.stack, sender, receiver),
        )
        .await;

        unreachable!();
    }

    async fn main_loop(
        stack: embassy_net::Stack<'static>,
        sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
        receiver: Receiver<'static, CriticalSectionRawMutex, SystemRequest, 10>,
    ) -> ! {
        loop {
            let request = receiver.receive().await;
            match request {
                SystemRequest::Radio(RadioRequest::GetTime) => {
                    let ntp = NtpClient::new(stack);
                    match ntp.get_time().await {
                        Ok(timestamp) => {
                            let _ = sender
                                .send(SystemEvent::Radio(RadioEvent::TimeReceived(timestamp)))
                                .await;
                        }
                        Err(e) => {
                            log::error!("[radio] Failed to get NTP time: {e:?}");
                        }
                    }
                }
            }
        }
    }
}
