use image::RgbaImage;

use super::*;

fn known(given: &Given, ctx: &egui::Context, path: &Path) -> Fact {
    for _ in 0..1000 {
        if let Some(fact) = given.fact(ctx, path) {
            return fact;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("nothing was found out about {path:?}");
}

fn given(folder: &Path) -> Given {
    Given::new(Some(&folder.join("window.json")))
}

#[test]
fn each_kind_of_file_is_described() {
    let folder = tempfile::tempdir().unwrap();
    let (given, ctx) = (given(folder.path()), egui::Context::default());
    let file = |name: &str, contents: &[u8]| {
        let path = folder.path().join(name);
        fs::write(&path, contents).unwrap();
        path
    };
    let about = |path: &Path| known(&given, &ctx, path).about();
    assert_eq!(
        about(&file("a.md", "one\ntwo ü\n".as_bytes())),
        "Text, 2 lines, 11 B"
    );
    assert_eq!(about(&file("a.bin", &[0, 1, 2])), "File, 3 B");
    assert_eq!(about(&file("broken.png", b"no picture")), "Picture, 10 B");
    assert_eq!(about(folder.path()), "Folder");
    let path = folder.path().join("a.png");
    RgbaImage::new(300, 200).save(&path).unwrap();
    assert!(about(&path).starts_with("Picture, 300 × 200, "));
}

#[test]
fn a_file_that_cannot_be_sent_stops_the_message() {
    let folder = tempfile::tempdir().unwrap();
    let (given, ctx) = (given(folder.path()), egui::Context::default());
    let [empty, gone] = ["empty.txt", "gone.txt"].map(|name| folder.path().join(name));
    fs::write(&empty, "").unwrap();
    assert_eq!(known(&given, &ctx, &empty).problem, Some(Problem::Empty));
    assert_eq!(given.blocked(std::slice::from_ref(&empty)), None);
    assert_eq!(known(&given, &ctx, &gone).problem, Some(Problem::Gone));
    assert!(given.blocked(&[empty, gone]).is_some());
}

#[test]
fn a_file_that_goes_away_is_noticed() {
    let folder = tempfile::tempdir().unwrap();
    let (given, ctx) = (given(folder.path()), egui::Context::default());
    let path = folder.path().join("a.txt");
    fs::write(&path, "x").unwrap();
    assert_eq!(known(&given, &ctx, &path).problem, None);
    fs::remove_file(&path).unwrap();
    std::thread::sleep(AGAIN);
    given.fact(&ctx, &path);
    for _ in 0..1000 {
        if given.blocked(std::slice::from_ref(&path)).is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("nobody noticed");
}

#[test]
fn what_is_pasted_becomes_a_file_and_goes_when_it_is_removed() {
    let folder = tempfile::tempdir().unwrap();
    let (given, ctx) = (given(folder.path()), egui::Context::default());
    let mut picture = ColorImage::filled([3, 2], egui::Color32::RED);
    picture.pixels_mut()[1] = egui::Color32::TRANSPARENT;
    let paste = || given.keep(&ctx, Pasted::Picture(Arc::new(picture.clone())));
    let (path, second) = (paste(), paste());
    assert_ne!(path, second, "two in the same second");
    let fact = known(&given, &ctx, &path);
    assert!(
        fact.about().starts_with("Picture, 3 × 2, "),
        "{}",
        fact.about()
    );
    let read = image::open(&path).unwrap().to_rgba8();
    assert_eq!(read.get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(read.get_pixel(1, 0).0[3], 0);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    given.drop_file(&path);
    assert!(!path.exists());

    let own = folder.path().join("mine.txt");
    fs::write(&own, "x").unwrap();
    given.drop_file(&own);
    assert!(own.exists(), "only what was pasted is murmur's own");
}

#[test]
fn a_picture_that_cannot_be_stored_says_so() {
    let folder = tempfile::tempdir().unwrap();
    // A file is where the folder would be.
    fs::write(folder.path().join("pasted"), "x").unwrap();
    let (given, ctx) = (given(folder.path()), egui::Context::default());
    let path = given.keep(&ctx, Pasted::Text("text".into()));
    assert_eq!(known(&given, &ctx, &path).problem, Some(Problem::NotKept));
}
