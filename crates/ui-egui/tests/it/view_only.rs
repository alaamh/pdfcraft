//! The view-only lock (`file.view_only`, `pdfcraft_engine::view_only`) in the real shell: the host
//! turns it on through the control channel as Ask AI's viewer does, after which no command, key,
//! form field, page drag, dropped file or save changes the document or its file, the menus and
//! tool bar stay with every change greyed, and reading, finding, zoom and the page box still work.

use std::sync::Arc;

use craft::host::{Picked, ScriptedFiles};
use egui::{Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfcraft_engine::Edit;
use pdfcraft_ui_egui::{PdfCraftApp, SaveTarget};
use serde_json::json;

use crate::control::{ControlClient, call};

/// An `n`-page document; page `i` shows "Page i+1".
fn fixture(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        let body = format!("BT /F1 24 Tf 20 150 Td (Page {}) Tj ET", i + 1);
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
    }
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

/// What the document would save now: unchanged while the lock holds.
fn saved(app: &PdfCraftApp) -> Arc<Vec<u8>> {
    app.session.save_bytes(app.views[0].id).unwrap()
}

fn rotations(app: &PdfCraftApp) -> Vec<u16> {
    app.session.get(app.views[0].id).unwrap().info.pages.iter().map(|p| p.rotation).collect()
}

/// Commands that change the document: each refused while the lock is on.
const CHANGES: &[&str] = &[
    "file.save",
    "file.revert",
    "edit.undo",
    "edit.redo",
    "edit.replace",
    "edit.text",
    "edit.edit_text",
    "edit.watermark",
    "page.rotate",
    "page.rotate_ccw",
    "page.delete",
    "page.insert_blank",
    "page.duplicate",
    "page.reverse",
    "page.crop",
    "page.paste",
    "page.cut",
    "page.number",
    "bookmark.add",
    "comment.note",
    "comment.highlight",
    "comment.stamp",
    "comment.paste",
    "redact.mark",
    "protect.password",
    "protect.unlock",
    "sign.digital",
    "sign.fill.text",
    "form.prepare",
    "ocr.recognize",
    "optimize.reduce",
    "standards.pdfa",
    "a11y.autotag",
    "tools.js_console",
];

/// Commands that read, move about or export: each still runs.
const READS: &[&str] = &[
    "view.read_mode",
    "view.fit_width_scrolling",
    "view.fit_one_page",
    "view.focus_page_input",
    "view.layout.two_up",
    "view.layout.single",
    "view.continuous",
    "edit.find",
    "file.properties",
    "protect.properties",
    "file.word_count",
    "comment.list",
    "sign.panel",
    // Twice: the toolbars hidden, then shown again.
    "view.toggle_interface",
    "view.toggle_interface",
];

/// The fixture with an edit to undo and one to redo, then locked as the host locks it.
fn locked_app(ctx: &egui::Context) -> PdfCraftApp {
    let mut app = crate::support::inline_app();
    app.set_option(ctx, "language", "en").unwrap();
    app.open_bytes(ctx, "doc.pdf", None, fixture(3)).unwrap();
    assert!(app.apply_edit(ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    assert!(app.apply_edit(ctx, Edit::RotatePages { pages: vec![1], degrees: 90 }));
    app.undo(ctx);
    assert!(app.execute(ctx, "file.view_only"), "the host's set-up runs file.view_only");
    app
}

#[test]
fn every_change_is_refused_and_reading_still_runs() {
    let ctx = egui::Context::default();
    let mut app = locked_app(&ctx);
    let before = saved(&app);
    assert_eq!(rotations(&app), [90, 0, 0]);
    for id in CHANGES {
        assert!(!app.execute(&ctx, id), "{id} must be refused while view only");
    }
    // Undo and Redo of the edits made before the lock, and edits applied directly.
    app.undo(&ctx);
    app.redo(&ctx);
    assert!(!app.apply_edit(&ctx, Edit::RotatePages { pages: vec![2], degrees: 90 }));
    assert!(!app.apply_edit(&ctx, Edit::DeletePages { pages: vec![2] }));
    assert_eq!(rotations(&app), [90, 0, 0], "the document changed");
    assert_eq!(saved(&app), before, "what Save would write changed");
    for id in READS {
        assert!(app.execute(&ctx, id), "{id} must still run");
    }
    assert_eq!(saved(&app), before);
    // Asked again (a second set-up), it still answers.
    assert!(app.execute(&ctx, "file.view_only"));
    // A document opened later in the session is locked too.
    app.open_bytes(&ctx, "other.pdf", None, fixture(2)).unwrap();
    assert!(!app.execute(&ctx, "page.rotate"), "a document opened after the lock is view only too");
}

fn control_harness() -> (Harness<'static, PdfCraftApp>, ControlClient) {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        craft::ui::runtime::windows::WindowHost::of(&cc.egui_ctx).keep_access_tree();
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.attach_control(craft::automation::ControlChannel::new(rx), None);
        app.open_bytes(&egui::Context::default(), "doc.pdf", None, fixture(3)).unwrap();
        app
    });
    h.run_steps(4);
    (h, tx)
}

/// `id` run as a command, as a menu row or a key runs it.
fn run(h: &mut Harness<'static, PdfCraftApp>, id: &str) -> bool {
    let ctx = h.ctx.clone();
    h.state_mut().execute(&ctx, id)
}

/// Ask AI's viewer (`services/doc-tools/web/protocol.js`, `readOnlyCommands`) runs Read mode,
/// then `file.view_only`, then page width, through `window.pdfcraft.execute`, which is
/// `ui.command`. The lock answers; a change after it is refused; the menus and tool bar stay.
#[test]
fn the_host_set_up_locks_it_through_the_control_channel_and_the_menus_stay() {
    let (mut h, c) = control_harness();
    let before = saved(h.state());
    for id in ["view.read_mode", "file.view_only", "view.fit_width_scrolling"] {
        let answer = call(&mut h, &c, "ui.command", json!({"id": id})).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(answer, json!({"ran": id}));
    }
    h.run_steps(3);
    for id in ["page.rotate", "edit.undo", "file.save", "comment.highlight"] {
        let refused = call(&mut h, &c, "ui.command", json!({"id": id})).expect_err(id);
        assert!(refused.contains("disabled"), "{id}: {refused}");
    }
    assert_eq!(saved(h.state()), before);
    // The mode bar and its document buttons are there, not hidden as the F8 toggle would hide them.
    for bar in ["Modes", "Document properties…", "Print…"] {
        assert!(h.query_all_by_label(bar).next().is_some(), "{bar} stays");
    }
}

fn organize() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::control::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "pages.pdf", None, fixture(4)).unwrap();
        assert!(app.execute(&ctx, "file.view_only"));
        app.set_option(&ctx, "organize", "on").unwrap();
        app
    });
    h.run_steps(4);
    h
}

#[derive(Debug)]
struct Dropped(&'static str, Vec<u8>);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        std::path::Path::new(self.0)
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Ok(self.1.clone())
    }
}

/// Organize pages: the page buttons are greyed, and a drag that would reorder pages, a file
/// dropped between pages, Delete and the undo keys change nothing.
#[test]
fn page_reorder_a_dropped_file_and_the_keys_change_nothing() {
    let mut h = organize();
    let before = saved(h.state());
    h.get_by_label("Page 2").hover();
    h.run_steps(2);
    assert!(h.get_by_label("Delete page 2").accesskit_node().is_disabled());
    assert!(h.get_by_label("Rotate page 2 clockwise").accesskit_node().is_disabled());
    // Drag page 1 after page 3.
    let from = h.get_by_label("Page 1").rect().center();
    let to = h.get_by_label("Page 3").rect().right_center() - egui::vec2(10.0, 0.0);
    h.hover_at(from);
    h.run_steps(1);
    h.event(egui::Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    for step in 1..=5 {
        h.hover_at(from + (to - from) * (step as f32 / 5.0));
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(4);
    // Delete, undo, redo, paste.
    h.get_by_label("Page 2").click();
    h.run_steps(2);
    h.key_press(Key::Delete);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.key_press_modifiers(Modifiers::COMMAND, Key::V);
    h.event(egui::Event::Paste("pasted".into()));
    h.run_steps(4);
    // A file dropped between pages 1 and 2 is not inserted: it opens on its own, view only too.
    let gap = h.query_all_by_label("Insert a file before page 2").next().map(|n| n.rect().center());
    if let Some(gap) = gap {
        h.hover_at(gap + egui::vec2(0.0, 40.0));
        h.run_steps(2);
    }
    h.input_mut().dropped_files.push(Arc::new(Dropped("extra.pdf", fixture(2))));
    h.run_steps(4);
    let app = h.state();
    let id = app.views.iter().find(|v| app.session.get(v.id).is_some_and(|d| d.name == "pages.pdf")).unwrap().id;
    assert_eq!(app.session.save_bytes(id).unwrap(), before, "the locked document changed");
    assert!(!app.session.get(id).unwrap().dirty);
    assert!(app.views.iter().all(|v| app.session.get(v.id).is_some_and(pdfcraft_engine::Document::view_only)));
}

fn form_harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::control::new_app();
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&ctx, "left", "closed").unwrap();
        app.set_option(&ctx, "zoom", "150").unwrap();
        assert!(app.execute(&ctx, "file.view_only"));
        app
    });
    crate::support::settle(&mut h);
    h
}

fn value(h: &Harness<'static, PdfCraftApp>, name: &str) -> Vec<String> {
    let s = h.state();
    s.session.get(s.views[0].id).unwrap().form.iter().find(|f| f.name == name).unwrap().value.clone()
}

fn click_field(h: &mut Harness<'static, PdfCraftApp>, name: &str, widget: usize) {
    let p = {
        let s = h.state();
        let doc = s.session.get(s.views[0].id).unwrap();
        let f = doc.form.iter().find(|f| f.name == name).unwrap();
        pdfcraft_ui_egui::forms_ui::field_screen_rect(&s.views[0], &doc.info, f, widget).expect("on screen").center()
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(3);
}

/// Form filling: typing into a text field, a check box, a radio button and Clear form change
/// nothing; the tool bar's editing buttons are greyed.
#[test]
fn typing_into_a_form_and_ticking_its_boxes_change_nothing() {
    let mut h = form_harness();
    let before = saved(h.state());
    click_field(&mut h, "name", 0);
    h.event(egui::Event::Text("Ada Lovelace".into()));
    h.run_steps(2);
    h.key_press(Key::Tab);
    h.run_steps(3);
    click_field(&mut h, "agree", 0);
    click_field(&mut h, "size", 1);
    assert!(!run(&mut h, "form.clear"));
    h.run_steps(2);
    assert!(value(&h, "name").is_empty(), "the field took typing");
    assert!(value(&h, "agree").is_empty() && value(&h, "size").is_empty(), "a box was ticked");
    assert_eq!(saved(h.state()), before);
    assert!(h.get_by_label("Crop pages").accesskit_node().is_disabled(), "the tool bar greys its editing buttons");
}

/// Save is refused; Save As may not write over the document's own file, and writes a copy
/// anywhere else (as an export does), after which the copy is still view only.
#[test]
fn save_and_a_save_as_over_its_own_file_are_refused() {
    let dir = std::env::temp_dir().join(format!("pdfcraft-view-only-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let own = dir.join("doc.pdf");
    std::fs::write(&own, fixture(3)).unwrap();
    let on_disk = std::fs::read(&own).unwrap();
    let files = Arc::new(ScriptedFiles::held());
    let app_files = files.clone();
    let path = own.to_string_lossy().into_owned();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let ctx = egui::Context::default();
        let mut app = crate::control::app_with_files(app_files);
        app.set_option(&ctx, "language", "en").unwrap();
        app.open_bytes(&ctx, "doc.pdf", Some(path), on_disk).unwrap();
        assert!(app.execute(&ctx, "file.view_only"));
        app
    });
    h.run_steps(4);
    let ctx = h.ctx.clone();
    assert!(!h.state_mut().save_active(&ctx, SaveTarget::InPlace));
    assert!(!run(&mut h, "file.save"));
    h.run_steps(2);
    assert_eq!(files.open(), 0, "Save asked where to save");
    // Save As over the document's own file, then the same file under another spelling.
    for over in [own.clone(), dir.join(".").join("doc.pdf")] {
        assert!(!h.state_mut().save_active(&ctx, SaveTarget::As), "Save As awaits the picker");
        h.run_steps(2);
        assert!(files.answer(Picked::Paths(vec![over.clone()])).is_some(), "Save As asked where");
        h.run_steps(4);
        assert!(files.file(&over).is_none(), "Save As wrote over the document's own file ({})", over.display());
    }
    assert!(files.written().is_empty(), "the document's file was written: {:?}", files.written());
    let copy = dir.join("copy.pdf");
    assert!(!h.state_mut().save_active(&ctx, SaveTarget::As));
    h.run_steps(2);
    assert!(files.answer(Picked::Paths(vec![copy.clone()])).is_some());
    h.run_steps(4);
    assert!(files.file(&copy).is_some(), "a copy under a new name");
    assert!(!run(&mut h, "page.rotate"), "still view only after the copy");
    let _ = std::fs::remove_dir_all(&dir);
}

/// UPS-12 (Ask AI): a view-only viewer has no command search, no Open, Home or Close, and no
/// link out to the makers' Discord, and nothing brings them back: not the palette's command or
/// a host asking for it, not Escape, not a tab's close.
#[test]
fn the_command_search_open_home_and_discord_are_not_there_and_nothing_brings_them_back() {
    let (mut h, c) = control_harness();
    for label in ["Find tools and commands", "Discord", "Open…", "Home", "Close doc.pdf"] {
        assert!(h.query_all_by_label(label).next().is_some(), "unlocked, {label} is there");
    }
    call(&mut h, &c, "ui.command", json!({"id": "file.view_only"})).unwrap();
    h.run_steps(3);
    let gone = |h: &Harness<'static, PdfCraftApp>| {
        for label in ["Find tools and commands", "Discord", "Open…", "Home", "Close doc.pdf"] {
            assert!(h.query_all_by_label(label).next().is_none(), "{label} is drawn while view only");
        }
        assert!(!h.state().palette_open, "the command search is open");
        assert_eq!(h.state().views.len(), 1, "the document was closed");
        assert!(h.state().active.is_some(), "the document is not shown");
    };
    gone(&h);
    for id in pdfcraft_ui_egui::VIEW_ONLY_HIDES {
        assert!(!run(&mut h, id), "{id} ran while view only");
        h.run_steps(2);
        gone(&h);
    }
    // Opened from inside anyway (the control channel's `palette` view state), then Escape.
    h.state_mut().palette_open = true;
    h.run_steps(2);
    gone(&h);
    h.key_press(Key::Escape);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.key_press_modifiers(Modifiers::COMMAND, Key::W);
    h.run_steps(3);
    gone(&h);
    let ctx = h.ctx.clone();
    h.state_mut().request_close_tab(&ctx, 0);
    h.state_mut().close_all(&ctx);
    h.run_steps(2);
    gone(&h);
}
