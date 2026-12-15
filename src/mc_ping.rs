use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ServerPingResult {
    pub online: bool,
    pub players_online: u32,
    pub players_max: u32,
    pub latency_ms: u32,
}

pub fn spawn_server_ping(address: String) -> Arc<Mutex<Option<ServerPingResult>>> {
    let slot = Arc::new(Mutex::new(None));
    let bg = Arc::clone(&slot);
    std::thread::spawn(move || {
        let res = ping_minecraft_server(&address, Duration::from_millis(3500));
        if let Ok(mut guard) = bg.lock() {
            *guard = Some(res);
        }
    });
    slot
}

fn parse_address(raw: &str) -> (String, u16) {
    let trimmed = raw.trim();
    if let Some((h, p)) = trimmed.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            if port > 0 {
                return (h.trim().to_string(), port);
            }
        }
    }
    (trimmed.to_string(), 25565)
}

fn encode_varint(mut value: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    loop {
        let mut temp = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            temp |= 0x80;
        }
        out.push(temp);
        if value == 0 {
            break;
        }
    }
    out
}

fn read_varint(buf: &[u8], offset: usize) -> Option<(u32, usize)> {
    let mut num_read = 0usize;
    let mut result = 0u32;
    loop {
        if num_read >= 5 {
            return None;
        }
        let byte = *buf.get(offset + num_read)?;
        result |= ((byte & 0x7f) as u32) << (7 * num_read);
        num_read += 1;
        if (byte & 0x80) == 0 {
            return Some((result, offset + num_read));
        }
    }
}

/// Real Minecraft Server List Ping (SLP) protocol over TCP.
pub fn ping_minecraft_server(address: &str, timeout: Duration) -> ServerPingResult {
    let offline = || ServerPingResult {
        online: false,
        players_online: 0,
        players_max: 0,
        latency_ms: 0,
    };

    let (host, port) = parse_address(address);
    if host.is_empty() {
        return offline();
    }
    let Ok(mut addrs) = (host.as_str(), port).to_socket_addrs() else {
        return offline();
    };
    let Some(sock_addr) = addrs.next() else {
        return offline();
    };

    let started = Instant::now();
    let Ok(mut stream) = TcpStream::connect_timeout(&sock_addr, timeout) else {
        return offline();
    };
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    // Handshake packet (ID 0x00, protocol 777 for MC 26.3, next state 1 = Status)
    let host_bytes = host.as_bytes();
    let mut payload = Vec::new();
    payload.extend_from_slice(&encode_varint(0x00));
    payload.extend_from_slice(&encode_varint(777));
    payload.extend_from_slice(&encode_varint(host_bytes.len() as u32));
    payload.extend_from_slice(host_bytes);
    payload.extend_from_slice(&port.to_be_bytes());
    payload.extend_from_slice(&encode_varint(1));

    let mut packet = encode_varint(payload.len() as u32);
    packet.extend_from_slice(&payload);
    // Status Request packet: length 1, packet ID 0x00
    packet.extend_from_slice(&[0x01, 0x00]);

    if stream.write_all(&packet).is_err() {
        return offline();
    }

    let mut received = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    for _ in 0..16 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                received.extend_from_slice(&chunk[..n]);
                if let Some((pkt_len, after_len)) = read_varint(&received, 0) {
                    if received.len() >= after_len + pkt_len as usize {
                        if let Some((pkt_id, after_id)) = read_varint(&received, after_len) {
                            if pkt_id == 0 {
                                if let Some((json_len, after_jlen)) =
                                    read_varint(&received, after_id)
                                {
                                    let Some(end) = after_jlen.checked_add(json_len as usize) else {
                                        return offline();
                                    };
                                    if received.len() >= end {
                                        if let Ok(text) =
                                            std::str::from_utf8(&received[after_jlen..end])
                                        {
                                            if let Ok(v) = serde_json::from_str::<Value>(text) {
                                                let online_p = v
                                                    .get("players")
                                                    .and_then(|p| p.get("online"))
                                                    .and_then(|x| x.as_u64())
                                                    .unwrap_or(0)
                                                    as u32;
                                                let max_p = v
                                                    .get("players")
                                                    .and_then(|p| p.get("max"))
                                                    .and_then(|x| x.as_u64())
                                                    .unwrap_or(0)
                                                    as u32;
                                                return ServerPingResult {
                                                    online: true,
                                                    players_online: online_p,
                                                    players_max: max_p,
                                                    latency_ms: started.elapsed().as_millis().max(1)
                                                        as u32,
                                                };
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    offline()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_varint_rejects_overflow_and_truncation() {
        assert_eq!(read_varint(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00], 0), None);
        assert_eq!(read_varint(&[0x80, 0x80], 0), None);
        assert_eq!(read_varint(&[], 0), None);
    }

    #[test]
    fn read_varint_reads_valid_values() {
        assert_eq!(read_varint(&[0x00], 0), Some((0, 1)));
        assert_eq!(read_varint(&[0x7f], 0), Some((127, 1)));
        assert_eq!(read_varint(&[0x80, 0x01], 0), Some((128, 2)));
        assert_eq!(read_varint(&[0xff, 0xff, 0xff, 0xff, 0x0f], 0), Some((u32::MAX, 5)));
        assert_eq!(read_varint(&[0x05, 0x2a], 1), Some((42, 2)));
    }

    #[test]
    fn parse_address_reads_host_and_port() {
        let cases: [(&str, &str, u16); 8] = [
            ("smp.socialrejects.xyz", "smp.socialrejects.xyz", 25565),
            ("smp.socialrejects.xyz:25566", "smp.socialrejects.xyz", 25566),
            ("  host:1234  ", "host", 1234),
            ("host:0", "host:0", 25565),
            ("host:65536", "host:65536", 25565),
            ("host:abc", "host:abc", 25565),
            ("host:", "host:", 25565),
            ("", "", 25565),
        ];
        for (raw, host, port) in cases {
            assert_eq!(parse_address(raw), (host.to_string(), port), "input {:?}", raw);
        }
    }
}
