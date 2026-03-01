//! Length-delimited control frames, separate from arbitrary plugin stdout/stderr.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::HostError;

pub(super) const MAX_FRAME: usize = 16 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum Frame {
    Request {
        id: u64,
        method: String,
        params: Value,
    },
    Result {
        id: u64,
        value: Value,
    },
    Error {
        id: u64,
        code: i32,
        message: String,
    },
}

pub(super) async fn read(input: &mut (impl AsyncRead + Unpin)) -> Result<Option<Frame>, HostError> {
    let mut header = [0; 4];
    if input.read(&mut header[..1]).await? == 0 {
        return Ok(None);
    }
    input.read_exact(&mut header[1..]).await?;
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(HostError::Protocol("invalid control frame length"));
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes).await?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

pub(super) async fn write(
    output: &mut (impl AsyncWrite + Unpin),
    frame: &Frame,
) -> Result<(), HostError> {
    let bytes = serde_json::to_vec(frame)?;
    if bytes.len() > MAX_FRAME {
        return Err(HostError::Protocol("control frame exceeds size limit"));
    }
    output
        .write_all(&(bytes.len() as u32).to_le_bytes())
        .await?;
    output.write_all(&bytes).await?;
    output.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use serde_json::json;
    use tokio::io::{AsyncWriteExt, duplex};

    use super::*;

    #[tokio::test]
    async fn fragmented_frames_preserve_identity_and_ieee_bits() -> Result<(), Box<dyn Error>> {
        let frame = Frame::Result {
            id: u64::MAX,
            value: json!({"object": "18446744073709551615", "double": "fff8000000000042", "text": "記録🦀"}),
        };
        let (mut sender, mut receiver) = duplex(1);
        let task = tokio::spawn(async move { write(&mut sender, &frame).await });
        let actual = read(&mut receiver).await?.ok_or("missing frame")?;
        task.await??;
        let Frame::Result { id, value } = actual else {
            return Err("incorrect frame kind".into());
        };
        assert_eq!(id, u64::MAX);
        assert_eq!(value["double"], "fff8000000000042");
        assert_eq!(value["object"], "18446744073709551615");
        assert_eq!(value["text"], "記録🦀");
        assert!(read(&mut receiver).await?.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn rejects_oversized_frames_before_reading_the_body() -> Result<(), Box<dyn Error>> {
        let (mut sender, mut receiver) = duplex(4);
        sender
            .write_all(&(MAX_FRAME as u32 + 1).to_le_bytes())
            .await?;
        assert!(matches!(
            read(&mut receiver).await,
            Err(HostError::Protocol(_))
        ));
        Ok(())
    }

    #[tokio::test]
    async fn a_truncated_header_is_an_error_not_clean_shutdown() -> Result<(), Box<dyn Error>> {
        let (mut sender, mut receiver) = duplex(4);
        sender.write_all(&[1, 0]).await?;
        drop(sender);
        assert!(matches!(read(&mut receiver).await, Err(HostError::Io(_))));
        Ok(())
    }
}
