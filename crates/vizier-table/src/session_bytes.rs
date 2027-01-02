//! The saved form of a [`TableSession`].
//!
//! The bytes are a mark, a version and compressed JSON. They hold what each
//! viewer was last shown, so they name hidden cards: only the host may have
//! them. The open prompt is not in them. It follows from the engine.

use super::{
    MatchId, Position, SeatObservation, Served, TableError, TableOptions, TableSession,
    ViewerStreamState, build_active_prompt,
};
use crate::handles::{MAX_SEATS, StoredStream};
use magic_table_proto::SeatId;
use serde::{Deserialize, Serialize};
use vizier_magic::MagicEngine;

const MARK: &[u8; 4] = b"VZTS";
const VERSION: u8 = 1;
/// Zlib's own default: higher levels save little here.
const LEVEL: u8 = 6;
/// Far above any real session, and a bound for damaged bytes.
const MAX_JSON: usize = 64 << 20;

#[derive(Serialize)]
struct Saved<'a> {
    game_id: &'a str,
    match_id: [u8; 16],
    seats: u8,
    public_view: bool,
    decision_seq: u64,
    served: &'a Option<Served>,
    streams: Vec<StoredStream>,
    shown: &'a [SeatObservation],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Loaded {
    game_id: String,
    match_id: [u8; 16],
    seats: u8,
    public_view: bool,
    decision_seq: u64,
    served: Option<Served>,
    streams: Vec<StoredStream>,
    shown: Vec<SeatObservation>,
}

fn malformed(detail: &dyn std::fmt::Display) -> TableError {
    TableError::Malformed(detail.to_string())
}

impl TableSession {
    /// The session as bytes for [`TableSession::from_bytes`]. They name cards
    /// that are hidden from some seats: keep them at the host.
    ///
    /// # Errors
    /// Fails only when a value of the session has no JSON form.
    pub fn to_bytes(&self) -> Result<Vec<u8>, TableError> {
        let json = serde_json::to_vec(&Saved {
            game_id: &self.game_id,
            match_id: self.match_id.0,
            seats: self.seats,
            public_view: self.options.public_view,
            decision_seq: self.decision_seq,
            served: &self.served,
            streams: self.streams.iter().map(ViewerStreamState::store).collect(),
            shown: &self.shown,
        })
        .map_err(|error| malformed(&error))?;
        let mut out = MARK.to_vec();
        out.push(VERSION);
        out.extend(miniz_oxide::deflate::compress_to_vec(&json, LEVEL));
        Ok(out)
    }

    /// The session that [`TableSession::to_bytes`] saved. `engine` must be the
    /// engine of that game where the session last observed it, or any number
    /// of commands later.
    ///
    /// # Errors
    /// Refuses bytes that are damaged, of another version or of another game,
    /// and the engines that [`TableSession::observe`] refuses.
    pub fn from_bytes(bytes: &[u8], engine: &MagicEngine) -> Result<Self, TableError> {
        let rest = bytes.strip_prefix(MARK).ok_or(TableError::NotASession)?;
        let (&version, packed) = rest.split_first().ok_or(TableError::NotASession)?;
        if version != VERSION {
            return Err(TableError::UnknownVersion(version));
        }
        let json = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, MAX_JSON)
            .map_err(|error| malformed(&error))?;
        let loaded: Loaded = serde_json::from_slice(&json).map_err(|error| malformed(&error))?;
        let viewers = usize::from(loaded.seats) + usize::from(loaded.public_view);
        let shown = if loaded.served.is_some() { viewers } else { 0 };
        if loaded.streams.len() != viewers || loaded.shown.len() != shown {
            return Err(malformed(&"its viewers do not match its seats"));
        }
        let streams = loaded
            .streams
            .into_iter()
            .map(|stream| {
                ViewerStreamState::restore(stream).ok_or_else(|| malformed(&"a handle twice"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let expected = (0..loaded.seats)
            .map(|seat| Some(SeatId(seat)))
            .chain(loaded.public_view.then_some(None));
        if !(2..=MAX_SEATS).contains(&usize::from(loaded.seats))
            || !streams.iter().map(ViewerStreamState::viewer).eq(expected)
        {
            return Err(malformed(&"its viewers do not match its seats"));
        }
        let mut session = Self {
            game_id: loaded.game_id,
            match_id: MatchId(loaded.match_id),
            seats: loaded.seats,
            options: TableOptions {
                public_view: loaded.public_view,
            },
            streams,
            shown: loaded.shown,
            decision_seq: loaded.decision_seq,
            served: loaded.served,
            prompt: None,
        };
        session.check_engine(engine)?;
        session.reopen_prompt(engine)?;
        Ok(session)
    }

    /// Builds the open prompt again. An engine that has moved on since will
    /// get its prompt from the next observation.
    fn reopen_prompt(&mut self, engine: &MagicEngine) -> Result<(), TableError> {
        let Some(served) = self
            .served
            .take_if(|served| served.asked.is_some() && served.at == Position::of(engine))
        else {
            return Ok(());
        };
        let known: Vec<usize> = self.streams.iter().map(ViewerStreamState::known).collect();
        let mut number = self.decision_seq.saturating_sub(1);
        self.prompt = build_active_prompt(engine, self.seats, &mut self.streams, &mut number);
        let asked = self.prompt().map(|prompt| prompt.controller_seat);
        let same = asked == served.asked
            && number == self.decision_seq
            && self.streams.iter().map(ViewerStreamState::known).eq(known);
        self.served = Some(served);
        if same {
            Ok(())
        } else {
            Err(malformed(&"its open prompt is not the engine's"))
        }
    }
}
