use bt_hci::{
    controller::ExternalController, uuid::appearance::display_equipment::GENERIC_DISPLAY_EQUIPMENT,
};
use embassy_futures::select::select;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Sender};
use embassy_time::Duration;
use esp_hal::peripherals;
use esp_radio::{Controller, ble::controller::BleConnector};
use static_cell::StaticCell;
use trouble_host::{
    Host, HostResources, Stack,
    gap::{GapConfig, PeripheralConfig},
    gatt::GattConnection,
    prelude::{
        AdStructure, Advertisement, AdvertisementParameters, BR_EDR_NOT_SUPPORTED,
        DefaultPacketPool, LE_GENERAL_DISCOVERABLE, Peripheral, TxPower,
    },
};

use crate::{
    events::{
        SystemEvent,
        radio::{BluetoothStatus, RadioEvent},
    },
    radio::ble::gatt::{BluetoothServer, run_task},
};

pub mod gatt;

static BLE_RES_INIT: StaticCell<HostResources<DefaultPacketPool, 1, 1, 1>> = StaticCell::new();
static BLE_STACK_INIT: StaticCell<
    Stack<'static, ExternalController<BleConnector<'static>, 1>, DefaultPacketPool>,
> = StaticCell::new();

#[derive(Debug)]
#[non_exhaustive]
pub enum BleError {
    AdvertisingFailed,
}

pub struct BleManager {
    name: &'static str,
    bluetooth: peripherals::BT<'static>,
    controller: &'static Controller<'static>,
}

impl BleManager {
    pub fn new(
        name: &'static str,
        controller: &'static Controller<'static>,
        bluetooth: peripherals::BT<'static>,
    ) -> Result<Self, BleError> {
        Ok(Self {
            name,
            bluetooth,
            controller,
        })
    }

    pub async fn run(self, sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>) -> ! {
        log::info!("[radio] starting Bluetooth manager");

        let ble_resources = BLE_RES_INIT.init(HostResources::new());
        let transport =
            BleConnector::new(self.controller, self.bluetooth, Default::default()).unwrap();
        let ble_controller = ExternalController::new(transport);
        let stack = BLE_STACK_INIT.init(trouble_host::new(ble_controller, ble_resources));

        let _ = sender
            .send(SystemEvent::Radio(RadioEvent::BluetoothStateChanged(
                BluetoothStatus::Enabled,
            )))
            .await;

        let Host {
            mut runner,
            peripheral,
            ..
        } = stack.build();

        let server = BluetoothServer::new_with_config(GapConfig::Peripheral(PeripheralConfig {
            name: self.name,
            appearance: &GENERIC_DISPLAY_EQUIPMENT,
        }))
        .unwrap();

        select(
            runner.run(),
            Self::main_loop(self.name, sender, peripheral, server),
        )
        .await;

        unreachable!()
    }

    async fn main_loop<C: trouble_host::Controller>(
        name: &'static str,
        sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
        mut peripheral: Peripheral<'static, C, DefaultPacketPool>,
        server: BluetoothServer<'static>,
    ) -> ! {
        loop {
            let _ = sender
                .send(SystemEvent::Radio(RadioEvent::BluetoothStateChanged(
                    BluetoothStatus::Pairing,
                )))
                .await;

            let connection = Self::start_pairing(name, &mut peripheral, &server)
                .await
                .expect("[radio] failed to start pairing");

            let _ = sender
                .send(SystemEvent::Radio(RadioEvent::BluetoothStateChanged(
                    BluetoothStatus::Connected,
                )))
                .await;

            run_task(&server, &connection).await.unwrap();

            let _ = sender
                .send(SystemEvent::Radio(RadioEvent::BluetoothStateChanged(
                    BluetoothStatus::Disconnected,
                )))
                .await;
        }
    }

    async fn start_pairing<'b, C: trouble_host::Controller>(
        name: &'static str,
        peripheral: &mut Peripheral<'static, C, DefaultPacketPool>,
        server: &'b BluetoothServer<'_>,
    ) -> Result<GattConnection<'static, 'b, DefaultPacketPool>, BleError> {
        log::info!("[radio] advertising as {name}");

        let mut adv_data = [0u8; 31];
        let scan_data = [0u8; 31];

        let ad_len = AdStructure::encode_slice(
            &[
                AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
                AdStructure::CompleteLocalName(name.as_bytes()),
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
                Err(BleError::AdvertisingFailed)
            }
        }
    }
}
