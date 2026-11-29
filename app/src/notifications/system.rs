//! Handing notifications to the system.
//!
//! shortcut: on Windows nothing is shown yet (`other` below does nothing);
//! that takes toast notifications, which want an AppUserModelID. What follows
//! describes the macOS centers the events were made for.
#![allow(dead_code)]
//!
//! `UNUserNotificationCenter` first. It wants a signed app and may turn an
//! ad-hoc build away, so `NSUserNotificationCenter`, deprecated but not
//! fussy, stands by. Which one works is only known once macOS has answered.
//!
//! macOS calls back on threads of its own, so everything it reports comes back
//! over a channel, and everything here runs on the main thread. gpui has a
//! notification API of its own over the same center and would set its own
//! delegate: Orbit does not use it, as it cannot say whether a notification got
//! through, which is what the fallback goes by.

use futures::channel::mpsc::UnboundedSender;

use super::{Center, SystemNotice};

/// What macOS reports back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    /// Which center to use, after asking for authorization.
    Decided(Center),
    Shown(String),
    Failed(String),
    Clicked(String),
}

pub type Events = UnboundedSender<SystemEvent>;

pub use other::{ask, post, remove, start};

mod other {
    use super::{Center, Events, SystemNotice};

    pub fn start(_events: Events) {}
    pub fn ask(_events: Events) {}
    pub fn post(_center: Center, _notice: &SystemNotice, _events: Events) {}
    pub fn remove(_center: Center, _id: &str) {}
}
