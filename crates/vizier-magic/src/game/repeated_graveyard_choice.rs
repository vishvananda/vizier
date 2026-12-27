//! Repeated distinct region-card choices separated by optional mana payments.

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, rejected};
use super::evaluator::{CoreActionEffect, ProgramEffect, evaluate_verified};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::query::{AbilityTargetQueries, RulesQuery};
use super::resolve::{InstantResolutionEffects, start_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, PendingObjectChoiceDecision,
};
use crate::state::{
    Color, MagicEventKind, ManaKind, ManaRequirement, ObjectLocation, ObjectReference, RulesSource,
    StackChoices, TargetRef,
};

struct Choice {
    chooser: PlayerId,
    recipient: PlayerId,
    objects: Vec<ObjectId>,
    destination: ObjectLocation,
    mana_kind: ManaKind,
    mana_amount: u32,
}

pub(super) fn handles(effects: &[ProgramEffect]) -> bool {
    matches!(
        effects,
        [ProgramEffect::CoreAction(
            CoreActionEffect::RepeatedRegionCardChoiceWithOptionalManaPayment { .. }
        )]
    )
}

fn choice(engine: RulesQuery<'_>, stack_object: ObjectId) -> Option<Choice> {
    let spell = engine.stack_spell(stack_object)?;
    let ability = engine.spell_ability(stack_object)?;
    let (program, verification) = engine.pack.verified_program(spell.program)?;
    let parameters =
        super::resolve::spell_program_inputs(program, ability, &spell.choices, spell.controller)?;
    let effects = evaluate_verified(
        &AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query: engine,
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(stack_object),
            variables: Some(&spell.choices.variables),
            settled: None,
        },
        engine.pack.ruleset(),
        program,
        verification,
        parameters,
    )
    .ok()?;
    let [
        ProgramEffect::CoreAction(
            CoreActionEffect::RepeatedRegionCardChoiceWithOptionalManaPayment {
                chooser,
                recipient,
                source,
                destination,
                mana_kind,
                mana_amount,
            },
        ),
    ] = effects.as_slice()
    else {
        return None;
    };
    (*chooser != *recipient
        && *recipient == spell.controller
        && engine.player(*chooser).is_some()
        && engine.player(*recipient).is_some())
    .then(|| Choice {
        chooser: *chooser,
        recipient: *recipient,
        objects: engine.objects_in(*source).to_vec(),
        destination: *destination,
        mana_kind: *mana_kind,
        mana_amount: *mana_amount,
    })
}

pub(super) fn current_payment_requirements(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<Vec<ManaRequirement>> {
    current_payment_choices(engine, stack_object)?;
    let choice = choice(engine.rules_query(), stack_object)?;
    let amount = i64::from(choice.mana_amount).into();
    Some(vec![match choice.mana_kind {
        ManaKind::White => ManaRequirement::Colored(Color::White, amount),
        ManaKind::Blue => ManaRequirement::Colored(Color::Blue, amount),
        ManaKind::Black => ManaRequirement::Colored(Color::Black, amount),
        ManaKind::Red => ManaRequirement::Colored(Color::Red, amount),
        ManaKind::Green => ManaRequirement::Colored(Color::Green, amount),
        ManaKind::Colorless => ManaRequirement::Colorless(amount),
    }])
}

fn remaining(choice: &Choice, chosen: &[ObjectId]) -> Option<Vec<ObjectId>> {
    if chosen
        .iter()
        .enumerate()
        .any(|(index, object)| !choice.objects.contains(object) || chosen[..index].contains(object))
    {
        return None;
    }
    Some(
        choice
            .objects
            .iter()
            .copied()
            .filter(|object| !chosen.contains(object))
            .collect(),
    )
}

fn chosen_from_payment(choices: &StackChoices) -> Option<Vec<ObjectId>> {
    if !choices.modes.is_empty()
        || !choices.variables.is_empty()
        || !choices.target_groups.is_empty()
        || !choices.divisions.is_empty()
    {
        return None;
    }
    let chosen = choices
        .ordered_objects
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    remaining_distinct(&chosen).then_some(chosen)
}

fn remaining_distinct(chosen: &[ObjectId]) -> bool {
    chosen
        .iter()
        .enumerate()
        .all(|(index, object)| !chosen[..index].contains(object))
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let choice = choice(engine.into(), stack_object)?;
    let remaining = remaining(&choice, chosen)?;
    (!remaining.is_empty()).then_some(remaining)
}

pub(super) fn decision_player<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
) -> Option<PlayerId> {
    Some(choice(engine.into(), stack_object)?.chooser)
}

pub(super) fn current_payment_choices(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Option<StackChoices> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.address != engine.state.active_flow_address()
        || cursor.subject != InFlightSubject::ResolutionSpell(stack_object)
        || cursor.decision_player != choice(engine.rules_query(), stack_object)?.recipient
    {
        return None;
    }
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    let chosen = chosen_from_payment(choices)?;
    let action = choice(engine.rules_query(), stack_object)?;
    remaining(&action, &chosen)?;
    (!chosen.is_empty() || action.objects.is_empty()).then(|| choices.clone())
}

pub(super) fn is_in_flight(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    current_candidates(engine, stack_object, &[]).is_some()
        || current_payment_choices(engine, stack_object).is_some()
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
) -> MagicOutcome {
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if !engine.players().contains(&choice.chooser) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if choice.objects.is_empty() {
        let outcome = engine.commit_resolution_pause(
            meta,
            RulesSource::Object(ObjectReference::Live(stack_object)),
            BoundaryPlan {
                before: vec![start_resolving(engine, stack_object)],
                ..BoundaryPlan::default()
            },
            ResolutionDecision {
                subject: InFlightSubject::ResolutionSpell(stack_object),
                player: choice.recipient,
                stage: InFlightStage::Payment(StackChoices::default()),
                mana_abilities: Vec::new(),
                special_mana: Vec::new(),
                evaluation: None,
                answers: ResolutionAnswers::default(),
            },
        );
        return continued_payment(engine, outcome);
    }
    engine.suspend_spell_resolution_for_object_choice(
        meta,
        stack_object,
        choice.chooser,
        choice.objects,
    )
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    stack_object: ObjectId,
    selected: ObjectId,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(candidates) = remaining(&choice, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !candidates.contains(&selected) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut ordered = chosen.to_vec();
    ordered.push(selected);
    if let Err(error) =
        in_flight.begin_payment_for_player(choice.recipient, payment_choices(ordered))
    {
        return faulted(error);
    }
    engine.in_flight = Some(in_flight.clone());
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
) -> MagicOutcome {
    let Some(choices) = current_payment_choices(engine, stack_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.subject != InFlightSubject::ResolutionSpell(stack_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(chosen) = chosen_from_payment(&choices) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let boundary_meta = suspended.as_ref().expect("validated repeated payment").meta;
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::ProgramEvaluation);
    };
    let outcome = finish(engine, boundary_meta, stack_object, &choice, &chosen);
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    stack_object: ObjectId,
    choices: &StackChoices,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let Some(current) = current_payment_choices(engine, stack_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if current != *choices {
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let subject = InFlightSubject::ResolutionSpell(stack_object);
    let Some(requirements) = engine.requirements_for_subject(subject, choices) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || value.subject != InFlightSubject::ResolutionSpell(stack_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let Some(chosen) = chosen_from_payment(choices) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let Some(player) = engine.player(decision_player) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::UnknownPlayer);
    };
    let before_mana = player.mana.clone();
    // Only the floating mana the payer chose is spent, with what the
    // chosen sources make; the rest stays in the pool.
    let crate::game::mana_floating::Floating {
        chosen: floating_chosen,
        kept: floating_kept,
    } = engine.floating_for(suspended.as_ref(), decision_player);
    let mut payable_mana = floating_chosen;
    let special_sources = suspended
        .as_ref()
        .map_or(&[][..], |value| value.activated_special_mana.as_slice());
    let source_plan = match engine.source_activation_plan_for_subject(
        decision_player,
        subject,
        sources,
        special_sources,
        suspended.as_ref().map(|cursor| &cursor.source_mana_rewards),
        &mut payable_mana,
    ) {
        Ok(plan) => plan,
        Err(code) => {
            engine.in_flight = suspended;
            return rejected(code);
        }
    };
    let permissions = engine.mana_spend_permissions_for_subject(decision_player, subject);
    let Some(spent) = super::mana::spend_mana(
        &payable_mana,
        &requirements,
        &engine.mana_spend_kind_for_subject(subject),
        &permissions,
        engine.unlimited_mana_for(decision_player),
    ) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before: before_mana,
        after: floating_kept.into_iter().chain(spent.remaining).collect(),
    };
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let Some(choice) = choice(engine.rules_query(), stack_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(next_candidates) = remaining(&choice, &chosen) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let boundary_meta = suspended.as_ref().expect("validated repeated payment").meta;
    let Some(reference) = engine.rules_query().resolution_reference(stack_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::StackObject);
    };
    let mut before = (engine.active_flow().stack.resolving.as_ref() != Some(&reference))
        .then(|| start_resolving(engine, stack_object))
        .into_iter()
        .collect::<Vec<_>>();
    before.extend(source_plan.mutations.iter().cloned());
    let (player, stage) = if next_candidates.is_empty() {
        // Even after the options are exhausted, the payer may repeat the
        // process. Only the impossible object choice is skipped.
        (
            choice.recipient,
            InFlightStage::Payment(payment_choices(chosen)),
        )
    } else {
        (
            choice.chooser,
            InFlightStage::ObjectChoice {
                candidates: next_candidates.clone(),
                chosen,
            },
        )
    };
    let decision = ResolutionDecision {
        subject,
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: suspended
            .as_ref()
            .map(ResolutionAnswers::from_cursor)
            .unwrap_or_default(),
    };
    let outcome = engine.commit_resolution_pause(
        boundary_meta,
        RulesSource::Object(ObjectReference::Live(stack_object)),
        BoundaryPlan {
            before,
            before_zone_change_batches: source_plan.zone_change_batches,
            middle: vec![mana_change],
            mana_activations: source_plan.mana_activations,
            ..BoundaryPlan::default()
        },
        decision,
    );
    let outcome = match outcome {
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_) if next_candidates.is_empty() => {
            continued_payment(engine, outcome)
        }
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_) => {
            let Some(cursor) = engine.in_flight.as_ref() else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
                id: cursor.decision,
                player: choice.chooser,
                authority: super::controlled_play::resolving_spell_authority(
                    engine.rules_query(),
                    choice.chooser,
                    stack_object,
                )
                .or_else(|| engine.decision_authority(choice.chooser))
                .expect("validated repeated-choice decision player"),
                source: stack_object,
                expected_revision: cursor.decision_revision,
                candidates: next_candidates,
            })
        }
        outcome => outcome,
    };
    if !outcome.accepted_payment_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

fn payment_choices(chosen: Vec<ObjectId>) -> StackChoices {
    StackChoices {
        ordered_objects: chosen.into_iter().map(ObjectReference::Live).collect(),
        ..StackChoices::default()
    }
}

fn continued_payment(engine: &mut MagicEngine, outcome: MagicOutcome) -> MagicOutcome {
    if !matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_)
    ) {
        return outcome;
    }
    let Some(payment) = engine.pending_payment() else {
        return faulted(EngineFault::PaymentProjection);
    };
    let revision = engine.state.revision;
    if let Some(cursor) = engine.in_flight.as_mut() {
        cursor.meta.base_revision = revision;
        cursor.refresh_hash();
    }
    MagicOutcome::SuspendedPayment(payment)
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    choice: &Choice,
    chosen: &[ObjectId],
) -> MagicOutcome {
    let Some(_remaining) = remaining(choice, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let requests = match chosen.last() {
        Some(object) => match super::zone_move::plan(
            engine.rules_query(),
            &TargetRef::Object(*object),
            choice.destination,
            choice.recipient,
        ) {
            Ok(Some(request)) => vec![request],
            Ok(None) => Vec::new(),
            Err(error) => return faulted(error),
        },
        None => Vec::new(),
    };
    let Some(reference) = engine.rules_query().resolution_reference(stack_object) else {
        return faulted(EngineFault::StackObject);
    };
    let mutations = (engine.active_flow().stack.resolving.as_ref() != Some(&reference))
        .then(|| start_resolving(engine, stack_object))
        .into_iter()
        .collect();
    engine.finish_instant(
        meta,
        stack_object,
        InstantResolutionEffects {
            mutations,
            before_zone_change_batches: (!requests.is_empty())
                .then_some(requests)
                .into_iter()
                .collect(),
            ..InstantResolutionEffects::default()
        },
    )
}
