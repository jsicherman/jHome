use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use trouble_host::gatt::{GattConnection, GattConnectionEvent, GattEvent};
use trouble_host::prelude::FromGatt;
use trouble_host::prelude::{DefaultPacketPool, gatt_server, gatt_service};

use crate::radio::credential_helper::save_wifi_credentials;

pub(crate) const SSID_LENGTH: usize = 32;
pub(crate) const PASSWORD_LENGTH: usize = 32;

#[gatt_server(mutex_type = CriticalSectionRawMutex, packet_type = DefaultPacketPool)]
pub struct BluetoothServer {
    pub wifi_provisioning: WifiProvisioningService,
}

#[gatt_service(uuid = "63716634-5001-2573-1023-896654420100")]
pub struct WifiProvisioningService {
    #[characteristic(uuid = "63716634-5001-2573-1023-896654420101", write)]
    pub ssid: [u8; SSID_LENGTH],
    #[characteristic(uuid = "63716634-5001-2573-1023-896654420102", write)]
    pub password: [u8; PASSWORD_LENGTH],
    #[characteristic(uuid = "63716634-5001-2573-1023-896654420103", read, notify)]
    pub status: u8, // 0=idle, 1=connecting, 2=connected, 3=failed
}

pub(crate) async fn run_task(
    server: &BluetoothServer<'_>,
    connection: &GattConnection<'_, '_, DefaultPacketPool>,
) -> Result<(), ()> {
    let wifi_ssid = server.wifi_provisioning.ssid;
    let wifi_password = server.wifi_provisioning.password;
    let wifi_status = server.wifi_provisioning.status;

    let mut received_ssid: Option<[u8; SSID_LENGTH]> = None;
    let mut received_password: Option<[u8; PASSWORD_LENGTH]> = None;

    let reason = loop {
        match connection.next().await {
            GattConnectionEvent::Disconnected { reason } => break reason,
            GattConnectionEvent::Gatt { event } => {
                match &event {
                    GattEvent::Write(write_event) => {
                        match write_event.handle() {
                            h if h == wifi_ssid.handle => {
                                let data = write_event.data();
                                let mut ssid = [0u8; SSID_LENGTH];
                                let len = data.len().min(SSID_LENGTH);
                                ssid[..len].copy_from_slice(&data[..len]);
                                received_ssid = Some(ssid);

                                server.set(&wifi_status, &1u8).unwrap();
                                let _ = wifi_status.notify(connection, &1u8).await;
                            }
                            h if h == wifi_password.handle => {
                                let data = write_event.data();
                                let mut password = [0u8; PASSWORD_LENGTH];
                                let len = data.len().min(PASSWORD_LENGTH);
                                password[..len].copy_from_slice(&data[..len]);
                                received_password = Some(password);
                            }
                            _ => {
                                log::debug!("[gatt] unknown characteristic");
                            }
                        }

                        if let (Some(ssid), Some(password)) = (received_ssid, received_password) {
                            if let Err(e) = save_wifi_credentials(&ssid, &password) {
                                log::error!("[gatt] failed to save credentials: {e:?}");
                            }

                            received_ssid = None;
                            received_password = None;
                        }
                    }
                    GattEvent::Read(read_event) => match read_event.handle() {
                        h if h == wifi_status.handle => {
                            let status = server.get(&wifi_status);
                            log::debug!("[gatt] Wi-Fi status: {status:?}");
                        }
                        _ => {}
                    },
                    GattEvent::Other(other) => {
                        log::info!("[gatt] event: {:?}", other.payload().handle());
                    }
                }

                match event.accept() {
                    Ok(reply) => {
                        reply.send().await;
                    }
                    Err(e) => log::warn!("[gatt] error sending response: {e:?}"),
                };
            }
            _ => {}
        }
    };

    log::info!("[gatt] disconnected: {reason:?}");
    Ok(())
}
