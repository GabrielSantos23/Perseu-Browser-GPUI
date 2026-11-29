//! Links dragged onto the sidebar. gpui only listens for files, so links get
//! a view of their own, laid over the sidebar and listening for nothing else.
//!
//! The view has no use for the mouse: an `NSView` hands what it does not
//! handle to its superview, which is gpui's, as the page's overlay blocker
//! relies on too.

/// The drop area of one window.
pub use platform::LinkDropArea;

mod platform {
    use gpui::Window;

    pub struct LinkDropArea;

    impl LinkDropArea {
        pub fn new(_window: &Window, _on_link: impl Fn(String) + 'static) -> Option<Self> {
            Some(Self)
        }

        pub fn set_width(&mut self, _width: f32) {}
    }
}
