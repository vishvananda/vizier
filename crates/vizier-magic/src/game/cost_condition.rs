//! A spell's own reduction qualified by its ability's condition program.
//!
//! The total cost is determined after targets are chosen (rules 601.2c and
//! 601.2f). One condition evaluation serves one ability; a target condition
//! adds one evaluation for each announced target.

use vizier_content_magic::{
    CostTargetRole, ProgramId, StaticCostModifier, decode_static_cost_modifier,
};
use vizier_core::{ObjectId, PlayerId};

use super::in_flight::InFlightSubject;
use super::{MagicEngine, PendingTargetGroup, condition_program};
use crate::state::{ObjectReference, ObjectRole, StackChoices, TargetRef};

pub(super) const fn is_conditional(modifier: StaticCostModifier<'_>) -> bool {
    matches!(
        modifier,
        StaticCostModifier::SelfSpellReductionIfCondition { .. }
            | StaticCostModifier::SelfSpellReductionIfTargetMatches { .. }
            | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { .. }
            | StaticCostModifier::SelfSpellReductionByCount { .. }
    )
}

/// Whether the reduction of `source` applies to `subject`. `None` is a
/// condition that cannot be evaluated.
pub(super) fn matches(
    engine: &MagicEngine,
    subject: InFlightSubject,
    source: ObjectId,
    modifier: StaticCostModifier<'_>,
    condition: Option<ProgramId>,
    caster: Option<PlayerId>,
    choices: &StackChoices,
) -> Option<bool> {
    // The abilities read here are those of the card's current face, so
    // another chosen face does not take them.
    let InFlightSubject::Cast(object) = subject else {
        return Some(false);
    };
    if object != source || engine.chose_adventure_face(object) {
        return Some(false);
    }
    let (caster, condition) = (caster?, condition?);
    // A count program prices the reduction; it does not qualify it.
    if let StaticCostModifier::SelfSpellReductionByCount { flashback, .. } = modifier {
        return Some(!flashback || super::flashback::casting(engine, object));
    }
    if let StaticCostModifier::SelfSpellReductionIfTargetMatches { target: wanted, .. }
    | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { target: wanted, .. } = modifier
    {
        for target in choices.targets() {
            if accepts_target(engine, condition, caster, target, wanted)? {
                return Some(true);
            }
        }
        return Some(false);
    }
    let spell = ObjectReference::Live(source);
    condition_program::holds(engine.rules_query(), condition, &spell, caster).ok()
}

/// Whether `subject` carries a printed targeted self-cost reduction.
pub(super) fn has_targeted_reduction(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    let Ok(characteristics) = engine.current_characteristics_shared(object) else {
        return false;
    };
    characteristics
        .abilities
        .iter()
        .filter_map(|ability| engine.pack.catalog().ability(*ability))
        .any(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| engine.pack.catalog().program(*program))
                .any(|program| {
                    matches!(
                        decode_static_cost_modifier(program),
                        Ok(StaticCostModifier::SelfSpellReductionIfTargetMatches { .. })
                    )
                })
        })
}

/// As for other targeting reductions, a legal target that qualifies permits
/// the announcement. The price locks only after targets are chosen.
pub(super) fn can_offer(
    engine: &MagicEngine,
    subject: InFlightSubject,
    caster: Option<PlayerId>,
    groups: &[PendingTargetGroup],
) -> bool {
    let (InFlightSubject::Cast(object), Some(caster)) = (subject, caster) else {
        return false;
    };
    let Ok(characteristics) = engine.current_characteristics_shared(object) else {
        return false;
    };
    characteristics
        .abilities
        .iter()
        .filter_map(|ability| engine.pack.catalog().ability(*ability))
        .filter_map(|ability| {
            let wanted = ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| engine.pack.catalog().program(*program))
                .find_map(|program| match decode_static_cost_modifier(program) {
                    Ok(StaticCostModifier::SelfSpellReductionIfTargetMatches {
                        target, ..
                    }) => Some(target),
                    _ => None,
                })?;
            Some((ability.programs.condition?, wanted))
        })
        .any(|(condition, wanted)| {
            groups.iter().any(|group| {
                group.maximum > 0
                    && group.legal_targets.iter().any(|target| {
                        let target = super::resolve_targets::target_ref(*target);
                        accepts_target(engine, condition, caster, &target, wanted) == Some(true)
                    })
            })
        })
}

/// A target condition names a permanent, a spell or a card in a graveyard,
/// and only a target of that role can satisfy it.
fn accepts_target(
    engine: &MagicEngine,
    condition: ProgramId,
    caster: PlayerId,
    target: &TargetRef,
    wanted: CostTargetRole,
) -> Option<bool> {
    let TargetRef::Object(object) = target else {
        return Some(false);
    };
    let present = engine
        .state
        .objects()
        .get(*object)
        .is_some_and(|state| match &state.role {
            ObjectRole::Permanent(permanent) => {
                wanted == CostTargetRole::Permanent && !permanent.phased_out
            }
            ObjectRole::Spell(_) => {
                matches!(wanted, CostTargetRole::Spell | CostTargetRole::StackObject)
            }
            ObjectRole::StackAbility(_) => wanted == CostTargetRole::StackObject,
            // The target declaration of the spell names the zone.
            ObjectRole::ZoneCard => wanted == CostTargetRole::Card,
            ObjectRole::InherentAbility(_) | ObjectRole::Emblem { .. } => false,
        });
    if !present {
        return Some(false);
    }
    let reference = ObjectReference::Live(*object);
    condition_program::holds(engine.rules_query(), condition, &reference, caster).ok()
}
