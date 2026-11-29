//! Opening Orbit when the user logs in, through macOS's own list of login items
//! (`SMAppService.mainAppService`, macOS 13 and later). The user can change it
//! in System Settings too, so Orbit asks macOS each time and keeps no copy.
//!
//! This only works from a signed app in /Applications. An unsigned or moved
//! build is refused, and the error is shown to the user.

pub fn is_on() -> bool {
    false
}

pub fn set(_on: bool) -> Result<(), String> {
    Err("Only on a Mac.".into())
}
