use std::collections::BTreeSet;

use vizier_core::{ClientCommandId, DecisionId, EventSeq, MatchId, RngSnapshot, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::event::{
    decode_damage_event, decode_zone_batch, encode_damage_event, encode_zone_batch,
};
#[cfg(test)]
use super::game_id;
use super::{
    WireError, decode_continuation_id, decode_counter_kind_id, decode_entity, decode_game_id,
    decode_hash, decode_location, decode_object_id, decode_player, decode_program_id,
    decode_rng_algorithm, decode_rule_tag, decode_source, decode_team_id, decode_token_id,
    decode_transaction_id, decode_typed, encode_continuation_id, encode_counter_kind_id,
    encode_entity, encode_game_id, encode_hash, encode_location, encode_object_id, encode_player,
    encode_program_id, encode_rng_algorithm, encode_rule_tag, encode_source, encode_team_id,
    encode_token_id, encode_transaction_id, encode_typed, required,
};
use crate::state::{
    BoundaryStage, ContinuationState, CounterSubject, DecisionState, EventProposal,
    EventProposalKind, ExecutionState, TransactionState,
};

pub(crate) fn encode_rng(value: RngSnapshot) -> wire::RngSnapshot {
    let low = u64::try_from(value.word_position() & u128::from(u64::MAX))
        .expect("masked RNG position fits u64");
    let high = u64::try_from(value.word_position() >> 64).expect("shifted RNG position fits u64");
    wire::RngSnapshot {
        algorithm: encode_rng_algorithm(value.algorithm()),
        key: value.private_key().to_vec(),
        commitment: Some(encode_hash(value.commitment())),
        stream: value.stream(),
        draw_position_low: low,
        draw_position_high: high,
    }
}

pub(crate) fn decode_rng(
    value: wire::RngSnapshot,
    match_id: MatchId,
) -> Result<RngSnapshot, WireError> {
    let algorithm = decode_rng_algorithm(value.algorithm, "rng.algorithm")?;
    let key = value
        .key
        .try_into()
        .map_err(|_| WireError::new(super::WireErrorKind::InvalidKey, "rng.key"))?;
    RngSnapshot::from_private_parts(
        match_id,
        algorithm,
        key,
        decode_hash(
            required(value.commitment, "rng.commitment")?,
            "rng.commitment",
        )?,
        value.stream,
        u128::from(value.draw_position_low) | (u128::from(value.draw_position_high) << 64),
    )
    .map_err(|_| WireError::new(super::WireErrorKind::CommitmentMismatch, "rng.commitment"))
}

pub(crate) fn encode_execution(value: &ExecutionState) -> wire::ExecutionState {
    use wire::execution_state::Kind;
    wire::ExecutionState {
        kind: Some(match value {
            ExecutionState::Ready => Kind::Ready(wire::Empty {}),
            ExecutionState::Running { flow, transaction } => {
                Kind::Running(wire::RunningExecution {
                    flow: Some(encode_entity(*flow)),
                    transaction: Some(encode_transaction(transaction)),
                })
            }
            ExecutionState::AwaitingDecision {
                flow,
                transaction,
                decision,
                continuation,
            } => Kind::Awaiting(wire::AwaitingExecution {
                flow: Some(encode_entity(*flow)),
                transaction: Some(encode_transaction(transaction)),
                decision: Some(encode_decision(decision)),
                continuation: Some(encode_continuation(continuation)),
            }),
            ExecutionState::BoundaryWork { flow, stage } => {
                Kind::Boundary(wire::BoundaryExecution {
                    flow: Some(encode_entity(*flow)),
                    stage: encode_boundary(*stage),
                })
            }
            ExecutionState::Faulted { flow, code } => Kind::Faulted(wire::FaultedExecution {
                flow: flow.map(encode_entity),
                code_rule: Some(encode_rule_tag(*code)),
            }),
            ExecutionState::SuspendedBySubgame {
                flow,
                child,
                source,
                controller,
                result_players,
                continuation,
            } => Kind::Subgame(wire::SubgameExecution {
                flow: Some(encode_entity(*flow)),
                child: Some(encode_game_id(*child)),
                source: Some(super::encode_reference(source)),
                controller: Some(encode_player(*controller)),
                result_players: match result_players {
                    vizier_content_magic::SubgameResultPlayers::Nonwinners => 1,
                    vizier_content_magic::SubgameResultPlayers::Winners => 2,
                    vizier_content_magic::SubgameResultPlayers::Participants => 3,
                },
                continuation: Some(encode_continuation(continuation)),
            }),
        }),
    }
}

pub(crate) fn decode_execution(
    value: wire::ExecutionState,
    match_id: MatchId,
) -> Result<ExecutionState, WireError> {
    use wire::execution_state::Kind;
    match required(value.kind, "execution.kind")? {
        Kind::Ready(_) => Ok(ExecutionState::Ready),
        Kind::Running(value) => Ok(ExecutionState::Running {
            flow: decode_entity(required(value.flow, "execution.running.flow")?)?,
            transaction: Box::new(decode_transaction(
                required(value.transaction, "execution.running.transaction")?,
                match_id,
            )?),
        }),
        Kind::Awaiting(value) => Ok(ExecutionState::AwaitingDecision {
            flow: decode_entity(required(value.flow, "execution.awaiting.flow")?)?,
            transaction: Box::new(decode_transaction(
                required(value.transaction, "execution.awaiting.transaction")?,
                match_id,
            )?),
            decision: Box::new(decode_decision(required(
                value.decision,
                "execution.awaiting.decision",
            )?)?),
            continuation: Box::new(decode_continuation(required(
                value.continuation,
                "execution.awaiting.continuation",
            )?)?),
        }),
        Kind::Boundary(value) => Ok(ExecutionState::BoundaryWork {
            flow: decode_entity(required(value.flow, "execution.boundary.flow")?)?,
            stage: decode_boundary(value.stage)?,
        }),
        Kind::Faulted(value) => Ok(ExecutionState::Faulted {
            flow: value.flow.map(decode_entity).transpose()?,
            code: decode_rule_tag(value.code_rule, "execution.faulted.code_rule")?,
        }),
        Kind::Subgame(value) => Ok(ExecutionState::SuspendedBySubgame {
            flow: decode_entity(required(value.flow, "execution.subgame.flow")?)?,
            child: decode_game_id(value.child, "execution.subgame.child")?,
            source: super::decode_reference(required(value.source, "execution.subgame.source")?)?,
            controller: decode_player(required(value.controller, "execution.subgame.controller")?),
            result_players: match value.result_players {
                1 => vizier_content_magic::SubgameResultPlayers::Nonwinners,
                2 => vizier_content_magic::SubgameResultPlayers::Winners,
                3 => vizier_content_magic::SubgameResultPlayers::Participants,
                _ => {
                    return Err(WireError::new(
                        super::WireErrorKind::UnknownTag,
                        "execution.subgame.result_players",
                    ));
                }
            },
            continuation: Box::new(decode_continuation(required(
                value.continuation,
                "execution.subgame.continuation",
            )?)?),
        }),
    }
}

fn encode_transaction(value: &TransactionState) -> wire::TransactionState {
    let TransactionState {
        id,
        command,
        base_revision,
        staged_events,
        proposals,
        consumed_replacements,
        rng_checkpoint,
    } = value;
    wire::TransactionState {
        id: Some(encode_transaction_id(*id)),
        command: Some(core::ClientCommandId { value: command.0 }),
        base_revision: Some(core::StateRevision {
            value: base_revision.0,
        }),
        staged_events: staged_events
            .iter()
            .map(|value| core::EventSeq { value: value.0 })
            .collect(),
        proposals: proposals.iter().map(encode_proposal).collect(),
        consumed_replacements: consumed_replacements
            .iter()
            .copied()
            .map(encode_entity)
            .collect(),
        rng_checkpoint: Some(encode_rng(*rng_checkpoint)),
    }
}

fn decode_transaction(
    value: wire::TransactionState,
    match_id: MatchId,
) -> Result<TransactionState, WireError> {
    Ok(TransactionState {
        id: decode_transaction_id(value.id, "transaction.id")?,
        command: ClientCommandId(required(value.command, "transaction.command")?.value),
        base_revision: StateRevision(
            required(value.base_revision, "transaction.base_revision")?.value,
        ),
        staged_events: value
            .staged_events
            .into_iter()
            .map(|value| EventSeq(value.value))
            .collect(),
        proposals: value
            .proposals
            .into_iter()
            .map(decode_proposal)
            .collect::<Result<_, _>>()?,
        consumed_replacements: value
            .consumed_replacements
            .into_iter()
            .map(decode_entity)
            .collect::<Result<BTreeSet<_>, _>>()?,
        rng_checkpoint: decode_rng(
            required(value.rng_checkpoint, "transaction.rng_checkpoint")?,
            match_id,
        )?,
    })
}

fn encode_proposal(value: &EventProposal) -> wire::EventProposal {
    use wire::event_proposal::Kind;
    let EventProposal { source, kind } = value;
    wire::EventProposal {
        source: Some(encode_source(source)),
        kind: Some(match kind {
            EventProposalKind::Damage(value) => Kind::Damage(encode_damage_event(value)),
            EventProposalKind::LifeChange {
                game,
                player,
                amount,
            } => Kind::LifeChange(wire::LifeChangeProposal {
                game: Some(encode_game_id(*game)),
                player: Some(encode_player(*player)),
                amount: amount.get(),
            }),
            EventProposalKind::ZoneChange(value) => Kind::ZoneChange(encode_zone_batch(value)),
            EventProposalKind::DrawCards {
                game,
                player,
                count,
            } => Kind::DrawCards(wire::DrawCardsProposal {
                game: Some(encode_game_id(*game)),
                player: Some(encode_player(*player)),
                count: *count,
            }),
            EventProposalKind::CounterChange {
                subject,
                kind,
                amount,
            } => Kind::CounterChange(wire::CounterChangeProposal {
                subject: Some(encode_counter_subject(*subject)),
                counter_kind: Some(encode_counter_kind_id(*kind)),
                amount: amount.get(),
            }),
            EventProposalKind::CreateToken {
                game,
                controller,
                definition,
                destination,
                count,
            } => Kind::CreateToken(wire::CreateTokenProposal {
                game: Some(encode_game_id(*game)),
                controller: Some(encode_player(*controller)),
                definition: Some(encode_token_id(*definition)),
                destination: Some(encode_location(*destination)),
                count: *count,
            }),
            EventProposalKind::Discard { object } => Kind::Discard(wire::DiscardProposal {
                object: Some(encode_object_id(*object)),
            }),
            EventProposalKind::TapState { object, tapped } => {
                Kind::TapState(wire::TapStateProposal {
                    object: Some(encode_object_id(*object)),
                    tapped: *tapped,
                })
            }
        }),
    }
}

fn decode_proposal(value: wire::EventProposal) -> Result<EventProposal, WireError> {
    use wire::event_proposal::Kind;

    Ok(EventProposal {
        source: decode_source(required(value.source, "proposal.source")?)?,
        kind: match required(value.kind, "proposal.kind")? {
            Kind::Damage(value) => EventProposalKind::Damage(decode_damage_event(value)?),
            Kind::LifeChange(value) => EventProposalKind::LifeChange {
                game: decode_game_id(value.game, "game")?,
                player: decode_player(required(value.player, "proposal.life_change.player")?),
                amount: value.amount.into(),
            },
            Kind::ZoneChange(value) => EventProposalKind::ZoneChange(decode_zone_batch(value)?),
            Kind::DrawCards(value) => EventProposalKind::DrawCards {
                game: decode_game_id(value.game, "game")?,
                player: decode_player(required(value.player, "proposal.draw_cards.player")?),
                count: value.count,
            },
            Kind::CounterChange(value) => EventProposalKind::CounterChange {
                subject: decode_counter_subject(required(
                    value.subject,
                    "proposal.counter_change.subject",
                )?)?,
                kind: decode_counter_kind_id(
                    value.counter_kind,
                    "proposal.counter_change.counter_kind",
                )?,
                amount: value.amount.into(),
            },
            Kind::CreateToken(value) => EventProposalKind::CreateToken {
                game: decode_game_id(value.game, "game")?,
                controller: decode_player(required(
                    value.controller,
                    "proposal.create_token.controller",
                )?),
                definition: decode_token_id(value.definition, "proposal.create_token.definition")?,
                destination: decode_location(required(
                    value.destination,
                    "proposal.create_token.destination",
                )?)?,
                count: value.count,
            },
            Kind::Discard(value) => EventProposalKind::Discard {
                object: decode_object_id(required(value.object, "proposal.discard.object")?)?,
            },
            Kind::TapState(value) => EventProposalKind::TapState {
                object: decode_object_id(required(value.object, "proposal.tap_state.object")?)?,
                tapped: value.tapped,
            },
        },
    })
}

fn encode_counter_subject(value: CounterSubject) -> wire::CounterSubject {
    use wire::counter_subject::Kind;

    wire::CounterSubject {
        kind: Some(match value {
            CounterSubject::Object(object) => Kind::Object(encode_object_id(object)),
            CounterSubject::Player { game, player } => Kind::Player(wire::GamePlayer {
                game: Some(encode_game_id(game)),
                player: Some(encode_player(player)),
            }),
            CounterSubject::Team { game, team } => Kind::Team(wire::GameTeam {
                game: Some(encode_game_id(game)),
                team: Some(encode_team_id(team)),
            }),
        }),
    }
}

fn decode_counter_subject(value: wire::CounterSubject) -> Result<CounterSubject, WireError> {
    use wire::counter_subject::Kind;

    match required(value.kind, "counter_subject.kind")? {
        Kind::Object(value) => decode_object_id(value).map(CounterSubject::Object),
        Kind::Player(value) => Ok(CounterSubject::Player {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "counter_subject.player")?),
        }),
        Kind::Team(value) => Ok(CounterSubject::Team {
            game: decode_game_id(value.game, "game")?,
            team: decode_team_id(value.team, "counter_subject.team")?,
        }),
    }
}

fn encode_decision(value: &DecisionState) -> wire::DecisionState {
    let DecisionState {
        id,
        kind,
        subject,
        authority,
        choices,
        expected_revision,
    } = value;
    wire::DecisionState {
        id: Some(core::DecisionId { value: id.0 }),
        kind_rule: Some(encode_rule_tag(*kind)),
        subject: Some(encode_player(*subject)),
        authority: Some(encode_player(*authority)),
        choices: choices.iter().map(encode_typed).collect(),
        expected_revision: Some(core::StateRevision {
            value: expected_revision.0,
        }),
    }
}

fn decode_decision(value: wire::DecisionState) -> Result<DecisionState, WireError> {
    Ok(DecisionState {
        id: DecisionId(required(value.id, "decision.id")?.value),
        kind: decode_rule_tag(value.kind_rule, "decision.kind_rule")?,
        subject: decode_player(required(value.subject, "decision.subject")?),
        authority: decode_player(required(value.authority, "decision.authority")?),
        choices: value
            .choices
            .into_iter()
            .map(decode_typed)
            .collect::<Result<_, _>>()?,
        expected_revision: StateRevision(
            required(value.expected_revision, "decision.expected_revision")?.value,
        ),
    })
}

fn encode_continuation(value: &ContinuationState) -> wire::ContinuationState {
    let ContinuationState {
        id,
        program,
        instruction,
        frames,
        registers,
        live_objects,
        semantic_work,
        choices,
    } = value;
    wire::ContinuationState {
        id: Some(encode_continuation_id(*id)),
        program: Some(encode_program_id(*program)),
        instruction: *instruction,
        frames: frames.clone(),
        registers: registers.iter().map(encode_typed).collect(),
        live_objects: live_objects.iter().copied().map(encode_object_id).collect(),
        semantic_work: *semantic_work,
        choices: choices
            .as_ref()
            .map(super::object::encode_choices_for_execution),
    }
}

fn decode_continuation(value: wire::ContinuationState) -> Result<ContinuationState, WireError> {
    Ok(ContinuationState {
        id: decode_continuation_id(value.id, "continuation.id")?,
        program: decode_program_id(value.program, "continuation.program")?,
        instruction: value.instruction,
        frames: value.frames,
        registers: value
            .registers
            .into_iter()
            .map(decode_typed)
            .collect::<Result<_, _>>()?,
        live_objects: value
            .live_objects
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        semantic_work: value.semantic_work,
        choices: value
            .choices
            .map(super::object::decode_choices_for_execution)
            .transpose()?,
    })
}

/// Encodes the shared work-stage tag used by checkpoints and host responses.
#[must_use]
pub const fn encode_boundary(value: BoundaryStage) -> i32 {
    match value {
        BoundaryStage::StateBasedActions => wire::BoundaryStage::StateBasedActions as i32,
        BoundaryStage::TriggerCollection => wire::BoundaryStage::TriggerCollection as i32,
        BoundaryStage::TriggerPlacement => wire::BoundaryStage::TriggerPlacement as i32,
        BoundaryStage::PriorityGrant => wire::BoundaryStage::PriorityGrant as i32,
        BoundaryStage::SubgameReturn => wire::BoundaryStage::SubgameReturn as i32,
        BoundaryStage::Evaluation => wire::BoundaryStage::Evaluation as i32,
    }
}

pub(crate) fn decode_boundary(value: i32) -> Result<BoundaryStage, WireError> {
    match wire::BoundaryStage::try_from(value) {
        Ok(wire::BoundaryStage::StateBasedActions) => Ok(BoundaryStage::StateBasedActions),
        Ok(wire::BoundaryStage::TriggerCollection) => Ok(BoundaryStage::TriggerCollection),
        Ok(wire::BoundaryStage::TriggerPlacement) => Ok(BoundaryStage::TriggerPlacement),
        Ok(wire::BoundaryStage::PriorityGrant) => Ok(BoundaryStage::PriorityGrant),
        Ok(wire::BoundaryStage::SubgameReturn) => Ok(BoundaryStage::SubgameReturn),
        Ok(wire::BoundaryStage::Evaluation) => Ok(BoundaryStage::Evaluation),
        Ok(wire::BoundaryStage::Unspecified) | Err(_) => Err(WireError::new(
            super::WireErrorKind::UnknownTag,
            "execution.boundary_stage",
        )),
    }
}

#[cfg(test)]
mod tests {
    use vizier_content_magic::TokenDefId;
    use vizier_core::{ObjectId, PlayerId};

    use super::*;
    use crate::state::{
        CounterKindId, DamageEvent, DamageRecipient, DamageSourceAssignment, ObjectLocation,
        ObjectReference, RegionId, RuleTag, RulesSource, TeamId, ZoneChangeBatch,
    };

    #[test]
    fn boundary_stages_keep_their_tags_and_reject_unknown_values() {
        for (tag, stage) in [
            (1, BoundaryStage::StateBasedActions),
            (2, BoundaryStage::TriggerCollection),
            (3, BoundaryStage::TriggerPlacement),
            (4, BoundaryStage::PriorityGrant),
            (5, BoundaryStage::SubgameReturn),
            (6, BoundaryStage::Evaluation),
        ] {
            assert_eq!(encode_boundary(stage), tag);
            assert_eq!(decode_boundary(tag).unwrap(), stage);
        }
        for tag in [0, -1, 7, i32::MAX] {
            assert!(decode_boundary(tag).is_err());
        }
    }

    #[test]
    fn every_typed_event_proposal_round_trips() {
        let game = game_id(0);
        let object = ObjectId::from_parts(3, 1);
        let location = ObjectLocation {
            region: RegionId::from_index(4),
            container: None,
        };
        let proposals = vec![
            EventProposalKind::Damage(DamageEvent {
                results: Vec::new(),
                assignments: vec![DamageSourceAssignment {
                    source: ObjectReference::Live(object),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![DamageRecipient::Player {
                        game,
                        player: PlayerId(1),
                        amount: 3_i64.into(),
                    }],
                    exceptions: crate::state::DamageExceptions::default(),
                }],
                prevention: Vec::new(),
            }),
            EventProposalKind::LifeChange {
                game,
                player: PlayerId(1),
                amount: 2_i64.into(),
            },
            EventProposalKind::DrawCards {
                game,
                player: PlayerId(2),
                count: 2,
            },
            EventProposalKind::CounterChange {
                subject: CounterSubject::Team {
                    game,
                    team: TeamId(7),
                },
                kind: CounterKindId(8),
                amount: (-1_i64).into(),
            },
            EventProposalKind::CreateToken {
                game,
                controller: PlayerId(1),
                definition: TokenDefId::from_index(9),
                destination: location,
                count: 3,
            },
            EventProposalKind::Discard { object },
            EventProposalKind::TapState {
                object,
                tapped: true,
            },
        ];

        for kind in proposals {
            let proposal = EventProposal {
                source: RulesSource::Rule(RuleTag(11)),
                kind,
            };
            assert_eq!(
                decode_proposal(encode_proposal(&proposal)).expect("typed proposal"),
                proposal
            );
        }

        let invalid_zone = EventProposal {
            source: RulesSource::Rule(RuleTag(11)),
            kind: EventProposalKind::ZoneChange(ZoneChangeBatch {
                game,
                simultaneous: true,
                transitions: Vec::new(),
                relations: Vec::new(),
                records: Vec::new(),
                entry_attachment: None,
            }),
        };
        assert_eq!(
            decode_proposal(encode_proposal(&invalid_zone))
                .expect_err("empty zone proposal")
                .kind,
            crate::WireErrorKind::EmptyCollection
        );
    }
}
