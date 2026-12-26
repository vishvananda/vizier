//! Targets that no player chooses: "chosen at random". The game draws each
//! one from the legal targets as the ability is put on the stack (rules
//! 601.2c, 602.2b and 603.3d). Every legal target has the same chance, and
//! each draw is one recorded outcome of the match's random source. The
//! drawn targets are public and stay with the ability.
//!
//! A game without such an ability does no work here: one test of the
//! target groups of each ability that waits for its targets.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::TargetChooser;

use super::command::{faulted, rejected};
use super::in_flight::InFlightSubject;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    Target, random_outcome,
};
use crate::state::{
    MagicEventKind, ObjectRole, RulesSource, StackChoices, TargetGroup, TargetOccurrenceId,
    TargetRef, TargetSpecId,
};

/// Whether the game draws the targets of this ability.
pub(super) fn drawn(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    engine.ability_for_subject(subject).is_some_and(|ability| {
        ability
            .targets
            .iter()
            .any(|group| group.chooser == TargetChooser::Random)
    })
}

/// The choices of the ability with its drawn targets, and the recorded
/// outcomes of the draws. `None` where a group has no legal target.
pub(super) fn draw(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Result<Option<(StackChoices, Vec<MagicEventKind>)>, EngineFault> {
    let groups = engine.legal_target_groups_for_subject_with_choices(subject, choices);
    if groups.is_empty() {
        return Ok(None);
    }
    let mut choices = choices.clone();
    let mut rng = engine.state.rng;
    let mut events = Vec::with_capacity(groups.len());
    for group in groups {
        let domain =
            u64::try_from(group.legal_targets.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
        if domain == 0 {
            return Ok(None);
        }
        let (index, after, event) =
            random_outcome::index(engine.state.active_game_id(), rng, domain)?;
        let target = usize::try_from(index)
            .ok()
            .and_then(|index| group.legal_targets.get(index))
            .ok_or(EngineFault::ProgramEvaluation)?;
        choices.target_groups.push(TargetGroup {
            occurrence: TargetOccurrenceId(u64::from(group.id)),
            restriction: TargetSpecId(group.id),
            targets: vec![match *target {
                Target::Player(player) => TargetRef::Player(player),
                Target::Object(object) => TargetRef::Object(object),
            }],
        });
        events.push(event);
        rng = after;
    }
    Ok(Some((choices, events)))
}

/// The draw of an activation, as part of the activation that completes, so
/// that no one can cancel it and draw again. The outcomes go with the other
/// events that come before the ability. The result is the refusal where
/// nothing can be drawn.
pub(super) fn of_activation(
    engine: &MagicEngine,
    activation: AbilityActivation,
    choices: &mut StackChoices,
    mutations: &mut Vec<MagicEventKind>,
) -> Option<MagicOutcome> {
    let subject = InFlightSubject::ActivatedAbility(activation);
    if !drawn(engine, subject) {
        return None;
    }
    match draw(engine, subject, choices) {
        Ok(Some((drawn, events))) => {
            *choices = drawn;
            mutations.extend(events);
            None
        }
        Ok(None) => Some(rejected(CommandRejection::NoLegalTargets)),
        Err(error) => Some(faulted(error)),
    }
}

/// Draw the targets of one triggered ability that waits on the stack.
pub(super) fn draw_pending(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Result<bool, EngineFault> {
    if engine.in_flight.is_some() {
        return Ok(false);
    }
    let Some(object) = engine.stack_objects().iter().copied().rev().find(|object| {
        let subject = InFlightSubject::ResolutionAbility(*object);
        drawn(engine, subject) && engine.is_pending_trigger_target(subject)
    }) else {
        return Ok(false);
    };
    let subject = InFlightSubject::ResolutionAbility(object);
    let Some(ObjectRole::StackAbility(ability)) =
        engine.state.objects().get(object).map(|value| &value.role)
    else {
        return Err(EngineFault::StackObject);
    };
    let (before, source) = (ability.choices.clone(), ability.source.clone());
    let Some((choices, mut events)) = draw(engine, subject, &before)? else {
        return Ok(false);
    };
    events.push(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before),
        after: Box::new(choices),
    });
    let outcome: MagicOutcome = engine.commit(meta, RulesSource::Object(source), events);
    if let MagicOutcome::Faulted(error) = outcome {
        return Err(error);
    }
    Ok(outcome.accepted_boundary())
}
