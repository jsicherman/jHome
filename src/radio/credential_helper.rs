use embedded_storage::ReadStorage;
use embedded_storage::Storage;
use esp_storage::FlashStorage;
use esp_storage::FlashStorageError;

use crate::radio::gatt::PASSWORD_LENGTH;
use crate::radio::gatt::SSID_LENGTH;

const NVS_WIFI_OFFSET: u32 = 0x9000;
const SSID_OFFSET: u32 = 0;
const PASSWORD_OFFSET: u32 = SSID_LENGTH as u32;
const CREDENTIALS_VALID_FLAG: u32 = 96;
const VALID: [u8; 4] = [0xAA, 0x55, 0xAA, 0x55];

#[derive(Debug, Clone)]
pub struct WifiCredentials {
    pub ssid: [u8; SSID_LENGTH],
    pub password: [u8; PASSWORD_LENGTH],
}

pub(crate) fn save_wifi_credentials(
    ssid: &[u8; SSID_LENGTH],
    password: &[u8; PASSWORD_LENGTH],
) -> Result<(), FlashStorageError> {
    let mut flash = FlashStorage::new();

    flash.write(NVS_WIFI_OFFSET + SSID_OFFSET, ssid)?;
    flash.write(NVS_WIFI_OFFSET + PASSWORD_OFFSET, password)?;
    flash.write(NVS_WIFI_OFFSET + CREDENTIALS_VALID_FLAG, &VALID)?;

    Ok(())
}

pub(crate) fn load_wifi_credentials() -> Option<WifiCredentials> {
    let mut flash = FlashStorage::new();

    let mut valid_flag = [0u8; VALID.len()];
    let Ok(_) = flash.read(NVS_WIFI_OFFSET + CREDENTIALS_VALID_FLAG, &mut valid_flag) else {
        return None;
    };

    if valid_flag != VALID {
        return None;
    }

    let mut ssid = [0u8; SSID_LENGTH];
    let mut password = [0u8; PASSWORD_LENGTH];
    match (
        flash.read(NVS_WIFI_OFFSET + SSID_OFFSET, &mut ssid),
        flash.read(NVS_WIFI_OFFSET + PASSWORD_OFFSET, &mut password),
    ) {
        (Ok(_), Ok(_)) => Some(WifiCredentials { ssid, password }),
        _ => None,
    }
}

pub fn clear_wifi_credentials() -> Result<(), FlashStorageError> {
    let mut flash = FlashStorage::new();
    let buffer = [0u8; VALID.len()];
    flash.write(NVS_WIFI_OFFSET + CREDENTIALS_VALID_FLAG, &buffer)?;
    Ok(())
}
