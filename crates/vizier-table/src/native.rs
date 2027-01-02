#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! What the binaries need from the operating system: card packs on disk, a
//! clock and the message loops.

use std::error::Error;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use magic_table_proto::{ClientToServerMessage, RunnerToHostMessage, ServerToClientMessage};
use magic_table_transport::{AsyncTransport, SyncTransport, TransportError};
use vizier_magic::{CardPack, CardPackError};

use crate::bot::TableBot;
use crate::host::VizierTableHost;

/// Milliseconds since the first call, for [`crate::bot::TimeLimit`].
#[must_use]
pub fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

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

/// Plays the seat at the other end of the transport until the game or the
/// connection ends.
///
/// # Errors
/// Returns the error of a broken frame, connection or event stream.
pub fn run_bot(
    bot: &mut TableBot,
    transport: &mut impl SyncTransport,
) -> Result<(), Box<dyn Error>> {
    transport.send_json(&bot.hello())?;
    loop {
        let message: ServerToClientMessage = match transport.recv_json() {
            Ok(message) => message,
            Err(TransportError::Eof) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        if let Some(reply) = bot.on_message(&message)? {
            transport.send_json(&reply)?;
        }
        if matches!(message, ServerToClientMessage::GameOver { .. }) {
            return Ok(());
        }
    }
}

/// Takes the seat that `join` names at a remote table, and plays it like
/// [`run_bot`].
///
/// # Errors
/// Returns the error of a broken frame, connection or event stream, or why
/// the server refused the bot.
pub async fn run_remote_bot(
    bot: &mut TableBot,
    transport: &mut impl AsyncTransport,
    join: ClientToServerMessage,
) -> Result<(), Box<dyn Error>> {
    transport.send_json(&bot.hello()).await?;
    let mut join = Some(join);
    loop {
        let message: ServerToClientMessage = match transport.recv_json().await {
            Ok(message) => message,
            Err(TransportError::Eof) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let reply = bot.on_message(&message)?;
        // The seat is asked for once the server has said hello.
        for message in reply.into_iter().chain(join.take()) {
            transport.send_json(&message).await?;
        }
        if matches!(message, ServerToClientMessage::GameOver { .. }) {
            return Ok(());
        }
    }
}
