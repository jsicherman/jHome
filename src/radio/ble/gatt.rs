use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use trouble_host::gatt::{GattConnection, GattConnectionEvent, GattEvent};
use trouble_host::prelude::{Characteristic, FromGatt};
use trouble_host::prelude::{DefaultPacketPool, gatt_server, gatt_service};

use crate::storage::wifi::{PASSWORD_SIZE, SSID_SIZE, WifiCredentials};
use crate::storage::{CredentialStorage, FlashCredentialStorage};

#[gatt_server(mutex_type = CriticalSectionRawMutex, packet_type = DefaultPacketPool)]
pub struct BluetoothServer {
    pub wifi_provisioning: WifiProvisioningService,
}

#[gatt_service(uuid = "63716634-5001-2573-1023-896654420100")]
pub struct WifiProvisioningService {
    #[characteristic(uuid = "63716634-5001-2573-1023-896654420101", write)]
    pub ssid: [u8; SSID_SIZE],
    #[characteristic(uuid = "63716634-5001-2573-1023-896654420102", write)]
    pub password: [u8; PASSWORD_SIZE],
    #[characteristic(uuid = "63716634-5001-2573-1023-896654420103", read, notify)]
    pub status: u8,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProvisioningStatus {
    Idle = 0,
    Receiving = 1,
    Validating = 2,
    Saving = 3,
    Success = 4,
    Failed = 5,
}

impl From<ProvisioningStatus> for u8 {
    fn from(status: ProvisioningStatus) -> u8 {
        status as u8
    }
}

struct ProvisioningHandler {
    ssid: Option<[u8; SSID_SIZE]>,
    password: Option<[u8; PASSWORD_SIZE]>,
    storage: FlashCredentialStorage<WifiCredentials>,
}

impl ProvisioningHandler {
    fn new() -> Self {
        Self {
            ssid: Default::default(),
            password: Default::default(),
            storage: Default::default(),
        }
    }

    fn handle_ssid_write(&mut self, data: &[u8]) -> ProvisioningStatus {
        if data.is_empty() || data.len() > SSID_SIZE {
            log::warn!("[gatt] invalid SSID length: {}", data.len());
            return ProvisioningStatus::Failed;
        }

        let mut ssid = [0u8; SSID_SIZE];
        let len = data.len().min(SSID_SIZE);
        ssid[..len].copy_from_slice(&data[..len]);
        self.ssid = Some(ssid);

        log::info!("[gatt] received SSID ({len} bytes)");
        ProvisioningStatus::Receiving
    }

    fn handle_password_write(&mut self, data: &[u8]) -> ProvisioningStatus {
        if data.is_empty() || data.len() > PASSWORD_SIZE {
            log::warn!("[gatt] invalid password length: {}", data.len());
            return ProvisioningStatus::Failed;
        }

        let mut password = [0u8; PASSWORD_SIZE];
        let len = data.len().min(PASSWORD_SIZE);
        password[..len].copy_from_slice(&data[..len]);
        self.password = Some(password);

        log::info!("[gatt] received password ({len} bytes)");

        if let Some(ssid) = self.ssid {
            self.save_credentials(ssid, password)
        } else {
            ProvisioningStatus::Receiving
        }
    }

    fn save_credentials(
        &mut self,
        ssid: [u8; SSID_SIZE],
        password: [u8; PASSWORD_SIZE],
    ) -> ProvisioningStatus {
        log::info!("[gatt] attempting to save credentials");

        let credentials = match WifiCredentials::from_bytes(&ssid, &password) {
            Ok(creds) => {
                log::info!("[gatt] credentials validated");
                creds
            }
            Err(e) => {
                log::error!("[gatt] invalid credentials: {e:?}");
                self.clear();
                return ProvisioningStatus::Failed;
            }
        };

        match self.storage.save(&credentials) {
            Ok(()) => {
                log::info!("[gatt] credentials saved successfully");
                self.clear();
                ProvisioningStatus::Success
            }
            Err(e) => {
                log::error!("[gatt] failed to save credentials: {e:?}");
                self.clear();
                ProvisioningStatus::Failed
            }
        }
    }

    fn clear(&mut self) {
        self.ssid = Default::default();
        self.password = Default::default();
    }
}

pub(crate) async fn run_task(
    server: &BluetoothServer<'_>,
    connection: &GattConnection<'_, '_, DefaultPacketPool>,
) -> Result<(), ()> {
    let mut handler = ProvisioningHandler::new();

    let wifi_ssid = server.wifi_provisioning.ssid;
    let wifi_password = server.wifi_provisioning.password;
    let wifi_status = server.wifi_provisioning.status;

    let _ = update_status(server, &wifi_status, connection, ProvisioningStatus::Idle).await;

    let reason = loop {
        match connection.next().await {
            GattConnectionEvent::Disconnected { reason } => break reason,
            GattConnectionEvent::Gatt { event } => {
                let status = handle_gatt_event(
                    &event,
                    &mut handler,
                    &wifi_ssid,
                    &wifi_password,
                    &wifi_status,
                    server,
                );

                if let Some(new_status) = status {
                    let _ = update_status(server, &wifi_status, connection, new_status).await;
                }

                match event.accept() {
                    Ok(reply) => {
                        reply.send().await;
                    }
                    Err(e) => {
                        log::warn!("[gatt] error sending response: {e:?}");
                    }
                }
            }

            _ => {}
        }
    };

    log::info!("[gatt] disconnected: {reason:?}");
    Ok(())
}

fn handle_gatt_event(
    event: &GattEvent<'_, '_, DefaultPacketPool>,
    handler: &mut ProvisioningHandler,
    wifi_ssid: &Characteristic<[u8; SSID_SIZE]>,
    wifi_password: &Characteristic<[u8; PASSWORD_SIZE]>,
    wifi_status: &Characteristic<u8>,
    server: &BluetoothServer<'_>,
) -> Option<ProvisioningStatus> {
    match event {
        GattEvent::Write(write_event) => {
            let handle = write_event.handle();
            let data = write_event.data();

            if handle == wifi_ssid.handle {
                Some(handler.handle_ssid_write(data))
            } else if handle == wifi_password.handle {
                Some(handler.handle_password_write(data))
            } else {
                log::info!("[gatt] write to unknown characteristic");
                None
            }
        }
        GattEvent::Read(read_event) => {
            if read_event.handle() == wifi_status.handle {
                let status = server.get(wifi_status);
                log::info!("[gatt] status read: {status:?}");
            }
            None
        }
        GattEvent::Other(other) => {
            log::info!("[gatt] other event: {:?}", other.payload().handle());
            None
        }
    }
}

async fn update_status(
    server: &BluetoothServer<'_>,
    wifi_status: &Characteristic<u8>,
    connection: &GattConnection<'_, '_, DefaultPacketPool>,
    status: ProvisioningStatus,
) -> Result<(), ()> {
    let status_byte: u8 = status.into();

    server.set(wifi_status, &status_byte).map_err(|_| ())?;

    wifi_status
        .notify(connection, &status_byte)
        .await
        .map_err(|_| ())?;

    log::info!("[gatt] status updated to: {status:?}");
    Ok(())
}
