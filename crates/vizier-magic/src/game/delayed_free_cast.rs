//! Optional casting during a delayed trigger's resolution, shared by suspend and rebound.
use super::command::{BoundaryPlan, rejected};
use super::{CommandRejection, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    ObjectReference, ObjectRole, RulesSource, TypedValue, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

fn source(engine: &MagicEngine, stack_object: ObjectId) -> Option<(ObjectId, PlayerId)> {
    if let Some(source) = super::cipher::casting::source(engine, stack_object) {
        return Some(source);
    }
    if let Some(source) = super::rebound::stack_source(engine, stack_object) {
        return Some(source);
    }
    let state = engine.state.objects().get(stack_object)?;
    let ObjectRole::StackAbility(ability) = &state.role else {
        return None;
    };
    if ability.captured.first() != Some(&TypedValue::Rule(super::suspend::LAST_REMOVED_RULE)) {
        return None;
    }
    let ObjectReference::Live(card) = ability.source else {
        return None;
    };
    Some((card, ability.controller))
}

pub(super) fn cast_context(
    engine: &MagicEngine,
    card: ObjectId,
    player: PlayerId,
) -> Option<ObjectId> {
    if !super::resolution_evaluation::draw_cast::normal_play(engine)
        && let Some(object) =
            super::resolution_evaluation::draw_cast::cast_context(engine, card, player)
    {
        return Some(object);
    }
    let stack_object = *engine.stack_objects().last()?;
    let (source, controller) = source(engine, stack_object)?;
    let authorized = engine.active_flow().stack.live_resolving() == Some(stack_object)
        || engine.in_flight.as_ref().is_some_and(|cursor| {
            cursor.decision_player == player
                && (matches!(cursor.subject,
                    super::in_flight::InFlightSubject::ResolutionAbility(object) if object == stack_object)
                    || matches!(cursor.subject,
                        super::in_flight::InFlightSubject::Cast(object)
                        | super::in_flight::InFlightSubject::CastBack(object) if object == card))
        });
    (authorized
        && source == card
        && controller == player
        && engine.state.active_object(card)?.location == engine.location(ZoneKind::Exile, None))
    .then_some(stack_object)
}

/// Whether a cast of the card pays no mana cost. An instruction can offer a
/// card that another player owns to its player (rule 608.2g).
pub(super) fn waives_mana_cost(engine: &MagicEngine, card: ObjectId, owner: PlayerId) -> bool {
    use super::resolution_evaluation::draw_cast;
    cast_context(engine, card, owner).is_some()
        || (!draw_cast::normal_play(engine)
            && draw_cast::request_player(engine)
                .is_some_and(|player| draw_cast::cast_context(engine, card, player).is_some()))
}

pub(super) fn is_free_cast(engine: &MagicEngine, card: ObjectId) -> bool {
    if super::resolution_evaluation::draw_cast::request_player(engine)
        .is_some_and(|player| cast_context(engine, card, player).is_some())
    {
        return true;
    }
    engine
        .stack_objects()
        .last()
        .and_then(|stack| source(engine, *stack))
        .is_some_and(|(_, player)| cast_context(engine, card, player).is_some())
}

/// The instructed caster can differ from the player whose pass began resolution.
pub(super) fn cast_meta(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
    meta: MagicCommandMeta,
) -> (MagicCommandMeta, MagicCommandMeta) {
    let Some(player) = casting_player(engine, subject) else {
        return (meta, meta);
    };
    let transaction = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject == subject)
        .map_or(meta, |cursor| cursor.meta);
    (
        transaction,
        MagicCommandMeta {
            player,
            ..transaction
        },
    )
}

pub(super) fn casting_player(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<PlayerId> {
    let (super::in_flight::InFlightSubject::Cast(card)
    | super::in_flight::InFlightSubject::CastBack(card)) = subject
    else {
        return None;
    };
    if let Some(player) = super::resolution_evaluation::draw_cast::request_player(engine) {
        return super::resolution_evaluation::draw_cast::cast_context(engine, card, player)
            .map(|_| player);
    }
    let (_, player) = source(engine, *engine.stack_objects().last()?)?;
    cast_context(engine, card, player).map(|_| player)
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ObjectId>> {
    if let Some(candidates) =
        super::resolution_evaluation::draw_cast::current_candidates(engine, stack_object)
    {
        return Some(candidates);
    }
    let Some((card, player)) = source(engine, stack_object) else {
        return super::rebound::is_stack_ability(engine, stack_object).then(Vec::new);
    };
    let can_cast = engine
        .state
        .active_object(card)
        .is_some_and(|state| state.location == engine.location(ZoneKind::Exile, None))
        && engine.card_definition(card).is_some_and(|definition| {
            !engine.pack.is_land(definition)
                && engine.card_casting_restrictions_allow(player, definition, None)
                && engine.original_expansion_action_allowed(definition).ok() == Some(true)
                && cast_has_completion(engine, card, player)
        });
    Some(if can_cast { vec![card] } else { Vec::new() })
}

pub(super) fn cast_has_completion(engine: &MagicEngine, card: ObjectId, player: PlayerId) -> bool {
    // Candidate admission queries the costs in a hypothetical resolving context.
    // The live queued trigger itself never grants casting authority.
    let mut prospective = engine.clone();
    let Some(stack) = engine.stack_objects().last().copied() else {
        return false;
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        actor: vizier_core::ActorId(0),
        command_id: vizier_core::ClientCommandId(0),
        player,
        base_revision: engine.state.revision,
        origin: super::CommandOrigin::Player,
    };
    let Ok(mut cursor) = super::in_flight::InFlightAction::for_resolution_object_choice(
        &prospective.state,
        meta,
        stack,
        player,
        vec![card],
    ) else {
        return false;
    };
    if super::resolution_evaluation::draw_cast::request_player(engine).is_some() {
        cursor.evaluation = engine
            .in_flight
            .as_ref()
            .and_then(|cursor| cursor.evaluation.clone());
    }
    prospective.in_flight = Some(cursor);
    let engine = &prospective;
    let subject = super::in_flight::InFlightSubject::Cast(card);
    let choices = crate::state::StackChoices::default();
    if engine.subject_has_variable_cost(subject) {
        if !engine
            .payable_variable_range(player, subject)
            .is_ok_and(|range| range.is_some())
        {
            return false;
        }
    } else if !engine.additional_costs_have_completion(player, subject, &choices) {
        return false;
    }
    let modal = engine
        .spell_ability(card)
        .is_some_and(|ability| ability.mode_choice.is_some());
    if modal {
        engine.modal_ability_has_completion(subject)
            && (!super::spree::has_cost(engine, subject)
                || engine.subject_can_pay(player, subject, &choices))
    } else {
        super::actions::target_groups_have_completion(
            &engine.legal_target_groups_for_subject(subject),
        )
    }
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
) -> Option<MagicOutcome> {
    if let Some(outcome) = super::cipher::casting::begin(engine, meta, stack_object) {
        return Some(outcome);
    }
    let candidates = current_candidates(engine, stack_object)?;
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    let player = ability.controller;
    Some(if candidates.is_empty() {
        finish(engine, meta, stack_object, None)
    } else {
        engine.suspend_resolution_for_object_choice(meta, stack_object, player, candidates)
    })
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    if super::resolution_evaluation::draw_cast::instruction(engine).is_some() {
        return super::resolution_evaluation::draw_cast::finish(
            engine,
            meta,
            stack_object,
            selected,
        );
    }
    if let Some(card) = selected {
        if current_candidates(engine, stack_object).as_deref() != Some(&[card]) {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        if let Some(cursor) = engine.in_flight.as_mut() {
            cursor.subject = super::in_flight::InFlightSubject::Cast(card);
            cursor.stage =
                super::in_flight::InFlightStage::Payment(crate::state::StackChoices::default());
            cursor.refresh_hash();
        }
        return engine.begin_cast_with_face_choice(
            meta,
            card,
            crate::state::StackChoices::default(),
        );
    }
    engine.in_flight = None;
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            before: (engine.active_flow().stack.live_resolving() != Some(stack_object))
                .then(|| super::resolve::start_resolving(engine, stack_object))
                .into_iter()
                .collect(),
            zone_change_batches: vec![
                super::cipher::casting::copy_source(engine, stack_object)
                    .into_iter()
                    .map(ZoneChangeRequest::retire)
                    .chain([ZoneChangeRequest::retire(stack_object)])
                    .collect(),
            ],
            after: vec![super::resolve::stop_resolving(engine, stack_object)],
            ..Default::default()
        },
        engine.priority_starter(),
    )
}

pub(super) fn finish_cast_plan(
    engine: &MagicEngine,
    stack_object: ObjectId,
    prepared: &mut super::controlled_play::PreparedCast,
) {
    if super::resolution_evaluation::draw_cast::instruction(engine).is_some() {
        return;
    }
    if engine.active_flow().stack.live_resolving() != Some(stack_object) {
        prepared
            .plan
            .before
            .insert(0, super::resolve::start_resolving(engine, stack_object));
    }
    prepared
        .plan
        .zone_change_batches
        .last_mut()
        .expect("suspend spell move")
        .insert(0, ZoneChangeRequest::retire(stack_object));
    prepared
        .plan
        .after
        .push(super::resolve::stop_resolving(engine, stack_object));
    prepared.source = RulesSource::Rule(
        if super::cipher::casting::source(engine, stack_object).is_some() {
            super::cipher::CIPHER_CAST
        } else if super::rebound::stack_source(engine, stack_object).is_some() {
            super::rebound::REBOUND_CAST
        } else {
            super::suspend::SUSPEND_CAST
        },
    );
    prepared.priority_holder = engine.priority_starter();
    prepared.state_based = true;
}
