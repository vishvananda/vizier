//! Rederive a damage-prevention choice on a fresh root.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{bound_battlefield, pending_meta, record_pending_command};
use crate::game::DamageInterceptionOption;
use crate::game::analysis::semantic_references::incoming_spell_damage;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::mana_damage::BoundaryDamageResume;
use crate::game::prevention::{DamageOrderChoice, DamageResolution};
use crate::game::resolution_evaluation::rebuild_first_spell_damage;
use crate::game::triggers::each_player_damage_payment;
use crate::state::{ObjectRole, ProgramEvaluation, StepKind};
use crate::{
    AnalysisHandle, CombatDamageChoice, CombatDamageTarget, DamageAffected, MagicCommand,
    MagicCommandMeta, MagicEngine, MagicOutcome, ManaAbilityActivation, SemanticDamageOrderOption,
    SemanticDamageOrderSubject, SemanticObjectReference, SemanticPendingDamageOrder,
    SemanticReferenceGraph, SemanticReferenceTarget, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDamageOrder,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.prior_answers.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || (!choice.prior_answers.is_empty()
            && matches!(
                choice.subject,
                SemanticDamageOrderSubject::AbilityPayment { .. }
            ))
        || choice.options.is_empty()
        || choice.options.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    let (subject, command, mut outcome) = rebuild(engine, graph, bindings, players, choice, meta)?;
    if matches!(
        choice.subject,
        SemanticDamageOrderSubject::ManaActivation(_)
    ) {
        if !choice.prior_answers.is_empty() {
            record_pending_command(engine, meta, command.clone(), outcome.clone());
            outcome =
                replay_mana_answers(engine, graph.viewer, meta, outcome, &choice.prior_answers)?;
        }
    } else {
        for &answer in &choice.prior_answers {
            outcome = replay_answer(engine, graph.viewer, meta, subject, &outcome, answer)?;
        }
    }
    let MagicOutcome::SuspendedDamageOrder(pending) = outcome else {
        return Err(Error::InvalidObservation);
    };
    let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
    let InFlightStage::DamageOrder {
        choices,
        affected,
        options,
        ..
    } = &cursor.stage
    else {
        return Err(Error::InvalidObservation);
    };
    let expected_affected = match choice.affected {
        SemanticReferenceTarget::Player(player) if players.contains(&player) => {
            DamageAffected::Player(player)
        }
        SemanticReferenceTarget::Object(SemanticObjectReference::Present(handle)) => {
            DamageAffected::Object(*bindings.get(&handle).ok_or(Error::InvalidObservation)?)
        }
        SemanticReferenceTarget::Object(_)
        | SemanticReferenceTarget::Player(_)
        | SemanticReferenceTarget::Team(_)
        | SemanticReferenceTarget::DepartedAbility => return Err(Error::InvalidObservation),
    };
    let history_matches = match &choice.subject {
        SemanticDamageOrderSubject::AbilityPayment { prior, .. } => {
            cursor.boundary_damage.is_none() && choices.len() == prior.len()
        }
        SemanticDamageOrderSubject::Spell(_)
        | SemanticDamageOrderSubject::Ability(_)
        | SemanticDamageOrderSubject::CombatStep
        | SemanticDamageOrderSubject::CombatAssignment(_) => {
            cursor.boundary_damage.is_none() && choices.len() == choice.prior_answers.len()
        }
        SemanticDamageOrderSubject::ManaActivation(_) => {
            mana_history_matches(cursor, &command, choice.prior_answers.len())
        }
    };
    if cursor.subject != subject
        || cursor.decision_player != choice.decision_player
        || (cursor.evaluation.is_some()
            && !matches!(
                (&choice.subject, subject),
                (
                    SemanticDamageOrderSubject::Spell(_),
                    InFlightSubject::ResolutionAbility(_)
                )
            ))
        || !history_matches
        || *affected != expected_affected
        || choice.incoming_spell_damage != incoming_spell_damage(engine)
        || options.len() != choice.options.len()
    {
        return Err(Error::InvalidObservation);
    }
    for (actual, expected) in options.iter().zip(&choice.options) {
        if !option_matches(actual, expected, bindings)? {
            return Err(Error::InvalidObservation);
        }
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending_command(
        engine,
        meta,
        command,
        MagicOutcome::SuspendedDamageOrder(pending),
    );
    Ok(())
}

fn replay_answer(
    engine: &mut MagicEngine,
    viewer: PlayerId,
    meta: MagicCommandMeta,
    subject: InFlightSubject,
    outcome: &MagicOutcome,
    answer: u32,
) -> Result<MagicOutcome, SimulationError> {
    use SimulationError as Error;
    let MagicOutcome::SuspendedDamageOrder(prompt) = outcome else {
        return Err(Error::InvalidObservation);
    };
    if prompt.authority != viewer {
        return Err(Error::InvalidObservation);
    }
    let cursor = engine.in_flight.as_mut().ok_or(Error::InvalidObservation)?;
    let InFlightStage::DamageOrder {
        proposal, options, ..
    } = &cursor.stage
    else {
        return Err(Error::InvalidObservation);
    };
    let proposal = proposal.clone();
    let selected = options
        .iter()
        .find(|option| option.id == answer)
        .ok_or(Error::InvalidObservation)?
        .interception;
    cursor
        .select_damage_interception(selected)
        .map_err(|_| Error::InvalidObservation)?;
    if cursor.evaluation.is_some() {
        let (
            InFlightSubject::ResolutionAbility(object),
            InFlightStage::DamageOrder { choices, .. },
        ) = (subject, &cursor.stage)
        else {
            return Err(Error::InvalidObservation);
        };
        let choices = choices.clone();
        let (next, evaluation) = rebuild_first_spell_damage(engine, object, &choices)
            .map_err(|_| Error::InvalidObservation)?;
        return suspend_evaluated_spell(engine, meta, object, &next, evaluation);
    }
    let DamageResolution::Choice(next) = engine
        .damage_after_prevention(proposal)
        .map_err(|_| Error::InvalidObservation)?
    else {
        return Err(Error::InvalidObservation);
    };
    Ok(engine.suspend_damage_order(meta, subject, &next))
}

fn suspend_evaluated_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    choice: &DamageOrderChoice,
    evaluation: ProgramEvaluation,
) -> Result<MagicOutcome, SimulationError> {
    use SimulationError as Error;
    let outcome =
        engine.suspend_damage_order(meta, InFlightSubject::ResolutionAbility(spell), choice);
    if !matches!(outcome, MagicOutcome::SuspendedDamageOrder(_)) {
        return Err(Error::InvalidObservation);
    }
    let cursor = engine.in_flight.as_mut().ok_or(Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    Ok(outcome)
}

fn replay_mana_answers(
    engine: &mut MagicEngine,
    viewer: PlayerId,
    meta: MagicCommandMeta,
    mut outcome: MagicOutcome,
    answers: &[u32],
) -> Result<MagicOutcome, SimulationError> {
    for &option in answers {
        let MagicOutcome::SuspendedDamageOrder(prompt) = outcome else {
            return Err(SimulationError::InvalidObservation);
        };
        if prompt.authority != viewer {
            return Err(SimulationError::InvalidObservation);
        }
        outcome = engine.submit(
            MagicCommandMeta {
                actor: vizier_core::ActorId(u64::from(viewer.0)),
                player: prompt.player,
                ..meta
            },
            MagicCommand::ChooseDamageInterception {
                decision_id: prompt.id,
                decision_revision: prompt.expected_revision,
                option,
            },
        );
    }
    Ok(outcome)
}

fn mana_history_matches(
    cursor: &crate::game::in_flight::InFlightAction,
    command: &MagicCommand,
    count: usize,
) -> bool {
    let MagicCommand::ActivateManaAbility { activation } = command else {
        return false;
    };
    cursor.boundary_damage.as_ref().is_some_and(|progress| {
        progress.resume == BoundaryDamageResume::Command
            && progress.player == cursor.meta.player
            && progress.activations.as_slice() == [*activation]
            && progress
                .selections
                .iter()
                .map(|selection| selection.choices.len())
                .sum::<usize>()
                == count
    })
}

fn rebuild(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDamageOrder,
    meta: MagicCommandMeta,
) -> Result<(InFlightSubject, MagicCommand, MagicOutcome), SimulationError> {
    use SimulationError as Error;
    let (subject, command, outcome) = match &choice.subject {
        SemanticDamageOrderSubject::Spell(handle) => {
            if !graph
                .stack
                .iter()
                .any(|entry| entry.object == *handle && entry.spell.is_some())
            {
                return Err(Error::InvalidObservation);
            }
            let spell = *bindings.get(handle).ok_or(Error::InvalidObservation)?;
            if let Ok((next, evaluation)) = rebuild_first_spell_damage(engine, spell, &[]) {
                return Ok((
                    InFlightSubject::ResolutionAbility(spell),
                    MagicCommand::PassPriority,
                    suspend_evaluated_spell(engine, meta, spell, &next, evaluation)?,
                ));
            }
            let Some(ObjectRole::Spell(role)) =
                engine.state.objects().get(spell).map(|row| &row.role)
            else {
                return Err(Error::InvalidObservation);
            };
            let role = role.clone();
            (
                InFlightSubject::ResolutionSpell(spell),
                MagicCommand::PassPriority,
                engine.resolve_spell(meta, spell, &role),
            )
        }
        SemanticDamageOrderSubject::Ability(handle) => {
            if graph
                .stack
                .last()
                .is_none_or(|entry| entry.object != *handle)
            {
                return Err(Error::InvalidObservation);
            }
            let object = *bindings.get(handle).ok_or(Error::InvalidObservation)?;
            let Some(ObjectRole::StackAbility(role)) =
                engine.state.objects().get(object).map(|row| &row.role)
            else {
                return Err(Error::InvalidObservation);
            };
            let role = role.clone();
            (
                InFlightSubject::ResolutionAbility(object),
                MagicCommand::PassPriority,
                engine.resolve_stack_ability(meta, object, &role),
            )
        }
        SemanticDamageOrderSubject::AbilityPayment {
            ability,
            payer,
            prior,
        } => {
            if !players.contains(payer)
                || !graph
                    .stack
                    .iter()
                    .any(|entry| entry.object == *ability && entry.references.triggered.is_some())
            {
                return Err(Error::InvalidObservation);
            }
            let ability = *bindings.get(ability).ok_or(Error::InvalidObservation)?;
            let answers = super::super::super::batch_optional_payments::bind(graph, bindings)?;
            let choice = payment_choice(engine, ability, *payer, prior, bindings, &answers)?;
            let subject = InFlightSubject::ResolutionAbility(ability);
            let outcome = engine.suspend_damage_order(meta, subject, &choice);
            if let Some(cursor) = engine.in_flight.as_mut() {
                cursor.batch_optional_payment_answers = answers;
                cursor.refresh_hash();
            }
            (subject, MagicCommand::PassPriority, outcome)
        }
        SemanticDamageOrderSubject::CombatStep => {
            if graph.combat.is_none() {
                return Err(Error::InvalidObservation);
            }
            let outcome =
                if engine.active_flow().turn.step == Some(StepKind::FirstStrikeCombatDamage) {
                    engine.regular_combat_damage(meta)
                } else {
                    engine.combat_damage(meta)
                };
            (
                InFlightSubject::CombatDamage,
                MagicCommand::PassPriority,
                outcome,
            )
        }
        SemanticDamageOrderSubject::CombatAssignment(choices) => {
            if graph.combat.is_none()
                || choices.is_empty()
                || choices.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
            {
                return Err(Error::InvalidObservation);
            }
            let assignments = choices
                .iter()
                .map(|choice| {
                    let recipient = match choice.recipient {
                        SemanticReferenceTarget::Player(player) if players.contains(&player) => {
                            CombatDamageTarget::Player(player)
                        }
                        SemanticReferenceTarget::Object(SemanticObjectReference::Present(
                            handle,
                        )) => {
                            CombatDamageTarget::Object(bound_battlefield(graph, bindings, handle)?)
                        }
                        SemanticReferenceTarget::Object(_)
                        | SemanticReferenceTarget::Player(_)
                        | SemanticReferenceTarget::Team(_)
                        | SemanticReferenceTarget::DepartedAbility => {
                            return Err(Error::InvalidObservation);
                        }
                    };
                    Ok(CombatDamageChoice {
                        source: bound_battlefield(graph, bindings, choice.source)?,
                        recipient,
                        amount: choice.amount,
                    })
                })
                .collect::<Result<Vec<_>, SimulationError>>()?;
            let outcome = engine.assign_combat_damage(meta, &assignments);
            (
                InFlightSubject::CombatDamageAssignment,
                MagicCommand::AssignCombatDamage { assignments },
                outcome,
            )
        }
        SemanticDamageOrderSubject::ManaActivation(activation) => {
            let command = MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: bound_battlefield(graph, bindings, activation.source)?,
                    ability_ordinal: activation.ability_ordinal,
                    mana_kind: activation.mana_kind,
                    sacrifice: activation
                        .sacrifice
                        .map(|handle| bound_battlefield(graph, bindings, handle))
                        .transpose()?,
                    counters_removed: activation.counters_removed,
                },
            };
            let outcome = engine.execute(meta, &command);
            (InFlightSubject::TurnBoundary, command, outcome)
        }
    };
    Ok((subject, command, outcome))
}

fn payment_choice(
    engine: &MagicEngine,
    object: ObjectId,
    payer: PlayerId,
    prior: &[SemanticDamageOrderOption],
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    batch_answers: &[crate::BatchOptionalPaymentAnswer<ObjectId>],
) -> Result<crate::game::prevention::DamageOrderChoice, SimulationError> {
    use SimulationError as Error;
    if prior.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(Error::InvalidObservation);
    }
    let proposal = if batch_answers.is_empty() {
        match each_player_damage_payment::damage_proposal(engine, object)
            .map_err(|_| Error::InvalidObservation)?
        {
            Some(proposal) => {
                if each_player_damage_payment::damage_anchor(&proposal) != Some(payer) {
                    return Err(Error::InvalidObservation);
                }
                proposal
            }
            None => crate::game::any_player_sacrifice_damage::payment_damage_proposal(
                engine, object, payer,
            )
            .map_err(|_| Error::InvalidObservation)?
            .ok_or(Error::InvalidObservation)?,
        }
    } else {
        crate::game::batch_optional_payments::resume_damage_proposal(
            engine,
            object,
            payer,
            batch_answers,
        )
        .map_err(|_| Error::InvalidObservation)?
    };
    let query = engine.rules_query();
    let mut answers = Vec::with_capacity(prior.len());
    let mut current = query
        .damage_after_prevention(proposal.clone(), &answers)
        .map_err(|_| Error::InvalidObservation)?;
    for expected in prior {
        let DamageResolution::Choice(choice) = current else {
            return Err(Error::InvalidObservation);
        };
        let actual = choice
            .options
            .iter()
            .find(|option| option.id == expected.id)
            .ok_or(Error::InvalidObservation)?;
        if !option_matches(actual, expected, bindings)? {
            return Err(Error::InvalidObservation);
        }
        answers.push(actual.interception);
        current = query
            .damage_with_progress(proposal.clone(), &answers, Some(*choice.progress))
            .map_err(|_| Error::InvalidObservation)?;
    }
    let DamageResolution::Choice(choice) = current else {
        return Err(Error::InvalidObservation);
    };
    (choice.choices == answers)
        .then_some(choice)
        .ok_or(Error::InvalidObservation)
}

fn option_matches(
    actual: &DamageInterceptionOption,
    expected: &SemanticDamageOrderOption,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<bool, SimulationError> {
    let source = expected
        .source
        .map(|handle| {
            bindings
                .get(&handle)
                .copied()
                .ok_or(SimulationError::InvalidObservation)
        })
        .transpose()?;
    Ok(actual.id == expected.id
        && actual.kind == expected.kind
        && Some(actual.basis()) == expected.basis
        && actual.source == source)
}
