use super::hash_key::StateHasher;
use super::{DayNight, MagicState};

/// Preserve search keys for positions without a designation. Once day or
/// night exists, append a domain-separated extension after the complete
/// legacy walk, including each game's identity and designation.
pub(super) fn hash<H: StateHasher>(state: &MagicState, hash: &mut H) {
    if !state
        .instances
        .iter()
        .any(|(_, game)| game.day_night != DayNight::Neither)
    {
        return;
    }
    hash.note("day and night");
    hash.bytes(b"vizier.rules-key.day-night.v1");
    super::hash::hash_len(hash, state.instances.iter().count());
    for (id, game) in state.instances.iter() {
        hash.u32(id.index());
        hash.tag(game.day_night as u8);
    }
}
