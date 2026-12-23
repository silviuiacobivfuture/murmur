//! The start of a connection.

use std::{io::Read, net::TcpStream};

use x11rb_protocol::{
    protocol::xproto::{
        BackingStore, Depth, EventMask, Format, ImageOrder, Screen, Setup, VisualClass, Visualtype,
    },
    x11_utils::Serialize,
};

use super::{ARGB, RGB, ROOT};

pub fn handshake(stream: &mut TcpStream) -> Option<()> {
    let mut head = [0; 12];
    stream.read_exact(&mut head).ok()?;
    let padded =
        |at: usize| usize::from(u16::from_ne_bytes([head[at], head[at + 1]])).next_multiple_of(4);
    let mut authorization = vec![0; padded(6) + padded(8)];
    stream.read_exact(&mut authorization).ok()
}

pub fn answer(client: u32) -> Vec<u8> {
    let visual = |id| Visualtype {
        visual_id: id,
        class: VisualClass::TRUE_COLOR,
        bits_per_rgb_value: 8,
        colormap_entries: 256,
        red_mask: 0xff_0000,
        green_mask: 0xff00,
        blue_mask: 0xff,
    };
    let depth = |depth, id| Depth {
        depth,
        visuals: vec![visual(id)],
    };
    let format = |depth, bits_per_pixel| Format {
        depth,
        bits_per_pixel,
        scanline_pad: 32,
    };
    let screen = Screen {
        root: ROOT,
        default_colormap: 5,
        white_pixel: 0xff_ffff,
        black_pixel: 0,
        current_input_masks: EventMask::NO_EVENT,
        width_in_pixels: 1920,
        height_in_pixels: 1080,
        width_in_millimeters: 500,
        height_in_millimeters: 280,
        min_installed_maps: 1,
        max_installed_maps: 1,
        root_visual: RGB,
        backing_stores: BackingStore::NOT_USEFUL,
        save_unders: false,
        root_depth: 24,
        allowed_depths: vec![depth(24, RGB), depth(32, ARGB)],
    };
    let setup = Setup {
        status: 1,
        protocol_major_version: 11,
        protocol_minor_version: 0,
        length: 0,
        release_number: 1,
        resource_id_base: client << 21,
        resource_id_mask: 0x1f_ffff,
        motion_buffer_size: 0,
        maximum_request_length: u16::MAX,
        image_byte_order: ImageOrder::LSB_FIRST,
        bitmap_format_bit_order: ImageOrder::LSB_FIRST,
        bitmap_format_scanline_unit: 32,
        bitmap_format_scanline_pad: 32,
        min_keycode: 8,
        max_keycode: 255,
        vendor: b"test".to_vec(),
        pixmap_formats: vec![format(1, 1), format(24, 32), format(32, 32)],
        roots: vec![screen],
    };
    let mut bytes = setup.serialize();
    let length = (bytes.len() as u16 - 8) / 4;
    bytes[6..8].copy_from_slice(&length.to_ne_bytes());
    bytes
}
