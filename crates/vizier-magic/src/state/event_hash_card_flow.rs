use super::{CanonicalHasher, ZoneChangeBatch, hash_object_id, hash_zone_change};

pub(super) fn hash_mutation(
    hash: &mut CanonicalHasher,
    target: vizier_core::ObjectId,
    over: bool,
    spell: &ZoneChangeBatch,
) {
    hash.tag(44);
    hash_object_id(hash, target);
    hash.bool(over);
    hash_zone_change(hash, spell);
}

pub(super) fn hash_cards_drawn(
    hash: &mut CanonicalHasher,
    game: crate::state::GameInstanceId,
    player: vizier_core::PlayerId,
    cards: &super::ZoneChangeBatch,
) {
    hash.tag(28);
    hash.u32(game.index());
    hash.u32(player.0);
    hash_zone_change(hash, cards);
}
