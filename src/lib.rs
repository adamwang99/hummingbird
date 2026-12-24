pub mod cli;
pub mod engine;
pub mod player;
pub mod settings;
pub mod text;
pub mod ui;
pub mod update;
pub mod vocab;
pub mod wav;

/// The version of this build. Trial builds may set another one.
pub const VERSION: &str = match option_env!("HUMMINGBIRD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// A zero-terminated UTF-16 string for Windows calls.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
