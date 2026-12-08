//! Client logic shared by the Mellow desktop and Android apps (ADR-0011): connection to one
//! instance, state, and sync. No UI code lives here.

mod error;
mod gateway;
mod instance;
pub mod interface_sounds;
mod klipy;
mod nonce;
mod rest;
pub mod ringtones;
pub mod shared_logic;
pub mod state;

pub use error::ClientError;
pub use gateway::{GatewayCommands, GatewayHandle, GatewayUpdate, run_gateway};
pub use instance::InstanceAddress;
pub use klipy::{KlipyClient, KlipyError};
pub use nonce::generate_message_nonce;
pub use rest::{
    Download, DownloadableFile, DownloadedFile, InviteCode, RestClient, SignIn, UploadProgress,
};
