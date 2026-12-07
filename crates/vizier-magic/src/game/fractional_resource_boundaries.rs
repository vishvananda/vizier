//! Commit each simultaneous resource step before opening the next choice.

use vizier_core::{ObjectId, PlayerId};

use super::{Progress, Stage, action, life_loss, plan};
use crate::game::command::{
    BoundaryPlan, BoundaryPreparation, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted,
    initial_mutations,
};
use crate::game::concession::ResolutionNext;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::resolve::{InstantResolutionEffects, start_resolving};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, MagicState, ObjectReference, RulesSource};

pub(super) fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let source = RulesSource::Object(ObjectReference::Live(object));
    let (initial, next) = match prepare(
        engine,
        meta,
        object,
        &source,
        engine.state.clone(),
        engine.in_flight.clone(),
    ) {
        Ok(prepared) => prepared,
        Err(error) => return faulted(error),
    };
    let cursor = engine.in_flight.take();
    let outcome = match next {
        ResolutionNext::Complete(player) => {
            engine.commit_prepared_initial(meta, source, initial, Some(player))
        }
        ResolutionNext::Decision(decision) => {
            engine.commit_resolution_pause_initial(meta, source, initial, *decision)
        }
    };
    if outcome.refused() {
        engine.in_flight = cursor;
        return outcome;
    }
    if matches!(outcome, MagicOutcome::Committed(_)) {
        if let Some(choice) = engine.pending_object_group_decision() {
            return MagicOutcome::SuspendedObjectGroup(choice);
        }
        if let Some(choice) = engine.pending_discard_placement_decision() {
            return MagicOutcome::SuspendedDiscardPlacement(choice);
        }
    }
    outcome
}

#[expect(
    clippy::large_enum_variant,
    reason = "An owned state avoids a heap allocation on each repeated resource transition"
)]
enum Step {
    Continue(MagicState, InitialPlan),
    Decision(Box<ResolutionDecision>),
    Complete(InitialPlan, PlayerId),
}

pub(in crate::game) fn prepare(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    source: &RulesSource,
    mut state: MagicState,
    mut cursor: Option<InFlightAction>,
) -> Result<(InitialPlan, ResolutionNext), EngineFault> {
    let cause = CauseRef::Command(meta.command_id);
    let mut initial = InitialPlan::default();
    loop {
        let step = engine.query_staged_state_with_cursor(state, cursor.clone(), |view| {
            let step = step(view, object)?;
            Ok::<_, EngineFault>(match step {
                BoundaryStep::Continue(next) => {
                    let (state, _) = view.preview_initial_mutations(
                        &view.state,
                        source.clone(),
                        cause,
                        next.mutations.clone(),
                    )?;
                    Step::Continue(state, next)
                }
                BoundaryStep::Decision(next) => Step::Decision(next),
                BoundaryStep::Complete(next) => Step::Complete(next, view.priority_starter()),
            })
        })?;
        match step {
            Step::Continue(staged, next) => {
                state = staged;
                initial.mutations.extend(next.mutations);
                // Every answer in the old cursor belongs to the completed step.
                cursor = None;
            }
            Step::Decision(next) => return Ok((initial, ResolutionNext::Decision(next))),
            Step::Complete(next, player) => {
                initial.mutations.extend(next.mutations);
                return Ok((initial, ResolutionNext::Complete(player)));
            }
        }
    }
}

enum BoundaryStep {
    Continue(InitialPlan),
    Decision(Box<ResolutionDecision>),
    Complete(InitialPlan),
}

fn step(engine: &MagicEngine, object: ObjectId) -> Result<BoundaryStep, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        let (players, divisor) = action(engine, object)?;
        let mut events = vec![start_resolving(engine, object)];
        events.extend(life_loss(engine, &players, divisor)?);
        return Ok(BoundaryStep::Continue(initial_mutations(BoundaryPlan {
            before: events,
            ..Default::default()
        })));
    }
    let (player, stage) = match plan(engine, object)? {
        Progress::Choice { player, spec, .. } => (
            player,
            InFlightStage::ObjectGroupChoice {
                source: spec.source,
                kind: spec.kind,
                minimum: spec.minimum,
                maximum: spec.maximum,
                ordered: spec.ordered,
                candidates: spec.candidates,
            },
        ),
        Progress::DiscardPlacement {
            player,
            source,
            cards,
        } => (
            player,
            InFlightStage::DiscardPlacementChoice {
                source: Some(source),
                cards,
            },
        ),
        Progress::Complete { stage, requests } => {
            let batches = vec![requests];
            let spell = engine
                .rules_query()
                .stack_spell(object)
                .ok_or(EngineFault::StackObject)?;
            let plan = if let Some(event) = stage.advance(object, spell) {
                BoundaryPlan {
                    before_zone_change_batches: batches,
                    after: vec![event],
                    ..Default::default()
                }
            } else {
                engine.instant_finish_plan(
                    object,
                    InstantResolutionEffects {
                        before_zone_change_batches: batches,
                        ..Default::default()
                    },
                    Vec::new(),
                )?
            };
            let BoundaryPreparation::Ready(plan) = engine.prepare_boundary_plan(plan)? else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            let initial = initial_mutations(*plan);
            return Ok(match stage {
                Stage::Hands | Stage::Creatures => BoundaryStep::Continue(initial),
                Stage::Lands => BoundaryStep::Complete(initial),
            });
        }
    };
    Ok(BoundaryStep::Decision(Box::new(ResolutionDecision {
        subject: InFlightSubject::ResolutionSpell(object),
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: engine
            .in_flight
            .as_ref()
            .map(ResolutionAnswers::from_cursor)
            .unwrap_or_default(),
    })))
}
