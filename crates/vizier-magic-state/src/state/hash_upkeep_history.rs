//! Sparse, domain-separated history preserves frozen zero-history vectors.
//! Zero is the default previous-turn count; any nonzero value adds an explicit
//! field marker so it cannot alias the adjacent current-turn or attack count.
use crate::state::GameInt;
use crate::state::hash_key::StateHasher;

pub(super) fn player<H: StateHasher>(hash: &mut H, count: GameInt) {
    if count.get() != 0 {
        hash.bytes(b"vizier.player.previous-turn-spells.v1");
        hash.i64(count.get());
    }
}
