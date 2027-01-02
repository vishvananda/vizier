#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! The names one viewer has for objects, and that viewer's event cursor.
//!
//! A handle is a function of the viewer and of the order in which the viewer
//! first saw the objects. It says nothing about other viewers or about the
//! engine's own object numbers.

use std::collections::BTreeMap;

use magic_table_proto::{
    ObjHandle, RedactedEvent, SeatId, StreamCursor, ZoneKind, compute_cursor_digest,
};
use serde::{Deserialize, Serialize};
use vizier_core::{ObjectId, PlayerId};

/// What a cursor chain starts from.
pub const GENESIS_CURSOR_DIGEST: &str = "genesis";

/// The most seats a table has.
pub const MAX_SEATS: usize = 8;

const HANDLE_SALT: u64 = 0x5649_5a49_4552_0001;
/// The place of an object that has left every zone a viewer can see.
const DEPARTED: u8 = 99;

/// One step of the splitmix64 generator: the mixed value of `x`.
pub(crate) const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Converts a 0-based `magic-table` seat into Vizier's 1-based `PlayerId`.
#[must_use]
pub const fn seat_to_player(seat: SeatId) -> PlayerId {
    PlayerId((seat.0 as u32) + 1)
}

/// Converts Vizier's 1-based `PlayerId` into a 0-based `magic-table` `SeatId`.
#[must_use]
pub fn player_to_seat(player: PlayerId) -> SeatId {
    SeatId(u8::try_from(player.0.saturating_sub(1)).unwrap_or(0))
}

const fn zone_group(z: ZoneKind) -> u8 {
    match z {
        ZoneKind::Library => 1,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Stack => 5,
        ZoneKind::Exile => 6,
        ZoneKind::Command => 7,
        ZoneKind::Sideboard => 8,
    }
}

/// An object at one place, as one viewer tells it apart (rule 400.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ObjKey {
    object: ObjectId,
    zone_group: u8,
    shuffle_epoch: u32,
}

impl ObjKey {
    /// A source that is known only from what it was.
    pub(crate) const fn departed(object: ObjectId) -> Self {
        Self {
            object,
            zone_group: DEPARTED,
            shuffle_epoch: 0,
        }
    }
}

/// The handles and the cursor of one viewer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ViewerStreamState {
    viewer: Option<SeatId>,
    /// Every key in the order of its first sight. The place of a key gives
    /// its handle.
    keys: Vec<ObjKey>,
    handles: BTreeMap<ObjKey, ObjHandle>,
    shuffle_epochs: [u32; MAX_SEATS],
    cursor_seq: u64,
    cursor_digest: String,
}

/// A [`ViewerStreamState`] as a session stores it. Handles follow from the
/// order of the keys.
#[derive(Serialize, Deserialize)]
pub(crate) struct StoredStream {
    viewer: Option<SeatId>,
    keys: Vec<(u32, u32, u8, u32)>,
    shuffles: [u32; MAX_SEATS],
    seq: u64,
    digest: String,
}

impl ViewerStreamState {
    pub(crate) fn new(viewer: Option<SeatId>) -> Self {
        Self {
            viewer,
            keys: Vec::new(),
            handles: BTreeMap::new(),
            shuffle_epochs: [0; MAX_SEATS],
            cursor_seq: 0,
            cursor_digest: GENESIS_CURSOR_DIGEST.to_owned(),
        }
    }

    pub(crate) const fn viewer(&self) -> Option<SeatId> {
        self.viewer
    }

    /// How many objects this viewer has a handle for.
    pub(crate) const fn known(&self) -> usize {
        self.keys.len()
    }

    pub(crate) fn on_shuffle(&mut self, seat: SeatId) {
        if let Some(epoch) = self.shuffle_epochs.get_mut(usize::from(seat.0)) {
            *epoch = epoch.wrapping_add(1);
        }
    }

    /// The key of an object that this viewer sees in `zone`. Only a library
    /// shuffle ends what was known of a place, so only a library key has the
    /// shuffle epoch: a card in hand keeps its handle.
    pub(crate) fn key_for(&self, object: ObjectId, zone: ZoneKind, owner: SeatId) -> ObjKey {
        let shuffle_epoch = if zone == ZoneKind::Library {
            self.shuffle_epochs
                .get(usize::from(owner.0))
                .copied()
                .unwrap_or(0)
        } else {
            0
        };
        ObjKey {
            object,
            zone_group: zone_group(zone),
            shuffle_epoch,
        }
    }

    pub(crate) fn handle_for(&mut self, key: ObjKey) -> ObjHandle {
        if let Some(&existing) = self.handles.get(&key) {
            return existing;
        }
        self.keys.push(key);
        let handle = handle_at(self.viewer, self.keys.len());
        self.handles.insert(key, handle);
        handle
    }

    /// The handle that this viewer already has for an object that was on the
    /// battlefield or the stack and is gone. What it never saw there stays
    /// unknown.
    pub(crate) fn departed(&self, object: ObjectId) -> Option<ObjHandle> {
        [ZoneKind::Battlefield, ZoneKind::Stack]
            .into_iter()
            .find_map(|zone| self.handles.get(&self.key_for(object, zone, SeatId(0))))
            .copied()
    }

    /// The handle of an object that is gone: the one that this viewer had for
    /// it in `zone`, its last, or a new one if the viewer never saw it there.
    pub(crate) fn last_handle(
        &mut self,
        object: ObjectId,
        zone: ZoneKind,
        owner: SeatId,
    ) -> ObjHandle {
        self.handles
            .get(&self.key_for(object, zone, owner))
            .copied()
            .or_else(|| self.departed(object))
            .unwrap_or_else(|| self.handle_for(ObjKey::departed(object)))
    }

    /// The cursor of a delivery without events.
    pub(crate) fn current_cursor(&self) -> StreamCursor {
        StreamCursor {
            viewer: self.viewer,
            prev_seq: self.cursor_seq,
            seq: self.cursor_seq,
            digest: self.cursor_digest.clone(),
        }
    }

    /// Chains `events` to the cursor. The first delivery starts the chain
    /// even when it has no events.
    pub(crate) fn advance_cursor(
        &mut self,
        events: &[RedactedEvent],
        is_initial: bool,
    ) -> Result<StreamCursor, serde_json::Error> {
        if !is_initial && events.is_empty() {
            return Ok(self.current_cursor());
        }
        let prev_seq = self.cursor_seq;
        let seq = prev_seq.saturating_add(events.len() as u64);
        self.cursor_digest = compute_cursor_digest(&self.cursor_digest, self.viewer, seq, events)?;
        self.cursor_seq = seq;
        Ok(StreamCursor {
            prev_seq,
            ..self.current_cursor()
        })
    }

    pub(crate) fn store(&self) -> StoredStream {
        StoredStream {
            viewer: self.viewer,
            keys: self
                .keys
                .iter()
                .map(|key| {
                    let object = key.object;
                    (
                        object.slot,
                        object.generation,
                        key.zone_group,
                        key.shuffle_epoch,
                    )
                })
                .collect(),
            shuffles: self.shuffle_epochs,
            seq: self.cursor_seq,
            digest: self.cursor_digest.clone(),
        }
    }

    /// The stream that was stored, or `None` when a key is there twice.
    pub(crate) fn restore(stored: StoredStream) -> Option<Self> {
        let mut out = Self {
            shuffle_epochs: stored.shuffles,
            cursor_seq: stored.seq,
            cursor_digest: stored.digest,
            ..Self::new(stored.viewer)
        };
        let count = stored.keys.len();
        for (slot, generation, zone_group, shuffle_epoch) in stored.keys {
            out.handle_for(ObjKey {
                object: ObjectId::from_parts(slot, generation),
                zone_group,
                shuffle_epoch,
            });
        }
        (out.keys.len() == count).then_some(out)
    }
}

/// The handle of the `ordinal`th object that a viewer saw, from one.
fn handle_at(viewer: Option<SeatId>, ordinal: usize) -> ObjHandle {
    let viewer_tag = viewer.map_or(0xff_u64, |seat| u64::from(seat.0));
    let ordinal = (ordinal as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    ObjHandle::from_raw(splitmix64(HANDLE_SALT ^ (viewer_tag << 48) ^ ordinal).max(1))
}

#[cfg(test)]
#[path = "handles_tests.rs"]
mod tests;
