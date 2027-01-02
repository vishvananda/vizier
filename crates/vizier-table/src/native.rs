#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! What the binaries need from the operating system: card packs on disk and
//! the host's message loop.

use std::path::Path;

use magic_table_proto::RunnerToHostMessage;
use magic_table_transport::{SyncTransport, TransportError};
use vizier_magic::{CardPack, CardPackError};

use crate::host::VizierTableHost;

/// Loads the pack in the directory that `VIZIER_CARDPACK_DIR` names, or the
/// repository's playtest pack when it is not set.
///
/// # Errors
/// Returns why the pack cannot be loaded.
pub fn load_default_pack() -> Result<CardPack, CardPackError> {
    match std::env::var_os("VIZIER_CARDPACK_DIR") {
        Some(directory) => CardPack::load(Path::new(&directory), None),
        None => CardPack::supported_playtest(),
    }
}

/// Answers the runner's messages until its end of the transport closes.
///
/// # Errors
/// Returns the error of a broken frame or connection.
pub fn run_host(
    host: &mut VizierTableHost,
    transport: &mut impl SyncTransport,
) -> Result<(), TransportError> {
    loop {
        let message: RunnerToHostMessage = match transport.recv_json() {
            Ok(message) => message,
            Err(TransportError::Eof) => return Ok(()),
            Err(error) => return Err(error),
        };
        transport.send_json(&host.handle(message))?;
    }
}
