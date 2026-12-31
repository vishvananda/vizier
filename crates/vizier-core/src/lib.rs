//! Game-neutral deterministic primitives.

mod arena;
mod canonical;
mod cpu_time;
mod disposable_transaction;
mod rng;
mod scalar;
mod shared;
mod shared_list;
mod transaction;
mod validate;

pub use arena::{
    ArenaError, ArenaSlotRef, ArenaSlotSnapshot, DenseArena, DenseId, EntityId, GenerationalArena,
    GenerationalArenaSnapshot,
};
pub use canonical::{CanonicalEncode, CanonicalHasher, Hash256};
pub use cpu_time::{CpuClock, CpuTimer};
pub use disposable_transaction::DisposableJournal;
pub use rng::{DeterministicRng, RngAlgorithm, RngDraw, RngError, RngSnapshot};
pub use scalar::{CheckedI64, NumericOverflow};
pub use shared::Shared;
pub use shared_list::SharedObjectList;
pub use transaction::{JournalError, Undo, UndoJournal};
pub use validate::ValidateDomain;

macro_rules! id_type {
    ($name:ident, $inner:ty, $write:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);

        impl CanonicalEncode for $name {
            fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
                hasher.$write(self.0);
            }
        }
    };
}

id_type!(ActorId, u64, u64);
id_type!(ClientCommandId, u64, u64);
id_type!(DecisionId, u64, u64);
id_type!(EventSeq, u64, u64);
id_type!(PlayerId, u32, u32);
id_type!(StateRevision, u64, u64);
id_type!(ViewHandle, u64, u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKey {}

pub type ObjectId = EntityId<ObjectKey>;

/// Definition identity within the selected immutable game catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardDefKey {}
pub type CardDefId = DenseId<CardDefKey>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MatchId(pub [u8; 16]);

impl CanonicalEncode for MatchId {
    fn encode_canonical(&self, hasher: &mut CanonicalHasher) {
        hasher.bytes(&self.0);
    }
}
