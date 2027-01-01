//! Pages of a PDF as pictures.

use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    hayro_interpret::InterpreterSettings,
    hayro_syntax::{LoadPdfError, Pdf},
    render,
    vello_cpu::color::palette::css::WHITE,
};

use crate::{
    ViewError,
    limits::{MAX_PAGES, MAX_PIXELS, MAX_SIDE, MAX_WIDTH, MIN_WIDTH},
};

fn open(bytes: Vec<u8>) -> Result<Pdf, ViewError> {
    Pdf::new(bytes).map_err(|error| match error {
        LoadPdfError::Decryption(_) => ViewError::Protected,
        LoadPdfError::Invalid => ViewError::Unreadable,
    })
}

/// The size of each page in points, and whether there are more.
pub(crate) fn pages(bytes: Vec<u8>) -> Result<(Vec<[f32; 2]>, bool), ViewError> {
    let pdf = open(bytes)?;
    let pages = pdf.pages();
    if pages.is_empty() {
        return Err(ViewError::Unreadable);
    }
    let sizes = pages.iter().take(MAX_PAGES);
    let sizes = sizes.map(|page| page.render_dimensions().into()).collect();
    Ok((sizes, pages.len() > MAX_PAGES))
}

/// How much larger than its points a page is drawn, in each direction. A page that would
/// get too many pixels is drawn smaller, and a side is never less than one.
pub(crate) fn scale((width, height): (f32, f32), wanted: u32) -> Option<(f32, f32)> {
    let (width, height) = (f64::from(width), f64::from(height));
    let is_usable = |side: f64| side.is_finite() && side > 0.0;
    if !is_usable(width) || !is_usable(height) {
        return None;
    }
    // A little more, since the library cuts off what is behind the comma.
    let wanted = f64::from(wanted.clamp(MIN_WIDTH, MAX_WIDTH)) + 0.01;
    let scale = (wanted / width)
        .min((MAX_PIXELS / (width * height)).sqrt())
        .min(MAX_SIDE / height);
    let of = |side: f64| scale.max(1.01 / side) as f32;
    Some((of(width), of(height)))
}

/// A page, where the first is 1, as a PNG.
pub(crate) fn page(bytes: Vec<u8>, number: usize, width: u32) -> Result<Vec<u8>, ViewError> {
    let pdf = open(bytes)?;
    let page = number
        .checked_sub(1)
        .and_then(|index| pdf.pages().get(index));
    let page = page.ok_or(ViewError::NoPage)?;
    let (x_scale, y_scale) = scale(page.render_dimensions(), width).ok_or(ViewError::Unreadable)?;
    let picture = render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale,
            y_scale,
            bg_color: WHITE,
        },
    );
    let (width, height) = (picture.width(), picture.height());
    let (pixels, _) = picture.data_as_u8_slice().as_chunks::<4>();
    // Paper is white, so that nothing shines through.
    let colors: Vec<u8> = pixels
        .iter()
        .flat_map(|[r, g, b, _]| [*r, *g, *b])
        .collect();
    write(width.into(), height.into(), &colors).map_err(|_| ViewError::Unreadable)
}

fn write(width: u32, height: u32, colors: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut picture = Vec::new();
    let mut encoder = png::Encoder::new(&mut picture, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(colors)?;
    writer.finish()?;
    Ok(picture)
}
