//! Files dropped on the window. Lives here because some compositors only send
//! the drag to the first `wl_data_device` of a program, and this crate has it.

use std::sync::OnceLock;

pub(crate) const MIME: &str = "text/uri-list";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Files are being dragged over the window.
    Enter,
    /// They left, or the drop failed.
    Leave,
    /// The dropped files, as a `text/uri-list`.
    Drop(String),
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;
static LISTENER: OnceLock<Listener> = OnceLock::new();

/// Without a listener every drag is refused. Only the first one counts.
pub fn listen(f: impl Fn(Event) + Send + Sync + 'static) {
    let _ = LISTENER.set(Box::new(f));
}

pub(crate) fn listening() -> bool {
    LISTENER.get().is_some()
}

pub(crate) fn tell(e: Event) {
    if let Some(f) = LISTENER.get() {
        f(e);
    }
}
