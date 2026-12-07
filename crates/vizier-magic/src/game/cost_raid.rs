//! A spell's own cost ability functions while casting, wherever it came from.

use super::{MagicEngine, in_flight::InFlightSubject};
use vizier_content_magic::{StaticCostModifier, decode_static_cost_modifier};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn source(engine: &MagicEngine, subject: InFlightSubject) -> Option<ObjectId> {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return None;
    };
    let characteristics = engine.current_characteristics_shared(object).ok()?;
    characteristics
        .abilities
        .iter()
        .filter_map(|ability| engine.pack.catalog().ability(*ability))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| engine.pack.catalog().program(*program))
        .any(|program| {
            matches!(
                decode_static_cost_modifier(program),
                Ok(
                    StaticCostModifier::SelfSpellReductionPerGraveyardCreature { .. }
                        | StaticCostModifier::SelfSpellReductionPerPartyCreature { .. }
                        | StaticCostModifier::SelfSpellReductionPerControlledColor { .. }
                        | StaticCostModifier::SelfSpellReductionIfBargained { .. }
                        | StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
                        | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
                        | StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
                )
            )
        })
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
