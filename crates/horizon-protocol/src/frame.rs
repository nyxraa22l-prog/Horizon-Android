//! Packet framing (Varint21FrameDecoder / Varint21LengthFieldPrepender) and
//! zlib compression above a threshold (CompressionEncoder / CompressionDecoder).
use crate::{
    Error, Result,
    buf::{Reader, write_varint},
};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::io::{Read, Write};

/// Frames are at most three VarInt bytes long (21 bits).
pub const MAX_FRAME: usize = (1 << 21) - 1;
/// CompressionDecoder.MAXIMUM_UNCOMPRESSED_LENGTH.
pub const MAX_UNCOMPRESSED: usize = 8_388_608;

/// Build the frame for one packet body (`id` + payload already concatenated):
/// length prefix, and with compression enabled the uncompressed-length
/// field (0 when below the threshold).
pub fn encode(body: &[u8], threshold: Option<usize>) -> Result<Vec<u8>> {
    Ok(prefixed(&contents(body, threshold)?))
}

/// What [`encode`] puts after the length prefix: the same for every
/// connection with the same threshold.
pub fn contents(body: &[u8], threshold: Option<usize>) -> Result<Vec<u8>> {
    let inner = match threshold {
        None => body.to_vec(),
        Some(t) if body.len() < t => {
            let mut v = Vec::with_capacity(body.len() + 1);
            v.push(0);
            v.extend_from_slice(body);
            v
        }
        Some(_) => {
            let mut v = Vec::with_capacity(body.len() / 2 + 8);
            write_varint(&mut v, body.len() as i32);
            let mut z = ZlibEncoder::new(v, Compression::default());
            z.write_all(body)?;
            z.finish()?
        }
    };
    if inner.len() > MAX_FRAME {
        return Err(Error::new(format!(
            "packet too large: {} bytes",
            inner.len()
        )));
    }
    Ok(inner)
}

/// A frame: the length prefix, then the [`contents`].
pub fn prefixed(contents: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(contents.len() + 3);
    prefixed_into(contents, &mut out);
    out
}

/// Write the length-prefixed frame for `contents` into a reusable `out` buffer.
pub fn prefixed_into(contents: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(contents.len() + 3);
    write_varint(out, contents.len() as i32);
    out.extend_from_slice(contents);
}

/// Encode `body` directly into a reusable `out` buffer with length prefix and
/// optional compression, avoiding intermediate `Vec` copies on the hot path.
pub fn encode_into(body: &[u8], threshold: Option<usize>, out: &mut Vec<u8>) -> Result<()> {
    match threshold {
        None => {
            if body.len() > MAX_FRAME {
                return Err(Error::new(format!(
                    "packet too large: {} bytes",
                    body.len()
                )));
            }
            out.clear();
            out.reserve(body.len() + 3);
            write_varint(out, body.len() as i32);
            out.extend_from_slice(body);
            Ok(())
        }
        Some(t) if body.len() < t => {
            let inner_len = body.len() + 1;
            if inner_len > MAX_FRAME {
                return Err(Error::new(format!(
                    "packet too large: {inner_len} bytes"
                )));
            }
            out.clear();
            out.reserve(inner_len + 3);
            write_varint(out, inner_len as i32);
            out.push(0);
            out.extend_from_slice(body);
            Ok(())
        }
        Some(_) => {
            let inner = contents(body, threshold)?;
            prefixed_into(&inner, out);
            Ok(())
        }
    }
}

/// Inspect the front of `buffer` for a complete frame without allocating or draining.
/// Returns `Ok(Some((payload_start, frame_end)))` when a full frame is present.
pub fn split_slice(buffer: &[u8]) -> Result<Option<(usize, usize)>> {
    let mut len = 0usize;
    for i in 0..3 {
        let Some(&b) = buffer.get(i) else {
            return Ok(None);
        };
        len |= usize::from(b & 0x7F) << (7 * i);
        if b & 0x80 == 0 {
            if len == 0 {
                // Varint21FrameDecoder: a frame with no bytes is a
                // corrupted frame, not an empty packet.
                return Err(Error::new("Frame length cannot be zero"));
            }
            let start = i + 1;
            let end = start + len;
            if buffer.len() < end {
                return Ok(None);
            }
            return Ok(Some((start, end)));
        }
    }
    Err(Error::new("length wider than 21 bits"))
}

/// Split one complete frame off the front of `buffer`, if available.
/// Returns the frame contents (without the length prefix).
pub fn split(buffer: &mut Vec<u8>) -> Result<Option<Vec<u8>>> {
    let Some((start, end)) = split_slice(buffer)? else {
        return Ok(None);
    };
    let frame = buffer[start..end].to_vec();
    buffer.drain(..end);
    Ok(Some(frame))
}

/// Undo compression on a borrowed frame slice, returning a zero-copy borrow when
/// uncompressed or below threshold, or an owned decompressed buffer otherwise.
pub fn decompress_slice(
    frame: &[u8],
    threshold: Option<usize>,
) -> Result<std::borrow::Cow<'_, [u8]>> {
    // Voice chat messages never reach the game's decoder: they are queued for the client's tick
    // and an empty body (which the reader skips) goes on instead.
    if voicechat_payloads::intercept(frame, threshold) {
        return Ok(std::borrow::Cow::Borrowed(&[]));
    }
    let Some(threshold) = threshold else {
        return Ok(std::borrow::Cow::Borrowed(frame));
    };
    let mut r = Reader::new(frame);
    let size = r.varint()?;
    if size == 0 {
        return Ok(std::borrow::Cow::Borrowed(&frame[r.position()..]));
    }
    let size = usize::try_from(size).map_err(|_| Error::new("negative uncompressed length"))?;
    if size < threshold {
        return Err(Error::new(format!(
            "Badly compressed packet - size of {size} is below server threshold of {threshold}"
        )));
    }
    if size > MAX_UNCOMPRESSED {
        return Err(Error::new(format!(
            "Badly compressed packet - size of {size} is larger than protocol maximum"
        )));
    }
    let start = r.position();
    let mut out = Vec::with_capacity(size);
    ZlibDecoder::new(&frame[start..])
        .take(size as u64 + 1)
        .read_to_end(&mut out)?;
    if out.len() != size {
        return Err(Error::new(format!(
            "Badly compressed packet - actual length {} does not match declared size {size}",
            out.len()
        )));
    }
    Ok(std::borrow::Cow::Owned(out))
}

pub mod voicechat_payloads;

/// Undo compression on a frame, giving the packet body (id + payload).
pub fn decompress(frame: Vec<u8>, threshold: Option<usize>) -> Result<Vec<u8>> {
    if threshold.is_none() {
        return Ok(frame);
    }
    Ok(decompress_slice(&frame, threshold)?.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncompressed_frames_round_trip() {
        let body = vec![0x00, 1, 2, 3];
        let framed = encode(&body, None).unwrap();
        assert_eq!(framed, [4, 0, 1, 2, 3]);
        let mut buffer = framed.clone();
        buffer.extend_from_slice(&framed[..2]);
        assert_eq!(split(&mut buffer).unwrap(), Some(body));
        assert_eq!(split(&mut buffer).unwrap(), None);
        assert_eq!(buffer, [4, 0]);
    }

    #[test]
    fn compression_threshold_like_vanilla() {
        // Below the threshold: a zero data length, then the raw body.
        let small = vec![7u8; 10];
        let framed = encode(&small, Some(256)).unwrap();
        assert_eq!(&framed[..2], &[11, 0]);
        let mut buffer = framed;
        let frame = split(&mut buffer).unwrap().unwrap();
        assert_eq!(decompress(frame, Some(256)).unwrap(), small);
        // At or above: the uncompressed size and a zlib stream.
        let big: Vec<u8> = (0..5000u32).map(|i| (i % 7) as u8).collect();
        let framed = encode(&big, Some(256)).unwrap();
        assert!(framed.len() < big.len());
        let mut buffer = framed;
        let frame = split(&mut buffer).unwrap().unwrap();
        assert_eq!(Reader::new(&frame).varint().unwrap(), 5000);
        assert_eq!(decompress(frame, Some(256)).unwrap(), big);
    }

    #[test]
    fn rejects_bad_compressed_lengths() {
        // Declared size below the threshold is a protocol error.
        let mut frame = vec![10];
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&[1; 10]).unwrap();
        frame.extend(z.finish().unwrap());
        assert!(decompress(frame, Some(256)).is_err());
        // Declared size that does not match the stream.
        let mut frame = Vec::new();
        write_varint(&mut frame, 300);
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&[1; 299]).unwrap();
        frame.extend(z.finish().unwrap());
        assert!(decompress(frame, Some(256)).is_err());
    }

    #[test]
    fn a_noncanonical_length_prefix_still_reads() {
        // The data-length VarInt is read, not measured: zero as `0x80 0x00`.
        assert_eq!(
            decompress(vec![0x80, 0x00, 7, 1, 2], Some(256)).unwrap(),
            [7, 1, 2]
        );
        // And a compressed packet whose size was written wide: 300.
        let body = vec![9; 300];
        let mut frame = vec![0xAC, 0x82, 0x00];
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(&body).unwrap();
        frame.extend(z.finish().unwrap());
        assert_eq!(decompress(frame, Some(256)).unwrap(), body);
    }
}
