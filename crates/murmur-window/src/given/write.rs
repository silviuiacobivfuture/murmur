//! Turns what was pasted into a file.

use std::{
    fs::{self, OpenOptions},
    io::{BufWriter, Write as _},
    path::Path,
};

use image::{RgbaImage, codecs::png::PngEncoder};

use super::Pasted;

type Problem = Box<dyn std::error::Error + Send + Sync>;

/// Only for the Human to read, and complete or not there.
pub(super) fn write(path: &Path, pasted: &Pasted) -> Result<(), Problem> {
    let folder = path.parent().unwrap_or(path);
    fs::create_dir_all(folder)?;
    let part = path.with_extension("part");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        options.mode(0o600);
    }
    let mut file = BufWriter::new(options.open(&part)?);
    match pasted {
        Pasted::Text(text) => file.write_all(text.as_bytes())?,
        Pasted::Png(png) => file.write_all(png)?,
        Pasted::File(contents) => file.write_all(contents)?,
        Pasted::Picture(picture) => {
            let pixels = picture.pixels().iter();
            let bytes = pixels.flat_map(|pixel| pixel.to_srgba_unmultiplied());
            let [width, height] = picture.resolution().map(|side| side as u32);
            let picture = RgbaImage::from_raw(width, height, bytes.collect());
            let picture = picture.ok_or("a picture without all of its pixels")?;
            picture.write_with_encoder(PngEncoder::new(&mut file))?;
        }
    }
    file.flush()?;
    drop(file);
    fs::rename(&part, path)?;
    Ok(())
}
