//! Length-prefixed frames for control messages.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::NetError;

/// Larger payloads are sent as attachments.
pub const MAX_FRAME: usize = 1024 * 1024;

pub async fn write_frame<W>(writer: &mut W, payload: &[u8]) -> Result<(), NetError>
where
    W: AsyncWrite + Unpin,
{
    if payload.len() > MAX_FRAME {
        return Err(NetError::FrameTooLarge(payload.len()));
    }
    let length = payload.len() as u32;
    writer
        .write_all(&length.to_le_bytes())
        .await
        .map_err(lost)?;
    writer.write_all(payload).await.map_err(lost)
}

/// Reads one frame into `buffer`, which is reused between calls.
pub async fn read_frame<R>(reader: &mut R, buffer: &mut Vec<u8>) -> Result<(), NetError>
where
    R: AsyncRead + Unpin,
{
    let length = reader.read_u32_le().await.map_err(lost)? as usize;
    if length > MAX_FRAME {
        return Err(NetError::FrameTooLarge(length));
    }
    buffer.clear();
    buffer.resize(length, 0);
    reader.read_exact(buffer).await.map_err(lost)?;
    Ok(())
}

fn lost(error: std::io::Error) -> NetError {
    NetError::Lost(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn frames_round_trip_including_empty() {
        let (mut a, mut b) = tokio::io::duplex(64);
        let mut buffer = Vec::new();
        for payload in [&b"hello"[..], b"", b"again"] {
            write_frame(&mut a, payload).await.unwrap();
            read_frame(&mut b, &mut buffer).await.unwrap();
            assert_eq!(buffer, payload);
        }
    }

    #[tokio::test]
    async fn oversized_and_truncated_frames_are_errors() {
        let mut buffer = Vec::new();
        let mut huge: &[u8] = &u32::MAX.to_le_bytes();
        let result = read_frame(&mut huge, &mut buffer).await;
        assert_eq!(result, Err(NetError::FrameTooLarge(u32::MAX as usize)));
        assert_eq!(buffer.capacity(), 0);
        let mut short: &[u8] = &[5, 0, 0, 0, 1];
        assert!(read_frame(&mut short, &mut buffer).await.is_err());
        let result = write_frame(&mut Vec::new(), &vec![0; MAX_FRAME + 1]).await;
        assert!(matches!(result, Err(NetError::FrameTooLarge(_))));
    }
}
