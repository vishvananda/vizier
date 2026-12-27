use vizier_content_magic::{AbilityDefId, ModeChooser};
use vizier_core::ObjectId;

use super::super::{modes_chosen, random_outcome};
use super::faulted;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, ObjectRole, RulesSource, StackChoices};

/// Draw the mode of one triggered ability that no player chooses, as it is put
/// on the stack (rules 700.2b and 603.3c).
pub(super) fn draw_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Result<bool, EngineFault> {
    if engine.in_flight.is_some() {
        return Ok(false);
    }
    let Some(object) = engine.stack_objects().iter().copied().rev().find(|object| {
        let Some(ObjectRole::StackAbility(ability)) =
            engine.state.objects().get(*object).map(|value| &value.role)
        else {
            return false;
        };
        !ability.choices.modes_announced()
            && draws(engine, ability.definition)
            && engine.modal_ability_has_completion(
                super::super::in_flight::InFlightSubject::ResolutionAbility(*object),
            )
    }) else {
        return Ok(false);
    };
    match draw(engine, meta, object) {
        MagicOutcome::Faulted(error) => Err(error),
        outcome => Ok(outcome.accepted_boundary()),
    }
}

/// Whether the mode of this ability is drawn at random.
pub(in crate::game) fn draws(engine: &MagicEngine, definition: AbilityDefId) -> bool {
    engine
        .pack
        .catalog()
        .ability(definition)
        .and_then(|definition| definition.mode_choice.as_ref())
        .is_some_and(|choice| match choice.chooser {
            ModeChooser::Controller | ModeChooser::Opponent => false,
            ModeChooser::Random => true,
        })
}

/// One sample of a uniform choice among the legal modes. The mode is public and
/// stays with the ability, and the sample is kept for the replay.
pub(in crate::game) fn draw(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let subject = super::super::in_flight::InFlightSubject::ResolutionAbility(object);
    let Some(ObjectRole::StackAbility(ability)) =
        engine.state.objects().get(object).map(|value| &value.role)
    else {
        return faulted(EngineFault::StackObject);
    };
    let (before, source) = (ability.choices.clone(), ability.source.clone());
    let legal = engine.completing_modes(subject, &StackChoices::default());
    let domain = u64::try_from(legal.len()).unwrap_or(u64::MAX);
    let (index, _, event) =
        match random_outcome::index(engine.state.active_game_id(), engine.state.rng, domain) {
            Ok(draw) => draw,
            Err(error) => return faulted(error),
        };
    let Some(mode) = usize::try_from(index)
        .ok()
        .and_then(|index| legal.get(index))
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let mut choices = before.clone();
    choices.modes.push(*mode);
    let record = engine.ability_for_subject(subject).and_then(|ability| {
        modes_chosen::record(engine.rules_query(), ability, &source, &choices.modes, &[])
    });
    let mut events = vec![
        event,
        MagicEventKind::StackChoicesChanged {
            object,
            before: Box::new(before),
            after: Box::new(choices),
        },
    ];
    events.extend(record);
    engine.commit(meta, RulesSource::Object(source), events)
}

pub(super) fn begin_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Result<Option<MagicOutcome>, EngineFault> {
    if engine.in_flight.is_some() {
        return Ok(None);
    }
    // Modes are chosen as each ability is put on the stack, so the one that
    // was put first, the lowest, chooses first (rule 603.3c).
    let Some(object) = engine.stack_objects().iter().copied().find(|object| {
        let Some(ObjectRole::StackAbility(ability)) =
            engine.state.objects().get(*object).map(|value| &value.role)
        else {
            return false;
        };
        matches!(
            ability.kind,
            crate::state::StackAbilityKind::Triggered { .. }
                | crate::state::StackAbilityKind::ReflexiveTriggered { .. }
        ) && !ability.choices.modes_announced()
            && engine
                .pack
                .catalog()
                .ability(ability.definition)
                .is_some_and(|definition| {
                    definition.trigger.is_some() && definition.mode_choice.is_some()
                })
            // One trigger without a legal mode must not keep the others
            // above it from their own choice.
            && !offers_no_mode(
                engine,
                super::super::in_flight::InFlightSubject::ResolutionAbility(*object),
            )
            && engine.modal_ability_has_completion(
                super::super::in_flight::InFlightSubject::ResolutionAbility(*object),
            )
    }) else {
        return Ok(None);
    };
    let subject = super::super::in_flight::InFlightSubject::ResolutionAbility(object);
    match engine.suspend_subject_for_modes(meta, subject) {
        outcome @ MagicOutcome::SuspendedModes(_) => Ok(Some(outcome)),
        MagicOutcome::Faulted(error) => Err(error),
        _ => unreachable!("trigger mode suspension returned a non-mode outcome"),
    }
}

/// Whether a computed number of modes is zero, so that nothing is asked and
/// the ability does nothing: "choose up to X" with X = 0 (rule 603.3c).
pub(in crate::game) fn offers_no_mode(
    engine: &MagicEngine,
    subject: super::super::in_flight::InFlightSubject,
) -> bool {
    engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
        .filter(|choice| choice.maximum_condition.is_some())
        .zip(engine.controller(subject.object()))
        .is_some_and(|(choice, player)| engine.casting_mode_bounds(choice, subject, player).1 == 0)
}
