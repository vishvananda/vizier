//! Runtime for a typed draw/choose/pay-life-or-put-on-top action.

use std::collections::BTreeSet;

use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, rejected};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::query::RulesQuery;
use super::resolve::start_resolving;
use super::{
    CommandRejection, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    ObjectGroupChoiceKind,
};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RulesSource, StackAbilityState, StackChoices,
    TargetRef, ZoneChangeRequest, ZoneKind,
};

#[path = "draw_choose_cards_pay_life_queue.rs"]
mod queue;
pub(super) use queue::{payment_life, payment_queue, restore_payment_queue};

#[derive(Clone, Copy)]
struct ActionChoice {
    player: PlayerId,
    draw_count: i64,
    choose_count: i64,
    life_cost: i64,
}

pub(super) fn is_ability(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    let Some(object) = engine.state.objects().get(stack_object) else {
        return false;
    };
    let ObjectRole::StackAbility(ability) = &object.role else {
        return false;
    };
    engine
        .pack
        .catalog()
        .program(ability.program)
        .is_some_and(|program| {
            super::program_action::contains(
                &program.operations,
                ActionKind::ThisTurnDrawnCardsLifeSettlement,
            )
        })
}

pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.subject,
            InFlightSubject::ResolutionAbility(object)
                if is_ability(engine, object)
                    && matches!(
                        cursor.stage,
                        InFlightStage::ObjectGroupChoice { .. } | InFlightStage::Payment(_)
                    )
        )
    })
}

pub(super) fn pays_life_on_resolution(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(subject, InFlightSubject::ResolutionAbility(object) if pending(engine)
        && matches!(
            engine.in_flight.as_ref().map(|cursor| &cursor.stage),
            Some(InFlightStage::Payment(_))
        )
        && is_ability(engine, object))
}

pub(super) fn resolve_if_matching(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [
        ProgramEffect::CoreAction(CoreActionEffect::ThisTurnDrawnCardsLifeSettlement {
            player,
            draw_count,
            choose_count,
            life_cost,
        }),
    ] = effects
    else {
        return None;
    };
    Some(begin(
        engine,
        meta,
        stack_object,
        ability,
        ActionChoice {
            player: *player,
            draw_count: *draw_count,
            choose_count: *choose_count,
            life_cost: *life_cost,
        },
    ))
}

fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    choice: ActionChoice,
) -> MagicOutcome {
    if choice.player != ability.controller
        || choice.draw_count <= 0
        || choice.choose_count < 0
        || choice.life_cost <= 0
    {
        return faulted(super::EngineFault::ProgramEvaluation);
    }
    let before_hand = hand_candidates(engine.rules_query(), choice.player)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let drawn_before = cards_drawn_this_turn(engine, choice.player);
    let plan = BoundaryPlan {
        before: vec![start_resolving(engine, stack_object)],
        draws: vec![super::draw::DrawInstruction {
            player: choice.player,
            count: choice.draw_count,
            observation: None,
        }],
        ..BoundaryPlan::default()
    };
    let Ok(preview) = engine.preview_boundary_prefix(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        plan.clone(),
    ) else {
        return faulted(super::EngineFault::ProgramEvaluation);
    };
    let query = engine.query_environment().query(&preview);
    let mut candidates = hand_candidates(query, choice.player);
    candidates.retain(|object| drawn_before.contains(object) || !before_hand.contains(object));
    let required = usize::try_from(choice.choose_count)
        .ok()
        .map_or(usize::MAX, |count| count.min(candidates.len()));
    let Ok(required) = u32::try_from(required) else {
        return faulted(super::EngineFault::ProgramEvaluation);
    };
    if required == 0 {
        return super::triggers::finish_ability_object_choice_with_draws(
            engine,
            meta,
            stack_object,
            plan.draws,
            Vec::new(),
            Vec::new(),
        );
    }
    let decision = ResolutionDecision {
        subject: InFlightSubject::ResolutionAbility(stack_object),
        player: choice.player,
        stage: InFlightStage::ObjectGroupChoice {
            source: Some(stack_object),
            kind: ObjectGroupChoiceKind::CleanupDiscard,
            minimum: required,
            maximum: required,
            ordered: true,
            candidates,
        },
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: ResolutionAnswers::default(),
    };
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        plan,
        decision,
    );
    if matches!(outcome, MagicOutcome::Committed(_)) {
        MagicOutcome::SuspendedObjectGroup(
            engine
                .pending_object_group_decision()
                .expect("stored draw choice projects"),
        )
    } else {
        outcome
    }
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionAbility(stack_object)
        || !is_ability(engine, stack_object)
    {
        return None;
    }
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return None;
    };
    Some((
        cursor.decision_player,
        ObjectGroupChoiceSpec {
            source: *source,
            kind: *kind,
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.clone(),
        },
    ))
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    pending(engine).then(|| engine.in_flight.take()).flatten()
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        objects,
    } = command
    else {
        return faulted(super::EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightSubject::ResolutionAbility(stack_object) = cursor.subject else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some((player, expected)) = current_choice(engine, stack_object) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let stage_matches = matches!(
        &cursor.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if *source == expected.source
            && *kind == expected.kind
            && *minimum == expected.minimum
            && *maximum == expected.maximum
            && *ordered == expected.ordered
            && *candidates == expected.candidates
    );
    if !stage_matches
        || !cursor.matches_resume_meta(meta)
        || player != meta.player
        || cursor.decision_player != meta.player
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine.in_flight.take().expect("validated draw choice");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    if let Err(error) = cursor.begin_payment(StackChoices::default()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    let outcome = engine.pending_payment().map_or_else(
        || faulted(super::EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    );
    engine.record_resumed_outcome(key, meta, command.clone(), outcome)
}

pub(super) fn payment_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    choice: &ManaPaymentChoice,
) -> Option<MagicOutcome> {
    let (subject, decision_player) = engine
        .in_flight
        .as_ref()
        .map(|cursor| (cursor.subject, cursor.decision_player))?;
    let InFlightSubject::ResolutionAbility(stack_object) = subject else {
        return None;
    };
    if !pays_life_on_resolution(engine, subject) {
        return None;
    }
    let Some(action) = action_choice(engine.rules_query(), stack_object) else {
        return Some(faulted(super::EngineFault::InvalidInFlightChoices));
    };
    if action.player != decision_player {
        return Some(rejected(CommandRejection::IllegalPaymentDecision));
    }
    let Some(card) = queued_card(engine) else {
        return Some(faulted(super::EngineFault::InvalidInFlightChoices));
    };
    // A portable whole payment has no mana resources for this life-only cost.
    // Keep the actual affordability check in this production owner.
    let choice = if matches!(choice, ManaPaymentChoice::Pay(selection)
        if selection == &crate::PaymentSelection::default())
    {
        &ManaPaymentChoice::PayLife
    } else {
        choice
    };
    match choice {
        ManaPaymentChoice::PayLife | ManaPaymentChoice::AutoPay { .. } => {
            let Ok(cost) = u64::try_from(action.life_cost) else {
                return Some(faulted(super::EngineFault::InvalidInFlightChoices));
            };
            if !super::life_paid_mana::can_pay_life(engine.rules_query(), decision_player, cost) {
                return Some(rejected(CommandRejection::CannotPay));
            }
            let Some(before) = engine.player(decision_player).map(|player| player.life) else {
                return Some(rejected(CommandRejection::UnknownPlayer));
            };
            let after = before
                .checked_sub(CheckedI64::new(action.life_cost))
                .expect("affordable life payment");
            Some(advance(
                engine,
                meta,
                stack_object,
                Some(MagicEventKind::LifeChanged {
                    game: engine.state.active_game_id(),
                    player: decision_player,
                    before,
                    after,
                }),
                None,
            ))
        }
        ManaPaymentChoice::Cancel => {
            let destination = engine.location(ZoneKind::Library, Some(decision_player));
            let request = match super::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(card),
                destination,
                decision_player,
            ) {
                Ok(Some(request)) => request,
                Ok(None) => return Some(faulted(super::EngineFault::InvalidInFlightChoices)),
                Err(error) => return Some(faulted(error)),
            };
            Some(advance(engine, meta, stack_object, None, Some(request)))
        }
        ManaPaymentChoice::Assist { .. }
        | ManaPaymentChoice::Contribute { .. }
        | ManaPaymentChoice::Splice { .. }
        | ManaPaymentChoice::Teamwork
        | ManaPaymentChoice::Bargain
        | ManaPaymentChoice::Replicate { .. }
        | ManaPaymentChoice::Kick
        | ManaPaymentChoice::KickSecond
        | ManaPaymentChoice::Buyback
        | ManaPaymentChoice::Pay(_) => Some(rejected(CommandRejection::CannotPay)),
    }
}

fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    life_change: Option<MagicEventKind>,
    request: Option<ZoneChangeRequest>,
) -> MagicOutcome {
    let Some(mut cursor) = engine.in_flight.take() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    if cursor.subject != InFlightSubject::ResolutionAbility(stack_object)
        || !cursor.matches_resume_meta(meta)
        || !matches!(cursor.stage, InFlightStage::Payment(_))
    {
        engine.in_flight = Some(cursor);
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(selection) = cursor.object_group_selections.last_mut() else {
        engine.in_flight = Some(cursor);
        return faulted(super::EngineFault::InvalidInFlightChoices);
    };
    if selection.objects.is_empty() {
        engine.in_flight = Some(cursor);
        return faulted(super::EngineFault::InvalidInFlightChoices);
    }
    selection.objects.remove(0);
    if selection.objects.is_empty() {
        return finish(engine, meta, stack_object, life_change, request);
    }
    let transaction_meta = cursor.meta;
    let decision = ResolutionDecision {
        subject: cursor.subject,
        player: cursor.decision_player,
        stage: InFlightStage::Payment(StackChoices::default()),
        mana_abilities: cursor.activated_mana_abilities.clone(),
        special_mana: cursor.activated_special_mana.clone(),
        evaluation: cursor.evaluation.clone(),
        answers: ResolutionAnswers::from_cursor(&cursor),
    };
    let mut plan = BoundaryPlan {
        middle: life_change.into_iter().collect(),
        ..BoundaryPlan::default()
    };
    if let Some(request) = request {
        plan.zone_change_batches.push(vec![request]);
    }
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        plan,
        decision,
    );
    if outcome.accepted_boundary() {
        if let Some(next) = engine.in_flight.as_mut() {
            next.meta.actor = transaction_meta.actor;
            next.meta.command_id = transaction_meta.command_id;
            next.meta.player = transaction_meta.player;
            next.meta.origin = transaction_meta.origin;
            next.refresh_hash();
        }
        if let MagicOutcome::Committed(_) = outcome
            && let Some(payment) = engine.pending_payment()
        {
            return MagicOutcome::SuspendedPayment(payment);
        }
    } else {
        engine.in_flight = Some(cursor);
    }
    outcome
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    life_change: Option<MagicEventKind>,
    request: Option<ZoneChangeRequest>,
) -> MagicOutcome {
    let mut requests = Vec::new();
    if let Some(request) = request {
        requests.push(request);
    }
    super::triggers::commit_stack_ability_effects(
        engine,
        meta,
        stack_object,
        super::triggers::StackEffectCommit {
            reveal_grants: Vec::new(),
            finalize: true,
            source_plan: super::payment::ManaSourcePaymentPlan::default(),
            payment_change: Vec::new(),
            mutations: life_change.into_iter().collect(),
            after: Vec::new(),
            damage: super::prevention::DamageResolution::Complete {
                damage: None,
                mutations: Vec::new(),
            },
            draws: Vec::new(),
            random_discards: Vec::new(),
            requests,
            payment_zone_changes: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
        },
    )
}

fn action_choice(engine: RulesQuery<'_>, stack_object: ObjectId) -> Option<ActionChoice> {
    let ability = engine.resolution_ability(stack_object)?.into_owned();
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine,
        &ability,
        definition,
        true,
        None,
        &ability.choices,
    )
    .ok()?;
    let [
        ProgramEffect::CoreAction(CoreActionEffect::ThisTurnDrawnCardsLifeSettlement {
            player,
            draw_count,
            choose_count,
            life_cost,
        }),
    ] = effects.as_slice()
    else {
        return None;
    };
    Some(ActionChoice {
        player: *player,
        draw_count: *draw_count,
        choose_count: *choose_count,
        life_cost: *life_cost,
    })
}

fn queued_card(engine: &MagicEngine) -> Option<ObjectId> {
    let cursor = engine.in_flight.as_ref()?;
    cursor
        .object_group_selections
        .last()
        .and_then(|selection| selection.objects.first().copied())
}

fn hand_candidates(engine: RulesQuery<'_>, player: PlayerId) -> Vec<ObjectId> {
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    candidates.sort_unstable();
    candidates
}

fn cards_drawn_this_turn(engine: &MagicEngine, player: PlayerId) -> BTreeSet<ObjectId> {
    super::turn_history::drawn_this_turn(engine.rules_query(), player)
        .map(|(_, card)| card)
        .collect()
}
