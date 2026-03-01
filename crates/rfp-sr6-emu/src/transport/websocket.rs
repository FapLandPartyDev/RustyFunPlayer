//! Minimal RFC 6455 server side: handshake and frame codec.

/// Largest accepted message (also bounds single frames).
pub const MESSAGE_LIMIT: usize = 1 << 20;
/// Largest accepted handshake request.
pub const HANDSHAKE_LIMIT: usize = 16 * 1024;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

pub const CONTINUATION: u8 = 0x0;
pub const TEXT: u8 = 0x1;
pub const BINARY: u8 = 0x2;
pub const CLOSE: u8 = 0x8;
pub const PING: u8 = 0x9;
pub const PONG: u8 = 0xA;

/// Outcome of reading the opening handshake from `input`.
#[derive(Debug, PartialEq, Eq)]
pub enum Handshake {
    /// More bytes are needed.
    Incomplete,
    /// The response to send and how many request bytes it consumed.
    Accepted { response: String, consumed: usize },
    /// Not a WebSocket upgrade; answer 400 and close.
    Rejected,
    /// The request grew past the limit; drop the connection.
    TooLarge,
}

pub fn handshake(input: &[u8]) -> Handshake {
    let Some(end) = input.windows(4).position(|window| window == b"\r\n\r\n") else {
        return if input.len() > HANDSHAKE_LIMIT {
            Handshake::TooLarge
        } else {
            Handshake::Incomplete
        };
    };
    let request = String::from_utf8_lossy(&input[..end]);
    let mut key = None;
    let mut upgrade = false;
    for header in request.split("\r\n").skip(1) {
        let Some((field, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim_matches([' ', '\t']);
        match field.to_ascii_lowercase().as_str() {
            "sec-websocket-key" => key = Some(value.to_owned()),
            "upgrade" => upgrade = value.eq_ignore_ascii_case("websocket"),
            _ => {}
        }
    }
    match key {
        Some(key) if upgrade && !key.is_empty() => Handshake::Accepted {
            response: format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Accept: {}\r\n\r\n",
                accept_key(&key)
            ),
            consumed: end + 4,
        },
        _ => Handshake::Rejected,
    }
}

pub fn accept_key(key: &str) -> String {
    use base64::Engine;
    let digest = sha1_smol::Sha1::from(format!("{key}{GUID}"))
        .digest()
        .bytes();
    base64::engine::general_purpose::STANDARD.encode(digest)
}

pub const BAD_REQUEST: &[u8] =
    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// One unmasked server frame with FIN set.
pub fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        length @ 0..126 => frame.push(length as u8),
        length @ 126..=0xFFFF => {
            frame.push(126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        }
        length => {
            frame.push(127);
            frame.extend_from_slice(&(length as u64).to_be_bytes());
        }
    }
    frame.extend_from_slice(payload);
    frame
}

/// A close frame with a status code.
pub fn close(code: u16) -> Vec<u8> {
    frame(CLOSE, &code.to_be_bytes())
}

/// One decoded client frame.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub fin: bool,
    pub opcode: u8,
    pub payload: Vec<u8>,
}

/// Result of decoding the front of the input buffer.
#[derive(Debug, PartialEq, Eq)]
pub enum Decoded {
    Incomplete,
    Frame(Frame, usize),
    /// Close with this status code (1002 protocol error, 1009 too big).
    Fail(u16),
}

pub fn decode(input: &[u8]) -> Decoded {
    if input.len() < 2 {
        return Decoded::Incomplete;
    }
    let (b0, b1) = (input[0], input[1]);
    let masked = b1 & 0x80 != 0;
    let mut length = u64::from(b1 & 0x7F);
    let mut header = 2;
    if length == 126 {
        let Some(bytes) = input.get(2..4) else {
            return Decoded::Incomplete;
        };
        length = u64::from(u16::from_be_bytes([bytes[0], bytes[1]]));
        header = 4;
    } else if length == 127 {
        let Some(bytes) = input.get(2..10) else {
            return Decoded::Incomplete;
        };
        length = bytes
            .iter()
            .fold(0, |value, &byte| (value << 8) | u64::from(byte));
        header = 10;
    }
    if b0 & 0x70 != 0 {
        return Decoded::Fail(1002); // no extensions were negotiated
    }
    if length > MESSAGE_LIMIT as u64 {
        return Decoded::Fail(1009);
    }
    let length = length as usize;
    let mask_at = header;
    if masked {
        header += 4;
    }
    if input.len() < header + length {
        return Decoded::Incomplete;
    }
    let mut payload = input[header..header + length].to_vec();
    if masked {
        for (index, byte) in payload.iter_mut().enumerate() {
            *byte ^= input[mask_at + index % 4];
        }
    }
    Decoded::Frame(
        Frame {
            fin: b0 & 0x80 != 0,
            opcode: b0 & 0x0F,
            payload,
        },
        header + length,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_key_matches_rfc_example() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn decodes_masked_frames() {
        let mask = [1, 2, 3, 4];
        let mut input = vec![0x81, 0x80 | 3];
        input.extend_from_slice(&mask);
        input.extend(
            b"D1\n"
                .iter()
                .enumerate()
                .map(|(i, byte)| byte ^ mask[i % 4]),
        );
        assert_eq!(
            decode(&input),
            Decoded::Frame(
                Frame {
                    fin: true,
                    opcode: TEXT,
                    payload: b"D1\n".to_vec()
                },
                9
            )
        );
        assert_eq!(decode(&input[..5]), Decoded::Incomplete);
    }
}
