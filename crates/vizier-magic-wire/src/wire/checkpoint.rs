use std::collections::BTreeMap;
#[path = "checkpoint_assist.rs"]
mod assist;
#[path = "checkpoint_priority.rs"]
mod priority;
use priority::decode_priority_cause;

use prost::Message;
use vizier_core::{ActorId, ClientCommandId, DecisionId, MatchId, ObjectId, StateRevision};
use vizier_protocol::vizier::{
    core::v1 as core,
    mtg::{private::v2 as private, v2 as wire},
};

use super::checkpoint_error::{decode_fault, decode_rejection, encode_fault, encode_rejection};
use super::{
    MAXIMUM_CHECKPOINT_BYTES, WireError, WireErrorKind, bounded, decode_ability_definition_id,
    decode_basic_land_type, decode_batch, decode_boundary, decode_command_origin,
    decode_component_id, decode_counter_kind_id, decode_counter_pick,
    decode_damage_interception_kind, decode_entity, decode_event, decode_hash, decode_mana_kind,
    decode_object_group_choice_kind, decode_object_id, decode_player, decode_program_id,
    decode_reference, decode_replacement_choice_kind, decode_rng, decode_state,
    decode_text_word_domain, decode_text_word_substitution, decode_transaction_id, decode_typed,
    encode_ability_definition_id, encode_basic_land_type, encode_batch, encode_boundary,
    encode_command_origin, encode_component_id, encode_counter_kind_id, encode_counter_pick,
    encode_damage_interception_kind, encode_entity, encode_event, encode_hash, encode_mana_kind,
    encode_object_group_choice_kind, encode_object_id, encode_player, encode_program_id,
    encode_reference, encode_replacement_choice_kind, encode_rng, encode_state,
    encode_text_word_domain, encode_text_word_substitution, encode_transaction_id, encode_typed,
    required,
};
use crate::{
    AttackBand, CardPack, DiscardPlacementSelection, EngineRestoreError, InFlightAction,
    InFlightStage, InFlightSubject, MagicCommand, MagicEngine, MagicEngineRecord, MagicOutcome,
    MagicState, ObjectGroupChoiceSpec, ObjectGroupSelection, OptionalUntapProgress, PaymentSubject,
    PendingBasicLandTypeDecision, PendingComponentDecision, PendingDamageInterceptionOption,
    PendingDamageOrderDecision, PendingDiscardPlacementDecision, PendingManaAbilityDecision,
    PendingManaPaymentDecision, PendingModeDecision, PendingObjectChoiceDecision,
    PendingObjectGroupDecision, PendingReplacementDecision, PendingTapStateDecision,
    PendingTargetDecision, PendingTargetGroup, PendingTextWordDecision, PendingVariableDecision,
    PendingWork, PriorityGrantCause, RandomDiscardWitness, RuleReplacementProposal,
    RuleReplacementSelection, StoredOutcome as DomainStoredOutcome, Target, VariableSelection,
};
#[cfg(test)]
use crate::{PendingReplacementOption, PendingVariable};

#[path = "checkpoint_attack_declaration.rs"]
mod attack_declaration;
#[path = "checkpoint_boundary.rs"]
mod boundary;
#[path = "checkpoint_boundary_damage.rs"]
mod boundary_damage;
#[path = "checkpoint_combat_assignments.rs"]
mod combat_assignments;
use combat_assignments::{decode_block, decode_combat_damage, encode_block, encode_combat_damage};
#[path = "checkpoint_damage.rs"]
pub(super) mod damage;

#[path = "checkpoint_activation.rs"]
mod activation;
pub(crate) use activation::{decode_ability_activation, encode_ability_activation};
use activation::{decode_mana_activation, encode_mana_activation};

#[path = "checkpoint_triggered_mana.rs"]
mod triggered_mana;

#[path = "checkpoint_payment.rs"]
mod payment;
#[cfg(test)]
#[path = "checkpoint_splice_tests.rs"]
mod splice_tests;
use payment::{decode_stored_payment, encode_stored_payment};
#[path = "checkpoint_in_flight.rs"]
pub(super) mod in_flight;
#[path = "checkpoint_pending.rs"]
mod pending;
#[path = "checkpoint_play_instruction.rs"]
mod play_instruction;
#[path = "checkpoint_proliferate.rs"]
mod proliferate;
#[path = "checkpoint_stored.rs"]
mod stored;
#[path = "checkpoint_text_word.rs"]
mod text_word;
#[path = "checkpoint_validation.rs"]
mod validation;
#[path = "checkpoint_venture.rs"]
pub(in crate::wire) mod venture;
#[cfg(test)]
use in_flight::{decode_in_flight, encode_in_flight};
use stored::{decode_stored, encode_stored};

use damage::{
    decode_damage_affected, decode_damage_interception_option, encode_damage_affected,
    encode_damage_interception_option, encode_damage_interception_selection,
};
pub(in crate::wire) use damage::{decode_damage_interception, encode_damage_interception};
use pending::{
    decode_component_selection, decode_pending, decode_pending_basic_land_type,
    decode_pending_component, decode_pending_damage_order, decode_pending_discard_placement,
    decode_pending_group, decode_pending_mana_ability, decode_pending_modes,
    decode_pending_object_choice, decode_pending_object_group, decode_pending_payment,
    decode_pending_replacement, decode_pending_tap_state, decode_pending_text_word,
    decode_pending_variables, decode_variable_range, encode_component_selection,
    encode_mana_ability_selection, encode_pending, encode_pending_basic_land_type,
    encode_pending_component, encode_pending_damage_order, encode_pending_discard_placement,
    encode_pending_group, encode_pending_mana_ability, encode_pending_modes,
    encode_pending_object_choice, encode_pending_object_group, encode_pending_payment,
    encode_pending_replacement, encode_pending_tap_state, encode_pending_text_word,
    encode_pending_variables, encode_variable_range,
};

/// A pending decision encoded with the same private messages as a checkpoint.
#[doc(hidden)]
pub enum EncodedPendingDecision {
    Variables(private::PendingVariableDecision),
    Modes(private::PendingModeDecision),
    Targets(private::PendingTargetDecision),
    ObjectChoice(private::PendingObjectChoiceDecision),
    ValueChoice(private::PendingValueDecision),
    TapState(private::PendingTapStateDecision),
    BasicLandType(private::PendingBasicLandTypeDecision),
    ManaAbility(private::PendingManaAbilityDecision),
    DamageOrder(private::PendingDamageOrderDecision),
    Payment(private::PendingManaPaymentDecision),
    Replacement(private::PendingReplacementDecision),
    ObjectGroup(private::PendingObjectGroupDecision),
    Proliferate(private::PendingProliferateDecision),
    Venture(private::PendingVentureDecision),
    Component(private::PendingComponentDecision),
    DiscardPlacement(private::PendingDiscardPlacementDecision),
    TextWord(private::PendingTextWordDecision),
}

/// Encodes the complete continuation for a suspended engine outcome.
///
/// Non-suspended outcomes do not have an open decision.
#[must_use]
#[doc(hidden)]
pub fn encode_pending_decision(value: &MagicOutcome) -> Option<EncodedPendingDecision> {
    match value {
        MagicOutcome::SuspendedVariables(value) => Some(EncodedPendingDecision::Variables(
            encode_pending_variables(value),
        )),
        MagicOutcome::SuspendedModes(value) => {
            Some(EncodedPendingDecision::Modes(encode_pending_modes(value)))
        }
        MagicOutcome::Suspended(value) => {
            Some(EncodedPendingDecision::Targets(encode_pending(value)))
        }
        MagicOutcome::SuspendedValueChoice(value) => Some(EncodedPendingDecision::ValueChoice(
            super::decision_value::encode_pending(value),
        )),
        MagicOutcome::SuspendedObjectChoice(value) => Some(EncodedPendingDecision::ObjectChoice(
            encode_pending_object_choice(value),
        )),
        MagicOutcome::SuspendedTapState(value) => Some(EncodedPendingDecision::TapState(
            encode_pending_tap_state(value),
        )),
        MagicOutcome::SuspendedBasicLandType(value) => Some(EncodedPendingDecision::BasicLandType(
            encode_pending_basic_land_type(value),
        )),
        MagicOutcome::SuspendedDamageOrder(value) => Some(EncodedPendingDecision::DamageOrder(
            encode_pending_damage_order(value),
        )),
        MagicOutcome::SuspendedPayment(value) => Some(EncodedPendingDecision::Payment(
            encode_pending_payment(value),
        )),
        MagicOutcome::SuspendedManaAbility(value) => Some(EncodedPendingDecision::ManaAbility(
            encode_pending_mana_ability(value),
        )),
        MagicOutcome::SuspendedReplacement(value) => Some(EncodedPendingDecision::Replacement(
            encode_pending_replacement(value),
        )),
        MagicOutcome::SuspendedObjectGroup(value) => Some(EncodedPendingDecision::ObjectGroup(
            encode_pending_object_group(value),
        )),
        MagicOutcome::SuspendedVenture(v) => {
            Some(EncodedPendingDecision::Venture(venture::encode_pending(v)))
        }
        MagicOutcome::SuspendedProliferate(v) => Some(proliferate::pending_decision(v)),
        MagicOutcome::SuspendedComponent(value) => Some(EncodedPendingDecision::Component(
            encode_pending_component(value),
        )),
        MagicOutcome::SuspendedDiscardPlacement(value) => Some(
            EncodedPendingDecision::DiscardPlacement(encode_pending_discard_placement(value)),
        ),
        MagicOutcome::SuspendedTextWord(value) => Some(EncodedPendingDecision::TextWord(
            encode_pending_text_word(value),
        )),
        MagicOutcome::Rejected(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Committed(_)
        | MagicOutcome::Faulted(_) => None,
    }
}

/// Encodes the complete engine checkpoint, including duplicate-command
/// outcomes and any suspended decision.
#[must_use]
pub fn encode_checkpoint_bytes(engine: &MagicEngine) -> Vec<u8> {
    encode_checkpoint_record(engine.serialization_record(), false)
}

/// Encodes a resumable checkpoint without the earlier event journal. It
/// retains the original match state, current state, deduplication outcomes,
/// pending work and recipient-view metadata. Replay audit of earlier events
/// requires a separately retained replay artifact.
///
/// # Errors
/// Rejects a journal that cannot replay to an open command's retained tail.
pub fn encode_compacted_checkpoint_bytes(
    engine: &MagicEngine,
) -> Result<Vec<u8>, crate::ReplayError> {
    let record = engine.compacted_serialization_record()?;
    let current_state_is_base = record.batches.is_empty();
    Ok(encode_checkpoint_record(record, current_state_is_base))
}

fn encode_checkpoint_record(record: MagicEngineRecord, current_state_is_base: bool) -> Vec<u8> {
    // Exhaustive on purpose: extending the domain record requires a wire decision.
    let MagicEngineRecord {
        initial_state,
        journal_base_state,
        state,
        idempotency,
        batches,
        had_committed_batch,
        last_priority_grant_cause,
        in_flight,
        boundary_work,
        work_budget,
    } = record;
    private::PrivateCheckpoint {
        state: Some(encode_state(&state)),
        initial_state: Some(encode_state(&initial_state)),
        journal_base_state: if current_state_is_base {
            None
        } else {
            journal_base_state.as_ref().map(encode_state)
        },
        current_state_is_base,
        had_committed_batch: Some(had_committed_batch),
        last_priority_grant_cause: Some(encode_priority_cause(last_priority_grant_cause)),
        idempotency: idempotency
            .iter()
            .map(|((actor, command_id), stored)| encode_stored(*actor, *command_id, stored))
            .collect(),
        batches: batches.iter().map(encode_batch).collect(),
        in_flight: in_flight.as_ref().map(in_flight::encode_in_flight),
        boundary_work: boundary_work.as_ref().map(boundary::encode_boundary_work),
        work_budget,
    }
    .encode_to_vec()
}

/// Restores a complete engine from a private Protobuf checkpoint.
///
/// # Errors
///
/// Returns an error for oversized or malformed input, incompatible content or
/// schema versions, invalid state, replay disagreement, or malformed records.
pub fn decode_checkpoint_bytes(bytes: &[u8], pack: CardPack) -> Result<MagicEngine, WireError> {
    if bytes.len() > MAXIMUM_CHECKPOINT_BYTES {
        return Err(WireError::new(
            super::WireErrorKind::MessageTooLarge,
            "checkpoint",
        ));
    }
    let value = private::PrivateCheckpoint::decode(bytes)
        .map_err(|_| WireError::new(super::WireErrorKind::MalformedProtobuf, "checkpoint"))?;
    let had_committed_batch =
        required(value.had_committed_batch, "checkpoint.had_committed_batch")?;
    let last_priority_grant_cause = decode_priority_cause(required(
        value.last_priority_grant_cause,
        "checkpoint.last_priority_grant_cause",
    )?)?;
    let work_budget = value.work_budget;
    if work_budget == 0 {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "checkpoint.work_budget",
        ));
    }
    let state = decode_state(required(value.state, "checkpoint.state")?)?;
    let initial_state = decode_state(required(value.initial_state, "checkpoint.initial_state")?)?;
    if value.current_state_is_base
        && (value.journal_base_state.is_some() || !value.batches.is_empty())
    {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "checkpoint.journal_base_state",
        ));
    }
    let journal_base_state = if value.current_state_is_base {
        Some(state.clone())
    } else {
        value.journal_base_state.map(decode_state).transpose()?
    };
    crate::state::validate_pinned_content(&state, &pack).map_err(|_| {
        WireError::new(
            super::WireErrorKind::InvalidContentReference,
            "checkpoint.state",
        )
    })?;
    crate::state::validate_pinned_content(&initial_state, &pack).map_err(|_| {
        WireError::new(
            super::WireErrorKind::InvalidContentReference,
            "checkpoint.initial_state",
        )
    })?;
    if let Some(base) = &journal_base_state {
        crate::state::validate_pinned_content(base, &pack).map_err(|_| {
            WireError::new(
                WireErrorKind::InvalidContentReference,
                "checkpoint.journal_base_state",
            )
        })?;
    }
    let state_record = state.serialization_record();
    let match_id = state_record.header.match_id;
    let batches = value
        .batches
        .into_iter()
        .map(|value| decode_batch(value, match_id))
        .collect::<Result<Vec<_>, _>>()?;
    let in_flight = value
        .in_flight
        .map(|value| in_flight::decode_in_flight(value, match_id))
        .transpose()?;
    let boundary_work = value
        .boundary_work
        .map(|value| boundary::decode_boundary_work(value, match_id, &pack))
        .transpose()?;
    let mut idempotency = BTreeMap::new();
    for stored in value.idempotency {
        let (key, outcome) = decode_stored(&state, match_id, stored)?;
        if idempotency.insert(key, outcome).is_some() {
            return Err(WireError::new(
                super::WireErrorKind::DuplicateKey,
                "checkpoint.idempotency",
            ));
        }
    }
    let record = MagicEngineRecord {
        initial_state,
        journal_base_state,
        state,
        idempotency,
        batches,
        had_committed_batch,
        last_priority_grant_cause,
        in_flight,
        boundary_work,
        work_budget,
    };
    validate_in_flight_outcome(&record)?;
    let elected_play = play_instruction::elected_play(&record);
    let entry_outcome = record
        .in_flight
        .as_ref()
        .filter(|cursor| matches!(cursor.stage, InFlightStage::EntryValues(_)))
        .and_then(|cursor| {
            record
                .idempotency
                .get(&(cursor.meta.actor, cursor.meta.command_id))
        })
        .map(|stored| stored.outcome.clone());
    let engine =
        MagicEngine::from_serialization_record(pack, record).map_err(|error| match error {
            EngineRestoreError::ReplayHeaderMismatch
            | EngineRestoreError::ReplayMismatch
            | EngineRestoreError::Replay(_) => {
                WireError::new(super::WireErrorKind::ReplayMismatch, "checkpoint.batches")
            }
            EngineRestoreError::InvalidInitialDomain(_) => WireError::new(
                super::WireErrorKind::InvalidDomain,
                "checkpoint.initial_state",
            ),
            EngineRestoreError::InvalidJournalBaseDomain(_) => WireError::new(
                WireErrorKind::InvalidDomain,
                "checkpoint.journal_base_state",
            ),
            EngineRestoreError::InvalidDomain(_) => {
                WireError::new(super::WireErrorKind::InvalidDomain, "checkpoint.state")
            }
            EngineRestoreError::ProjectionMetadata => WireError::new(
                WireErrorKind::InvalidDomain,
                "checkpoint.last_priority_grant_cause",
            ),
            EngineRestoreError::InFlight(_) => WireError::new(
                super::WireErrorKind::InvalidInFlight,
                "checkpoint.in_flight",
            ),
            EngineRestoreError::BoundaryWork(_) => WireError::new(
                super::WireErrorKind::InvalidBoundaryWork,
                "checkpoint.boundary_work",
            ),
        })?;
    play_instruction::validate(&engine, elected_play)?;
    if entry_outcome.is_some() && engine.pending_entry_value_decision() != entry_outcome {
        return Err(WireError::new(
            super::WireErrorKind::InFlightOutcomeMismatch,
            "checkpoint.entry_values",
        ));
    }
    Ok(engine)
}

const fn encode_priority_cause(cause: PriorityGrantCause) -> u32 {
    match cause {
        PriorityGrantCause::TurnBoundary => 0,
        PriorityGrantCause::ActionCommitted => 1,
        PriorityGrantCause::StackChanged => 2,
        PriorityGrantCause::ObjectResolved => 3,
        PriorityGrantCause::DecisionCompleted => 4,
    }
}

include!("checkpoint_match_id.rs");

/// Encodes one trusted domain command after a host resolves viewer handles.
#[must_use]
#[doc(hidden)]
pub fn encode_stored_command(value: &MagicCommand) -> private::StoredMagicCommand {
    use private::stored_magic_command::Kind;
    if let Some(kind) = encode_extended_stored_command(value) {
        return private::StoredMagicCommand { kind: Some(kind) };
    }
    private::StoredMagicCommand {
        kind: Some(match value {
            MagicCommand::ChooseStartingPlayer { on_play } => Kind::ChooseStartingPlayer(*on_play),
            MagicCommand::KeepOpeningHand => Kind::KeepOpeningHand(wire::Empty {}),
            MagicCommand::Mulligan => Kind::Mulligan(wire::Empty {}),
            MagicCommand::Concede => Kind::Concede(wire::Empty {}),
            MagicCommand::PlayLand { object } => Kind::PlayLand(encode_stored_object(*object)),
            MagicCommand::PlayBackFace { object } => {
                Kind::PlayBackFace(encode_stored_object(*object))
            }
            MagicCommand::ActivateManaAbility { activation } => {
                Kind::ActivateManaAbility(encode_mana_activation(*activation))
            }
            MagicCommand::ActivateManaAbilityWithTriggeredMana {
                activation,
                accepted,
            } => Kind::ActivateManaWithTriggers(triggered_mana::encode_command(
                *activation,
                accepted,
            )),
            MagicCommand::ActivateAbility { activation } => {
                Kind::ActivateAbility(encode_ability_activation(*activation))
            }
            MagicCommand::TakeSpecialAction { effect } => {
                Kind::TakeSpecialAction(private::StoredSpecialActionCommand {
                    effect: Some(encode_entity(*effect)),
                })
            }
            MagicCommand::CastSpell { object } => Kind::CastSpell(encode_stored_object(*object)),
            MagicCommand::ChooseModes {
                decision_id,
                decision_revision,
                modes,
            } => Kind::ChooseModes(private::StoredModeSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                modes: modes.iter().map(|mode| mode.0).collect(),
            }),
            MagicCommand::ChooseVariables {
                decision_id,
                decision_revision,
                variables,
            } => Kind::ChooseVariables(private::StoredVariableSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                variables: variables
                    .iter()
                    .map(
                        |VariableSelection { variable, value }| wire::VariableSelection {
                            variable: Some(wire::VariableId { value: variable.0 }),
                            value: value.get(),
                        },
                    )
                    .collect(),
            }),
            MagicCommand::ChooseTargets {
                decision_id,
                decision_revision,
                groups,
            } => Kind::ChooseTargets(private::StoredTargetSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                groups: groups.iter().map(encode_selection).collect(),
            }),
            MagicCommand::ChooseValue {
                decision_id,
                decision_revision,
                value,
            } => Kind::ChooseValue(private::StoredValueSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                value: Some(super::decision_value::encode(*value)),
            }),
            MagicCommand::ChooseObject {
                decision_id,
                decision_revision,
                object,
            } => Kind::ChooseObject(private::StoredObjectSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                object: Some(encode_object_id(*object)),
            }),
            MagicCommand::ChooseTappedState {
                decision_id,
                decision_revision,
                tapped,
            } => Kind::ChooseTapState(private::StoredTapStateSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                tapped: *tapped,
            }),
            MagicCommand::ChooseBasicLandType {
                decision_id,
                decision_revision,
                land_type,
            } => Kind::ChooseBasicLandType(private::StoredBasicLandTypeSelectionDecision {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
                land_type: encode_basic_land_type(*land_type),
            }),
            MagicCommand::ChooseDamageInterception { .. }
            | MagicCommand::ChooseReplacement { .. }
            | MagicCommand::ChooseObjectGroup { .. }
            | MagicCommand::ChooseProliferate { .. }
            | MagicCommand::ChooseVenture { .. }
            | MagicCommand::ChooseTriggerOrder { .. }
            | MagicCommand::ChooseComponent { .. }
            | MagicCommand::ChooseDiscardPlacement { .. }
            | MagicCommand::ChooseTextWordSubstitution { .. } => {
                unreachable!("extended decisions returned before command dispatch")
            }
            MagicCommand::ChoosePayment {
                decision_id,
                decision_revision,
                choice,
            } => Kind::ChoosePayment(encode_stored_payment(
                *decision_id,
                *decision_revision,
                choice,
            )),
            MagicCommand::ChooseManaAbility {
                decision_id,
                decision_revision,
                activation,
            } => Kind::ChooseManaAbility(encode_mana_ability_selection(
                *decision_id,
                *decision_revision,
                *activation,
            )),
            MagicCommand::DecisionCancellation {
                decision_id,
                decision_revision,
            } => Kind::CancelDecision(private::StoredDecisionCancellation {
                decision: Some(core::DecisionId {
                    value: decision_id.0,
                }),
                decision_revision: Some(core::StateRevision {
                    value: decision_revision.0,
                }),
            }),
            MagicCommand::DeclareAttackers {
                attackers,
                defender,
                bands,
                attacker_defenders,
            } => Kind::DeclareAttackers(attack_declaration::encode(
                attackers,
                *defender,
                bands,
                attacker_defenders,
            )),
            MagicCommand::DeclareBlockers { blocks } => {
                Kind::DeclareBlockers(private::StoredDeclareBlockers {
                    blocks: blocks.iter().map(encode_block).collect(),
                })
            }
            MagicCommand::AssignCombatDamage { assignments } => {
                Kind::AssignCombatDamage(private::StoredAssignCombatDamage {
                    assignments: assignments.iter().map(encode_combat_damage).collect(),
                })
            }
            MagicCommand::PassPriority => Kind::PassPriority(wire::Empty {}),
        }),
    }
}

fn encode_stored_object(object: ObjectId) -> private::StoredObjectCommand {
    private::StoredObjectCommand {
        object: Some(encode_object_id(object)),
    }
}

use extended_commands::encode_extended_stored_command;
use venture::extended_commands;

/// Decodes one trusted domain command at a private persistence boundary.
#[doc(hidden)]
pub fn decode_stored_command(
    value: private::StoredMagicCommand,
) -> Result<MagicCommand, WireError> {
    use private::stored_magic_command::Kind;
    let kind = required(value.kind, "stored.command.kind")?;
    if matches!(
        &kind,
        Kind::ChooseValue(_)
            | Kind::ChooseDamageInterception(_)
            | Kind::ChooseReplacement(_)
            | Kind::ChooseObjectGroup(_)
            | Kind::ChooseProliferate(_)
            | Kind::ChooseVenture(_)
            | Kind::ChooseTriggerOrder(_)
            | Kind::ChooseComponent(_)
            | Kind::ChooseDiscardPlacement(_)
            | Kind::ChooseTextWordSubstitution(_)
    ) {
        return decode_extended_stored_command(kind);
    }
    match kind {
        Kind::ChooseStartingPlayer(on_play) => Ok(MagicCommand::ChooseStartingPlayer { on_play }),
        Kind::KeepOpeningHand(_) => Ok(MagicCommand::KeepOpeningHand),
        Kind::Mulligan(_) => Ok(MagicCommand::Mulligan),
        Kind::Concede(_) => Ok(MagicCommand::Concede),
        Kind::PlayLand(value) => decode_stored_object(value, "stored.command.play_land")
            .map(|object| MagicCommand::PlayLand { object }),
        Kind::PlayBackFace(value) => decode_stored_object(value, "stored.command.play_back_face")
            .map(|object| MagicCommand::PlayBackFace { object }),
        Kind::ActivateManaAbility(value) => decode_mana_activation(&value)
            .map(|activation| MagicCommand::ActivateManaAbility { activation }),
        Kind::ActivateManaWithTriggers(value) => triggered_mana::decode_command(value),
        Kind::ActivateAbility(value) => decode_ability_activation(value)
            .map(|activation| MagicCommand::ActivateAbility { activation }),
        Kind::TakeSpecialAction(value) => Ok(MagicCommand::TakeSpecialAction {
            effect: decode_entity(required(value.effect, "stored.special_action.effect")?)?,
        }),
        Kind::CastSpell(value) => decode_stored_object(value, "stored.command.cast_spell")
            .map(|object| MagicCommand::CastSpell { object }),
        Kind::ChooseModes(value) => Ok(MagicCommand::ChooseModes {
            decision_id: DecisionId(required(value.decision, "stored.modes.decision")?.value),
            decision_revision: StateRevision(
                required(value.decision_revision, "stored.modes.decision_revision")?.value,
            ),
            modes: value
                .modes
                .into_iter()
                .map(vizier_magic::state::ModeId)
                .collect(),
        }),
        Kind::ChooseVariables(value) => Ok(MagicCommand::ChooseVariables {
            decision_id: DecisionId(required(value.decision, "stored.variables.decision")?.value),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.variables.decision_revision",
                )?
                .value,
            ),
            variables: value
                .variables
                .into_iter()
                .map(|selection| {
                    Ok(VariableSelection {
                        variable: vizier_magic::state::VariableId(
                            required(selection.variable, "stored.variables.variable")?.value,
                        ),
                        value: vizier_core::CheckedI64::new(selection.value),
                    })
                })
                .collect::<Result<_, WireError>>()?,
        }),
        Kind::ChooseTargets(value) => Ok(MagicCommand::ChooseTargets {
            decision_id: DecisionId(required(value.decision, "stored.targets.decision")?.value),
            decision_revision: StateRevision(
                required(value.decision_revision, "stored.targets.decision_revision")?.value,
            ),
            groups: value
                .groups
                .into_iter()
                .map(decode_selection)
                .collect::<Result<_, _>>()?,
        }),
        Kind::ChooseObject(value) => Ok(MagicCommand::ChooseObject {
            decision_id: DecisionId(
                required(value.decision, "stored.object_choice.decision")?.value,
            ),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.object_choice.decision_revision",
                )?
                .value,
            ),
            object: decode_object_id(required(value.object, "stored.object_choice.object")?)?,
        }),
        Kind::ChooseTapState(value) => Ok(MagicCommand::ChooseTappedState {
            decision_id: DecisionId(required(value.decision, "stored.tap_state.decision")?.value),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.tap_state.decision_revision",
                )?
                .value,
            ),
            tapped: value.tapped,
        }),
        Kind::ChooseBasicLandType(value) => Ok(MagicCommand::ChooseBasicLandType {
            decision_id: DecisionId(
                required(value.decision, "stored.basic_land_type.decision")?.value,
            ),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.basic_land_type.decision_revision",
                )?
                .value,
            ),
            land_type: decode_basic_land_type(value.land_type, "stored.basic_land_type.land_type")?,
        }),
        Kind::ChooseValue(_)
        | Kind::ChooseDamageInterception(_)
        | Kind::ChooseReplacement(_)
        | Kind::ChooseObjectGroup(_)
        | Kind::ChooseProliferate(_)
        | Kind::ChooseVenture(_)
        | Kind::ChooseTriggerOrder(_)
        | Kind::ChooseComponent(_)
        | Kind::ChooseDiscardPlacement(_)
        | Kind::ChooseTextWordSubstitution(_) => {
            unreachable!("extended decisions returned before command dispatch")
        }
        Kind::ChoosePayment(value) => Ok(MagicCommand::ChoosePayment {
            decision_id: DecisionId(required(value.decision, "stored.payment.decision")?.value),
            decision_revision: StateRevision(
                required(value.decision_revision, "stored.payment.decision_revision")?.value,
            ),
            choice: decode_stored_payment(value)?,
        }),
        Kind::ChooseManaAbility(value) => Ok(MagicCommand::ChooseManaAbility {
            decision_id: DecisionId(
                required(value.decision, "stored.mana_ability.decision")?.value,
            ),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.mana_ability.decision_revision",
                )?
                .value,
            ),
            activation: decode_mana_activation(required(
                value.activation.as_ref(),
                "stored.mana_ability.activation",
            )?)?,
        }),
        Kind::CancelDecision(value) => Ok(MagicCommand::DecisionCancellation {
            decision_id: DecisionId(required(value.decision, "stored.cancel.decision")?.value),
            decision_revision: StateRevision(
                required(value.decision_revision, "stored.cancel.decision_revision")?.value,
            ),
        }),
        Kind::DeclareAttackers(value) => attack_declaration::decode(value),
        Kind::DeclareBlockers(value) => Ok(MagicCommand::DeclareBlockers {
            blocks: value
                .blocks
                .into_iter()
                .map(decode_block)
                .collect::<Result<_, _>>()?,
        }),
        Kind::AssignCombatDamage(value) => Ok(MagicCommand::AssignCombatDamage {
            assignments: value
                .assignments
                .into_iter()
                .map(decode_combat_damage)
                .collect::<Result<_, _>>()?,
        }),
        Kind::PassPriority(_) => Ok(MagicCommand::PassPriority),
    }
}

fn decode_extended_stored_command(
    value: private::stored_magic_command::Kind,
) -> Result<MagicCommand, WireError> {
    use private::stored_magic_command::Kind;
    match value {
        Kind::ChooseValue(value) => Ok(MagicCommand::ChooseValue {
            decision_id: DecisionId(required(value.decision, "choice.decision")?.value),
            decision_revision: StateRevision(
                required(value.decision_revision, "choice.revision")?.value,
            ),
            value: super::decision_value::decode(required(value.value, "choice.value")?)?,
        }),
        Kind::ChooseVenture(value) => venture::decode_command(value),
        Kind::ChooseProliferate(value) => proliferate::decode_command(value),
        Kind::ChooseDamageInterception(value) => {
            if value.option_id == 0 {
                return Err(WireError::new(
                    WireErrorKind::InvalidDecision,
                    "stored.damage_interception.option_id",
                ));
            }
            Ok(MagicCommand::ChooseDamageInterception {
                decision_id: DecisionId(
                    required(value.decision, "stored.damage_interception.decision")?.value,
                ),
                decision_revision: StateRevision(
                    required(
                        value.decision_revision,
                        "stored.damage_interception.decision_revision",
                    )?
                    .value,
                ),
                option: value.option_id,
            })
        }
        Kind::ChooseReplacement(value) => Ok(MagicCommand::ChooseReplacement {
            decision_id: DecisionId(required(value.decision, "stored.replacement.decision")?.value),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.replacement.decision_revision",
                )?
                .value,
            ),
            option: value.option_id,
        }),
        Kind::ChooseObjectGroup(value) => Ok(MagicCommand::ChooseObjectGroup {
            decision_id: DecisionId(
                required(value.decision, "stored.object_group.decision")?.value,
            ),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.object_group.decision_revision",
                )?
                .value,
            ),
            objects: value
                .objects
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        }),
        Kind::ChooseTriggerOrder(value) => Ok(MagicCommand::ChooseTriggerOrder {
            decision_id: DecisionId(required(value.decision, "trigger_order.decision")?.value),
            decision_revision: StateRevision(
                required(value.decision_revision, "trigger_order.revision")?.value,
            ),
            order: value.order,
        }),
        Kind::ChooseComponent(value) => decode_component_selection(value),
        Kind::ChooseDiscardPlacement(value) => Ok(MagicCommand::ChooseDiscardPlacement {
            decision_id: DecisionId(
                required(value.decision, "stored.discard_placement.decision")?.value,
            ),
            decision_revision: StateRevision(
                required(
                    value.decision_revision,
                    "stored.discard_placement.decision_revision",
                )?
                .value,
            ),
            library_top: value
                .library_top
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        }),
        Kind::ChooseTextWordSubstitution(value) => text_word::decode_selection(value),
        _ => Err(WireError::new(
            WireErrorKind::InvalidDecision,
            "stored.extended_decision.kind",
        )),
    }
}

fn decode_stored_object(
    value: private::StoredObjectCommand,
    field: &'static str,
) -> Result<ObjectId, WireError> {
    decode_object_id(required(value.object, field)?)
}

fn encode_selection(value: &crate::TargetSelection) -> private::StoredTargetGroupSelection {
    let crate::TargetSelection {
        group_id,
        targets,
        divisions,
    } = value;
    private::StoredTargetGroupSelection {
        group_id: Some(wire::TargetGroupId { value: *group_id }),
        targets: targets.iter().copied().map(encode_stored_target).collect(),
        divisions: divisions.clone(),
    }
}

fn decode_selection(
    value: private::StoredTargetGroupSelection,
) -> Result<crate::TargetSelection, WireError> {
    Ok(crate::TargetSelection {
        group_id: required(value.group_id, "stored.targets.group_id")?.value,
        targets: value
            .targets
            .into_iter()
            .map(decode_stored_target)
            .collect::<Result<_, _>>()?,
        divisions: value.divisions,
    })
}

fn encode_stored_target(value: Target) -> private::StoredTarget {
    use private::stored_target::Kind;
    private::StoredTarget {
        kind: Some(match value {
            Target::Player(player) => Kind::Player(encode_player(player)),
            Target::Object(object) => Kind::Object(encode_object_id(object)),
        }),
    }
}

fn decode_stored_target(value: private::StoredTarget) -> Result<Target, WireError> {
    use private::stored_target::Kind;
    match required(value.kind, "stored.target.kind")? {
        Kind::Player(player) => Ok(Target::Player(decode_player(player))),
        Kind::Object(object) => decode_object_id(object).map(Target::Object),
    }
}

fn encode_outcome(value: &MagicOutcome) -> private::StoredOutcome {
    use private::stored_outcome::Kind;
    private::StoredOutcome {
        kind: Some(match value {
            MagicOutcome::Rejected(value) => Kind::Rejection(encode_rejection(*value) as i32),
            MagicOutcome::SuspendedVariables(value) => {
                Kind::SuspendedVariables(encode_pending_variables(value))
            }
            MagicOutcome::SuspendedModes(value) => {
                Kind::SuspendedModes(encode_pending_modes(value))
            }
            MagicOutcome::Suspended(value) => Kind::Suspended(encode_pending(value)),
            MagicOutcome::SuspendedValueChoice(value) => {
                Kind::SuspendedValueChoice(super::decision_value::encode_pending(value))
            }
            MagicOutcome::SuspendedObjectChoice(value) => {
                Kind::SuspendedObjectChoice(encode_pending_object_choice(value))
            }
            MagicOutcome::SuspendedTapState(value) => {
                Kind::SuspendedTapState(encode_pending_tap_state(value))
            }
            MagicOutcome::SuspendedBasicLandType(value) => {
                Kind::SuspendedBasicLandType(encode_pending_basic_land_type(value))
            }
            MagicOutcome::SuspendedDamageOrder(value) => {
                Kind::SuspendedDamageOrder(encode_pending_damage_order(value))
            }
            MagicOutcome::SuspendedPayment(value) => {
                Kind::SuspendedPayment(encode_pending_payment(value))
            }
            MagicOutcome::SuspendedManaAbility(value) => {
                Kind::SuspendedManaAbility(encode_pending_mana_ability(value))
            }
            MagicOutcome::SuspendedReplacement(value) => {
                Kind::SuspendedReplacement(encode_pending_replacement(value))
            }
            MagicOutcome::SuspendedObjectGroup(value) => {
                Kind::SuspendedObjectGroup(encode_pending_object_group(value))
            }
            MagicOutcome::SuspendedVenture(v) => Kind::SuspendedVenture(venture::encode_pending(v)),
            MagicOutcome::SuspendedProliferate(v) => {
                Kind::SuspendedProliferate(proliferate::encode_pending(v))
            }
            MagicOutcome::SuspendedComponent(value) => {
                Kind::SuspendedComponent(encode_pending_component(value))
            }
            MagicOutcome::SuspendedDiscardPlacement(value) => {
                Kind::SuspendedDiscardPlacement(encode_pending_discard_placement(value))
            }
            MagicOutcome::SuspendedTextWord(value) => {
                Kind::SuspendedTextWord(encode_pending_text_word(value))
            }
            MagicOutcome::DecisionAborted => Kind::Cancelled(wire::Empty {}),
            MagicOutcome::WorkYield(PendingWork {
                stage,
                completed_iterations,
                completed_slices,
            }) => Kind::WorkYield(private::StoredWorkYield {
                stage: encode_boundary(*stage),
                completed_iterations: *completed_iterations,
                completed_slices: *completed_slices,
            }),
            MagicOutcome::Committed(value) => Kind::Committed(encode_batch(value)),
            MagicOutcome::Faulted(value) => Kind::Fault(encode_fault(*value) as i32),
        }),
    }
}

fn decode_outcome(
    value: private::StoredOutcome,
    match_id: MatchId,
) -> Result<MagicOutcome, WireError> {
    use private::stored_outcome::Kind;
    match required(value.kind, "stored_outcome.kind")? {
        Kind::Rejection(value) => decode_rejection(value).map(MagicOutcome::Rejected),
        Kind::SuspendedVariables(value) => {
            decode_pending_variables(value).map(MagicOutcome::SuspendedVariables)
        }
        Kind::SuspendedModes(value) => {
            decode_pending_modes(value).map(MagicOutcome::SuspendedModes)
        }
        Kind::Suspended(value) => decode_pending(value).map(MagicOutcome::Suspended),
        Kind::SuspendedValueChoice(value) => {
            super::decision_value::decode_pending(value).map(MagicOutcome::SuspendedValueChoice)
        }
        Kind::SuspendedObjectChoice(value) => {
            decode_pending_object_choice(value).map(MagicOutcome::SuspendedObjectChoice)
        }
        Kind::SuspendedTapState(value) => {
            decode_pending_tap_state(value).map(MagicOutcome::SuspendedTapState)
        }
        Kind::SuspendedBasicLandType(value) => {
            decode_pending_basic_land_type(value).map(MagicOutcome::SuspendedBasicLandType)
        }
        Kind::SuspendedDamageOrder(value) => {
            decode_pending_damage_order(value).map(MagicOutcome::SuspendedDamageOrder)
        }
        Kind::SuspendedPayment(value) => {
            decode_pending_payment(value).map(MagicOutcome::SuspendedPayment)
        }
        Kind::SuspendedManaAbility(value) => {
            decode_pending_mana_ability(value).map(MagicOutcome::SuspendedManaAbility)
        }
        Kind::SuspendedReplacement(value) => {
            decode_pending_replacement(value).map(MagicOutcome::SuspendedReplacement)
        }
        Kind::SuspendedObjectGroup(value) => {
            decode_pending_object_group(value).map(MagicOutcome::SuspendedObjectGroup)
        }
        Kind::SuspendedVenture(value) => {
            venture::decode_pending(value).map(MagicOutcome::SuspendedVenture)
        }
        Kind::SuspendedProliferate(value) => {
            proliferate::decode_pending(value).map(MagicOutcome::SuspendedProliferate)
        }
        Kind::SuspendedComponent(value) => {
            decode_pending_component(value).map(MagicOutcome::SuspendedComponent)
        }
        Kind::SuspendedDiscardPlacement(value) => {
            decode_pending_discard_placement(value).map(MagicOutcome::SuspendedDiscardPlacement)
        }
        Kind::SuspendedTextWord(value) => {
            decode_pending_text_word(value).map(MagicOutcome::SuspendedTextWord)
        }
        Kind::Cancelled(_) => Ok(MagicOutcome::DecisionAborted),
        Kind::WorkYield(value) => Ok(MagicOutcome::WorkYield(PendingWork {
            stage: decode_boundary(value.stage)?,
            completed_iterations: value.completed_iterations,
            completed_slices: value.completed_slices,
        })),
        Kind::Committed(value) => decode_batch(value, match_id).map(MagicOutcome::Committed),
        Kind::Fault(value) => decode_fault(value).map(MagicOutcome::Faulted),
    }
}

fn validate_in_flight_outcome(engine: &MagicEngineRecord) -> Result<(), WireError> {
    let suspended = engine
        .idempotency
        .values()
        .filter(|stored| validation::is_suspended_outcome(&stored.outcome))
        .count();
    let Some(in_flight) = &engine.in_flight else {
        return if suspended == 0 {
            Ok(())
        } else {
            Err(WireError::new(
                super::WireErrorKind::OrphanedSuspendedOutcome,
                "checkpoint.idempotency",
            ))
        };
    };
    if suspended > 1 {
        return Err(WireError::new(
            super::WireErrorKind::InvalidSuspendedCount,
            "checkpoint.idempotency",
        ));
    }
    let stored = engine
        .idempotency
        .get(&(in_flight.meta.actor, in_flight.meta.command_id))
        .ok_or_else(|| {
            WireError::new(
                super::WireErrorKind::MissingInFlightCommand,
                "checkpoint.idempotency",
            )
        })?;
    let command_matches = validation::in_flight_command_matches(in_flight, stored)
        || validation::post_boundary_origin_matches(in_flight, stored, &engine.batches);
    if suspended == 0 {
        return if validation::post_boundary_outcome_matches(in_flight, stored, &engine.batches) {
            Ok(())
        } else {
            Err(WireError::new(
                super::WireErrorKind::InFlightOutcomeMismatch,
                "checkpoint.idempotency",
            ))
        };
    }
    let outcome_matches = suspended_outcome_matches(in_flight, &stored.outcome, &engine.state)?;
    if command_matches && outcome_matches {
        Ok(())
    } else {
        Err(WireError::new(
            super::WireErrorKind::InFlightOutcomeMismatch,
            "checkpoint.idempotency",
        ))
    }
}

fn suspended_outcome_matches(
    in_flight: &InFlightAction,
    outcome: &MagicOutcome,
    state: &MagicState,
) -> Result<bool, WireError> {
    Ok(
        if matches!(
            in_flight.stage,
            InFlightStage::ReplacementChoice { .. }
                | InFlightStage::ObjectGroupChoice { .. }
                | InFlightStage::ComponentChoice { .. }
                | InFlightStage::DiscardPlacementChoice { .. }
                | InFlightStage::TextWordChoice { .. }
        ) {
            validate_extended_in_flight_outcome(in_flight, outcome)
        } else {
            match (&in_flight.stage, outcome) {
                (
                    InFlightStage::ValueChoice { candidates },
                    MagicOutcome::SuspendedValueChoice(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.source == in_flight.subject.object()
                        && value.player == in_flight.decision_player
                        && value.candidates == *candidates
                }
                // The reconstructed engine compares the complete typed request,
                // including its pinned domain and current legal candidates.
                (
                    InFlightStage::EntryValues(_),
                    MagicOutcome::Suspended(_)
                    | MagicOutcome::SuspendedModes(_)
                    | MagicOutcome::SuspendedBasicLandType(_)
                    // A card name lists no candidate.
                    | MagicOutcome::SuspendedValueChoice(_),
                ) => true,
                (
                    InFlightStage::Modes {
                        minimum,
                        maximum,
                        modes,
                        ..
                    },
                    MagicOutcome::SuspendedModes(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.spell == in_flight.subject.object()
                        && value.minimum == *minimum
                        && value.maximum == *maximum
                        && value.modes == *modes
                }
                (
                    InFlightStage::VentureChoice { options },
                    MagicOutcome::SuspendedVenture(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.player == in_flight.decision_player
                        && value.options == *options
                }
                (
                    InFlightStage::ProliferateChoice { objects, players },
                    MagicOutcome::SuspendedProliferate(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.player == in_flight.decision_player
                        && value.candidates == *objects
                        && value.players == *players
                }
                (InFlightStage::Variables { .. }, MagicOutcome::SuspendedVariables(value)) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.spell == in_flight.subject.object()
                }
                (InFlightStage::Targets { .. }, MagicOutcome::Suspended(value)) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.spell == in_flight.subject.object()
                }
                (
                    InFlightStage::PlayerChoice { candidates, .. },
                    MagicOutcome::Suspended(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.spell == in_flight.subject.object()
                        && value.player == in_flight.decision_player
                        && value.groups.as_slice()
                            == [crate::PendingTargetGroup {
                                id: 0,
                                minimum: 1,
                                maximum: 1,
                                ordered: false,
                                allow_repeated: false,
                                candidate_partitions: Vec::new(),
                                relations: Vec::new(),
                                legal_targets: candidates
                                    .iter()
                                    .copied()
                                    .map(crate::Target::Player)
                                    .collect(),
                            }]
                }
                (
                    InFlightStage::ObjectChoice { candidates, .. },
                    MagicOutcome::SuspendedObjectChoice(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && in_flight.subject.object_opt().map_or_else(
                            || state.objects().get(value.source).is_some(),
                            |object| value.source == object,
                        )
                        && value.player == in_flight.decision_player
                        && value.candidates == *candidates
                }
                (
                    InFlightStage::TapStateChoice { target, .. },
                    MagicOutcome::SuspendedTapState(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.source == in_flight.subject.object()
                        && value.player == in_flight.decision_player
                        && value.target == *target
                }
                (
                    InFlightStage::DamageOrder { options, .. },
                    MagicOutcome::SuspendedDamageOrder(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.player == in_flight.decision_player
                        && value.options
                            == options
                                .iter()
                                .map(|option| crate::PendingDamageInterceptionOption {
                                    id: option.id,
                                    kind: option.kind,
                                    source: option.source,
                                    share: option.share(),
                                })
                                .collect::<Vec<_>>()
                }
                (
                    InFlightStage::ReplacementChoice { .. }
                    | InFlightStage::ObjectGroupChoice { .. }
                    | InFlightStage::ComponentChoice { .. }
                    | InFlightStage::DiscardPlacementChoice { .. }
                    | InFlightStage::TextWordChoice { .. },
                    _,
                ) => unreachable!("extended outcomes validated before standard dispatch"),
                (InFlightStage::Payment(_), MagicOutcome::SuspendedPayment(value)) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.subject
                            == validation::payment_subject(in_flight.subject).ok_or_else(|| {
                                WireError::new(
                                    super::WireErrorKind::InFlightOutcomeMismatch,
                                    "in_flight.payment.subject",
                                )
                            })?
                        && value.player == in_flight.decision_player
                }
                (
                    InFlightStage::ManaAbilityChoice { .. },
                    MagicOutcome::SuspendedManaAbility(value),
                ) => {
                    value.id == in_flight.decision
                        && value.expected_revision == in_flight.decision_revision
                        && value.spell == in_flight.subject.object()
                        && value.player == in_flight.decision_player
                }
                _ => false,
            }
        },
    )
}

#[path = "checkpoint_extended_outcome.rs"]
mod extended_outcome;
use extended_outcome::validate_extended_in_flight_outcome;

#[cfg(test)]
#[path = "checkpoint_tests.rs"]
mod tests;
