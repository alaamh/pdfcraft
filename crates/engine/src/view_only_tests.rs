//! The view-only lock (`file.view_only`, `view_only.rs`) in the engine: every edit, Undo, Redo,
//! Revert, the permissions password and signing are refused and leave the document as it was;
//! the registry greys every change; copying and printing stay; nothing lifts it.

use std::sync::Arc;

use crate::commands::{COMMANDS, is_enabled};
use crate::view_only::{VIEW_ONLY, refuses};
use crate::{AddedText, DocId, Edit, EditError, FieldValue, NewAnnotation, Session, Shape, Style};

/// Every command the lock lets run: they read, move about, copy, print, export, open or close,
/// or change the app's own settings. Any other command is refused while the lock is on, so a
/// command added to the registry is either refused or added here on purpose.
const LET_THROUGH: &[&str] = &[
    // Tools that select or look.
    "view.select_tool",
    "view.hand_tool",
    "edit.find",
    "edit.advanced_search",
    "edit.copy",
    "comment.copy",
    "edit.column_select",
    "edit.snapshot",
    "page.copy",
    "measure.info",
    "measure.snap",
    "measure.export",
    // Files: open, create new ones, close, print, export, a copy under another name.
    "file.open",
    "file.open_recent",
    "file.clear_recent",
    "file.pin_folder",
    "file.close",
    "file.close_all",
    "file.save_as",
    "file.view_only",
    "create.blank",
    "create.file",
    "create.multiple",
    "create.multiple_separate",
    "create.images",
    "create.clipboard",
    "page.combine",
    "print.dialog",
    "export.image",
    "export.text",
    "export.docx",
    "export.pptx",
    "export.html",
    "export.rtf",
    "export.all_images",
    "form.merge_data",
    "doc.compare",
    // Reading the document's own information.
    "file.properties",
    "file.word_count",
    "optimize.audit",
    "protect.properties",
    "comment.list",
    "form.fields",
    "sign.validate",
    "sign.panel",
    "a11y.check",
    "a11y.find_untagged",
    "a11y.report",
    "a11y.tags",
    "page.organize",
    // The view.
    "view.palette",
    "view.layout.single",
    "view.layout.two_up",
    "view.continuous",
    "view.page_gaps",
    "view.layout.cover",
    "view.fit_width_scrolling",
    "view.fit_one_page",
    "view.fit_visible",
    "view.marquee_zoom",
    "view.full_screen",
    "view.full_screen_with_menu_bar",
    "view.rulers",
    "view.read_mode",
    "view.split",
    "view.toggle_interface",
    "view.next_tab",
    "view.previous_tab",
    "view.previous_view",
    "view.next_view",
    "view.focus_page_input",
    "view.first_page",
    "view.last_page",
    "view.next_page",
    "view.previous_page",
    "view.zoom.in",
    "view.zoom.out",
    "view.zoom.actual_size",
    "view.zoom.fit_width",
    "view.zoom.page_level",
    // The view's rotation, not the pages'.
    "view.rotate.cw",
    "view.rotate.ccw",
    "view.side_panel",
    "view.tools_pane",
    "ui.dock.reset",
    "view.theme",
    "view.theme.system",
    "view.theme.light",
    "view.theme.dark",
    "comment.hide_all",
    // The app's own settings and the person's saved signature, not the document.
    "app.preferences",
    "redact.properties",
    "sign.fill.signature.change",
    "sign.fill.signature.remove",
    "sign.fill.initials.change",
    "sign.fill.initials.remove",
    "help.shortcuts",
    "help.discord",
    "help.app_page",
    "help.github",
    "help.website",
    "help.check_updates",
    "help.about",
];

fn refused<T: std::fmt::Debug>(what: &str, r: Result<T, EditError>) {
    match r {
        Err(EditError::ReadOnly(why)) if why == VIEW_ONLY => {}
        other => panic!("{what} must be refused as view only, got {other:?}"),
    }
}

/// What the document is now: what Save would write, its undo and redo, and its dirty flag.
fn state(s: &Session, id: DocId) -> (Arc<Vec<u8>>, Option<String>, Option<String>, bool) {
    let d = s.get(id).unwrap();
    (s.save_bytes(id).unwrap(), d.can_undo().map(String::from), d.can_redo().map(String::from), d.dirty)
}

/// Three pages, an edit to undo and one to redo, locked as the host locks it after opening.
fn locked() -> (Session, DocId) {
    let mut s = Session::new().with_clock(|| 1_700_000_000);
    let id = s.open("doc.pdf", None, Arc::new(crate::tests::fixture(3)), None).unwrap();
    s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    s.apply(id, Edit::RotatePages { pages: vec![1], degrees: 90 }).unwrap();
    s.undo(id).unwrap();
    s.lock_view_only();
    (s, id)
}

#[test]
fn every_edit_undo_redo_revert_and_signing_is_refused() {
    let (mut s, id) = locked();
    let before = state(&s, id);
    assert!(before.1.is_some() && before.2.is_some(), "an edit to undo and one to redo");
    let shape = Shape::Rectangle { rect: [10.0, 10.0, 50.0, 50.0] };
    let edits = vec![
        Edit::RotatePages { pages: vec![2], degrees: 90 },
        Edit::DeletePages { pages: vec![2] },
        Edit::MovePages { pages: vec![0], to: 2 },
        Edit::AddText { page: 0, text: AddedText { text: "typed".into(), rect: [20.0, 120.0, 180.0, 150.0], ..Default::default() } },
        Edit::AddAnnotation(NewAnnotation { page: 0, style: Style::default_for(&shape), shape, contents: "a note".into(), author: String::new() }),
        Edit::ResetForm { names: None },
        Edit::BookmarksFromStructure,
        Edit::AutoTagText,
        Edit::ClearRedactions,
        Edit::Sanitize,
        Edit::FlattenFillSign,
        Edit::RemoveProtection,
        Edit::Protect(crate::Protection { permissions_password: Some("owner".into()), ..Default::default() }),
    ];
    for edit in edits {
        let label = format!("{edit:?}");
        refused(&label, s.apply(id, edit));
    }
    refused("undo", s.undo(id));
    refused("redo", s.redo(id));
    refused("revert", s.revert(id));
    refused("prepare text", s.prepare_text(id, 0));
    refused("unlock", s.unlock(id, "owner"));
    let bytes = s.save_bytes(id).unwrap();
    refused("mark signed", s.mark_signed(id, bytes, None));
    assert_eq!(state(&s, id), before, "a refused change left a trace");
}

#[test]
fn form_filling_is_refused() {
    let mut s = Session::new();
    let id = s.open("form.pdf", None, Arc::new(crate::tests::form_fixture()), None).unwrap();
    s.lock_view_only();
    let before = state(&s, id);
    refused("type", s.apply(id, Edit::SetFieldValue { name: "name".into(), value: FieldValue::Text("Ada".into()) }));
    refused("tick", s.apply(id, Edit::SetFieldValue { name: "ok".into(), value: FieldValue::Check(true) }));
    assert!(!s.get(id).unwrap().allows_form_filling());
    assert_eq!(state(&s, id), before);
}

#[test]
fn the_document_reads_as_one_that_cant_be_changed_and_still_copies_and_prints() {
    let (s, id) = locked();
    let d = s.get(id).unwrap();
    assert!(d.view_only() && !d.editable());
    assert!(!d.allows_assembly() && !d.allows_page_extraction() && !d.allows_modification());
    assert!(!d.allows_annotation() && !d.allows_form_filling() && !d.allows_security_change() && !d.can_unlock());
    assert!(d.allows_copying() && d.allows_printing(), "copying and printing stay");
}

#[test]
fn the_registry_is_classified_and_greys_every_change() {
    let (s, id) = locked();
    // The same document unlocked, for what each command allows without the lock.
    let mut open = Session::new().with_clock(|| 1_700_000_000);
    let other = open.open("doc.pdf", None, Arc::new(crate::tests::fixture(3)), None).unwrap();
    open.apply(other, Edit::RotatePages { pages: vec![0], degrees: 90 }).unwrap();
    open.apply(other, Edit::RotatePages { pages: vec![1], degrees: 90 }).unwrap();
    open.undo(other).unwrap();
    let mut unclassified = vec![];
    for spec in COMMANDS {
        let let_through = LET_THROUGH.contains(&spec.id);
        if let_through == refuses(spec) {
            unclassified.push(spec.id);
        }
        let locked_on = is_enabled(spec, &s, Some(id));
        if let_through {
            assert_eq!(locked_on, is_enabled(spec, &open, Some(other)), "{} changed under the lock", spec.id);
        } else {
            assert!(!locked_on, "{} must be greyed while view only", spec.id);
        }
    }
    assert!(unclassified.is_empty(), "neither refused nor let through on purpose: {unclassified:?}");
    for id in LET_THROUGH {
        assert!(crate::commands::command(id).is_some(), "{id} is not a command");
    }
    // Rotating is enabled without the lock, so the greying is the lock's.
    let rotate = crate::commands::command("page.rotate").unwrap();
    assert!(is_enabled(rotate, &open, Some(other)) && !is_enabled(rotate, &s, Some(id)));
}

#[test]
fn nothing_lifts_it_not_another_document_nor_a_permissions_password() {
    // A document restricted by a permissions password, opened after the lock.
    let mut maker = Session::new();
    let m = maker.open("doc.pdf", None, Arc::new(crate::tests::fixture(2)), None).unwrap();
    maker
        .apply(
            m,
            Edit::Protect(crate::Protection { permissions_password: Some("owner".into()), changes: crate::Changes::None, ..Default::default() }),
        )
        .unwrap();
    let restricted = maker.save_bytes(m).unwrap();
    let (mut s, first) = locked();
    let id = s.open("restricted.pdf", None, restricted, None).unwrap();
    assert!(s.get(id).unwrap().view_only(), "a document opened after the lock is view only");
    assert!(!s.get(id).unwrap().can_unlock(), "no password prompt is offered");
    refused("the owner password", s.unlock(id, "owner"));
    refused("rotate", s.apply(id, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    // Closing every document and opening a new one keeps it.
    s.close(first);
    s.close(id);
    let fresh = s.open("new.pdf", None, Arc::new(crate::tests::fixture(1)), None).unwrap();
    assert!(s.view_only() && s.get(fresh).unwrap().view_only());
    refused("rotate", s.apply(fresh, Edit::RotatePages { pages: vec![0], degrees: 90 }));
}
