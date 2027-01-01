//! A mana ability authorized by a resolving cost's payment window.

use crate::game::command::{
    BoundaryPlan, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted, initial_mutations,
    rejected,
};
use crate::game::in_flight::{
    InFlightAction, InFlightStage, InFlightSubject, SuspendedManaAbility,
};
use crate::game::mana_ability_activation::Refusal;
use crate::game::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{MagicEventKind, ObjectReference, RulesSource};

pub(in crate::game) fn active(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(cursor.stage, InFlightStage::Payment(_))
            && matches!(
                cursor.subject,
                InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
            )
    })
}

pub(in crate::game) fn allows_activation(engine: &MagicEngine) -> bool {
    let Some(cursor) = engine
        .in_flight
        .as_ref()
        .filter(|cursor| active(engine) && empty_selection(cursor))
    else {
        return false;
    };
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return false;
    };
    engine
        .requirements_for_subject(cursor.subject, choices)
        .is_some_and(|requirements| {
            requirements.iter().any(|requirement| {
                super::super::payment_requirement::requirement_amount(*requirement).get() > 0
            })
        })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseManaAbility {
        decision_id,
        decision_revision,
        activation,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(reason) = engine.validate_meta(meta) {
        return rejected(reason);
    }
    let Some(cursor) = engine.in_flight.as_ref().filter(|cursor| {
        active(engine)
            && cursor.matches_resume_meta(meta)
            && cursor.decision_player == meta.player
            && cursor.decision == decision_id
            && cursor.decision_revision == decision_revision
            && cursor.validate_fence_in(engine).is_ok()
    }) else {
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    };
    if !allows_activation(engine)
        || engine
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .is_none()
    {
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    }
    let Some(pending) = engine.pending_payment() else {
        return rejected(CommandRejection::IllegalManaAbilityDecision);
    };
    if !pending
        .sources
        .iter()
        .any(|offer| engine.mana_source_selection_matches(*offer, activation))
    {
        return rejected(CommandRejection::ManaSourceUnavailable);
    }
    if can_interrupt(engine, cursor) {
        let questions = match engine.mana_trigger_questions(meta.player, activation) {
            Ok(questions) => questions,
            Err(error) => return faulted(error),
        };
        if let Some(question) = questions.first() {
            let InFlightStage::Payment(choices) = &cursor.stage else {
                unreachable!("validated resolving payment stage");
            };
            let ability = SuspendedManaAbility {
                activation,
                triggered_mana: Some(Vec::new()),
                next_mana_trigger: Some(0),
                payment_resume: Some(Box::new(choices.clone())),
            };
            let mut next = cursor.clone();
            if let Err(error) = next.advance_mana_trigger(ability, question.mode_ids()) {
                return faulted(error);
            }
            engine.in_flight = Some(next);
            let outcome = engine.pending_mode_decision().map_or_else(
                || faulted(EngineFault::InvalidInFlightModes),
                MagicOutcome::SuspendedModes,
            );
            return engine.record_resumed_outcome(key, meta, command, outcome);
        }
    }
    let outcome = match plan_mana(engine, meta, cursor, &pending.sources, activation, None) {
        Ok((source, plan, decision)) => {
            engine.commit_resolution_pause_initial(meta, source, plan, decision)
        }
        Err(refusal) => refusal.outcome(),
    };
    engine.record_resumed_outcome(key, meta, command, outcome)
}

pub(in crate::game) fn can_interrupt(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    let choices = match &cursor.stage {
        InFlightStage::Payment(choices) => Some(choices),
        InFlightStage::Modes { .. } => cursor
            .mana_ability
            .as_deref()
            .and_then(|ability| ability.payment_resume.as_deref()),
        _ => None,
    };
    matches!(
        cursor.subject,
        InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
    ) && cursor.evaluation.is_none()
        && empty_selection(cursor)
        && choices.is_some_and(|choices| {
            engine
                .requirements_for_subject(cursor.subject, choices)
                .is_some_and(|requirements| {
                    requirements.iter().any(|requirement| {
                        super::super::payment_requirement::requirement_amount(*requirement).get()
                            > 0
                    })
                })
        })
}

pub(in crate::game) fn commit_triggered(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    ability: &SuspendedManaAbility,
) -> MagicOutcome {
    let parent = match engine
        .in_flight
        .as_ref()
        .expect("resolving mana trigger")
        .mana_trigger_parent()
    {
        Ok(Some(parent)) => parent,
        Ok(None) => return faulted(EngineFault::InvalidInFlightModes),
        Err(error) => return faulted(error),
    };
    let available =
        engine.available_mana_abilities_for_subject(parent.decision_player, parent.subject);
    match plan_mana(
        engine,
        meta,
        &parent,
        &available,
        ability.activation,
        ability.triggered_mana.as_deref(),
    ) {
        Ok((source, plan, decision)) => {
            engine.commit_resolution_pause_initial(meta, source, plan, decision)
        }
        Err(refusal) => refusal.outcome(),
    }
}

fn plan_mana(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    cursor: &InFlightAction,
    available: &[crate::ManaAbilityActivation],
    activation: crate::ManaAbilityActivation,
    elections: Option<&[crate::TriggeredManaSelection]>,
) -> Result<(RulesSource, InitialPlan, ResolutionDecision), Refusal> {
    let Some(player) = engine.player(meta.player) else {
        return Err(Refusal::Rejected(CommandRejection::UnknownPlayer));
    };
    let before = player.mana.clone();
    let mut after = before.clone();
    let rewards = elections.map(|elections| {
        crate::PaymentTriggeredMana::from([(activation.source, elections.to_vec())])
    });
    let source_plan = super::sources::prepare(
        engine,
        meta.player,
        available,
        &[activation],
        rewards.as_ref(),
        &mut after,
        None,
    )
    .map_err(Refusal::Rejected)?;
    let mut before_events =
        crate::game::resolve::resolving_mutations(engine, cursor.subject.object());
    before_events.extend(source_plan.mutations);
    let plan = BoundaryPlan {
        before: before_events,
        before_zone_change_batches: source_plan.zone_change_batches,
        middle: vec![MagicEventKind::ManaChanged {
            game: engine.state.active_game_id(),
            player: meta.player,
            before,
            after,
        }],
        mana_activations: source_plan.mana_activations,
        ..BoundaryPlan::default()
    };
    let rules_source = RulesSource::Object(ObjectReference::Live(cursor.subject.object()));
    let plan = if super::super::mana_damage::has_damage(engine, &plan) {
        // A damage-order suspension needs to resume the standalone activation,
        // leaving the original payment open. The existing damage-order
        // continuation for payments commits the whole payment.
        if !active(engine) {
            return Err(Refusal::Rejected(
                CommandRejection::IllegalManaAbilityDecision,
            ));
        }
        match super::super::mana_damage::prepare(engine, meta, &rules_source, plan) {
            Ok(super::super::mana_damage::Plan::Complete(plan)) => *plan,
            Ok(super::super::mana_damage::Plan::Choice(_, _)) => {
                return Err(Refusal::Rejected(
                    CommandRejection::IllegalManaAbilityDecision,
                ));
            }
            Err(error) => return Err(Refusal::Faulted(error)),
        }
    } else {
        plan
    };
    let decision = ResolutionDecision {
        subject: cursor.subject,
        player: cursor.decision_player,
        stage: cursor.stage.clone(),
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: cursor.evaluation.clone(),
        answers: ResolutionAnswers::from_cursor(cursor),
    };
    Ok((rules_source, initial_mutations(plan), decision))
}

fn empty_selection(cursor: &InFlightAction) -> bool {
    cursor.activated_mana_abilities.is_empty()
        && cursor.activated_special_mana.is_empty()
        && cursor.spent_floating.is_empty()
}
