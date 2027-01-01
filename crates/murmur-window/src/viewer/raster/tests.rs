use std::sync::Arc;

use eframe::egui::Rect;
use image::Rgba;

use super::{super::marks::COLOURS, *};

const RED: [u8; 4] = [0xe0, 0x32, 0x2f, 255];
const WHITE: [u8; 4] = [255; 4];

fn mark(tool: Tool, points: &[(f32, f32)]) -> Arc<Mark> {
    Arc::new(Mark {
        tool,
        colour: COLOURS[0].1,
        size: 4.0,
        points: points.iter().map(|(x, y)| pos2(*x, *y)).collect(),
        text: String::new(),
        turn: 0,
    })
}

fn made(value: &Value) -> RgbaImage {
    let base = RgbaImage::from_pixel(100, 60, Rgba(WHITE));
    let file = make(&base, value, &[], false).unwrap();
    image::load_from_memory(&file).unwrap().to_rgba8()
}

fn with(marks: Vec<Arc<Mark>>) -> Value {
    Value {
        marks,
        ..Value::default()
    }
}

#[test]
fn each_mark_covers_its_place_and_nothing_else() {
    let at = |picture: &RgbaImage, x, y| picture.get_pixel(x, y).0;
    let pen = made(&with(vec![mark(Tool::Pen, &[(10.0, 10.0), (50.0, 10.0)])]));
    assert_eq!((at(&pen, 30, 10), at(&pen, 30, 20)), (RED, WHITE));
    let frame = made(&with(vec![mark(Tool::Box, &[(80.0, 50.0), (20.0, 10.0)])]));
    assert_eq!((at(&frame, 20, 30), at(&frame, 50, 30)), (RED, WHITE));
    let arrow = made(&with(vec![mark(
        Tool::Arrow,
        &[(10.0, 30.0), (80.0, 30.0)],
    )]));
    assert_eq!((at(&arrow, 20, 30), at(&arrow, 64, 35)), (RED, RED));
    assert_eq!((at(&arrow, 20, 35), at(&arrow, 90, 30)), (WHITE, WHITE));
}

#[test]
fn a_mark_beyond_the_picture_does_no_harm() {
    for tool in [Tool::Pen, Tool::Box, Tool::Arrow] {
        let far = [(-500.0, -90.0), (900.0, 800.0)];
        assert_eq!(made(&with(vec![mark(tool, &far)])).dimensions(), (100, 60));
        let away = [(500.0, 500.0), (600.0, 600.0)];
        let same = made(&with(vec![mark(tool, &away)]));
        assert!(same.pixels().all(|pixel| pixel.0 == WHITE));
    }
}

#[test]
fn a_picture_is_cut_first_and_then_turned() {
    let value = Value {
        turn: 1,
        crop: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(40.0, 20.0))),
        marks: vec![mark(Tool::Pen, &[(1.0, 1.0), (1.0, 1.0)])],
    };
    let picture = made(&value);
    assert_eq!(picture.dimensions(), (20, 40));
    // What was at the left top is at the right top now.
    assert_eq!(picture.get_pixel(18, 1).0, RED);
    assert_eq!(picture.get_pixel(1, 1).0, WHITE);
}

#[test]
fn letters_have_a_light_line_around_them() {
    let mut text = Mark::clone(&mark(Tool::Text, &[(20.0, 30.0)]));
    let mut letters = GrayImage::new(10, 10);
    for x in 0..10 {
        letters.put_pixel(x, 5, Luma([255]));
    }
    let base = RgbaImage::from_pixel(100, 60, Rgba([0, 0, 0, 255]));
    let draw = |text: &Mark| {
        let value = with(vec![Arc::new(text.clone())]);
        let file = make(&base, &value, &[Letters(letters.clone())], false).unwrap();
        image::load_from_memory(&file).unwrap().to_rgba8()
    };
    let picture = draw(&text);
    assert_eq!(picture.get_pixel(25, 30).0, RED);
    assert_eq!(picture.get_pixel(25, 32).0, WHITE);
    assert_eq!(picture.get_pixel(25, 40).0, [0, 0, 0, 255]);
    // In a picture that was turned it goes up, and is upright for the Human.
    text.turn = 1;
    assert_eq!(draw(&text).get_pixel(20, 25).0, RED);
}

#[test]
fn a_jpeg_stays_one() {
    let base = RgbaImage::from_pixel(10, 10, Rgba(WHITE));
    let file = make(&base, &Value::default(), &[], true).unwrap();
    assert!(file.starts_with(b"\xff\xd8"));
}
