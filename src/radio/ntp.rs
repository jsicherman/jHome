use core::net::{Ipv4Addr, SocketAddrV4};
use embassy_net::{
    Stack,
    udp::{PacketMetadata, UdpSocket},
};
use embassy_time::{Duration, with_timeout};

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum NtpError {
    NoResponse,
    InvalidState,
    NoRoute,
    SocketNotBound,
    PacketTooLarge,
    InvalidResponse,
    Timeout,
}

pub struct NtpClient<'a> {
    stack: Stack<'a>,
}

impl<'a> NtpClient<'a> {
    pub fn new(stack: Stack<'a>) -> Self {
        Self { stack }
    }

    pub async fn get_time(&self) -> Result<u64, NtpError> {
        let ntp_servers = [
            (129, 6, 15, 28),  // time.nist.gov
            (216, 239, 35, 0), // time.google.com
            (132, 163, 96, 1), // time.windows.com
        ];

        for server in ntp_servers {
            log::debug!(
                "[NTP] trying {}.{}.{}.{}",
                server.0,
                server.1,
                server.2,
                server.3
            );

            match self.query_ntp_server(server).await {
                Ok(timestamp) => {
                    log::debug!("[NTP] got time: {timestamp}");
                    return Ok(timestamp);
                }
                Err(e) => {
                    log::warn!("[NTP] failed: {e:?}, trying next server");
                    continue;
                }
            }
        }

        Err(NtpError::NoResponse)
    }

    async fn query_ntp_server(&self, server: (u8, u8, u8, u8)) -> Result<u64, NtpError> {
        const TIMEOUT_SEC: u64 = 15;

        let mut rx_meta = [PacketMetadata::EMPTY; 1];
        let mut rx_buffer = [0u8; 48];
        let mut tx_meta = [PacketMetadata::EMPTY; 1];
        let mut tx_buffer = [0u8; 48];

        let mut socket = UdpSocket::new(
            self.stack,
            &mut rx_meta,
            &mut rx_buffer,
            &mut tx_meta,
            &mut tx_buffer,
        );

        socket.bind(0).map_err(|e| match e {
            embassy_net::udp::BindError::InvalidState => NtpError::InvalidState,
            embassy_net::udp::BindError::NoRoute => NtpError::NoRoute,
        })?;

        let mut request = [0u8; 48];
        request[0] = 0x1B; // LI=0, VN=3, Mode=3 (client)

        let remote = SocketAddrV4::new(Ipv4Addr::new(server.0, server.1, server.2, server.3), 123);

        socket
            .send_to(&request, remote)
            .await
            .map_err(|e| match e {
                embassy_net::udp::SendError::NoRoute => NtpError::NoRoute,
                embassy_net::udp::SendError::SocketNotBound => NtpError::SocketNotBound,
                embassy_net::udp::SendError::PacketTooLarge => NtpError::PacketTooLarge,
            })?;

        let mut response = [0u8; 48];

        match with_timeout(
            Duration::from_secs(TIMEOUT_SEC),
            socket.recv_from(&mut response),
        )
        .await
        {
            Ok(Ok((len, _addr))) => {
                if len < 48 {
                    return Err(NtpError::InvalidResponse);
                }

                // Extract transmit timestamp (bytes 40-47)
                // NTP uses 64-bit timestamp: 32-bit seconds + 32-bit fraction
                let seconds =
                    u32::from_be_bytes([response[40], response[41], response[42], response[43]]);

                // NTP timestamp epoch: Jan 1, 1900
                // Unix timestamp epoch: Jan 1, 197
                const NTP_UNIX_OFFSET: u64 = 2208988800;

                Ok((seconds as u64).saturating_sub(NTP_UNIX_OFFSET))
            }
            Ok(Err(_)) => Err(NtpError::InvalidResponse),
            Err(_) => Err(NtpError::Timeout),
        }
    }
}
