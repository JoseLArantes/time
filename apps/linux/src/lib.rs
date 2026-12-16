pub mod api;
pub mod merge;
pub mod paths;
pub mod report;

#[cfg(feature = "ui")]
mod ui;

#[cfg(feature = "ui")]
pub use ui::run;
