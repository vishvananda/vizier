use std::collections::BTreeMap;
use std::fmt;

use prost::Message;
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_protocol::parse_text_message;
use vizier_protocol::vizier::{core::v1 as core, protocol::v1 as protocol, test::v1 as test};

use crate::state::{ObjectRole, RegionScope, ZoneKind};
use crate::{
    BlockAssignment, CardPack, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ScenarioError, Target, TargetSelection, ViewerProjection, decode_command,
    decode_target_selection, encode_command, encode_target_selection,
};

const SCENARIO_RNG_SEED: [u8; 32] = [0x53; 32];

#[path = "scenario_assertions.rs"]
mod assertions;
#[cfg(test)]
#[path = "scenario_tests.rs"]
mod tests;

use assertions::assert_transition;

#[derive(Debug)]
pub struct MagicScenarioFailure {
    pub step: Option<String>,
    pub error: ScenarioError,
}

impl MagicScenarioFailure {
    fn global(error: impl Into<ScenarioError>) -> Self {
        Self {
            step: None,
            error: error.into(),
        }
    }

    fn at(step: &str, error: impl Into<ScenarioError>) -> Self {
        Self {
            step: Some(step.to_owned()),
            error: error.into(),
        }
    }
}

impl fmt::Display for MagicScenarioFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.step {
            Some(step) => write!(formatter, "Magic scenario step {step:?}: {}", self.error),
            None => self.error.fmt(formatter),
        }
    }
}

impl std::error::Error for MagicScenarioFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicScenarioReport {
    pub steps: usize,
    pub committed_batches: usize,
    pub protocol_frames: usize,
    pub reconnects: usize,
    pub snapshot_round_trips: usize,
    pub production_replay_checked: bool,
    pub audit_replay_checked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SubmittedAction {
    meta: MagicCommandMeta,
    command: MagicCommand,
}

/// Parses and executes a descriptor-backed MTG Protobuf Text Format scenario.
///
/// Each command crosses the player protocol boundary before execution. The
/// scenario may checkpoint and reconnect at any step, then verifies production
/// event replay and command audit replay.
///
/// # Errors
///
/// Returns the first schema, setup, protocol, transition, projection,
/// checkpoint, or replay failure.
pub fn run_text_scenario(
    input: &str,
    pack: CardPack,
) -> Result<MagicScenarioReport, MagicScenarioFailure> {
    let scenario: test::MagicScenario = parse_text_message("vizier.test.v1.MagicScenario", input)
        .map_err(MagicScenarioFailure::global)?;
    let header = scenario
        .header
        .as_ref()
        .ok_or_else(|| MagicScenarioFailure::global(ScenarioError::missing("scenario.header")))?;
    if header.ruleset != "mtg-complete-state-v2" {
        return Err(MagicScenarioFailure::global(
            ScenarioError::UnsupportedRuleset(header.ruleset.clone()),
        ));
    }
    let setup = scenario
        .setup
        .as_ref()
        .ok_or_else(|| MagicScenarioFailure::global(ScenarioError::missing("scenario.setup")))?;
    let mut engine = build_engine(setup, pack.clone()).map_err(MagicScenarioFailure::global)?;
    let initial = engine.state().clone();
    let mut known = BTreeMap::new();
    let mut submitted = Vec::with_capacity(scenario.steps.len());
    let mut expected_outcomes = Vec::with_capacity(scenario.steps.len());
    let replay = scenario.replay.unwrap_or_default();
    let mut reconnects = 0;
    let mut snapshot_round_trips = 0;

    for (protocol_sequence, step) in (1..).zip(&scenario.steps) {
        if step.checkpoint_before_input {
            engine = checkpoint(&engine, pack.clone())
                .map_err(|message| MagicScenarioFailure::at(&step.label, message))?;
            snapshot_round_trips += 1;
        }
        let action = decode_action(&engine, step, &known)
            .map_err(|message| MagicScenarioFailure::at(&step.label, message))?;
        let action = cross_protocol(&engine, &action, protocol_sequence)
            .map_err(|message| MagicScenarioFailure::at(&step.label, message))?;
        known
            .entry(action.meta.command_id)
            .or_insert_with(|| action.clone());
        let outcome = engine.submit(action.meta, action.command.clone());
        let expected = step.expected.as_ref().ok_or_else(|| {
            MagicScenarioFailure::at(&step.label, ScenarioError::missing("step.expected"))
        })?;
        assert_transition(&engine, &outcome, expected)
            .map_err(|message| MagicScenarioFailure::at(&step.label, message))?;
        submitted.push(action);
        expected_outcomes.push(outcome);

        if step.disconnect_after_input {
            engine = checkpoint(&engine, pack.clone())
                .map_err(|message| MagicScenarioFailure::at(&step.label, message))?;
            reconnects += 1;
            snapshot_round_trips += 1;
        } else if replay.snapshot_round_trip {
            let restored = crate::wire::decode_snapshot_bytes(
                &crate::wire::encode_snapshot_bytes(engine.state()),
                &pack,
            )
            .map_err(|error| MagicScenarioFailure::at(&step.label, error))?;
            if restored != *engine.state() {
                return Err(MagicScenarioFailure::at(
                    &step.label,
                    ScenarioError::mismatch("state snapshot", "original", "round trip"),
                ));
            }
            snapshot_round_trips += 1;
        }
    }

    if replay.production_replay {
        let (replay_initial, batches) = crate::wire::decode_replay_bytes(
            &crate::wire::encode_replay_bytes(&initial, engine.batches()),
            &pack,
        )
        .map_err(MagicScenarioFailure::global)?;
        if replay_initial != initial {
            return Err(MagicScenarioFailure::global(ScenarioError::mismatch(
                "replay initial state",
                "recorded",
                "decoded",
            )));
        }
        let replayed = MagicEngine::production_replay(replay_initial, &batches)
            .map_err(MagicScenarioFailure::global)?;
        if replayed != *engine.state() {
            return Err(MagicScenarioFailure::global(ScenarioError::mismatch(
                "production replay state",
                "live state",
                "replayed state",
            )));
        }
    }
    if replay.audit_replay {
        assert_audit_replay(setup, pack, &submitted, &expected_outcomes, engine.state())?;
    }

    Ok(MagicScenarioReport {
        steps: scenario.steps.len(),
        committed_batches: engine.batches().len(),
        protocol_frames: scenario.steps.len(),
        reconnects,
        snapshot_round_trips,
        production_replay_checked: replay.production_replay,
        audit_replay_checked: replay.audit_replay,
    })
}

fn build_engine(
    setup: &test::MagicTestSetup,
    pack: CardPack,
) -> Result<MagicEngine, ScenarioError> {
    let match_id = decode_match_id(
        setup
            .match_id
            .as_ref()
            .ok_or_else(|| ScenarioError::missing("setup.match_id"))?,
    )?;
    if setup.players.len() != 2 {
        return Err(ScenarioError::InvalidInput {
            field: "setup.players",
            reason: "exactly two players are required",
        });
    }
    let players = setup
        .players
        .iter()
        .map(|deck| {
            let player = PlayerId(
                deck.player
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("deck.player"))?
                    .value,
            );
            let cards = deck
                .oracle_ids
                .iter()
                .map(|oracle| {
                    pack.id_for_oracle(oracle)
                        .ok_or_else(|| ScenarioError::UnknownOracle(oracle.clone()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((player, cards))
        })
        .collect::<Result<Vec<_>, ScenarioError>>()?;
    let players: [_; 2] = players
        .try_into()
        .map_err(|_| ScenarioError::InvalidInput {
            field: "setup.players",
            reason: "exactly two players are required",
        })?;
    let opening_hand = usize::try_from(setup.opening_hand)
        .map_err(|_| ScenarioError::NumericOverflow("setup.opening_hand"))?;
    if setup.complete_match {
        if setup.starting_life != 20 {
            return Err(ScenarioError::InvalidInput {
                field: "setup.starting_life",
                reason: "complete matches start at 20 life",
            });
        }
        MagicEngine::new_complete_match(match_id, SCENARIO_RNG_SEED, pack, players, opening_hand)
            .map_err(ScenarioError::from)
    } else {
        MagicEngine::new_configured(
            match_id,
            SCENARIO_RNG_SEED,
            pack,
            players,
            opening_hand,
            setup.starting_life,
        )
        .map_err(ScenarioError::from)
    }
}

fn decode_match_id(value: &core::MatchId) -> Result<MatchId, ScenarioError> {
    value
        .value
        .clone()
        .try_into()
        .map(MatchId)
        .map_err(|_| ScenarioError::InvalidInput {
            field: "match_id.value",
            reason: "must contain exactly 16 bytes",
        })
}

fn checkpoint(engine: &MagicEngine, pack: CardPack) -> Result<MagicEngine, ScenarioError> {
    crate::wire::decode_checkpoint_bytes(&crate::wire::encode_checkpoint_bytes(engine), pack)
        .map_err(ScenarioError::from)
}

fn decode_action(
    engine: &MagicEngine,
    step: &test::MagicScenarioStep,
    known: &BTreeMap<ClientCommandId, SubmittedAction>,
) -> Result<SubmittedAction, ScenarioError> {
    use test::magic_scenario_step::Input;
    match step
        .input
        .as_ref()
        .ok_or_else(|| ScenarioError::missing("step.input"))?
    {
        Input::Command(input) => {
            let player = PlayerId(
                input
                    .player
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("command.player"))?
                    .value,
            );
            let command_id = ClientCommandId(
                input
                    .command_id
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("command.command_id"))?
                    .value,
            );
            Ok(SubmittedAction {
                meta: MagicCommandMeta {
                    match_id: engine.match_id(),
                    command_id,
                    actor: ActorId(100 + u64::from(player.0)),
                    player,
                    base_revision: engine.state().revision(),
                    origin: vizier_magic::CommandOrigin::Player,
                },
                command: decode_test_command(
                    engine,
                    player,
                    input
                        .command
                        .as_ref()
                        .ok_or_else(|| ScenarioError::missing("command.command"))?,
                )?,
            })
        }
        Input::Resend(value) => {
            let id = ClientCommandId(
                value
                    .command_id
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("resend.command_id"))?
                    .value,
            );
            known
                .get(&id)
                .cloned()
                .ok_or(ScenarioError::UnknownCommand(id))
        }
    }
}

fn decode_test_command(
    engine: &MagicEngine,
    player: PlayerId,
    value: &test::MagicTestCommand,
) -> Result<MagicCommand, ScenarioError> {
    use test::magic_test_command::Kind;
    match value
        .kind
        .as_ref()
        .ok_or_else(|| ScenarioError::missing("test_command.kind"))?
    {
        Kind::KeepOpeningHand(_) => Ok(MagicCommand::KeepOpeningHand),
        Kind::AutoPay(_) => {
            let payment = engine
                .pending_payment()
                .ok_or(ScenarioError::InvalidInput {
                    field: "auto_pay",
                    reason: "a payment must be pending",
                })?;
            Ok(MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            })
        }
        Kind::PlayLand(value) => find_object(engine, player, &value.oracle_id, ZoneKind::Hand)
            .map(|object| MagicCommand::PlayLand { object }),
        Kind::ActivateManaAbility(value) => {
            find_object(engine, player, &value.oracle_id, ZoneKind::Battlefield).map(|source| {
                MagicCommand::ActivateManaAbility {
                    activation: crate::ManaAbilityActivation {
                        source,
                        ability_ordinal: value.ability_ordinal,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                }
            })
        }
        Kind::CastSpell(value) => find_object(engine, player, &value.oracle_id, ZoneKind::Hand)
            .map(|object| MagicCommand::CastSpell { object }),
        Kind::ChoosePlayerTarget(value) => {
            let decision = engine
                .project(player)
                .decision
                .ok_or(ScenarioError::InvalidInput {
                    field: "choose_player_target",
                    reason: "a target decision must be pending",
                })?;
            let group = decision
                .groups
                .first()
                .ok_or(ScenarioError::UnexpectedShape(
                    "target decision has no groups",
                ))?;
            Ok(MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.revision,
                groups: vec![TargetSelection {
                    group_id: group.id,
                    targets: vec![Target::Player(PlayerId(
                        value
                            .player
                            .as_ref()
                            .ok_or_else(|| ScenarioError::missing("target.player"))?
                            .value,
                    ))],
                    divisions: Vec::new(),
                }],
            })
        }
        Kind::PassPriority(_) => Ok(MagicCommand::PassPriority),
        Kind::DeclareAttackers(value) => {
            let attackers = value
                .attacker_oracle_ids
                .iter()
                .map(|oracle| find_object(engine, player, oracle, ZoneKind::Battlefield))
                .collect::<Result<Vec<_>, _>>()?;
            let defender = PlayerId(
                value
                    .defender
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("attack.defender"))?
                    .value,
            );
            Ok(MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers,
                defender,
                bands: Vec::new(),
            })
        }
        Kind::DeclareBlockers(value) => value
            .blocks
            .iter()
            .map(|block| {
                let attacker = engine
                    .state()
                    .active_flow_context()
                    .ok()
                    .and_then(|context| context.flow().turn.player.active())
                    .ok_or(ScenarioError::UnexpectedShape("active player is missing"))?;
                Ok(BlockAssignment {
                    blocker: find_object(
                        engine,
                        player,
                        &block.blocker_oracle_id,
                        ZoneKind::Battlefield,
                    )?,
                    attacker: find_object(
                        engine,
                        attacker,
                        &block.attacker_oracle_id,
                        ZoneKind::Battlefield,
                    )?,
                })
            })
            .collect::<Result<Vec<_>, ScenarioError>>()
            .map(|blocks| MagicCommand::DeclareBlockers { blocks }),
    }
}

fn find_object(
    engine: &MagicEngine,
    player: PlayerId,
    oracle: &str,
    zone: ZoneKind,
) -> Result<ObjectId, ScenarioError> {
    let definition = engine
        .card_pack()
        .id_for_oracle(oracle)
        .ok_or_else(|| ScenarioError::UnknownOracle(oracle.to_owned()))?;
    engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            if object_definition(object)? != definition {
                return None;
            }
            let region = engine
                .state()
                .active_instance()
                .regions
                .get(object.location.region)?;
            if region.kind != zone {
                return None;
            }
            let controlled = match (&region.scope, &object.role) {
                (RegionScope::Player(owner), _) => *owner == player,
                (_, ObjectRole::Permanent(value)) => value.base_controller == player,
                _ => true,
            };
            controlled.then_some(id)
        })
        .ok_or_else(|| ScenarioError::MissingObject {
            oracle: oracle.to_owned(),
            zone,
            player,
        })
}

fn object_definition(object: &crate::state::ObjectState) -> Option<crate::DefinitionId> {
    object
        .representation
        .card_like()
        .and_then(crate::state::CardLikeRepresentation::card_definition)
}

fn active_game(engine: &MagicEngine) -> &crate::state::GameInstanceState {
    engine.state().active_instance()
}

fn cross_protocol(
    engine: &MagicEngine,
    action: &SubmittedAction,
    sequence: u64,
) -> Result<SubmittedAction, ScenarioError> {
    let mut projection = ViewerProjection::new(action.meta.player, 1);
    let view = engine.project_with(&mut projection);
    let payload = match &action.command {
        MagicCommand::ChooseTargets { .. } => {
            protocol::client_envelope::Payload::Decision(protocol::ClientDecision {
                meta: Some(encode_meta(action.meta)),
                player_view_delivery: None,
                last_applied_event: Some(core::EventSeq {
                    value: engine.state().next_event().0,
                }),
                answer: Some(protocol::client_decision::Answer::MtgTargets(
                    encode_target_selection(&action.command, |object| {
                        projection.issued_handle(object)
                    })
                    .map_err(ScenarioError::from)?,
                )),
            })
        }
        MagicCommand::ChoosePayment { .. } => return Ok(action.clone()),
        _ => protocol::client_envelope::Payload::Command(protocol::ClientCommand {
            meta: Some(encode_meta(action.meta)),
            player_view_delivery: None,
            last_applied_event: Some(core::EventSeq {
                value: engine.state().next_event().0,
            }),
            game: Some(protocol::client_command::Game::Mtg(
                encode_command(&action.command, |object| projection.issued_handle(object))
                    .map_err(ScenarioError::from)?,
            )),
        }),
    };
    let envelope = protocol::ClientEnvelope {
        protocol: Some(protocol::ProtocolVersion { major: 1, minor: 0 }),
        match_id: Some(core::MatchId {
            value: action.meta.match_id.0.to_vec(),
        }),
        connection_id: Some(protocol::ConnectionId {
            value: [u8::try_from(action.meta.player.0).unwrap_or(0); 16].to_vec(),
        }),
        client_message_seq: sequence,
        payload: Some(payload),
    };
    let decoded = vizier_protocol::decode_client_frame(&envelope.encode_to_vec())
        .map_err(ScenarioError::from)?
        .into_inner();
    let (meta, command) = match decoded
        .payload
        .ok_or_else(|| ScenarioError::missing("decoded_client.payload"))?
    {
        protocol::client_envelope::Payload::Command(command) => {
            let meta = decode_meta(
                command
                    .meta
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("decoded_command.meta"))?,
            )?;
            let Some(protocol::client_command::Game::Mtg(command)) = command.game else {
                return Err(ScenarioError::UnexpectedShape(
                    "decoded MTG command is missing",
                ));
            };
            let command =
                decode_command(command, |handle| projection.resolve(handle), &view.actions)
                    .map_err(ScenarioError::from)?;
            (meta, command)
        }
        protocol::client_envelope::Payload::Decision(decision) => {
            let meta = decode_meta(
                decision
                    .meta
                    .as_ref()
                    .ok_or_else(|| ScenarioError::missing("decoded_decision.meta"))?,
            )?;
            let Some(protocol::client_decision::Answer::MtgTargets(answer)) = decision.answer
            else {
                return Err(ScenarioError::UnexpectedShape(
                    "decoded target answer changed kind",
                ));
            };
            let command = decode_target_selection(answer, |handle| projection.resolve(handle))
                .map_err(ScenarioError::from)?;
            (meta, command)
        }
        _ => {
            return Err(ScenarioError::UnexpectedShape(
                "decoded payload changed kind",
            ));
        }
    };
    Ok(SubmittedAction { meta, command })
}

fn encode_meta(value: MagicCommandMeta) -> core::CommandMeta {
    core::CommandMeta {
        match_id: Some(core::MatchId {
            value: value.match_id.0.to_vec(),
        }),
        command_id: Some(core::ClientCommandId {
            value: value.command_id.0,
        }),
        actor: Some(core::ActorId {
            value: value.actor.0,
        }),
        player: Some(core::PlayerId {
            value: value.player.0,
        }),
        base_revision: Some(core::StateRevision {
            value: value.base_revision.0,
        }),
    }
}

fn decode_meta(value: &core::CommandMeta) -> Result<MagicCommandMeta, ScenarioError> {
    Ok(MagicCommandMeta {
        match_id: decode_match_id(
            value
                .match_id
                .as_ref()
                .ok_or_else(|| ScenarioError::missing("meta.match_id"))?,
        )?,
        command_id: ClientCommandId(
            value
                .command_id
                .as_ref()
                .ok_or_else(|| ScenarioError::missing("meta.command_id"))?
                .value,
        ),
        actor: ActorId(
            value
                .actor
                .as_ref()
                .ok_or_else(|| ScenarioError::missing("meta.actor"))?
                .value,
        ),
        player: PlayerId(
            value
                .player
                .as_ref()
                .ok_or_else(|| ScenarioError::missing("meta.player"))?
                .value,
        ),
        base_revision: vizier_core::StateRevision(
            value
                .base_revision
                .as_ref()
                .ok_or_else(|| ScenarioError::missing("meta.base_revision"))?
                .value,
        ),
        origin: vizier_magic::CommandOrigin::Player,
    })
}

fn assert_audit_replay(
    setup: &test::MagicTestSetup,
    pack: CardPack,
    actions: &[SubmittedAction],
    outcomes: &[MagicOutcome],
    final_state: &crate::MagicState,
) -> Result<(), MagicScenarioFailure> {
    let mut engine = build_engine(setup, pack).map_err(MagicScenarioFailure::global)?;
    for (index, (action, expected)) in actions.iter().zip(outcomes).enumerate() {
        let actual = engine.submit(action.meta, action.command.clone());
        if actual != *expected {
            return Err(MagicScenarioFailure::global(ScenarioError::mismatch(
                "audit replay outcome",
                format!("recorded outcome at step {}", index + 1),
                format!("replayed outcome at step {}", index + 1),
            )));
        }
    }
    if engine.state() != final_state {
        return Err(MagicScenarioFailure::global(ScenarioError::mismatch(
            "audit replay final state",
            "live state",
            "replayed state",
        )));
    }
    Ok(())
}
