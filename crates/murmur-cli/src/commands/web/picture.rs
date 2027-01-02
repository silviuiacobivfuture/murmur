//! An address as a picture that a phone reads.

use qrcode::{Color, EcLevel, QrCode};

/// The standard asks for four empty modules around a code.
const MARGIN: usize = 4;

/// A QR code with two rows of modules per line, and its width in columns.
pub fn qr(url: &str, color: bool) -> Option<(String, usize)> {
    let code = QrCode::with_error_correction_level(url, EcLevel::L).ok()?;
    let size = code.width() + 2 * MARGIN;
    let dark = |x: usize, y: usize| {
        let inside = MARGIN..MARGIN + code.width();
        inside.contains(&x) && inside.contains(&y) && code[(x - MARGIN, y - MARGIN)] == Color::Dark
    };
    let mut text = String::new();
    for y in (0..size).step_by(2) {
        let row = (0..size).map(|x| match (dark(x, y), dark(x, y + 1)) {
            // Drawn in the light colour, as most terminals are dark.
            (false, false) => '█',
            (false, true) => '▀',
            (true, false) => '▄',
            (true, true) => ' ',
        });
        let row: String = row.collect();
        if color {
            // Fixed colours, so the code is dark on light under any theme.
            text += &format!("\x1b[97;40m{row}\x1b[0m\n");
        } else {
            text += &format!("{row}\n");
        }
    }
    Some((text, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_square_and_has_a_margin() {
        let (text, size) = qr("https://desk.example.ts.net:8443/", false).unwrap();
        let lines: Vec<Vec<char>> = text.lines().map(|line| line.chars().collect()).collect();
        assert!(lines.iter().all(|line| line.len() == size));
        assert_eq!(lines.len(), size.div_ceil(2));
        for line in &lines[..2] {
            assert!(line.iter().all(|c| *c == '█'));
        }
        assert!(lines.iter().all(|line| line[..4] == ['█'; 4]));
        // The top left finder pattern: seven dark modules, then a light one.
        let top: String = lines[2][4..12].iter().collect();
        assert_eq!(top, " ▄▄▄▄▄ █");
    }
}
