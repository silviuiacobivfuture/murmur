//! PDF files to try the viewer with. They are made here, and nobody's. Tests of other
//! crates use this file too.
#![allow(dead_code)]

/// A PDF with these objects, the first of which is its catalogue.
pub fn objects(objects: &[String]) -> Vec<u8> {
    let mut file = b"%PDF-1.7\n".to_vec();
    let mut places = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        places.push(file.len());
        let object = format!("{} 0 obj\n{object}\nendobj\n", index + 1);
        file.extend(object.bytes());
    }
    let table = file.len();
    let count = objects.len() + 1;
    file.extend(format!("xref\n0 {count}\n0000000000 65535 f \n").bytes());
    for place in places {
        file.extend(format!("{place:010} 00000 n \n").bytes());
    }
    let end = format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    file.extend(end.bytes());
    file
}

/// Pages of this size, each with a red square at its top left and some words.
pub fn pdf(pages: usize, width: f32, height: f32) -> Vec<u8> {
    let kids: String = (0..pages)
        .map(|page| format!("{} 0 R ", page + 5))
        .collect();
    let top = height - 50.0;
    let drawn = format!("1 0 0 rg 0 {top} 50 50 re f 0 g BT /F 12 Tf 60 {top} Td (Hello) Tj ET");
    let mut all = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Count {pages} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        format!("<< /Length {} >>\nstream\n{drawn}\nendstream", drawn.len()),
    ];
    all.extend((0..pages).map(|_| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R \
             /Resources << /Font << /F 3 0 R >> >> >>"
        )
    }));
    objects(&all)
}

/// A page that draws itself, and a list of pages that is in itself.
pub fn loops() -> [Vec<u8>; 2] {
    let form = "<< /Type /XObject /Subtype /Form /BBox [0 0 99 99] /Length 5 \
                /Resources << /XObject << /X 4 0 R >> >> >>\nstream\n/X Do\nendstream";
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 99 99] /Contents 4 0 R \
                /Resources << /XObject << /X 4 0 R >> >> >>";
    let pages = |kids: &str| format!("<< /Type /Pages /Count 1 /Kids [{kids}] >>");
    let catalogue = || "<< /Type /Catalog /Pages 2 0 R >>".to_owned();
    [
        objects(&[catalogue(), pages("3 0 R"), page.into(), form.into()]),
        objects(&[catalogue(), pages("2 0 R 2 0 R")]),
    ]
}

/// A page whose content needs far more work than anybody waits for.
pub fn slow() -> Vec<u8> {
    // Each of the forms draws the next one ten times.
    const DEEP: usize = 12;
    let draws = "/X Do ".repeat(10);
    let mut all = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 99 99] /Contents 4 0 R \
         /Resources << /XObject << /X 5 0 R >> >> >>"
            .into(),
        format!("<< /Length {} >>\nstream\n{draws}\nendstream", draws.len()),
    ];
    all.extend((0..DEEP).map(|index| {
        let next = index + 6;
        let (drawn, inside) = match index + 1 < DEEP {
            true => (draws.as_str(), format!("/XObject << /X {next} 0 R >>")),
            false => ("0 0 9 9 re f", String::new()),
        };
        format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 99 99] /Length {} \
             /Resources << {inside} >> >>\nstream\n{drawn}\nendstream",
            drawn.len()
        )
    }));
    objects(&all)
}
