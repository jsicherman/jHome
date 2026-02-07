use core::marker::PhantomData;

use embedded_storage::{ReadStorage, Storage};
use esp_storage::FlashStorage;

pub mod wifi;

pub trait CredentialStorage<T: Credentials> {
    fn save(&mut self, credentials: &T) -> Result<(), StorageError>;
    fn load(&mut self) -> Result<Option<T>, StorageError>;
    fn exists(&mut self) -> bool;
    fn clear(&mut self) -> Result<(), StorageError>;
    fn new() -> Self;
}

#[derive(Debug)]
#[non_exhaustive]
pub enum StorageError {
    FlashStorageError(esp_storage::FlashStorageError),
    InvalidData(u8),
    BufferTooSmall,
}

impl From<esp_storage::FlashStorageError> for StorageError {
    fn from(e: esp_storage::FlashStorageError) -> Self {
        Self::FlashStorageError(e)
    }
}

pub trait Credentials: Sized {
    const SIZE: u32;
    const OFFSET: u32;
    const MAGIC_OFFSET: u32;
    const MAGIC: [u8; 4];

    fn serialize(&self) -> impl Iterator<Item = (u32, &[u8])>;
    fn deserialize(data: &[u8]) -> Result<Self, StorageError>;

    fn layout() -> impl Iterator<Item = (u32, u32)>;
}

pub struct FlashCredentialStorage<T: Credentials> {
    flash: FlashStorage,
    _phantom: PhantomData<T>,
}

impl<T: Credentials> Default for FlashCredentialStorage<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Credentials> CredentialStorage<T> for FlashCredentialStorage<T> {
    fn new() -> Self {
        Self {
            flash: FlashStorage::new(),
            _phantom: PhantomData,
        }
    }

    fn save(&mut self, credentials: &T) -> Result<(), StorageError> {
        for (offset, data) in credentials.serialize() {
            self.flash.write(T::OFFSET + offset, data)?;
        }

        self.flash.write(T::OFFSET + T::MAGIC_OFFSET, &T::MAGIC)?;
        Ok(())
    }

    fn exists(&mut self) -> bool {
        let mut magic = [0; 4];

        match self.flash.read(T::OFFSET + T::MAGIC_OFFSET, &mut magic) {
            Ok(()) => (),
            Err(e) => {
                log::warn!("[storage] failed to read magic: {e:?}");
                return false;
            }
        }

        magic == T::MAGIC
    }

    fn load(&mut self) -> Result<Option<T>, StorageError> {
        if !CredentialStorage::<T>::exists(self) {
            return Ok(None);
        }

        if T::SIZE as usize > 256 {
            return Err(StorageError::BufferTooSmall);
        }

        let mut buffer = [0; 256];
        self.flash.read(T::OFFSET, &mut buffer)?;

        T::deserialize(&buffer).map(Some)
    }

    fn clear(&mut self) -> Result<(), StorageError> {
        self.flash.write(T::OFFSET + T::MAGIC_OFFSET, &[0; 4])?;
        Ok(())
    }
}
