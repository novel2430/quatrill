//! Shared bounded RGBA PAM frame format for artwork and video.
use std::io::{BufRead, Cursor, Read};

pub const HEADER_LIMIT: usize = 512;

#[derive(Debug)]
pub struct RgbaFrame {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
pub struct Limits {
    width: usize,
    height: usize,
}
impl Limits {
    pub const ARTWORK: Self = Self {
        width: 1024,
        height: 1024,
    };
    pub const VIDEO: Self = Self {
        width: 960,
        height: 540,
    };
    pub const fn max_bytes(self) -> usize {
        self.width * self.height * 4 + HEADER_LIMIT
    }
}

// Both consumers use the same parser and header boundary. EOF before a
// frame is normal for a stream; EOF inside a header or payload is an error.
fn header(input: &mut impl BufRead, limits: Limits) -> Result<Option<([usize; 2], usize)>, String> {
    let mut bytes = Vec::with_capacity(128);
    loop {
        let start = bytes.len();
        let n = (&mut *input)
            .take((HEADER_LIMIT - start) as u64)
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return if start == 0 {
                Ok(None)
            } else {
                Err("incomplete PAM header".into())
            };
        }
        if &bytes[start..] == b"ENDHDR\n" || &bytes[start..] == b"ENDHDR\r\n" {
            break;
        }
        if bytes.len() >= HEADER_LIMIT {
            return Err("oversized PAM header".into());
        }
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let mut lines = text.lines();
    if lines.next() != Some("P7") {
        return Err("invalid PAM magic".into());
    }
    let (mut w, mut h, mut depth, mut max) = (0usize, 0usize, 0usize, 0usize);
    for line in lines {
        let mut fields = line.split_whitespace();
        let target = match fields.next() {
            Some("WIDTH") => &mut w,
            Some("HEIGHT") => &mut h,
            Some("DEPTH") => &mut depth,
            Some("MAXVAL") => &mut max,
            _ => continue,
        };
        *target = fields
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("invalid PAM field")?;
    }
    if w == 0 || h == 0 || w > limits.width || h > limits.height || depth != 4 || max != 255 {
        return Err("invalid PAM dimensions or RGBA format".into());
    }
    let len = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(4))
        .ok_or("PAM payload overflow")?;
    Ok(Some(([w, h], len)))
}

/// Read exactly one frame, leaving the next frame unread.
pub fn read(input: &mut impl BufRead, limits: Limits) -> Result<Option<RgbaFrame>, String> {
    let Some((size, len)) = header(input, limits)? else {
        return Ok(None);
    };
    let mut rgba = vec![0; len];
    input.read_exact(&mut rgba).map_err(|e| e.to_string())?;
    Ok(Some(RgbaFrame { size, rgba }))
}

/// Decode a single image in-place: reject trailing bytes and reuse the
/// existing bounded output buffer rather than allocating a second payload.
pub fn decode(mut bytes: Vec<u8>, limits: Limits) -> Result<RgbaFrame, String> {
    let mut input = Cursor::new(bytes.as_slice());
    let (size, len) = header(&mut input, limits)?.ok_or("empty PAM image")?;
    let end = input.position() as usize;
    if bytes.len() - end != len {
        return Err("invalid PAM payload length".into());
    }
    bytes.drain(..end);
    Ok(RgbaFrame { size, rgba: bytes })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pam(w: usize, h: usize) -> Vec<u8> {
        let mut bytes =
            format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n")
                .into_bytes();
        bytes.extend(std::iter::repeat_n(127, w * h * 4));
        bytes
    }
    #[test]
    fn owned_and_streaming_frames_are_equivalent() {
        let bytes = pam(3, 2);
        let a = decode(bytes.clone(), Limits::ARTWORK).unwrap();
        let mut stream = Cursor::new([bytes.clone(), bytes].concat());
        for _ in 0..2 {
            let b = read(&mut stream, Limits::VIDEO).unwrap().unwrap();
            assert_eq!(a.size, b.size);
            assert_eq!(a.rgba, b.rgba);
        }
        assert!(read(&mut stream, Limits::VIDEO).unwrap().is_none());
    }
    #[test]
    fn limits_are_per_consumer_and_payload_is_exact() {
        let bytes = pam(961, 1);
        assert!(decode(bytes.clone(), Limits::ARTWORK).is_ok());
        assert!(read(&mut Cursor::new(bytes), Limits::VIDEO).is_err());
        let mut extra = pam(1, 1);
        extra.push(0);
        assert!(decode(extra, Limits::ARTWORK).is_err());
        let mut truncated = pam(2, 1);
        truncated.pop();
        assert!(decode(truncated.clone(), Limits::ARTWORK).is_err());
        assert!(read(&mut Cursor::new(truncated), Limits::VIDEO).is_err());
    }
    #[test]
    #[ignore = "requires installed FFmpeg"]
    fn ffmpeg_fixture_rgba() {
        use std::{sync::atomic::AtomicBool, time::Duration};
        let bytes = crate::process::read_bounded(
            crate::ffmpeg::command().unwrap().args([
                "-nostdin",
                "-hide_banner",
                "-v",
                "error",
                "-i",
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../tests/fixtures/media/video.mp4"
                ),
                "-frames:v",
                "2",
                "-pix_fmt",
                "rgba",
                "-c:v",
                "pam",
                "-threads",
                "1",
                "-f",
                "image2pipe",
                "pipe:1",
            ]),
            &AtomicBool::new(false),
            Duration::from_secs(10),
            2 * (64 * 64 * 4 + HEADER_LIMIT),
        )
        .unwrap();
        let mut stream = Cursor::new(bytes.as_slice());
        let first = read(&mut stream, Limits::VIDEO).unwrap().unwrap();
        let end = stream.position() as usize;
        let still = decode(bytes[..end].to_vec(), Limits::ARTWORK).unwrap();
        assert_eq!(first.size, [64, 64]);
        assert_eq!(still.size, first.size);
        assert_eq!(still.rgba, first.rgba);
        assert!(
            first
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        let second = read(&mut stream, Limits::VIDEO).unwrap().unwrap();
        assert_eq!(second.size, first.size);
        assert_ne!(second.rgba, first.rgba);
        assert!(read(&mut stream, Limits::VIDEO).unwrap().is_none());
    }
    #[test]
    fn malformed_header_is_bounded_and_end_marker_is_a_line() {
        for bytes in [
            vec![b'x'; HEADER_LIMIT + 1],
            b"P7\nWIDTH 2\n".to_vec(),
            b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nNOTENDHDR\n".to_vec(),
            b"P6\nENDHDR\n".to_vec(),
        ] {
            assert!(decode(bytes.clone(), Limits::ARTWORK).is_err());
            assert!(read(&mut Cursor::new(bytes), Limits::VIDEO).is_err());
        }
    }
}
