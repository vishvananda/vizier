//! Demonstrate (rule 702.144a): "you may copy it and may choose new targets
//! for the copy. If you do, choose an opponent. That player copies it and may
//! choose new targets for that copy."
//!
//! The choice to copy is the trigger's. This resolution then asks, in the
//! order of the instructions (rule 608.2c): the controller for the targets of
//! their copy, the controller for the opponent if there are several, and that
//! opponent for the targets of theirs. The copy of the controller is on the
//! stack before the later questions, so what stands above the resolving
//! ability says which question is open.
//!
//! Work: linear in the targets that the spell offers and in the players.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability};

use super::command::{
    BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, initial_mutations,
};
use super::copy_spell::{CopyContext, commit, context_for_source, copy_choices};
use super::in_flight::{InFlightStage, InFlightSubject};
use super::resolve::start_resolving;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingTargetGroup, Target};
use crate::state::{
    CastMethod, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RulesSource,
    StackChoices, TargetRef,
};

/// The open question of a demonstrate resolution.
#[derive(Clone, Copy)]
enum Question {
    /// New targets for the copy of the controller.
    OwnTargets,
    /// Which opponent copies the spell.
    Opponent,
    /// New targets for the copy of that opponent.
    OpponentTargets(PlayerId),
}

fn question(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    player: PlayerId,
) -> Question {
    if player != controller {
        Question::OpponentTargets(player)
    } else if engine.rules_query().stack_objects().last() == Some(&object) {
        Question::OwnTargets
    } else {
        Question::Opponent
    }
}

fn opponent_group(engine: &MagicEngine, controller: PlayerId) -> PendingTargetGroup {
    PendingTargetGroup {
        id: 0,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        legal_targets: engine
            .rules_query()
            .resolution_opponents(controller)
            .into_iter()
            .map(Target::Player)
            .collect(),
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
    }
}

fn copy_context(
    engine: &MagicEngine,
    player: PlayerId,
    source: &ObjectReference,
) -> Option<CopyContext> {
    context_for_source(engine, player, source, 1, false)
}

pub(super) fn target_context(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    source: &ObjectReference,
    player: PlayerId,
) -> Option<(Vec<PendingTargetGroup>, StackChoices)> {
    match question(engine, object, controller, player) {
        Question::Opponent => {
            let own = copy_context(engine, controller, source)?;
            Some((vec![opponent_group(engine, controller)], own.base_choices))
        }
        Question::OwnTargets => {
            let own = copy_context(engine, controller, source)?;
            Some((own.groups, own.base_choices))
        }
        Question::OpponentTargets(opponent) => {
            let theirs = copy_context(engine, opponent, source)?;
            Some((theirs.groups, theirs.base_choices))
        }
    }
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    source: &ObjectReference,
) -> MagicOutcome {
    let Some(own) = copy_context(engine, controller, source) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if own.groups.is_empty() {
        offer(
            engine,
            meta,
            object,
            controller,
            source,
            (controller, own, None),
        )
    } else {
        engine.suspend_resolution_ability_for_targets(
            meta,
            object,
            controller,
            own.groups,
            own.base_choices,
        )
    }
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    source: &ObjectReference,
    player: PlayerId,
    selected: Option<&StackChoices>,
) -> MagicOutcome {
    match question(engine, object, controller, player) {
        Question::OwnTargets => {
            let Some(own) = copy_context(engine, controller, source) else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            let own = (controller, own, selected);
            offer(engine, meta, object, controller, source, own)
        }
        Question::Opponent => {
            let chosen = selected
                .and_then(|choices| choices.target_groups.first())
                .map(|group| group.targets.as_slice());
            let Some(&[TargetRef::Player(opponent)]) = chosen else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            let Some(theirs) = copy_context(engine, opponent, source) else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            if theirs.groups.is_empty() {
                copy_and_finish(engine, meta, object, &[(opponent, theirs, None)])
            } else {
                // Nothing changes before this question.
                engine.suspend_resolution_ability_for_targets(
                    meta,
                    object,
                    opponent,
                    theirs.groups,
                    theirs.base_choices,
                )
            }
        }
        Question::OpponentTargets(opponent) => {
            let Some(theirs) = copy_context(engine, opponent, source) else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            copy_and_finish(engine, meta, object, &[(opponent, theirs, selected)])
        }
    }
}

type Copy<'a> = (PlayerId, CopyContext, Option<&'a StackChoices>);

/// What follows the targets of the controller's copy. `own` is that copy,
/// which is not on the stack yet.
fn offer(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
    source: &ObjectReference,
    own: Copy<'_>,
) -> MagicOutcome {
    let opponents = engine.rules_query().resolution_opponents(controller);
    match opponents.as_slice() {
        [] => copy_and_finish(engine, meta, object, &[own]),
        [opponent] => {
            let opponent = *opponent;
            let Some(theirs) = copy_context(engine, opponent, source) else {
                return faulted(EngineFault::ProgramEvaluation);
            };
            if theirs.groups.is_empty() {
                copy_and_finish(engine, meta, object, &[own, (opponent, theirs, None)])
            } else {
                let stage = InFlightStage::Targets {
                    groups: theirs.groups,
                    choices: theirs.base_choices,
                };
                copy_and_ask(engine, meta, object, &own, opponent, stage)
            }
        }
        [_, _, ..] => {
            let stage = InFlightStage::Targets {
                groups: vec![opponent_group(engine, controller)],
                choices: own.1.base_choices.clone(),
            };
            copy_and_ask(engine, meta, object, &own, controller, stage)
        }
    }
}

/// The copies in the order of the slice: the last one is on top.
fn created(engine: &MagicEngine, copies: &[Copy<'_>]) -> Result<Vec<MagicEventKind>, EngineFault> {
    let ids = engine
        .state
        .objects()
        .next_ids_with_limit(copies.len(), super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let mut events = Vec::with_capacity(ids.len());
    for (id, (player, context, selected)) in ids.into_iter().zip(copies) {
        let choices = copy_choices(context, *selected, 0).ok_or(EngineFault::ProgramEvaluation)?;
        let object =
            super::copy_spell_object::create(engine, &context.target, *player, id, choices, None)
                .ok_or(EngineFault::SpellDefinition)?;
        events.push(MagicEventKind::ObjectCreated {
            object: Box::new(object),
            placement: RegionPlacement::Top,
        });
    }
    Ok(events)
}

fn copy_and_finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    copies: &[Copy<'_>],
) -> MagicOutcome {
    match created(engine, copies) {
        Ok(events) => commit(engine, meta, object, true, events),
        Err(error) => faulted(error),
    }
}

/// Put the copy of the controller on the stack and ask the next question.
fn copy_and_ask(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    own: &Copy<'_>,
    player: PlayerId,
    stage: InFlightStage,
) -> MagicOutcome {
    let events = match created(engine, std::slice::from_ref(own)) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    let mut prefix = BoundaryPlan::default();
    if !engine.rules_query().is_resolving_object(object) {
        prefix.before.push(start_resolving(engine, object));
    }
    prefix.before.extend(events);
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    engine.in_flight = None;
    engine.commit_resolution_pause_initial(
        meta,
        RulesSource::Object(reference),
        initial_mutations(prefix),
        ResolutionDecision {
            subject: InFlightSubject::ResolutionAbility(object),
            player,
            stage,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}

/// Whether what stands above the resolving `object` is the copy that this
/// resolution has made already, which an independent root must accept.
pub(super) fn proves_own_copy(engine: &MagicEngine, object: ObjectId, above: &[ObjectId]) -> bool {
    let Some(ability) = engine.rules_query().resolution_ability(object) else {
        return false;
    };
    let demonstrates = engine
        .pack
        .catalog()
        .program(ability.program)
        .is_some_and(|program| {
            program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::DemonstrateCopy))
        });
    let [copy] = above else {
        return false;
    };
    demonstrates
        && engine.state.objects().get(*copy).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Spell(spell)
                if spell.controller == ability.controller
                    && matches!(spell.cast_via, CastMethod::Copy))
        })
}
