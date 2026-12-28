//! Collection has a distinct event commitment from the exiled zone changes.

pub(super) fn hash(hash: &mut vizier_core::CanonicalHasher, kind: &crate::state::MagicEventKind) {
    let crate::state::MagicEventKind::EvidenceCollected {
        game,
        player,
        reflexive,
    } = kind
    else {
        unreachable!("collection event hash dispatch");
    };
    hash.tag(50);
    hash.u32(game.index());
    hash.u32(player.0);
    hash.bool(reflexive.is_some());
    if let Some((source, ability)) = reflexive {
        super::hash_object_reference(hash, source);
        hash.u32(ability.index());
    }
}
