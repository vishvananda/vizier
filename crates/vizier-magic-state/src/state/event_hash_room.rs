use super::{CanonicalHasher, MagicEventKind, hash_object_id};
pub(super) fn hash(hash: &mut CanonicalHasher, value: &MagicEventKind) {
    let MagicEventKind::RoomFullyUnlocked { game, room, player } = value else {
        unreachable!("Room event hash dispatch");
    };

    hash.tag(51);
    hash.u32(game.index());
    hash_object_id(hash, *room);
    hash.u32(player.0);
}
