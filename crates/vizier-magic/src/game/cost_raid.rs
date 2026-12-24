//! A spell's own cost ability functions while casting, wherever it came from.

use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::CurrentCharacteristics;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn source(
    engine: &MagicEngine,
    subject: InFlightSubject,
    characteristics: &CurrentCharacteristics,
) -> Option<ObjectId> {
    if !engine.pack.has_self_cost_reductions() {
        return None;
    }
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return None;
    };
    characteristics
        .abilities
        .iter()
        .filter_map(|ability| engine.pack.catalog().ability(*ability))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| engine.pack.catalog().program(*program))
        .any(crate::cardpack::runtime_index::is_self_spell_cost_reduction)
        .then_some(object)
}

pub(super) fn matches(
    engine: &MagicEngine,
    subject: InFlightSubject,
    source: ObjectId,
    caster: Option<PlayerId>,
) -> bool {
    matches!(subject, InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) if object == source)
        && caster.is_some_and(|player| {
            super::query::player_attacked_this_turn(engine.rules_query(), player)
        })
}
