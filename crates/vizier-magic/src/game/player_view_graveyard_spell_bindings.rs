//! Admit a graveyard spell offer only with a live, unspent public grant.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::graveyard_spell_permission::{
    decode_grant, permanent_spell_value, recipient_spent,
};
use crate::state::StackChoices;
use crate::{CardPack, SemanticReferenceGraph};
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

pub(super) fn allows(
    graph: &SemanticReferenceGraph,
    pack: &CardPack,
    player: PlayerId,
    definition: Option<CardDefId>,
) -> bool {
    if graph.turn.player.active() != Some(player) {
        return false;
    }
    let Some(value) = definition
        .and_then(|definition| pack.default_face(definition))
        .and_then(|face| permanent_spell_value(pack, face.id, &StackChoices::default()))
    else {
        return false;
    };
    let mut grants = graph
        .battlefield
        .iter()
        .filter(|row| {
            row.characteristics.controller == Some(player)
                && row.permanent.as_ref().is_some_and(|row| !row.phased_out)
        })
        .flat_map(|row| {
            row.characteristics
                .abilities
                .iter()
                .filter_map(move |ability| {
                    let (program, maximum) = decode_grant(pack, *ability)?;
                    (value <= i64::from(maximum)).then_some((row.handle, *ability, program))
                })
        })
        .filter(|(handle, ability, program)| {
            !recipient_spent(graph, player, *handle, *ability, *program)
        });
    // Native currently issues only an unambiguous grant-backed announcement.
    grants.next().is_some() && grants.next().is_none()
}
