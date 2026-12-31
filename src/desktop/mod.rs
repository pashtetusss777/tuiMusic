#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{already_running, run};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{already_running, run};
