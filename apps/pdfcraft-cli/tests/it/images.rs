//! `images`: one PDF from an ordered list of pictures, one page per picture, each page the size
//! of its picture or the picture fitted to A4. Until this command the only way in from the
//! command line was the automation table (`run doc_create from=images` and a save after it).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_pdfcraft-cli");

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().unwrap()
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdfcraft-cli-images-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 4 x 2 PNG at 144 dpi: a landscape picture of 2 x 1 points.
fn png() -> Vec<u8> {
    let img = craft_image_codecs::Image::from_u8(4, 2, craft_image_codecs::ChannelLayout::Rgb, vec![200u8; 24]).unwrap();
    let mut img = img;
    img.meta.dpi = Some((144.0, 144.0));
    craft_image_codecs::encode(&img, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default()).unwrap()
}

/// A baseline JPEG header (JFIF at 300 dpi, 3 x 2 pixels): the data is embedded as it is, so
/// only the headers matter. A landscape picture of 0.72 x 0.48 points.
fn jpeg() -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8];
    v.extend_from_slice(&[0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0x01, 0x2C, 0x01, 0x2C, 0, 0]);
    v.extend_from_slice(&[0xFF, 0xC0, 0, 17, 8, 0, 2, 0, 3, 3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
    v.extend_from_slice(&[0xFF, 0xD9]);
    v
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `info` of a made PDF: its page count and its first page's size.
fn made(pdf: &Path) -> (u64, [f64; 2]) {
    let out = run(&["info", s(pdf)]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let first = &json["first_page_pt"];
    (json["pages"].as_u64().unwrap(), [first[0].as_f64().unwrap(), first[1].as_f64().unwrap()])
}

#[test]
fn every_picture_is_a_page_in_the_order_given() {
    let d = dir("order");
    let (a, b) = (d.join("a.png"), d.join("b.jpg"));
    std::fs::write(&a, png()).unwrap();
    std::fs::write(&b, jpeg()).unwrap();
    let (ab, ba) = (d.join("ab.pdf"), d.join("ba.pdf"));
    for (out, first, second) in [(&ab, &a, &b), (&ba, &b, &a)] {
        let r = run(&["images", s(first), s(second), "--out", s(out)]);
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    }
    let ((n_ab, first_ab), (n_ba, first_ba)) = (made(&ab), made(&ba));
    assert_eq!((n_ab, n_ba), (2, 2), "one page per picture");
    // Each page is its own picture's size, so the first page follows the first picture: the
    // PNG's page is the wider one (`info` rounds the sides to whole points).
    assert!(first_ab[0] > first_ba[0], "{first_ab:?} {first_ba:?}");
    assert!(first_ab[0] > first_ab[1], "a landscape picture gives a landscape page: {first_ab:?}");
}

#[test]
fn a4_fits_every_picture_on_an_a4_sheet() {
    let d = dir("a4");
    let (a, b) = (d.join("a.png"), d.join("b.jpg"));
    std::fs::write(&a, png()).unwrap();
    std::fs::write(&b, jpeg()).unwrap();
    let pdf = d.join("a4.pdf");
    let r = run(&["images", s(&a), s(&b), "--page", "a4", "--out", s(&pdf)]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let (pages, [w, h]) = made(&pdf);
    assert_eq!(pages, 2);
    // A4 is 595 x 842 points; the sheet turns to match a landscape picture.
    let (short, long) = (w.min(h), w.max(h));
    assert!((short - 595.28).abs() < 1.0 && (long - 841.89).abs() < 1.0, "{w} x {h}");
    assert!(w > h, "a landscape picture gets a landscape sheet: {w} x {h}");
    // `--page image` is the default made explicit.
    let own = d.join("own.pdf");
    assert!(run(&["images", s(&a), "--page", "image", "--out", s(&own)]).status.success());
    assert!(made(&own).1[0] < 10.0, "a 2 x 1 point picture stays that small");
}

#[test]
fn refusals_write_nothing() {
    let d = dir("refusals");
    let a = d.join("a.png");
    std::fs::write(&a, png()).unwrap();
    let not_a_picture = d.join("notes.txt");
    std::fs::write(&not_a_picture, b"not a picture").unwrap();
    let out = d.join("out.pdf");
    for (args, says) in [
        (vec!["images", "--out", s(&out)], "at least one picture"),
        (vec!["images", s(&a)], "missing --out"),
        (vec!["images", s(&a), "--page", "letterhead", "--out", s(&out)], "--page"),
        (vec!["images", s(&a), s(&not_a_picture), "--out", s(&out)], "notes.txt"),
        (vec!["images", s(&a), "--size", "a4", "--out", s(&out)], "unknown option"),
    ] {
        let r = run(&args);
        assert!(!r.status.success(), "{args:?} succeeded");
        let stderr = String::from_utf8_lossy(&r.stderr);
        assert!(stderr.contains(says), "{args:?}: {stderr}");
        assert!(!out.exists(), "{args:?} wrote {}", out.display());
    }
}

#[test]
fn usage_names_the_command() {
    let out = run(&["--help"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("pdfcraft-cli images <a.jpg> <b.png>"));
}
