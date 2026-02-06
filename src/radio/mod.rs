use alloc::string::ToString;
use bt_hci::{
    controller::ExternalController, uuid::appearance::display_equipment::GENERIC_DISPLAY_EQUIPMENT,
};
use embassy_futures::join::join;
use embassy_futures::select::select;
use embassy_net::{Config, Runner, StackResources};
use embassy_sync::{
    blocking_mutex::raw::{CriticalSectionRawMutex, RawMutex},
    channel::Sender,
};
use embassy_time::Duration;
use esp_hal::peripherals;
use esp_radio::{
    Controller,
    ble::controller::BleConnector,
    wifi::{ClientConfig, ModeConfig, WifiController, WifiDevice},
};
use static_cell::StaticCell;
use trouble_host::{
    Host, HostResources, Stack,
    gap::{GapConfig, PeripheralConfig},
    gatt::GattConnection,
    prelude::{
        AdStructure, Advertisement, AdvertisementParameters, BR_EDR_NOT_SUPPORTED,
        DefaultPacketPool, LE_GENERAL_DISCOVERABLE, Peripheral, TxPower, service,
    },
};

use crate::radio::{
    credential_helper::load_wifi_credentials,
    exchange::{ClientboundAction, HostboundAction, RADIO_CHANNEL, RadioClientbound},
    gatt::{BluetoothServer, PASSWORD_LENGTH, SSID_LENGTH, run_task},
    ntp::NtpClient,
};

mod credential_helper;
pub mod exchange;
mod gatt;
mod ntp;

const PRODUCT_NAME: &str = "jHome";

static RADIO_INIT: StaticCell<Controller<'static>> = StaticCell::new();

static BLE_RES_INIT: StaticCell<HostResources<DefaultPacketPool, 1, 1, 1>> = StaticCell::new();
static BLE_STACK_INIT: StaticCell<
    Stack<'static, ExternalController<BleConnector<'static>, 1>, DefaultPacketPool>,
> = StaticCell::new();

static NET_RES_INIT: StaticCell<StackResources<3>> = StaticCell::new();

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum BluetoothError {
    AdvertisingFailed,
}

pub struct RadioController<'a, M: RawMutex + 'static = CriticalSectionRawMutex> {
    wifi_controller: Option<WifiController<'a>>,
    wifi_stack: Option<embassy_net::Stack<'static>>,
    wifi_runner: Option<Runner<'static, WifiDevice<'static>>>,
    bluetooth: Option<peripherals::BT<'a>>,
    sender: Option<Sender<'static, M, RadioClientbound, 10>>,
    radio_initialization: &'static Controller<'static>,
    ble_resources: &'static mut HostResources<DefaultPacketPool, 1, 1>,
}

impl<'a, M: RawMutex + 'static> RadioController<'a, M> {
    pub fn new(
        wifi: Option<peripherals::WIFI<'static>>,
        bluetooth: Option<peripherals::BT<'a>>,
    ) -> Self {
        let radio_initialization = RADIO_INIT.init(esp_radio::init().unwrap());

        let wifi_controller: Option<WifiController<'a>>;
        let wifi_stack: Option<embassy_net::Stack<'static>>;
        let wifi_runner: Option<Runner<'static, WifiDevice<'static>>>;

        if let Some(wifi) = wifi {
            if let Some(credentials) = load_wifi_credentials() {
                let (mut controller, interfaces) =
                    esp_radio::wifi::new(radio_initialization, wifi, Default::default())
                        .expect("Failed to initialize Wi-Fi controller");

                let net_resources = NET_RES_INIT.init(StackResources::new());
                let (stack, runner) = embassy_net::new(
                    interfaces.sta,
                    Config::dhcpv4(Default::default()),
                    net_resources,
                    0,
                );

                wifi_stack = Some(stack);
                wifi_runner = Some(runner);

                let ssid_str = str::from_utf8(
                    &credentials.ssid[..credentials
                        .ssid
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(SSID_LENGTH)],
                )
                .unwrap();
                let password_str = str::from_utf8(
                    &credentials.password[..credentials
                        .password
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(PASSWORD_LENGTH)],
                )
                .unwrap();

                controller
                    .set_config(&ModeConfig::Client(
                        ClientConfig::default()
                            .with_ssid(ssid_str.to_string())
                            .with_password(password_str.to_string()),
                    ))
                    .unwrap();
                wifi_controller = Some(controller);
            } else {
                wifi_controller = None;
                wifi_stack = None;
                wifi_runner = None;
            }
        } else {
            wifi_controller = None;
            wifi_stack = None;
            wifi_runner = None;
        }

        let ble_resources = BLE_RES_INIT.init(HostResources::new());

        Self {
            wifi_controller,
            wifi_stack,
            wifi_runner,
            bluetooth,
            sender: None,
            radio_initialization,
            ble_resources,
        }
    }

    /// Connects the RadioController to the specified sender for clientbound messages.
    pub fn connect(&mut self, sender: Sender<'static, M, RadioClientbound, 10>) {
        self.sender = Some(sender);
    }

    /// The [RadioController] can only be enabled in either Wi-Fi or Bluetooth mode,
    /// depending on the peripherals provided at initialization and the Wi-Fi credential
    /// availability. This method returns `true` if the controller has the necessary peripherals
    /// and credentials to run in Wi-Fi mode.
    ///
    /// If this method returns `false`, the controller should be run in Bluetooth mode instead.
    pub fn has_wifi(&self) -> bool {
        self.wifi_controller.is_some()
    }
}

impl<'a, M: RawMutex + 'static> RadioController<'a, M>
where
    'a: 'static,
{
    /// Runs the Wi-Fi controller, handling net requests.
    pub async fn run_wifi(self) -> ! {
        let Some(sender) = self.sender else {
            panic!("RadioController must be connected to sender");
        };
        let Some(mut wifi) = self.wifi_controller else {
            panic!("RadioController needs a Wi-Fi peripheral");
        };
        let (Some(mut runner), Some(stack)) = (self.wifi_runner, self.wifi_stack) else {
            panic!("RadioController Wi-Fi not properly initialized");
        };

        let _ = sender
            .send(RadioClientbound::new(ClientboundAction::WifiEnabled))
            .await;

        match wifi.start_async().await {
            Ok(_) => {
                log::debug!("[radio] Wi-Fi started successfully");
            }
            Err(e) => {
                log::error!("[radio] Failed to start Wi-Fi: {e:?}");
                let _ = sender
                    .send(RadioClientbound::new(ClientboundAction::WifiDisabled))
                    .await;
            }
        }

        match wifi.connect_async().await {
            Ok(()) => {
                log::debug!("[radio] Wi-Fi connected successfully");
                let _ = sender
                    .send(RadioClientbound::new(ClientboundAction::WifiConnected))
                    .await;
            }
            Err(e) => {
                log::error!("[radio] Wi-Fi connection failed: {e:?}");
                let _ = sender
                    .send(RadioClientbound::new(ClientboundAction::WifiDisabled))
                    .await;
            }
        }

        join(runner.run(), Self::run_wifi_task(stack, sender)).await;

        unreachable!();
    }

    /// Handles incoming hostbound radio requests in Wi-Fi mode, and broadcasts
    /// clientbound responses to `sender`.
    async fn run_wifi_task(
        stack: embassy_net::Stack<'static>,
        sender: Sender<'static, M, RadioClientbound, 10>,
    ) -> ! {
        let receiver = RADIO_CHANNEL.receiver();

        loop {
            let request = receiver.receive().await;
            match request.action() {
                HostboundAction::GetTime => {
                    let ntp = NtpClient::new(stack);
                    match ntp.get_time().await {
                        Ok(timestamp) => {
                            let _ = sender
                                .send(RadioClientbound::new(ClientboundAction::ReceivedTime {
                                    timestamp,
                                }))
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

    /// In Bluetooth mode, we will run a GATT server to handle incoming connections
    /// and requests. This will enter pairing mode and wait for a client to connect
    /// and send Wi-Fi credentials.
    pub async fn run_bluetooth(self) -> ! {
        let Some(sender) = self.sender else {
            panic!("RadioController not connected to sender");
        };
        let Some(bluetooth) = self.bluetooth else {
            panic!("Bluetooth peripheral not provided");
        };

        let _ = sender
            .send(RadioClientbound::new(ClientboundAction::BluetoothEnabled))
            .await;

        let transport =
            BleConnector::new(self.radio_initialization, bluetooth, Default::default()).unwrap();
        let ble_controller = ExternalController::new(transport);

        let stack = BLE_STACK_INIT.init(trouble_host::new(ble_controller, self.ble_resources));

        let Host {
            mut runner,
            peripheral,
            ..
        } = stack.build();

        let server = BluetoothServer::new_with_config(GapConfig::Peripheral(PeripheralConfig {
            name: PRODUCT_NAME,
            appearance: &GENERIC_DISPLAY_EQUIPMENT,
        }))
        .unwrap();

        select(
            runner.run(),
            Self::handle_bluetooth(sender, peripheral, server),
        )
        .await;

        unreachable!()
    }

    /// Handles incoming Bluetooth connections and GATT requests. This is mainly
    /// just used to accept Wi-Fi credentials from a paired client.
    ///
    /// TODO: once receiving credentials, reset in Wi-Fi mode.
    async fn handle_bluetooth<C: trouble_host::Controller>(
        sender: Sender<'static, M, RadioClientbound, 10>,
        mut peripheral: Peripheral<'a, C, DefaultPacketPool>,
        server: BluetoothServer<'static>,
    ) -> ! {
        loop {
            let connection = Self::start_pairing(&mut peripheral, PRODUCT_NAME, &server)
                .await
                .expect("[radio] failed to start pairing");

            let _ = sender
                .send(RadioClientbound::new(ClientboundAction::BluetoothConnected))
                .await;

            run_task(&server, &connection).await.unwrap();

            let _ = sender
                .send(RadioClientbound::new(
                    ClientboundAction::BluetoothDisconnected,
                ))
                .await;
        }
    }
}

impl<'a, M: RawMutex + 'static> RadioController<'a, M> {
    async fn start_pairing<'b, C: trouble_host::Controller>(
        peripheral: &mut Peripheral<'a, C, DefaultPacketPool>,
        device_name: &str,
        server: &'b BluetoothServer<'a>,
    ) -> Result<GattConnection<'a, 'b, DefaultPacketPool>, BluetoothError> {
        log::info!("[radio] advertising as {device_name}");

        let mut adv_data = [0u8; 31];
        let scan_data = [0u8; 31];

        let ad_len = AdStructure::encode_slice(
            &[
                AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
                AdStructure::CompleteLocalName(device_name.as_bytes()),
                AdStructure::ServiceUuids16(&[
                    service::BATTERY.to_le_bytes(),
                    service::DEVICE_INFORMATION.to_le_bytes(),
                ]),
            ],
            &mut adv_data,
        )
        .unwrap();

        let advertisement = Advertisement::ConnectableScannableUndirected {
            adv_data: &adv_data[..ad_len],
            scan_data: &scan_data[..0],
        };

        let config = AdvertisementParameters {
            interval_min: Duration::from_millis(100),
            interval_max: Duration::from_millis(150),
            tx_power: TxPower::Plus3dBm,
            ..AdvertisementParameters::default()
        };

        match peripheral.advertise(&config, advertisement).await {
            Ok(advertiser) => {
                let conn = advertiser
                    .accept()
                    .await
                    .unwrap()
                    .with_attribute_server(server)
                    .unwrap();

                log::info!("[radio] connection established");

                Ok(conn)
            }
            Err(e) => {
                log::error!("[radio] advertising failed: {e:?}");
                Err(BluetoothError::AdvertisingFailed)
            }
        }
    }
}
