//! Rebuild a payment with its production subject and staged sources.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

use super::{
    bound_battlefield, payment_offers, pending_meta, reconstruct_pending_announcement,
    record_pending_command, restore_cast_form, restore_subject, restore_suspended_mana_ability,
};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::state::{LastKnownId, StackChoices};
use crate::{
    AbilityActivation, AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome,
    ManaAbilityActivation, SemanticPendingPayment, SemanticPendingSubject, SemanticReferenceGraph,
    SimulationError,
};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<crate::SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    payment: &SemanticPendingPayment,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&payment.command_player)
        || !players.contains(&payment.decision_player)
        || (matches!(
            payment.subject,
            SemanticPendingSubject::SpecialAction(_)
                | SemanticPendingSubject::ActivatedAbility { .. }
        ) && payment.command_player != payment.decision_player
            && payment.assist.is_none())
    {
        return Err(Error::InvalidObservation);
    }
    let mut subject = if payment.subject == SemanticPendingSubject::CombatDeclaration {
        if payment.mana_ability.is_some() {
            return Err(Error::InvalidObservation);
        }
        InFlightSubject::CombatDeclaration
    } else if let SemanticPendingSubject::SpecialAction(handle) = payment.subject {
        payment_offers::special_subject(engine, graph, handle, payment.decision_player)?
    } else {
        restore_subject(engine, graph, bindings, payment.subject).inspect_err(|error| {
            crate::fault_capture::note_subject(|| {
                format!("recipient payment subject binding: {error:?}")
            });
        })?
    };
    if (payment.instruction_payment || payment.mode_position.is_some())
        && let InFlightSubject::ResolutionSpell(object) = subject
    {
        subject = InFlightSubject::ResolutionAbility(object);
    }
    let object = subject.object_opt();
    // A cast instruction can have another transaction owner. Preserve that
    // identity, but derive the payer from the exact restored instruction.
    if matches!(
        payment.subject,
        SemanticPendingSubject::Cast(_)
            | SemanticPendingSubject::CastBack(_)
            | SemanticPendingSubject::CastFace { .. }
    ) && crate::game::resolution_evaluation::discover_cast_player(engine, subject)
        .unwrap_or_else(|| {
            crate::game::cast_method::controller(engine, subject.object(), payment.command_player)
        })
        != payment
            .assist
            .as_ref()
            .map_or(payment.decision_player, |a| a.0)
    {
        return Err(Error::InvalidObservation);
    }
    if (payment.subject == SemanticPendingSubject::CombatDeclaration)
        != payment.combat_declaration.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    let command = payment
        .combat_declaration
        .as_ref()
        .map(|declaration| restore_declaration(graph, bindings, declaration))
        .transpose()?;
    let choices =
        reconstruct_pending_announcement(engine, &payment.announcement, bindings, snapshots)?;
    if subject == InFlightSubject::CombatDeclaration && choices != StackChoices::default() {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, payment.command_player);
    let mut cursor = if let Some(command) = &command {
        let outcome = engine.submit(meta, command.clone());
        if !matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
            return Err(Error::InvalidObservation);
        }
        engine
            .in_flight
            .clone()
            .filter(|cursor| cursor.decision_player == payment.decision_player)
            .ok_or(Error::InvalidObservation)?
    } else {
        match payment.subject {
            SemanticPendingSubject::SpecialAction(_) => {
                let InFlightSubject::SpecialAction(effect) = subject else {
                    return Err(Error::InvalidObservation);
                };
                InFlightAction::for_payment_special_action(&engine.state, meta, effect, choices)
            }
            SemanticPendingSubject::Cast(_)
            | SemanticPendingSubject::CastBack(_)
            | SemanticPendingSubject::CastFace { .. } => {
                InFlightAction::for_payment_cast_subject_with_player(
                    &engine.state,
                    meta,
                    subject,
                    payment.decision_player,
                    choices,
                )
            }
            SemanticPendingSubject::ResolutionSpell(_) => {
                let constructor = if payment.instruction_payment || payment.mode_position.is_some()
                {
                    InFlightAction::for_resolution_payment
                } else {
                    InFlightAction::for_spell_resolution_payment
                };
                constructor(
                    &engine.state,
                    meta,
                    object.ok_or(Error::InvalidObservation)?,
                    payment.decision_player,
                    choices,
                )
            }
            SemanticPendingSubject::ResolutionAbility(_)
            | SemanticPendingSubject::RetainedResolutionAbility(_) => {
                InFlightAction::for_resolution_payment(
                    &engine.state,
                    meta,
                    object.ok_or(Error::InvalidObservation)?,
                    payment.decision_player,
                    choices,
                )
            }
            SemanticPendingSubject::ActivatedAbility {
                ability_ordinal, ..
            } => InFlightAction::for_payment_activation(
                &engine.state,
                meta,
                AbilityActivation {
                    source: object.ok_or(Error::InvalidObservation)?,
                    ability_ordinal,
                },
                choices,
            ),
            SemanticPendingSubject::ReturnEntry(_)
            | SemanticPendingSubject::TurnBoundary
            | SemanticPendingSubject::CombatDeclaration => {
                return Err(Error::InvalidObservation);
            }
        }
        .map_err(|_| Error::InvalidObservation)?
    };
    restore_assist(engine, bindings, payment, &mut cursor)?;
    restore_instruction_payment_prefix(engine, payment, &mut cursor)?;
    restore_counter_payment(engine, payment, &mut cursor)?;
    restore_cast_form(engine, &mut cursor, payment.subject)?;
    cursor.mana_ability = restore_suspended_mana_ability(
        engine,
        graph,
        bindings,
        subject,
        payment.command_player,
        payment.mana_ability.as_ref(),
    )?;
    restore_drawn_card_queue(engine, graph, bindings, payment, &mut cursor)?;
    cursor.refresh_hash();
    restore_sources(engine, graph, bindings, payment, &mut cursor)?;
    let special = if payment.selected_special_sources.is_empty() {
        Vec::new()
    } else {
        let effect_handles = super::super::super::effect_handles(engine)?;
        payment
            .selected_special_sources
            .iter()
            .map(|handle| {
                if !graph.effects.iter().any(|effect| effect.id == *handle) {
                    return Err(Error::InvalidObservation);
                }
                effect_handles
                    .iter()
                    .find_map(|(effect, bound)| (*bound == *handle).then_some(*effect))
                    .ok_or(Error::InvalidObservation)
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    crate::game::resolution_evaluation::retain_discover_cast(engine, &mut cursor);
    engine.in_flight = Some(cursor);
    // Instruction-controlled casts derive authority from their current cursor
    // and restored stack instruction, not from a permanent seat delegation.
    if engine.decision_authority(payment.decision_player) != Some(graph.viewer) {
        return Err(Error::InvalidObservation);
    }
    for effect in special {
        engine
            .stage_payment(crate::game::payment_stage::PaymentPart::Special(effect))
            .map_err(|_| Error::InvalidObservation)?;
    }
    for unit in &payment.selected_floating {
        engine
            .stage_payment(crate::game::payment_stage::PaymentPart::Floating(*unit))
            .map_err(|_| Error::InvalidObservation)?;
    }
    engine.validate_in_flight().map_err(|error| {
        crate::fault_capture::note_subject(|| {
            format!("recipient payment cursor validation: {error:?}")
        });
        Error::InvalidObservation
    })?;
    let pending = engine.pending_payment().ok_or(Error::InvalidObservation)?;
    payment_offers::validate(engine, graph, bindings, payment, &pending).inspect_err(|error| {
        crate::fault_capture::note_subject(|| format!("recipient payment offer validation: {error:?}; expected remaining {:?}; rebuilt {:?}", payment.remaining, engine.pending_payment_requirements()));
    })?;
    record_pending_command(
        engine,
        meta,
        command.unwrap_or(MagicCommand::PassPriority),
        MagicOutcome::SuspendedPayment(pending),
    );
    Ok(())
}

fn restore_drawn_card_queue(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    payment: &SemanticPendingPayment,
    cursor: &mut InFlightAction,
) -> Result<(), SimulationError> {
    if payment.drawn_card_life_queue.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::InvalidObservation);
    }
    let cards = payment
        .drawn_card_life_queue
        .iter()
        .map(|handle| {
            if !graph
                .recipient_hand
                .iter()
                .any(|card| card.handle == *handle)
                || payment.decision_player != graph.viewer
            {
                return Err(SimulationError::InvalidObservation);
            }
            bindings
                .get(handle)
                .copied()
                .ok_or(SimulationError::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    crate::game::draw_choose_cards_pay_life::restore_payment_queue(engine, cursor, cards)
        .map_err(|_| SimulationError::InvalidObservation)
}

fn restore_sources(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    payment: &SemanticPendingPayment,
    cursor: &mut InFlightAction,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let bind = |handle| bound_battlefield(graph, bindings, handle);
    if !payment.selected_mana_rewards.keys().all(|source| {
        payment
            .selected_sources
            .iter()
            .any(|activation| activation.source == *source)
    }) {
        return Err(Error::InvalidObservation);
    }
    let rewards = crate::game::analysis::simulation_triggered_mana::bind_payment(
        &payment.selected_mana_rewards,
        bind,
    )?;
    let mut staged = crate::game::payment::assist::caster_after_assistant(engine, cursor)
        .map_err(|_| Error::InvalidObservation)?;
    let engine = staged.as_mut().unwrap_or(engine);
    let previous = engine.in_flight.replace(cursor.clone());
    let result = payment.selected_sources.iter().try_for_each(|selected| {
        let activation = ManaAbilityActivation {
            source: *bindings
                .get(&selected.source)
                .ok_or(Error::InvalidObservation)?,
            ability_ordinal: selected.ability_ordinal,
            mana_kind: selected.mana_kind,
            sacrifice: selected.sacrifice.map(bind).transpose()?,
            counters_removed: selected.counters_removed,
        };
        let accepted = if crate::game::payment::delve::is_delve(activation) {
            None
        } else {
            super::bound_mana_source(engine, bindings, selected.source)?;
            rewards.get(&activation.source)
        };
        match accepted {
            Some(accepted) => {
                engine.stage_payment_source_with_rewards(activation, accepted.as_slice().into())
            }
            None => engine.stage_payment(crate::PaymentPart::Source(activation)),
        }
        .map_err(|_| Error::InvalidObservation)
    });
    let restored = std::mem::replace(&mut engine.in_flight, previous);
    result?;
    *cursor = restored.ok_or(Error::InvalidObservation)?;
    Ok(())
}

pub(super) fn restore_declaration(
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    declaration: &crate::SemanticCombatDeclaration,
) -> Result<MagicCommand, SimulationError> {
    let bind = |handle| bound_battlefield(graph, bindings, handle);
    Ok(match declaration {
        crate::SemanticCombatDeclaration::Attack {
            attacker_defenders,
            attackers,
            defender,
            bands,
        } => {
            if attackers.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
                || bands.len() > attackers.len()
                || bands.iter().map(Vec::len).sum::<usize>()
                    > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
                || !graph.players.iter().any(|player| player.id == *defender)
            {
                return Err(SimulationError::InvalidObservation);
            }
            MagicCommand::DeclareAttackers {
                attacker_defenders: crate::game::analysis::attack_defenders::bind(
                    attacker_defenders,
                    bind,
                )?,
                attackers: attackers
                    .iter()
                    .copied()
                    .map(bind)
                    .collect::<Result<_, _>>()?,
                defender: *defender,
                bands: bands
                    .iter()
                    .map(|band| {
                        if band.len() > attackers.len() {
                            return Err(SimulationError::InvalidObservation);
                        }
                        Ok(crate::AttackBand {
                            attackers: band.iter().copied().map(bind).collect::<Result<_, _>>()?,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
            }
        }
        crate::SemanticCombatDeclaration::Block { blocks } => {
            if blocks.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(SimulationError::InvalidObservation);
            }
            MagicCommand::DeclareBlockers {
                blocks: blocks
                    .iter()
                    .map(|(blocker, attacker)| {
                        Ok(crate::BlockAssignment {
                            blocker: bind(*blocker)?,
                            attacker: bind(*attacker)?,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
            }
        }
    })
}

fn choices_not_empty(cursor: &InFlightAction) -> bool {
    !matches!(&cursor.stage, crate::game::in_flight::InFlightStage::Payment(choices) if *choices == StackChoices::default())
}

fn restore_counter_payment(
    engine: &mut MagicEngine,
    payment: &SemanticPendingPayment,
    cursor: &mut InFlightAction,
) -> Result<(), SimulationError> {
    let Some(position) = payment.mode_position else {
        return Ok(());
    };
    if !payment.subject.is_resolving_spell()
        || payment.instruction_payment
        || payment.assist.is_some()
        || payment.mana_ability.is_some()
        || !payment.drawn_card_life_queue.is_empty()
        || choices_not_empty(cursor)
    {
        return Err(SimulationError::InvalidObservation);
    }
    cursor.evaluation = Some(
        crate::game::resolution_evaluation::modal_counter_payment::rebuild(
            engine,
            cursor.subject.object(),
            payment.decision_player,
            position,
        )
        .map_err(|_| SimulationError::InvalidObservation)?,
    );
    // Source and floating-mana validation read the newly rebuilt production cost.
    engine.in_flight = Some(cursor.clone());
    Ok(())
}

fn restore_instruction_payment_prefix(
    engine: &mut MagicEngine,
    payment: &SemanticPendingPayment,
    cursor: &mut InFlightAction,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if payment.instruction_payment {
        if !matches!(
            cursor.subject,
            InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
        ) || payment.mana_ability.is_some()
            || choices_not_empty(cursor)
        {
            return Err(Error::InvalidObservation);
        }
        cursor.evaluation = Some(
            crate::game::resolution_evaluation::rebuild_mana_payment_prefix(
                engine,
                cursor.subject.object(),
                payment.decision_player,
            )
            .map_err(|_| Error::InvalidObservation)?,
        );
        engine.in_flight = Some(cursor.clone());
    }
    Ok(())
}

fn restore_assist(
    engine: &MagicEngine,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    payment: &SemanticPendingPayment,
    cursor: &mut InFlightAction,
) -> Result<(), SimulationError> {
    let Some((caster, assistant, selection)) = &payment.assist else {
        return if payment.assist_mana_windows.is_none() {
            Ok(())
        } else {
            Err(SimulationError::InvalidObservation)
        };
    };
    let contribution = selection
        .as_ref()
        .map(|selection| {
            if !selection.floating_assignments.is_empty() {
                return Err(SimulationError::InvalidObservation);
            }
            let effects = super::super::super::effect_handles(engine)?;
            Ok::<_, SimulationError>(crate::AssistContribution {
                amount: selection
                    .assist_amount
                    .filter(|n| *n >= 0)
                    .ok_or(SimulationError::InvalidObservation)?,
                payment: crate::PaymentSelection {
                    triggered_mana: crate::game::analysis::simulation_triggered_mana::bind_payment(
                        &selection.triggered_mana,
                        |handle| {
                            bindings
                                .get(&handle)
                                .copied()
                                .ok_or(SimulationError::InvalidObservation)
                        },
                    )?,
                    phyrexian_life: selection.phyrexian_life,
                    sources: selection
                        .sources
                        .iter()
                        .map(|s| {
                            Ok(ManaAbilityActivation {
                                source: *bindings
                                    .get(&s.source)
                                    .ok_or(SimulationError::InvalidObservation)?,
                                ability_ordinal: s.ordinal,
                                mana_kind: s.mana,
                                sacrifice: None,
                                counters_removed: s.counters_removed,
                            })
                        })
                        .collect::<Result<_, SimulationError>>()?,
                    special_sources: selection
                        .special_sources
                        .iter()
                        .map(|handle| {
                            effects
                                .iter()
                                .find_map(|(id, h)| (h == handle).then_some(*id))
                                .ok_or(SimulationError::InvalidObservation)
                        })
                        .collect::<Result<_, _>>()?,
                    floating: selection.floating.clone(),
                    floating_assignments: selection.floating_assignments.clone(),
                    sacrifices: selection
                        .sacrifices
                        .iter()
                        .map(|h| {
                            bindings
                                .get(h)
                                .copied()
                                .ok_or(SimulationError::InvalidObservation)
                        })
                        .collect::<Result<_, _>>()?,
                    counters: selection
                        .counters
                        .iter()
                        .map(|pick| {
                            Ok(crate::state::CounterPick {
                                object: bindings
                                    .get(&pick.object)
                                    .copied()
                                    .ok_or(SimulationError::InvalidObservation)?,
                                kind: pick.kind,
                            })
                        })
                        .collect::<Result<_, SimulationError>>()?,
                },
            })
        })
        .transpose()?;
    let bind_window = |sources: &[crate::SemanticSelectedManaSource]| {
        sources
            .iter()
            .map(|source| {
                Ok(ManaAbilityActivation {
                    source: bindings
                        .get(&source.source)
                        .copied()
                        .ok_or(SimulationError::InvalidObservation)?,
                    ability_ordinal: source.ability_ordinal,
                    mana_kind: source.mana_kind,
                    sacrifice: None,
                    counters_removed: source.counters_removed,
                })
            })
            .collect::<Result<Vec<_>, SimulationError>>()
    };
    cursor.assist = Some(crate::AssistProgress {
        caster: *caster,
        assistant: *assistant,
        contribution,
        mana_windows: payment
            .assist_mana_windows
            .as_ref()
            .map(|windows| {
                Ok::<_, SimulationError>(crate::AssistManaWindows {
                    assistant: windows.assistant.as_deref().map(bind_window).transpose()?,
                    caster: windows.caster.as_deref().map(bind_window).transpose()?,
                })
            })
            .transpose()?,
    });
    crate::game::payment::assist::validate(engine, cursor)
        .map_err(|_| SimulationError::InvalidObservation)
}
