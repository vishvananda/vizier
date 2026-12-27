//! Reserve the lands each player pays for, then pay and destroy the unpaid set.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::{BoundaryPlan, MagicEngine, MagicOutcome, PaymentContext, Phase, ProgramEffect};
use crate::game::command::{ResolutionAnswers, ResolutionDecision, faulted};
use crate::game::in_flight::{InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicCommand, MagicCommandMeta, ObjectGroupChoiceKind};
use crate::state::{MagicEventKind, ObjectReference, RulesSource};

type Offer = (PlayerId, ObjectGroupChoiceSpec);

struct Allocation {
    next: Option<Offer>,
    context: PaymentContext,
    payments: Vec<MagicEventKind>,
    answered: Vec<PlayerId>,
}

fn action(engine: &MagicEngine, object: ObjectId) -> Option<(Vec<ObjectReference>, i64, bool)> {
    let query = engine.rules_query();
    let spell = query.stack_spell(object)?;
    let ability = query.spell_ability(object)?;
    let (program, verification) = query.pack.verified_program(spell.program)?;
    let parameters = crate::game::resolve::spell_program_inputs(
        program,
        ability,
        &spell.choices,
        spell.controller,
    )?;
    let effects = crate::game::evaluator::evaluate_verified(
        &crate::game::query::AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query,
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(object),
            variables: Some(&spell.choices.variables),
            settled: None,
        },
        query.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    let [
        ProgramEffect::LifePaymentProtectedObjectSet {
            objects,
            life,
            regeneration_allowed,
        },
    ] = effects.as_slice()
    else {
        return None;
    };
    Some((objects.clone(), *life, *regeneration_allowed))
}

fn plan(
    engine: &MagicEngine,
    spell: ObjectId,
    objects: &[ObjectReference],
    life: i64,
    regeneration_allowed: bool,
) -> Option<Allocation> {
    let price = u64::try_from(life).ok().filter(|price| *price > 0)?;
    let objects = objects
        .iter()
        .map(|object| match object {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return None;
    }
    let mut selection = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == InFlightSubject::ResolutionSpell(spell))
        .into_iter()
        .flat_map(|cursor| &cursor.object_group_selections);
    let mut reserved = BTreeSet::new();
    let mut answered = Vec::new();
    let mut payments = Vec::new();
    let mut next = None;
    for player in engine.players_in_apnap_order() {
        let before = engine.player(player)?.life;
        let candidates = objects
            .iter()
            .copied()
            .filter(|object| !reserved.contains(object))
            .collect::<Vec<_>>();
        let maximum = u64::try_from(before.get().max(0)).ok()? / price;
        let maximum = usize::try_from(maximum)
            .unwrap_or(usize::MAX)
            .min(candidates.len());
        if maximum == 0 {
            continue;
        }
        let spec = ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::CoordinatedLandSelection,
            minimum: 0,
            maximum: u32::try_from(maximum).ok()?,
            ordered: false,
            candidates,
        };
        let Some(answer) = selection.next() else {
            next = Some((player, spec));
            break;
        };
        if !spec.same_selection_domain(&answer.choice)
            || answer.objects.len() > maximum
            || answer
                .objects
                .iter()
                .any(|object| !spec.candidates.contains(object) || !reserved.insert(*object))
        {
            return None;
        }
        answered.push(player);
        if !answer.objects.is_empty() {
            payments.push(crate::game::life_paid_mana::payment_event(
                engine.state.active_game_id(),
                player,
                before,
                price.checked_mul(u64::try_from(answer.objects.len()).ok()?)?,
            ));
        }
    }
    if selection.next().is_some() {
        return None;
    }
    let unpaid = objects
        .iter()
        .enumerate()
        .filter_map(|(index, object)| (!reserved.contains(object)).then_some(index))
        .collect();
    Some(Allocation {
        next,
        payments,
        answered,
        context: PaymentContext {
            phase: Phase::Destruction,
            object_index: objects.len(),
            unpaid,
            objects,
            life,
            regeneration_allowed,
            players: Vec::new(),
            player_index: 0,
        },
    })
}

fn current(engine: &MagicEngine, spell: ObjectId) -> Option<Allocation> {
    let (objects, life, regeneration) = action(engine, spell)?;
    plan(engine, spell, &objects, life, regeneration)
}

pub(in crate::game) fn current_choice(engine: &MagicEngine, spell: ObjectId) -> Option<Offer> {
    current(engine, spell)?.next
}

pub(in crate::game) fn is_spell(engine: &MagicEngine, spell: ObjectId) -> bool {
    action(engine, spell).is_some()
}

pub(in crate::game) fn prior_players(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Option<Vec<PlayerId>> {
    Some(current(engine, spell)?.answered)
}

pub(in crate::game) fn after_departure(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Result<crate::game::concession::MultiplayerProgress, EngineFault> {
    use crate::game::command::BoundaryPreparation;
    use crate::game::concession::{MultiplayerProgress, ResolutionNext};
    let Allocation {
        next,
        context,
        payments,
        ..
    } = current(engine, spell).ok_or(EngineFault::InvalidInFlightChoices)?;
    if let Some((player, spec)) = next {
        return Ok(MultiplayerProgress::Group(player, spec));
    }
    let meta = engine
        .in_flight
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .meta;
    let mut plan = initial_plan(engine, spell, payments);
    let next = if let Some((player, candidates)) =
        super::stage_unpaid(&mut engine.clone(), meta, spell, &context, &mut plan, &[])?
    {
        let current = &engine
            .rules_query()
            .stack_spell(spell)
            .ok_or(EngineFault::StackObject)?
            .choices;
        let marked = super::marked_choices(current, &context);
        plan.middle
            .push(super::stack_choices_event(spell, current, &marked));
        ResolutionNext::Decision(Box::new(ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(spell),
            player,
            stage: InFlightStage::ObjectChoice {
                candidates,
                chosen: Vec::new(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        }))
    } else {
        plan = super::final_plan(engine, spell, plan)?;
        ResolutionNext::Complete(engine.priority_starter())
    };
    let BoundaryPreparation::Ready(plan) = engine.prepare_boundary_plan(plan)? else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    Ok(MultiplayerProgress::Prepared(plan, next))
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    crate::game::in_flight::resume_spell_object_group(engine, meta, command, current_choice)
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    objects: &[ObjectReference],
    regeneration: bool,
    life: i64,
) -> MagicOutcome {
    let Some(Allocation {
        next,
        context,
        payments,
        ..
    }) = plan(engine, spell, objects, life, regeneration)
    else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    if let Some((player, spec)) = next {
        if let Some(cursor) = engine.in_flight.as_mut() {
            if let Err(error) = cursor.continue_object_group_choice(player, spec) {
                return faulted(error);
            }
        } else {
            let source = RulesSource::Object(ObjectReference::Live(spell));
            let outcome = engine.commit_resolution_pause(
                meta,
                source,
                initial_plan(engine, spell, Vec::new()),
                ResolutionDecision {
                    subject: InFlightSubject::ResolutionSpell(spell),
                    player,
                    stage: InFlightStage::ObjectGroupChoice {
                        source: spec.source,
                        kind: spec.kind,
                        minimum: spec.minimum,
                        maximum: spec.maximum,
                        ordered: spec.ordered,
                        candidates: spec.candidates,
                    },
                    mana_abilities: Vec::new(),
                    special_mana: Vec::new(),
                    evaluation: None,
                    answers: ResolutionAnswers::default(),
                },
            );
            if !matches!(outcome, MagicOutcome::Committed(_)) {
                return outcome;
            }
        }
        return engine.pending_object_group_decision().map_or_else(
            || faulted(EngineFault::DecisionRouting),
            MagicOutcome::SuspendedObjectGroup,
        );
    }
    let plan = initial_plan(engine, spell, payments);
    let cursor = engine.in_flight.take();
    let outcome = super::finish_unpaid(engine, meta, spell, context, plan, Vec::new());
    if outcome.refused() {
        engine.in_flight = cursor;
    }
    outcome
}

fn initial_plan(
    engine: &MagicEngine,
    spell: ObjectId,
    payments: Vec<MagicEventKind>,
) -> BoundaryPlan {
    let before = if engine.rules_query().is_resolving_object(spell) {
        Vec::new()
    } else {
        vec![super::start_resolving(engine, spell)]
    };
    BoundaryPlan {
        before,
        middle: payments,
        ..BoundaryPlan::default()
    }
}
