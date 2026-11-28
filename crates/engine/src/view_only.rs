//! The view-only lock (`file.view_only`): a host that shows a PDF to someone who may only read
//! it turns the lock on once, right after it opens the document ([`crate::Session::lock_view_only`]).
//! From then on nothing changes any document of the session, and the menus and tool bar grey
//! every change ([`crate::commands::is_enabled`]); reading, selecting and copying text, finding,
//! zoom, page navigation, printing, exporting and a Save As to another file stay as they were.
//!
//! Where it holds, so that no way of editing is missed:
//!
//! - [`Document::editable`](crate::Document::editable) is false, so every `allows_*` that changes
//!   the document is false (page changes and extraction, content, form filling, comments,
//!   security, the permissions password), as for a document that can't be edited; copying and
//!   printing are untouched. The page canvas, the form editor and the tools ask the same.
//! - [`Session::apply`](crate::Session::apply), which every edit goes through (tools, forms, Fill
//!   & Sign, OCR, scripts, paste, Organize), refuses with [`EditError::ReadOnly`](crate::EditError)
//!   and [`VIEW_ONLY`]; so do Undo, Redo, Revert, entering a permissions password and marking a
//!   document signed.
//! - [`refuses`] names every command that changes a document, also the ones that need no more
//!   than an open document (Save, signing, Reduce file size, PDF/A, the JavaScript console), so the
//!   interface greys them and runs none of them.
//!
//! Who may lift it: nobody. The lock belongs to the session, not to a file: there is no command or
//! method that turns it off, nothing a document holds is read for it (its own JavaScript, its
//! permissions or its permissions password included), and it covers every document the session
//! opens after it. A host that wants an editor starts a new session (in the browser, a new page
//! load) without it.

use crate::commands::{CommandSpec, Needs};

/// Why an edit is refused while the lock is on (as `EditError::ReadOnly`: "this document can't be
/// edited: it is open view only").
pub const VIEW_ONLY: &str = "it is open view only";

/// Commands that change a document, or write it, although they need no more than an open
/// document (or nothing): refused while the lock is on.
pub const CHANGES: &[&str] = &[
    // Writes the document's own file.
    "file.save",
    // Add a signature to the document.
    "sign.digital",
    "sign.certify",
    "sign.certify_invisible",
    // Rewrite the document: Reduce file size, Optimize, PDF/A, tagging, reading options, the
    // calculation order of its fields, its recognized text.
    "optimize.reduce",
    "optimize.advanced",
    "standards.pdfa",
    "a11y.autotag",
    "a11y.reading_options",
    "form.calculation_order",
    "ocr.correct",
    // Runs JavaScript typed by the person against the document.
    "tools.js_console",
    // Batch tools that rewrite files.
    "actions.wizard",
    "actions.distribution",
    "actions.optimize_scans",
    "ocr.recognize_batch",
    "edit.bates_files",
];

/// Whether the lock refuses command `spec`: everything that needs a right to change the document,
/// Undo and Redo, and [`CHANGES`].
pub fn refuses(spec: &CommandSpec) -> bool {
    use Needs::*;
    match spec.needs {
        Assembly | PageExtraction | Modification | Annotate | FillForms | HasComments | HasFields | HasRedactions | Marks(_) | Security
        | ProtectedSecurity | Unlock | Undo | Redo => true,
        Nothing | Document | Copying | Printing | TwoPageView => CHANGES.contains(&spec.id),
    }
}

impl crate::Session {
    /// Whether the view-only lock is on: every change to every document is refused.
    pub fn view_only(&self) -> bool {
        self.view_only
    }

    /// Turn the view-only lock on for the rest of the session: for every document open now and
    /// every one opened after. Nothing turns it off.
    pub fn lock_view_only(&mut self) {
        self.view_only = true;
        for doc in &mut self.docs {
            doc.view_only = true;
        }
    }
}
