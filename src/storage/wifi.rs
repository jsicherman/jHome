use crate::storage::{Credentials, StorageError};

pub const SSID_SIZE: usize = 32;
pub const PASSWORD_SIZE: usize = 32;

#[derive(Debug, Clone)]
pub struct WifiCredentials {
    ssid: [u8; SSID_SIZE],
    password: [u8; PASSWORD_SIZE],
}

impl WifiCredentials {
    pub fn new(ssid: &str, password: &str) -> Result<Self, StorageError> {
        if ssid.len() > SSID_SIZE || password.len() > PASSWORD_SIZE {
            return Err(StorageError::BufferTooSmall);
        }

        let mut credentials = Self {
            ssid: [0; SSID_SIZE],
            password: [0; PASSWORD_SIZE],
        };

        credentials.ssid[..ssid.len()].copy_from_slice(ssid.as_bytes());
        credentials.password[..password.len()].copy_from_slice(password.as_bytes());

        Ok(credentials)
    }

    pub fn from_bytes(ssid: &[u8], password: &[u8]) -> Result<Self, StorageError> {
        if ssid.len() > SSID_SIZE || password.len() > PASSWORD_SIZE {
            return Err(StorageError::BufferTooSmall);
        }

        let mut credentials = Self {
            ssid: [0u8; SSID_SIZE],
            password: [0u8; PASSWORD_SIZE],
        };

        let ssid_len = ssid.len().min(SSID_SIZE);
        let password_len = password.len().min(PASSWORD_SIZE);

        credentials.ssid[..ssid_len].copy_from_slice(&ssid[..ssid_len]);
        credentials.password[..password_len].copy_from_slice(&password[..password_len]);

        Ok(credentials)
    }

    pub fn ssid(&self) -> Result<&str, StorageError> {
        let len = self.ssid.iter().position(|&b| b == 0).unwrap_or(SSID_SIZE);
        str::from_utf8(&self.ssid[..len]).map_err(|_| StorageError::InvalidData(1))
    }

    pub fn password(&self) -> Result<&str, StorageError> {
        let len = self
            .password
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(PASSWORD_SIZE);
        str::from_utf8(&self.password[..len]).map_err(|_| StorageError::InvalidData(2))
    }

    pub fn ssid_bytes(&self) -> &[u8] {
        let len = self.ssid.iter().position(|&b| b == 0).unwrap_or(SSID_SIZE);
        &self.ssid[..len]
    }

    pub fn password_bytes(&self) -> &[u8] {
        let len = self
            .password
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(PASSWORD_SIZE);
        &self.password[..len]
    }
}

impl Credentials for WifiCredentials {
    const SIZE: u32 = (SSID_SIZE + PASSWORD_SIZE) as u32;
    const OFFSET: u32 = 0x9000;
    const MAGIC_OFFSET: u32 = 96;
    const MAGIC: [u8; 4] = [0xAA, 0x55, 0xAA, 0x55];

    fn serialize(&self) -> impl Iterator<Item = (u32, &[u8])> {
        [(0, &self.ssid[..]), (SSID_SIZE as u32, &self.password[..])].into_iter()
    }

    fn layout() -> impl Iterator<Item = (u32, u32)> {
        [
            (0, SSID_SIZE as u32),
            (SSID_SIZE as u32, PASSWORD_SIZE as u32),
        ]
        .into_iter()
    }

    fn deserialize(data: &[u8]) -> Result<Self, StorageError> {
        if data.len() < SSID_SIZE + PASSWORD_SIZE {
            return Err(StorageError::InvalidData(0));
        }

        let mut credentials = Self {
            ssid: [0; SSID_SIZE],
            password: [0; PASSWORD_SIZE],
        };

        credentials.ssid.copy_from_slice(&data[0..SSID_SIZE]);
        credentials
            .password
            .copy_from_slice(&data[SSID_SIZE..SSID_SIZE + PASSWORD_SIZE]);

        Ok(credentials)
    }
}
