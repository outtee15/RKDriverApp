//! The SparkLink HID protocol used by Royal Kludge magnetic keyboards.
pub mod keyboard;
pub mod models;
pub mod sim;
pub mod state;
pub mod transport;
pub mod wire;

pub use hidapi::HidApi;
pub use keyboard::{KeyValue, Keyboard, Live, kv};
pub use state::*;
