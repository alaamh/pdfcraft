/// Told every frame whether any tab has unsaved work, or an OCR review is not yet accepted or
/// rejected, so a host page can warn before leaving.
pub type HostDirtyFn = Box<dyn FnMut(bool)>;

/// Delivers a saved document to an embedding web page: name, bytes, and whether Save As was requested.
pub type HostSaveFn = Box<dyn Fn(&str, &[u8], bool) -> Result<(), String>>;

/// Told, for each file handed in (a host's open or a `?file=` URL), whether it opened:
/// `(name, Ok(()))` once it is the document shown, `(name, Err(why))` when it did not open and
/// what was shown before stays. A host page says "could not open" from it instead of waiting.
pub type HostOpenedFn = Box<dyn FnMut(&str, Result<(), &str>)>;
