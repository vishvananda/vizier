//! Casualty's additional-cost election; the normal casting/payment path owns payment.
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ModeId, ObjectRole, StackChoices};
use vizier_core::{ObjectId, PlayerId};
pub(super) const CAST_OPTIONS: [ModeId; 2] = [ModeId(1), ModeId(2)];

pub(super) fn cost(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<super::casualty_variable::Cost> {
    engine
        .pack
        .abilities(engine.card_definition(object)?)
        .into_iter()
        .find_map(
            |ability| match ability.trigger.as_ref()?.intervening_condition.as_ref()? {
                vizier_content_magic::TriggerConditionDefinition::SourceCasualtyPaid(power) => {
                    Some(super::casualty_variable::Cost::Fixed(*power))
                }
                vizier_content_magic::TriggerConditionDefinition::SourceCasualtyVariablePaid => {
                    Some(super::casualty_variable::Cost::Variable)
                }
                _ => None,
            },
        )
}

fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    use super::casualty_variable::Cost;
    let Some(cost) = cost(engine, object) else {
        return false;
    };
    let threshold = match cost {
        Cost::Fixed(power) => power,
        Cost::Variable => 0,
    };
    engine
        .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .any(|creature| matches(engine, player, threshold, creature))
}

pub(super) fn cast_modes(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> Vec<ModeId> {
    CAST_OPTIONS[..=usize::from(can_elect(engine, object, player))].to_vec()
}

pub(super) fn election_label(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<String> {
    use super::casualty_variable::Cost;
    Some(match cost_for_subject(engine, subject)? {
        Cost::Fixed(power) => {
            format!("Casualty {power}: sacrifice a creature with power {power} or greater")
        }
        Cost::Variable => "Casualty X: sacrifice a creature with power X or greater".to_owned(),
    })
}

pub(super) fn cost_for_subject(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<super::casualty_variable::Cost> {
    use super::in_flight::InFlightSubject;
    match subject {
        InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => cost(engine, object),
        InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::PlayLand(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::TurnBoundary
        | InFlightSubject::OpeningHand => None,
    }
}

pub(super) fn matches(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    threshold: u16,
    object: ObjectId,
) -> bool {
    engine.controller(object) == Some(player)
        && engine.state.objects().get(object).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        })
        && super::fight::is_creature_target(engine.rules_query(), object)
        && engine.power(object).is_some_and(|power| power.get() >= i64::from(threshold))
        && engine.spell_can_sacrifice(player, object)
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return super::command::rejected(super::CommandRejection::NoPriority);
    }
    if !engine.can_play_card_from_hand_or_exile(object, meta.player) {
        return super::command::rejected(super::CommandRejection::NotInHand);
    }
    let cursor = match super::in_flight::InFlightAction::for_subject_modes(
        &engine.state,
        meta,
        super::in_flight::InFlightSubject::Cast(object),
        1,
        1,
        cast_modes(engine, object, meta.player),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return super::command::faulted(error),
    };
    engine.in_flight = Some(cursor);
    engine.pending_mode_decision().map_or_else(
        || super::command::faulted(super::EngineFault::DecisionRouting),
        MagicOutcome::SuspendedModes,
    )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    modes: &[ModeId],
) -> MagicOutcome {
    let subject = super::in_flight::InFlightSubject::Cast(object);
    let mut choices = engine
        .in_flight
        .as_ref()
        .map_or_else(StackChoices::default, |cursor| cursor.cast_choices.clone());
    choices.casualty_paid = (modes == [ModeId(2)]).into();
    if engine.subject_has_variable_cost(subject)
        || (choices.casualty_paid.is_paid()
            && super::casualty_variable::is_variable(engine, subject))
    {
        super::mode_variables::suspend(engine, meta, subject, choices)
    } else {
        engine.resume_cast_choices(meta, object, choices)
    }
}

#[cfg(test)]
#[path = "casualty_tests.rs"]
pub(crate) mod tests;

pub(super) fn pending_objects(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    subject: super::in_flight::InFlightSubject,
    choices: &StackChoices,
    threshold: u16,
) -> Vec<ObjectId> {
    engine
        .pending_sacrifice_objects(player, subject, choices)
        .into_iter()
        .filter(|object| matches(engine, player, threshold, *object))
        .collect()
}
