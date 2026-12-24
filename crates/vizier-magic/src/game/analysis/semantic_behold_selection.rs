//! Only a committed reveal exposes a hand card that paid a cost.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    MagicEngine,
    state::{KnowledgeMask, ObjectReference},
};

/// Every player saw a revealed card. With a `viewer`, that player's knowledge
/// alone decides.
pub(super) fn public_revealed_witness(
    engine: &MagicEngine,
    viewer: Option<vizier_core::PlayerId>,
    reference: &ObjectReference,
) -> bool {
    match reference {
        ObjectReference::Live(object) => {
            let query = engine.rules_query();
            let players = viewer.map_or_else(|| query.participating_players(), |one| vec![one]);
            !players.is_empty()
                && players.into_iter().all(|player| {
                    query
                        .object_knowledge(player, *object)
                        .contains(KnowledgeMask::DEFINITION)
                })
        }
        ObjectReference::LastKnown(_) => false,
    }
}
