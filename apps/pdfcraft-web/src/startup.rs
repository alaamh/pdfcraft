//! What the page's URL asks of the app at start-up, read from the query values alone so the
//! rules hold without a browser.
//!
//! - `?javascript=off`: the document's own JavaScript does not run, whatever the saved
//!   preference says, for a page that shows files it did not make (a host's file viewer).
//! - `?remote-file=off`: a `?file=` address is not fetched; the host hands the bytes over
//!   itself (`pdfcraft:open`), so the app reaches no address the URL names.

/// Whether a switch's value turns it off (`off`, `0`, `false`, `no`; any case).
fn is_off(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|v| ["off", "0", "false", "no"].iter().any(|off| v.eq_ignore_ascii_case(off)))
}

/// Whether document JavaScript stays as the preference sets it (`true`), or is turned off by
/// `?javascript=off` (`false`).
pub(crate) fn javascript_allowed(javascript: Option<&str>) -> bool {
    !is_off(javascript)
}

/// The `?file=` address to fetch, or `None` when there is none or `?remote-file=off` forbids it.
pub(crate) fn remote_file<'a>(file: Option<&'a str>, remote_file: Option<&str>) -> Option<&'a str> {
    if is_off(remote_file) { None } else { file.filter(|url| !url.trim().is_empty()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn javascript_off_turns_document_scripts_off_and_nothing_else_does() {
        assert!(javascript_allowed(None), "the app's own preference stands by default");
        for off in ["off", "OFF", " 0 ", "false", "no"] {
            assert!(!javascript_allowed(Some(off)), "{off}");
        }
        assert!(javascript_allowed(Some("on")));
        assert!(javascript_allowed(Some("")));
    }

    #[test]
    fn remote_file_off_keeps_a_file_address_from_being_fetched() {
        assert_eq!(remote_file(Some("https://example.org/a.pdf"), None), Some("https://example.org/a.pdf"));
        assert_eq!(remote_file(Some("https://example.org/a.pdf"), Some("off")), None);
        assert_eq!(remote_file(None, None), None);
        assert_eq!(remote_file(Some("  "), None), None);
    }
}
