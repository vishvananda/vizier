//! Three-seat starts and independent recipient continuations for directional attacks.
use crate::{common, knight};
use vizier_core::{Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{
    CardLikeRepresentation, DecisionValue, DefenderRef, ObjectReference, PhaseKind, PlayerTopology,
    PriorityState, SeatId, StepKind, TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{
    AttackerDefender, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, SemanticLocation,
    SemanticRegionHandle, SemanticRootHypothesis, SimulationError, ViewerProjection,
};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const C: PlayerId = PlayerId(3);
const LAND: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const CREATURE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const WALKER: &str = "dfb5f660-fd8b-4b7b-934c-6a71cd182f15";

pub(crate) fn root(game: &MagicEngine, viewer: PlayerId) -> Result<MagicEngine, SimulationError> {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(decoded, view);
    if game.pending_value_decision().is_some() {
        let prompt = decoded.view().value_choice.as_ref();
        if viewer == A {
            assert_eq!(prompt.unwrap().labels, ["Left", "Right"]);
        } else {
            assert!(prompt.is_none());
            assert!(decoded.recipient().graph().pending_value_choice.is_none());
        }
    }
    let mut hypothesis = SemanticRootHypothesis {
        rights: game.recipient_hidden_rights(viewer).unwrap(),
        ..game
            .recipient_audit_successors(&projection, &decoded)
            .unwrap()
    };
    let flow = game.state().active_flow_context().unwrap();
    for player in game.players() {
        let definitions = |zone| {
            common::region(game, player, zone)
                .into_iter()
                .map(|id| {
                    flow.objects()
                        .find(|(object, _)| *object == id)
                        .unwrap()
                        .1
                        .representation
                        .card_like()
                        .and_then(CardLikeRepresentation::card_definition)
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let mut library = definitions(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, definitions(ZoneKind::Hand));
    }
    MagicEngine::from_semantic_graph(
        MatchId([74; 16]),
        [74; 32],
        game.card_pack().clone(),
        decoded.recipient().graph(),
        &hypothesis,
    )
}

pub(crate) fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

pub(crate) fn pay(game: &mut MagicEngine, id: &mut u64, result: MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = result {
        let pending = game.pending_command_id().unwrap();
        committed(&common::issued_payment(game, &payment, pending));
        *id = pending.0 + 1;
    } else {
        committed(&result);
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, player: PlayerId, oracle: &str) {
    let object = knight::object_in(game, Some(player), ZoneKind::Hand, oracle);
    let result = common::issued(game, id, player, &MagicCommand::CastSpell { object });
    pay(game, id, result);
}

pub(crate) fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in game.players() {
        committed(&common::pass(game, id));
    }
}

fn until_main(game: &mut MagicEngine, id: &mut u64, actor: PlayerId) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && turn.normal_turn_player == actor
        {
            return;
        }
        committed(&common::advance_quietly(game, id));
    }
    panic!("missing precombat main phase");
}

/// Play the opening turns normally so the attackers have been controlled
/// since before the current turn. B controls a second legal type of defender.
pub(crate) fn start(source: &str, oracle: &str) -> (MagicEngine, u64) {
    let pack = common::wire_pack(source);
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20_i64.into());
    topology.players.push(PlayerTopology {
        player: C,
        seat: SeatId(2),
        starting_life: 20_i64.into(),
    });
    let decks = [A, B, C]
        .into_iter()
        .map(|player| {
            let mut deck = vec![pack.id_for_oracle(LAND).unwrap(); 12];
            deck.push(pack.id_for_oracle(CREATURE).unwrap());
            deck.push(
                pack.id_for_oracle(if player == A { oracle } else { WALKER })
                    .unwrap(),
            );
            (player, deck)
        })
        .collect();
    let mut game =
        MagicEngine::new_with_topology(MatchId([73; 16]), [73; 32], pack, &topology, decks, 3)
            .unwrap();
    let mut id = 1;
    for round in 1..=5 {
        for player in [A, B, C] {
            until_main(&mut game, &mut id, player);
            let object = knight::object_in(&game, Some(player), ZoneKind::Hand, LAND);
            committed(&common::submit(
                &mut game,
                &mut id,
                player,
                MagicCommand::PlayLand { object },
            ));
            if round == 1 {
                cast(&mut game, &mut id, player, CREATURE);
                resolve(&mut game, &mut id);
            }
            if round == 4 && player == B {
                cast(&mut game, &mut id, B, WALKER);
                resolve(&mut game, &mut id);
            }
            if round == 5 {
                for viewer in game.players() {
                    root(&game, viewer).unwrap();
                }
                cast(&mut game, &mut id, A, oracle);
                resolve(&mut game, &mut id);
                return (game, id);
            }
        }
    }
    unreachable!()
}

pub(crate) fn wait(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..160 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let result = common::advance_quietly(game, id);
        if !matches!(result, MagicOutcome::SuspendedValueChoice(_)) {
            committed(&result);
        }
    }
    panic!("expected direction choice");
}

fn answer(game: &mut MagicEngine, option: u16) -> u64 {
    let choice = game.pending_value_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!(
        choice.candidates,
        [DecisionValue::VoteOption(0), DecisionValue::VoteOption(1)]
    );
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::VoteOption(option),
    };
    let mut id = game.pending_command_id().unwrap().0;
    committed(&common::issued(game, &mut id, A, &command));
    id
}

pub(crate) fn choose(game: &mut MagicEngine, id: &mut u64, option: u16) {
    wait(game, id);
    for viewer in [B, C] {
        assert!(matches!(
            root(game, viewer),
            Err(SimulationError::IncompleteKnowledge)
        ));
    }
    let mut independently = root(game, A).unwrap();
    let mut independent_id = answer(&mut independently, option);
    to_attacks(&mut independently, &mut independent_id, A);
    declarations(&independently, A, Some(if option == 0 { B } else { C }));
    *id = answer(game, option);
}

pub(crate) fn to_attacks(game: &mut MagicEngine, id: &mut u64, actor: PlayerId) {
    for _ in 0..100 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.normal_turn_player == actor
            && flow.turn.step == Some(StepKind::DeclareAttackers)
            && matches!(flow.priority, PriorityState::Unavailable)
        {
            return;
        }
        committed(&common::advance_quietly(game, id));
    }
    panic!("missing attack declaration");
}

fn attacker(game: &MagicEngine, player: PlayerId) -> ObjectId {
    let context = game.state().active_flow_context().unwrap();
    let definition = game.card_pack().id_for_oracle(CREATURE).unwrap();
    context
        .objects()
        .find(|(id, object)| {
            object
                .representation
                .card_like()
                .and_then(CardLikeRepresentation::card_definition)
                == Some(definition)
                && game
                    .current_characteristics(*id)
                    .is_ok_and(|c| c.controller == Some(player))
        })
        .unwrap()
        .0
}

fn declarations(game: &MagicEngine, player: PlayerId, permitted: Option<PlayerId>) {
    let object = attacker(game, player);
    for defender in game.players().into_iter().filter(|p| *p != player) {
        let mut targets = vec![DefenderRef::Player(defender)];
        if defender == B {
            let walker = knight::object_in(game, None, ZoneKind::Battlefield, WALKER);
            targets.push(DefenderRef::Planeswalker(ObjectReference::Live(walker)));
        }
        for target in targets {
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![object],
                defender,
                bands: vec![],
                attacker_defenders: vec![AttackerDefender {
                    attacker: object,
                    defender: target,
                }],
            };
            let mut branch = game.clone();
            let mut id = 9_000;
            if permitted.is_none_or(|allowed| allowed == defender) {
                committed(&common::issued(&mut branch, &mut id, player, &command));
            } else {
                let mut projection = ViewerProjection::for_player_view(player, 7);
                assert!(matches!(
                    branch.player_view_action_for_command(&mut projection, player, &command),
                    Err(SimulationError::InvalidAction)
                ));
                let hash = branch.state().canonical_hash();
                assert!(matches!(
                    common::submit(&mut branch, &mut id, player, command),
                    MagicOutcome::Rejected(CommandRejection::IllegalAttacker)
                ));
                assert_eq!(branch.state().canonical_hash(), hash);
            }
        }
    }
}

pub(crate) fn check(game: &MagicEngine, actor: PlayerId, permitted: Option<PlayerId>) {
    for viewer in game.players() {
        declarations(&root(game, viewer).unwrap(), actor, permitted);
    }
}
