//! The typed cascade procedure. Its exile set lives in the resolving ability's
//! ordered object choices, so every announcement decision retains incarnation IDs.
use super::command::{
    InitialMutation, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted,
};
use super::in_flight::{InFlightStage, InFlightSubject};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, MagicEventKind, ObjectReference, RulesSource, StackAbilityState, ZoneKind,
};
use vizier_core::ObjectId;

#[path = "cascade_cast.rs"]
mod casting;
#[path = "cascade_context.rs"]
mod context;
#[path = "cascade_discover.rs"]
mod discover;
#[cfg(test)]
#[path = "cascade_discover_tests.rs"]
mod discover_tests;
#[path = "cascade_faces.rs"]
mod faces;
#[path = "cascade_plan.rs"]
mod plan;
#[cfg(test)]
#[path = "cascade_tests.rs"]
mod tests;
pub(super) use casting::{
    cast_context, controller as cast_controller, finish_cast_plan, is_free_cast,
    selected_face_allowed,
};
#[cfg(test)]
pub(super) use discover_tests::{
    discover_casts_equal_value_or_puts_the_hit_in_hand_after_checkpoint,
    discover_uncastable_hit_goes_to_hand_and_a_missing_ability_does_nothing,
};
pub(super) use faces::{
    expected_modes as expected_face_modes, finish as finish_face, labels as face_labels,
};
#[cfg(test)]
pub(super) use tests::{
    cascade_choice_roundtrips_and_casts_for_free_with_recorded_random_bottom,
    cascade_limits_the_selected_face_and_preserves_its_choice,
};
pub(super) const CASCADE_CAST: crate::state::RuleTag = crate::state::RuleTag(70_285);

fn ability(engine: &MagicEngine, object: ObjectId) -> Option<context::Context<'_>> {
    let ability = context::load(engine, object)?;
    let (program, _) = engine.pack.verified_program(ability.program)?;
    (matches!(program.operations.as_slice(), [vizier_rules::Operation::ApplyAction {
        kind: vizier_rules::ActionKind::Cascade, inputs, .. }, vizier_rules::Operation::Return]
        if inputs.is_empty() && ability.spell.is_none())
        || discover::limit(engine, &ability).is_some()
        || super::energy_cast::is_procedure(engine, ability.program))
    .then_some(ability)
}

fn mana_limit(engine: &MagicEngine, ability: &context::Context<'_>) -> Option<i64> {
    if super::energy_cast::is_procedure(engine, ability.program) {
        return Some(i64::MAX);
    }
    if let Some(limit) = discover::limit(engine, ability) {
        return Some(limit);
    }
    engine
        .rules_query()
        .object_reference_mana_value(&ability.source)
        .map(vizier_core::CheckedI64::get)
}

fn value_allowed(engine: &MagicEngine, ability: &context::Context<'_>, value: i64) -> bool {
    if super::energy_cast::is_procedure(engine, ability.program) {
        return value >= 0;
    }
    mana_limit(engine, ability).is_some_and(|limit| {
        if discover::limit(engine, ability).is_some() {
            value <= limit
        } else {
            value < limit
        }
    })
}

pub(super) fn current_candidates(engine: &MagicEngine, object: ObjectId) -> Option<Vec<ObjectId>> {
    let ability = ability(engine, object)?;
    engine
        .rules_query()
        .is_resolving_object(object)
        .then_some(())?;
    let last = ability
        .choices
        .ordered_objects
        .last()
        .and_then(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        });
    let candidates = last
        .filter(|card| {
            engine
                .state
                .active_object(*card)
                .is_some_and(|state| state.location == engine.location(ZoneKind::Exile, None))
                && engine.card_definition(*card).is_some_and(|id| {
                    !engine.pack.is_land(id)
                        && engine.card_casting_restrictions_allow(ability.controller, id, None)
                        && engine.original_expansion_action_allowed(id).ok() == Some(true)
                })
                && engine
                    .rules_query()
                    .object_reference_mana_value(&ObjectReference::Live(*card))
                    .is_some_and(|value| value_allowed(engine, &ability, value.get()))
                && faces::has_completion(engine, *card, ability.controller)
        })
        .into_iter()
        .collect();
    Some(candidates)
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    _source: &StackAbilityState,
) -> MagicOutcome {
    resolve_object(engine, meta, object)
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    effects: &[super::evaluator::ProgramEffect],
) -> Option<MagicOutcome> {
    let context = ability(engine, object)?;
    context.spell?;
    let [super::evaluator::ProgramEffect::ResolveDiscover { player, limit }] = effects else {
        return None;
    };
    (*player == context.controller && Some(*limit) == discover::limit(engine, &context))
        .then(|| resolve_object(engine, meta, object))
}

fn resolve_object(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    let Some(source) = ability(engine, object) else {
        return faulted(EngineFault::StackObject);
    };
    let controller = source.controller;
    match exile_prefix(engine, CauseRef::Command(meta.command_id), object, &source) {
        Ok((view, mut initial)) => {
            let candidates = current_candidates(&view, object).unwrap_or_default();
            if candidates.is_empty() {
                let cleanup = match plan::cleanup(&view, object, None) {
                    Ok(value) => value,
                    Err(error) => return faulted(error),
                };
                initial.mutations.extend(cleanup.mutations);
                return engine.commit_prepared_initial(
                    meta,
                    RulesSource::Object(ObjectReference::Live(object)),
                    initial,
                    Some(engine.priority_starter()),
                );
            }
            engine.commit_resolution_pause_initial(
                meta,
                RulesSource::Object(ObjectReference::Live(object)),
                initial,
                ResolutionDecision {
                    subject: InFlightSubject::ResolutionAbility(object),
                    player: controller,
                    stage: InFlightStage::ObjectChoice {
                        candidates,
                        chosen: Vec::new(),
                    },
                    mana_abilities: Vec::new(),
                    special_mana: Vec::new(),
                    evaluation: None,
                    answers: ResolutionAnswers::default(),
                },
            )
        }
        Err(error) => faulted(error),
    }
}

pub(super) fn exile_evaluated(
    engine: &MagicEngine,
    cause: CauseRef,
    object: ObjectId,
) -> Result<(MagicEngine, InitialPlan), EngineFault> {
    let source = ability(engine, object).ok_or(EngineFault::ProgramEvaluation)?;
    exile_prefix(engine, cause, object, &source)
}

pub(super) fn discovered_mana_value(
    engine: &MagicEngine,
    object: ObjectId,
    limit: i64,
) -> Result<Option<i64>, EngineFault> {
    // A completed cast has already released its announcement cursor. The
    // resolving object's public choices and the bound limit remain authoritative.
    let source = context::load(engine, object).ok_or(EngineFault::InvalidInFlightCursor)?;
    Ok(discover::hit(engine, &source, limit).map(|(_, value)| value))
}

pub(super) fn cleanup_evaluated(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<InitialPlan, EngineFault> {
    plan::cleanup(engine, object, None)
}

fn exile_prefix(
    engine: &MagicEngine,
    cause: CauseRef,
    object: ObjectId,
    source: &context::Context<'_>,
) -> Result<(MagicEngine, InitialPlan), EngineFault> {
    mana_limit(engine, source).ok_or(EngineFault::ProgramEvaluation)?;
    let mut view = engine.clone();
    let mut initial = InitialPlan::default();
    if !engine.rules_query().is_resolving_object(object) {
        let start = InitialMutation::Events(vec![super::resolve::start_resolving(engine, object)]);
        stage(&mut view, cause, object, start.clone())?;
        initial.mutations.push(start);
    }
    let library = engine.location(ZoneKind::Library, Some(source.controller));
    let exile = engine.location(ZoneKind::Exile, None);
    let mut exiled = Vec::new();
    while let Some(card) = view.objects_in(library).last().copied() {
        let request = super::zone_move::plan(
            view.rules_query(),
            &crate::state::TargetRef::Object(card),
            exile,
            source.controller,
        )?
        .ok_or(EngineFault::ZoneChange)?;
        let mutation = InitialMutation::ZoneChanges(vec![request]);
        stage(&mut view, cause, object, mutation.clone())?;
        initial.mutations.push(mutation);
        let Some(moved) = view
            .objects_in(exile)
            .iter()
            .copied()
            .find(|id| id.slot == card.slot)
        else {
            continue;
        };
        exiled.push(ObjectReference::Live(moved));
        let definition = view
            .card_definition(moved)
            .ok_or(EngineFault::SpellDefinition)?;
        if !view.pack.is_land(definition)
            && view
                .rules_query()
                .object_reference_mana_value(&ObjectReference::Live(moved))
                .is_some_and(|value| value_allowed(&view, source, value.get()))
        {
            break;
        }
    }
    if !exiled.is_empty() {
        let before = source.choices.clone();
        let mut after = before.clone();
        after.ordered_objects = exiled;
        let choices = InitialMutation::Events(vec![MagicEventKind::StackChoicesChanged {
            object,
            before: Box::new(before),
            after: Box::new(after),
        }]);
        stage(&mut view, cause, object, choices.clone())?;
        initial.mutations.push(choices);
    }
    Ok((view, initial))
}

fn stage(
    view: &mut MagicEngine,
    cause: CauseRef,
    object: ObjectId,
    mutation: InitialMutation,
) -> Result<(), EngineFault> {
    let (state, _) = view.preview_initial_mutations(
        &view.state,
        RulesSource::Object(ObjectReference::Live(object)),
        cause,
        vec![mutation],
    )?;
    view.state = state;
    Ok(())
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    mut meta: MagicCommandMeta,
    object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    if let Some(card) = selected {
        // Exiling the prefix can commit a revision before the casting
        // announcement opens. Its new cursor fences the current state.
        meta.base_revision = engine.state.revision;
        if let Some(request) = super::resolution_evaluation::discover_instruction(engine) {
            meta.player = request.player;
            meta.actor = vizier_core::ActorId(u64::from(request.player.0));
        }
        if !current_candidates(engine, object).is_some_and(|cards| cards.contains(&card)) {
            return super::command::rejected(super::CommandRejection::IllegalObjectDecision);
        }
        if let Some(evaluation) = super::resolution_evaluation::discover_evaluation(engine) {
            let mut cursor = match super::in_flight::InFlightAction::for_payment_cast(
                &engine.state,
                meta,
                card,
                crate::state::StackChoices::default(),
            ) {
                Ok(cursor) => cursor,
                Err(error) => return faulted(error),
            };
            cursor.evaluation = Some(evaluation);
            cursor.refresh_hash();
            engine.in_flight = Some(cursor);
        }
        return faces::begin(engine, meta, card);
    }
    let initial = match plan::cleanup(engine, object, None) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    if let Some(evaluation) = super::resolution_evaluation::discover_evaluation(engine) {
        return super::resolution_evaluation::resume_discover(
            engine, meta, object, evaluation, initial,
        );
    }
    engine.commit_prepared_initial(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        initial,
        Some(engine.priority_starter()),
    )
}

pub(super) fn decision_player(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<vizier_core::PlayerId> {
    Some(ability(engine, object)?.controller)
}
