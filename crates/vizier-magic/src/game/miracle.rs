//! CR 702.94 linked casting instruction; only its revealed hand incarnation is eligible.
use super::command::{BoundaryPlan, faulted, rejected};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ObjectReference, ObjectRole, RulesSource, StackAbilityState, TypedValue, ZoneChangeRequest,
    ZoneKind,
};
use vizier_core::ObjectId;
use vizier_rules::ActionKind;
pub(super) const MIRACLE_CAST: crate::state::RuleTag = crate::state::RuleTag(70_294);
#[path = "miracle_draw.rs"]
pub(in crate::game) mod draw;
fn stack_ability(engine: &MagicEngine, object: ObjectId) -> Option<&StackAbilityState> {
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(object)?.role else {
        return None;
    };
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    super::program_action::contains(&program.operations, ActionKind::MiracleChoice)
        .then_some(ability)
}

fn candidate(engine: &MagicEngine, ability: &StackAbilityState) -> Option<ObjectId> {
    let [TypedValue::Object(ObjectReference::Live(card))] = ability.captured.as_slice() else {
        return None;
    };
    if ability.source != ObjectReference::Live(*card) {
        return None;
    }
    let state = engine.state.objects().get(*card)?;
    if state.location != engine.location(ZoneKind::Hand, Some(ability.owner))
        || engine.owner(*card) != Some(ability.owner)
    {
        return None;
    }
    let definition = engine.card_definition(*card)?;
    engine
        .pack
        .default_face(definition)?
        .miracle_cost
        .map(|_| *card)
}

pub(super) fn current_candidates(engine: &MagicEngine, object: ObjectId) -> Option<Vec<ObjectId>> {
    Some(vec![candidate(engine, stack_ability(engine, object)?)?])
}

pub(super) fn cast_source(
    engine: &MagicEngine,
    card: ObjectId,
    player: vizier_core::PlayerId,
) -> Option<ObjectId> {
    let object = engine.stack_objects().last().copied()?;
    if !engine.rules_query().is_resolving_object(object) {
        return None;
    }
    stack_ability(engine, object)
        .is_some_and(|ability| ability.owner == player && candidate(engine, ability) == Some(card))
        .then_some(object)
}

impl MagicEngine {
    /// The resolving instruction granting this exact revealed hand cast.
    /// Trusted checkpoint adapters use this after restoring the typed cursor.
    #[doc(hidden)]
    #[must_use]
    pub fn miracle_cast_instruction_source(&self, card: ObjectId) -> Option<ObjectId> {
        cast_source(self, card, self.owner(card)?)
    }
}

pub(super) fn cost_id(
    engine: &MagicEngine,
    card: ObjectId,
    player: vizier_core::PlayerId,
) -> Option<vizier_content_magic::CostExprId> {
    cast_source(engine, card, player)?;
    let definition = engine.card_definition(card)?;
    engine.pack.default_face(definition)?.miracle_cost
}

pub(super) fn augment_cast_plan(
    engine: &MagicEngine,
    card: ObjectId,
    player: vizier_core::PlayerId,
    plan: &mut BoundaryPlan,
) {
    let Some(source) = cast_source(engine, card, player) else {
        return;
    };
    if !engine.rules_query().is_resolving_object(source) {
        plan.before
            .insert(0, super::resolve::start_resolving(engine, source));
    }
    if let Some(batch) = plan.zone_change_batches.last_mut() {
        batch.push(ZoneChangeRequest::retire(source));
    }
    plan.after
        .insert(0, super::resolve::stop_resolving(engine, source));
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
) -> MagicOutcome {
    if stack_ability(engine, object).is_none() {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    let Some(card) = candidate(engine, ability) else {
        return finish_decline(engine, meta, object, None);
    };
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        BoundaryPlan {
            before: vec![super::resolve::start_resolving(engine, object)],
            ..BoundaryPlan::default()
        },
        super::command::ResolutionDecision {
            subject: super::in_flight::InFlightSubject::ResolutionAbility(object),
            player: ability.owner,
            stage: super::in_flight::InFlightStage::ObjectChoice {
                candidates: vec![card],
                chosen: Vec::new(),
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: super::command::ResolutionAnswers::default(),
        },
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        engine
            .pending_object_choice_decision()
            .map_or(outcome, MagicOutcome::SuspendedObjectChoice)
    } else {
        outcome
    }
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let card = stack_ability(engine, stack_object).and_then(|ability| candidate(engine, ability));
    if selected.is_some() && selected != card {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if let Some(card) = selected {
        return finish_cast(engine, meta, stack_object, card);
    }
    finish_decline(engine, meta, stack_object, card)
}

fn finish_decline(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    card: Option<ObjectId>,
) -> MagicOutcome {
    let requests = vec![ZoneChangeRequest::retire(stack_object)];
    let _ = card;
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            before: (!engine.rules_query().is_resolving_object(stack_object))
                .then(|| super::resolve::start_resolving(engine, stack_object))
                .into_iter()
                .collect(),
            zone_change_batches: vec![requests],
            after: vec![super::resolve::stop_resolving(engine, stack_object)],
            ..BoundaryPlan::default()
        },
        engine.priority_starter(),
    )
}

fn finish_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    card: ObjectId,
) -> MagicOutcome {
    if cast_source(engine, card, meta.player) != Some(stack_object) {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    engine.begin_miracle_cast(meta, card)
}
