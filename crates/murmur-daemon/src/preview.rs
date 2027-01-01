//! Makes small copies of pictures. Another machine chose the contents, so only
//! this module opens them, with strict limits and decoders in safe Rust.

use std::{io::Cursor, sync::Arc};

use base64::{Engine as _, prelude::BASE64_STANDARD};
use image::{
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, codecs::jpeg::JpegEncoder,
};
use murmur_proto::Picture;
use murmur_store::{Blobs, Hash};
use tokio::{
    sync::{Mutex, MutexGuard},
    task::spawn_blocking,
};

use crate::{DaemonError, files, hub::Hub, upkeep};

/// The longer side of the copy, in pixels. The viewer shows it large, and even the worst
/// picture of this size is far below the longest answer on the socket.
const MAX_COPY: u16 = 2048;
const QUALITY: u8 = 82;
/// Bytes of a file that is opened.
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// A picture of a few bytes can claim to be enormous.
const MAX_SIDE: u32 = 20_000;
const MAX_MEMORY: u64 = 256 * 1024 * 1024;

/// One at a time, so that the memory of many large pictures never adds up.
static TURN: Mutex<()> = Mutex::const_new(());

/// `None` if the file is too large or is not a picture that can be shown.
pub(crate) async fn make(
    hub: &Arc<Hub>,
    hash: &Hash,
    side: u16,
) -> Result<Option<Picture>, DaemonError> {
    let file = files::find(hub, hash)?.ok_or(DaemonError::FileUnavailable)?;
    if file.size > MAX_FILE || !file.media_type.starts_with("image/") {
        return Ok(None);
    }
    let blobs = hub.blobs()?;
    if !blobs.contains(hash) {
        // Whoever wants few files to come by themselves gets no surprise here.
        if file.size > upkeep::file_limits(hub)?.automatic {
            return Err(DaemonError::FileUnavailable);
        }
        files::fetch(hub, &file).await?;
    }
    let turn = TURN.lock().await;
    let hash = *hash;
    let made = spawn_blocking(move || {
        // Kept until the end, even if nobody waits for the answer any more.
        let _turn: MutexGuard<'static, ()> = turn;
        Ok(shrink(&read(&blobs, &hash)?, side))
    });
    // A decoder that panics has only found one more kind of broken picture.
    made.await.unwrap_or(Ok(None))
}

fn read(blobs: &Blobs, hash: &Hash) -> Result<Vec<u8>, DaemonError> {
    let mut reader = blobs.read(hash)?;
    let mut contents = Vec::new();
    // The size came from another machine too.
    while contents.len() as u64 <= MAX_FILE
        && let Some(chunk) = reader.next_chunk()?
    {
        contents.extend(chunk);
    }
    Ok(contents)
}

fn shrink(contents: &[u8], side: u16) -> Option<Picture> {
    let side = u32::from(side.clamp(1, MAX_COPY));
    let mut reader = ImageReader::new(Cursor::new(contents))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    if width.max(height) > MAX_SIDE || decoder.total_bytes() > MAX_MEMORY {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if picture.width().max(picture.height()) > side {
        picture = picture.thumbnail(side, side);
    }
    // Phones store photos as the sensor saw them.
    if let Some(orientation) = orientation {
        picture.apply_orientation(orientation);
    }
    let mut small = Cursor::new(Vec::new());
    if picture.color().has_alpha() {
        let picture = picture.to_rgba8();
        picture.write_to(&mut small, ImageFormat::Png).ok()?;
    } else {
        let encoder = JpegEncoder::new_with_quality(&mut small, QUALITY);
        picture.to_rgb8().write_with_encoder(encoder).ok()?;
    }
    Some(Picture {
        width: picture.width(),
        height: picture.height(),
        data: BASE64_STANDARD.encode(small.into_inner()),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    use super::*;

    fn stored(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        picture.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn opened(picture: &Picture) -> DynamicImage {
        image::load_from_memory(&BASE64_STANDARD.decode(&picture.data).unwrap()).unwrap()
    }

    #[test]
    fn a_large_picture_becomes_small_and_keeps_its_shape() {
        let photo = RgbImage::from_pixel(3000, 1500, Rgb([200, 30, 30]));
        for format in [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::WebP] {
            let small = shrink(&stored(&photo.clone().into(), format), 5000).unwrap();
            assert_eq!((small.width, small.height), (2048, 1024));
            let seen = opened(&small).to_rgb8();
            assert_eq!(seen.dimensions(), (2048, 1024));
            assert!(seen.get_pixel(1024, 512).0[0] > 180);
            let tiny = shrink(&stored(&photo.clone().into(), format), 144).unwrap();
            assert_eq!((tiny.width, tiny.height), (144, 72));
        }
    }

    #[test]
    fn a_small_picture_keeps_its_size_and_what_is_transparent() {
        let icon = RgbaImage::from_pixel(16, 8, Rgba([0, 0, 255, 0]));
        for format in [ImageFormat::Png, ImageFormat::Gif] {
            let small = shrink(&stored(&icon.clone().into(), format), 960).unwrap();
            assert_eq!((small.width, small.height), (16, 8));
            assert_eq!(opened(&small).to_rgba8().get_pixel(3, 3).0[3], 0);
        }
    }

    #[test]
    fn other_contents_and_enormous_pictures_are_refused() {
        let svg: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
        for bad in [&b""[..], b"hello", svg, b"\x89PNG\r\n\x1a\n", b"GIF89a"] {
            assert_eq!(shrink(bad, 960), None);
        }
        let mut cut = stored(&RgbImage::new(500, 500).into(), ImageFormat::Png);
        cut.truncate(60);
        assert_eq!(shrink(&cut, 960), None);
        // Says that it is 60,000 pixels wide and high, in a few bytes.
        let mut bomb = b"GIF89a".to_vec();
        bomb.extend([0x60, 0xea, 0x60, 0xea, 0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
        bomb.extend([
            0x2c, 0, 0, 0, 0, 0x60, 0xea, 0x60, 0xea, 0, 2, 2, 0x4c, 1, 0, 0x3b,
        ]);
        assert_eq!(shrink(&bomb, 960), None);
    }
}
