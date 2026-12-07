//! Only a committed reveal to every player exposes a Behold hand witness.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    MagicEngine,
    state::{KnowledgeMask, ObjectReference},
};

pub(super) fn public_revealed_witness(engine: &MagicEngine, reference: &ObjectReference) -> bool {
    match reference {
        ObjectReference::Live(object) => {
            let query = engine.rules_query();
            let players = query.participating_players();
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
