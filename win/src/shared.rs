//! Platform-independent logic shared with the Linux build, read from its
//! source files so the prototype leaves the Linux crates untouched.

// Only part of each shared module is used here.
#[allow(dead_code)]
#[path = "../../daemon/src/detector.rs"]
pub mod detector;

#[allow(dead_code)]
#[path = "../../app/src/state/list.rs"]
pub mod list;
