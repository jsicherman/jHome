use chrono::{DateTime, Timelike, Utc};
use embedded_io::Write;
use esp_hal::time::Instant;

#[derive(Clone, Copy)]
pub struct TimeManager {
    timezone_offset: i64,
    last_sync: Option<Instant>,
    base_timestamp: Option<u64>,
}

impl TimeManager {
    pub fn new(timezone_offset: i64) -> Self {
        Self {
            timezone_offset,
            last_sync: None,
            base_timestamp: None,
        }
    }

    pub fn timezone_offset(&self) -> i64 {
        self.timezone_offset
    }

    pub fn update_from_ntp(&mut self, timestamp: u64) {
        self.base_timestamp = Some(timestamp);
        self.last_sync = Some(Instant::now());
        log::debug!("[time] synced with NTP: {timestamp}");
    }

    pub fn current_time(&self) -> Option<DateTime<Utc>> {
        let base = self.base_timestamp?;
        let elapsed = self.last_sync?.elapsed();

        DateTime::from_timestamp((base + elapsed.as_secs()) as i64 + self.timezone_offset, 0)
    }

    pub fn needs_update(&self) -> bool {
        if let Some(last_sync) = self.last_sync {
            last_sync.elapsed().as_secs() % 3600 == 0
        } else {
            false
        }
    }

    pub fn format_current_time<'a>(&self, buffer: &'a mut [u8]) -> Option<&'a str> {
        let time = self.current_time()?;

        let hour = time.hour();
        let minute = time.minute();

        write!(&mut buffer[..], "{hour:02}:{minute:02}").ok()?;

        let len = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
        str::from_utf8(&buffer[..len]).ok()
    }
}
