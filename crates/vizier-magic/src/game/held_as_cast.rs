//! "As you cast this spell" conditions: read once as the casting is completed,
//! after its costs are paid, and kept with the choices of the spell (rules
//! 601.2i and 400.7d). A copy was not cast and keeps nothing (rule 707.10).
//!
//! Work: a card without such a condition reads its face's abilities only. A
//! card with one copies the state once and applies the payment to the copy.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;

use super::payment::ManaSourcePaymentPlan;
use super::{EngineFault, MagicEngine};
use crate::state::{CauseRef, MagicEventKind, ObjectRole, RuleTag, RulesSource};

/// The rule that the events of the copy name.
const RULE: RuleTag = RuleTag(601_003);

/// Whether the condition of the cast card holds for `caster` once `payment` is
/// made: nothing that a cost or a mana ability removes counts.
pub(super) fn capture(
    engine: &MagicEngine,
    caster: PlayerId,
    subject: super::in_flight::InFlightSubject,
    payment: &ManaSourcePaymentPlan,
) -> Result<bool, EngineFault> {
    let Some(condition) = engine
        .card_definition(subject.object())
        .and_then(|definition| engine.pack.default_face(definition))
        .and_then(|face| {
            face.abilities
                .iter()
                .filter_map(|ability| engine.pack.catalog().ability(*ability))
                .find_map(|ability| engine.pack.ability_held_condition(ability))
        })
    else {
        return Ok(false);
    };
    let mut paid = engine.clone();
    for mutation in &payment.mutations {
        apply(&mut paid, mutation.clone());
    }
    let leaving = payment
        .zone_change_batches
        .iter()
        .flatten()
        .map(|request| request.object)
        .filter(|object| *object != subject.object());
    for object in leaving {
        // A permanent that has phased out is not one that a player controls
        // (rule 702.26b), so this removes it from the count.
        if let Some(value) = paid.state.objects_mut().get_mut(object)
            && let ObjectRole::Permanent(permanent) = &mut value.role
        {
            permanent.phased_out = true;
        }
    }
    super::condition_program::holds_for_player(paid.rules_query(), condition, caster)
}

/// Apply one event to the copy. An event that depends on an earlier move of
/// this payment does not apply, and changes nothing.
fn apply(engine: &mut MagicEngine, kind: MagicEventKind) {
    let rule = RULE;
    let event = super::command::boundary_event(
        &engine.state,
        RulesSource::Rule(rule),
        CauseRef::Rule(rule),
        None,
        kind,
    );
    let _ = crate::state::apply_committed_batch_production(&mut engine.state, &[event]);
}
