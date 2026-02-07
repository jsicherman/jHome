use core::net::{Ipv4Addr, SocketAddrV4};
use embassy_net::{
    Stack,
    udp::{BindError, PacketMetadata, SendError, UdpSocket},
};
use embassy_time::{Duration, with_timeout};

#[derive(Debug)]
#[non_exhaustive]
pub enum NtpError {
    NoResponse,
    InvalidState,
    NoRoute,
    SocketNotBound,
    PacketTooLarge,
    InvalidResponse,
    Timeout,
    InvalidPacketSize,
}

const NTP_PACKET_SIZE: usize = 48;
const NTP_PORT: u16 = 123;
const NTP_UNIX_OFFSET: u64 = 2208988800; // Seconds between 1900 and 1970
const NTP_VERSION: u8 = 3;
const NTP_MODE_CLIENT: u8 = 3;

impl From<BindError> for NtpError {
    fn from(e: BindError) -> Self {
        match e {
            BindError::InvalidState => NtpError::InvalidState,
            BindError::NoRoute => NtpError::NoRoute,
        }
    }
}

impl From<SendError> for NtpError {
    fn from(e: SendError) -> Self {
        match e {
            SendError::NoRoute => NtpError::NoRoute,
            SendError::SocketNotBound => NtpError::SocketNotBound,
            SendError::PacketTooLarge => NtpError::PacketTooLarge,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct NtpServer {
    addr: Ipv4Addr,
    name: &'static str,
}

impl NtpServer {
    pub const fn new(a: u8, b: u8, c: u8, d: u8, name: &'static str) -> Self {
        Self {
            addr: Ipv4Addr::new(a, b, c, d),
            name,
        }
    }

    pub fn socket_addr(&self) -> SocketAddrV4 {
        SocketAddrV4::new(self.addr, NTP_PORT)
    }
}

/// Default NTP servers
const DEFAULT_NTP_SERVERS: &[NtpServer] = &[
    NtpServer::new(129, 6, 15, 28, "time.nist.gov"),
    NtpServer::new(216, 239, 35, 0, "time.google.com"),
    NtpServer::new(132, 163, 96, 1, "time.windows.com"),
];

/// Configuration for NTP client
#[derive(Debug, Clone, Copy)]
pub struct NtpConfig {
    pub timeout: Duration,
    pub max_retries: usize,
}

impl Default for NtpConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(5),
            max_retries: 3,
        }
    }
}

/// NTP client for querying network time
pub struct NtpClient<'a> {
    stack: Stack<'a>,
    config: NtpConfig,
    servers: &'a [NtpServer],
}

impl<'a> NtpClient<'a> {
    pub fn new(stack: Stack<'a>) -> Self {
        Self {
            stack,
            config: NtpConfig::default(),
            servers: DEFAULT_NTP_SERVERS,
        }
    }

    /// Get current Unix timestamp from NTP servers. Tries each configured server in
    /// order until one succeeds.
    ///
    /// Returns the Unix timestamp (seconds since Jan 1, 1970).
    pub async fn get_time(&self) -> Result<u64, NtpError> {
        let mut last_error = NtpError::NoResponse;

        for server in self
            .servers
            .iter()
            .cycle()
            .take(self.config.max_retries * self.servers.len())
        {
            log::info!("[NTP] querying {} ({})", server.name, server.addr);

            match self.query_server(server).await {
                Ok(timestamp) => {
                    log::info!("[NTP] time from {}: {timestamp}", server.name);
                    return Ok(timestamp);
                }
                Err(e) => {
                    log::warn!("[NTP] {} failed: {e:?}", server.name);
                    last_error = e;
                }
            }
        }

        Err(last_error)
    }

    /// Query a specific NTP server
    async fn query_server(&self, server: &NtpServer) -> Result<u64, NtpError> {
        let mut rx_meta = [PacketMetadata::EMPTY; 1];
        let mut rx_buffer = [0; NTP_PACKET_SIZE];
        let mut tx_meta = [PacketMetadata::EMPTY; 1];
        let mut tx_buffer = [0; NTP_PACKET_SIZE];

        let mut socket = UdpSocket::new(
            self.stack,
            &mut rx_meta,
            &mut rx_buffer,
            &mut tx_meta,
            &mut tx_buffer,
        );

        socket.bind(0)?;

        let request = Self::build_request_packet();
        socket.send_to(&request, server.socket_addr()).await?;

        let mut response = [0; NTP_PACKET_SIZE];
        let (len, _addr) = with_timeout(self.config.timeout, socket.recv_from(&mut response))
            .await
            .map_err(|_| NtpError::Timeout)?
            .map_err(|_| NtpError::InvalidResponse)?;

        Self::parse_response(&response, len)
    }

    fn build_request_packet() -> [u8; NTP_PACKET_SIZE] {
        let mut packet = [0; NTP_PACKET_SIZE];

        // Set LI (0), Version (3), and Mode (3 = client)
        // Bits: LI (2) | VN (3) | Mode (3)
        packet[0] = (NTP_VERSION << 3) | NTP_MODE_CLIENT;

        packet
    }

    /// Parse NTP response packet and extract Unix timestamp
    fn parse_response(packet: &[u8], len: usize) -> Result<u64, NtpError> {
        if len < NTP_PACKET_SIZE {
            log::warn!("[NTP] packet too small: {len} bytes");
            return Err(NtpError::InvalidPacketSize);
        }

        // Validate response mode (should be 4 = server)
        let mode = packet[0] & 0x07;
        if mode != 4 {
            log::warn!("[NTP] invalid mode: {mode}");
            return Err(NtpError::InvalidResponse);
        }

        // Extract transmit timestamp (bytes 40-43 for seconds)
        const OFFSET: usize = 40;
        let ntp_seconds = u32::from_be_bytes([
            packet[OFFSET],
            packet[OFFSET + 1],
            packet[OFFSET + 2],
            packet[OFFSET + 3],
        ]);

        Ok((ntp_seconds as u64).saturating_sub(NTP_UNIX_OFFSET))
    }
}
