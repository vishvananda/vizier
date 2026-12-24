//! A resolving spell that copies itself (rules 707.10 and 608.2c).
//!
//! The copy is the last instruction of the spell. The effects before it are
//! already part of the state, so the choice of the new targets does not
//! evaluate the program again: the copy and its controller are all that it
//! needs.
//!
//! Work: linear in the targets that the spell offers.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Capability};

use super::command::{InitialPlan, ResolutionAnswers, ResolutionDecision, faulted};
use super::copy_spell::{CopyContext, context_for_source, created_copies};
use super::evaluator::ProgramEffect;
use super::in_flight::{InFlightStage, InFlightSubject};
use super::resolution_evaluation::Step;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, ProgramEvaluation, RulesSource};

/// Whether the object is a spell whose program copies itself.
pub(super) fn holds(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(ObjectRole::Spell(spell)) =
        engine.state.objects().get(object).map(|value| &value.role)
    else {
        return false;
    };
    engine
        .pack
        .verified_program(spell.program)
        .is_some_and(|(program, _)| {
            program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::CopyResolvingSpell))
        })
}

/// The one copy that `copier` controls, with the targets that it can take.
pub(super) fn context(
    engine: &MagicEngine,
    object: ObjectId,
    copier: PlayerId,
) -> Option<CopyContext> {
    context_for_source(engine, copier, &ObjectReference::Live(object), 1, false)
}

/// What the evaluator does when it reaches the copy.
pub(super) enum Reached {
    /// The copier chooses the new targets first.
    Ask(Box<Step>),
    /// The copy has no target to choose.
    Make(Vec<MagicEventKind>),
}

/// `None` if these effects are not the copy of a resolving spell.
///
/// The cursor yields at the copy effect, before it reaches the end of the
/// program. The compiler admits no instruction after the copy, so a choice of
/// targets does not resume the cursor.
pub(super) fn reached(
    view: &MagicEngine,
    object: ObjectId,
    effects: &[ProgramEffect],
) -> Result<Option<Reached>, EngineFault> {
    let [ProgramEffect::CopyResolvingSpell { copier }] = effects else {
        return Ok(None);
    };
    let copier = *copier;
    let copy = context(view, object, copier).ok_or(EngineFault::ProgramEvaluation)?;
    if copy.groups.is_empty() {
        return created_copies(view, &copy, None).map(|created| Some(Reached::Make(created)));
    }
    Ok(Some(Reached::Ask(Box::new(Step {
        state: view.state.clone(),
        initial: InitialPlan::default(),
        events: Vec::new(),
        decision: Some((
            copier,
            InFlightStage::Targets {
                groups: copy.groups,
                choices: copy.base_choices,
            },
        )),
        pending: None,
        complete: false,
        work_required: None,
    }))))
}

/// Ask the copier for the new targets, after the effects of this command that
/// are not yet committed. The evaluation has ended.
pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    initial: InitialPlan,
    player: PlayerId,
    stage: InFlightStage,
) -> MagicOutcome {
    if initial.mutations.is_empty()
        && let InFlightStage::Targets { groups, choices } = stage
    {
        return engine.suspend_spell_resolution_for_targets(meta, object, player, groups, choices);
    }
    if !matches!(stage, InFlightStage::Targets { .. }) {
        return faulted(EngineFault::DecisionRouting);
    }
    engine.commit_resolution_pause_initial(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        initial,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(object),
            player,
            stage,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None::<ProgramEvaluation>,
            answers: ResolutionAnswers::default(),
        },
    )
}
