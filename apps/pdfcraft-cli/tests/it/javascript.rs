//! A document's own JavaScript does not run from the command line unless `--javascript` asks
//! for it: a server that converts or renders untrusted PDFs must not run their scripts.

use std::path::PathBuf;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_pdfcraft-cli");

/// A one-field form (`log`) whose open action writes "ran-on-open" into the field. The script
/// builds the words from pieces, so they appear in a saved file only when it ran.
fn form_with_open_script() -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /OpenAction 6 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>",
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (log) /V () /Rect [20 250 180 270] /P 3 0 R /F 4 >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        "<< /S /JavaScript /JS (getField\\('log'\\).value = 'ran' + '-on-' + 'open';) >>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn tmp(test: &str, name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pdfcraft-cli-js-{test}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

fn edited(test: &str, extra: &[&str]) -> String {
    let input = tmp(test, "in.pdf");
    std::fs::write(&input, form_with_open_script()).unwrap();
    let output = tmp(test, "out.pdf");
    let mut args = vec!["edit", input.to_str().unwrap(), "--out", output.to_str().unwrap(), "--title", "Checked"];
    args.extend_from_slice(extra);
    let out = Command::new(BIN).args(&args).output().unwrap();
    assert!(out.status.success(), "edit failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&std::fs::read(&output).unwrap()).into_owned()
}

#[test]
fn a_documents_open_script_does_not_run_by_default() {
    let saved = edited("off", &[]);
    assert!(!saved.contains("ran-on-open"), "the open action ran without --javascript");
}

#[test]
fn javascript_runs_only_when_asked_for() {
    let saved = edited("on", &["--javascript"]);
    assert!(saved.contains("ran-on-open"), "--javascript should let the open action run");
}
