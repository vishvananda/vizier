//! Printed Telepathy's continuous visibility and team boundary.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    PhaseKind, PlayerTopology, PriorityState, SeatId, StepKind, TeamId, TeamTopology,
    TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, ViewerProjection};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);
const D: PlayerId = PlayerId(4);
const TELEPATHY: &str = "d2e647ac-717f-46e6-baa8-6a793e7bdc32";
const BOOMERANG: &str = "dc4a4996-108a-4aac-850f-2d9f76403446";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SOURCE: &str = concat!(
    "{\"oracle_id\":\"d2e647ac-717f-46e6-baa8-6a793e7bdc32\",\"name\":\"Telepathy\",\"layout\":\"normal\",\"mana_cost\":\"{U}\",\"type_line\":\"Enchantment\",\"oracle_text\":\"Your opponents play with their hands revealed.\",\"colors\":[\"U\"],\"keywords\":[]}\n",
    "{\"oracle_id\":\"dc4a4996-108a-4aac-850f-2d9f76403446\",\"name\":\"Boomerang\",\"layout\":\"normal\",\"mana_cost\":\"{U}{U}\",\"type_line\":\"Instant\",\"oracle_text\":\"Return target permanent to its owner's hand.\",\"colors\":[\"U\"],\"keywords\":[]}\n",
    "{\"oracle_id\":\"b2c6aa39-2d2a-459c-a555-fb48ba993373\",\"name\":\"Island\",\"layout\":\"normal\",\"mana_cost\":\"\",\"type_line\":\"Basic Land — Island\",\"oracle_text\":\"({T}: Add {U}.)\",\"produced_mana\":[\"U\"],\"keywords\":[]}\n",
    "{\"oracle_id\":\"14c8f55d-d177-4c25-a931-ebeb9e6062a0\",\"name\":\"Balduvian Bears\",\"layout\":\"normal\",\"mana_cost\":\"{1}{G}\",\"type_line\":\"Creature — Bear\",\"oracle_text\":\"\",\"power\":\"2\",\"toughness\":\"2\",\"colors\":[\"G\"],\"keywords\":[]}\n",
);

fn game(multiplayer: bool, teams: bool) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let seats: &[PlayerId] = if multiplayer { &[A, B, C, D] } else { &[A, B] };
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20.into());
    topology.players = seats
        .iter()
        .enumerate()
        .map(|(i, &player)| PlayerTopology {
            seat: SeatId(u32::try_from(i).expect("fixture seat fits u32")),
            player,
            starting_life: 20.into(),
        })
        .collect();
    if teams {
        topology.teams = vec![
            TeamTopology {
                team: TeamId(1),
                members: vec![A, C],
                shared_life: None,
            },
            TeamTopology {
                team: TeamId(2),
                members: vec![B, D],
                shared_life: None,
            },
        ];
    }
    let island = pack.id_for_oracle(ISLAND).unwrap();
    let bear = pack.id_for_oracle(BEAR).unwrap();
    let telepathy = pack.id_for_oracle(TELEPATHY).unwrap();
    let boomerang = pack.id_for_oracle(BOOMERANG).unwrap();
    let decks = seats
        .iter()
        .map(|&p| {
            (
                p,
                if p == A {
                    vec![
                        island, island, island, island, bear, boomerang, island, telepathy, island,
                    ]
                } else {
                    vec![bear; 10]
                },
            )
        })
        .collect();
    MagicEngine::new_with_topology(MatchId([71; 16]), [71; 32], pack, &topology, decks, 5).unwrap()
}

fn visible_hand(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> usize {
    engine
        .project(viewer)
        .zones
        .iter()
        .find(|z| z.kind == ZoneKind::Hand && z.owner == Some(owner))
        .unwrap()
        .cards
        .len()
}

fn cast(engine: &mut MagicEngine, id: &mut u64, bind: bool) {
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(pass(engine, id), MagicOutcome::Committed(_)));
    }
    let island = object_in(engine, Some(A), ZoneKind::Hand, ISLAND);
    assert!(matches!(
        submit(engine, id, A, MagicCommand::PlayLand { object: island }),
        MagicOutcome::Committed(_)
    ));
    tap_mana(engine, id, A, ISLAND, 1);
    let card = object_in(engine, Some(A), ZoneKind::Hand, TELEPATHY);
    let action = MagicCommand::CastSpell { object: card };
    if bind {
        engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &action,
            )
            .expect("cast is offered to its controller");
    }
    let outcome = submit(engine, id, A, action);
    finish_payment(engine, id, outcome);
}

#[test]
fn printed_telepathy_serialized_roots_before_on_stack_and_after_resolution() {
    let mut engine = game(false, false);
    let mut id = 1;
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Telepathy", "initial");
    }
    assert_eq!(visible_hand(&engine, A, B), 0);
    cast(&mut engine, &mut id, true);
    assert_eq!(
        visible_hand(&engine, A, B),
        0,
        "a spell on the stack has no static effect"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Telepathy", "on stack");
    }
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(visible_hand(&engine, A, B), 5);
    assert_eq!(
        visible_hand(&engine, B, A),
        0,
        "the controller's own hand stays private"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Telepathy", "resolved");
    }
}

#[test]
fn printed_telepathy_reveals_opponents_but_not_teammates() {
    for teams in [false, true] {
        let mut engine = game(true, teams);
        let mut id = 1;
        cast(&mut engine, &mut id, !teams);
        for _ in 0..4 {
            assert!(matches!(
                pass(&mut engine, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
        for viewer in [A, B, C, D] {
            assert_eq!(visible_hand(&engine, viewer, B), 5);
            assert_eq!(visible_hand(&engine, viewer, D), 5);
            if viewer != C {
                assert_eq!(visible_hand(&engine, viewer, C), if teams { 0 } else { 5 });
            }
            if viewer != A {
                assert_eq!(visible_hand(&engine, viewer, A), 0);
            }
        }
    }
}

#[test]
fn printed_telepathy_draw_and_removal_keep_only_current_hand_knowledge() {
    let mut engine = game(false, false);
    let mut id = 1;
    cast(&mut engine, &mut id, true);
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(visible_hand(&engine, A, B), 5);
    let mut saw_b = false;
    for _ in 0..120 {
        let flow = engine.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        let active = turn.player.active().unwrap();
        saw_b |= active == B;
        if saw_b && active == A && turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let defender = if active == A { B } else { A };
            assert!(matches!(
                submit(
                    &mut engine,
                    &mut id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender,
                        bands: Vec::new(),
                        attacker_defenders: Vec::new(),
                    }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(
                pass(&mut engine, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
    }
    let flow = engine.state().active_flow_context().unwrap();
    let turn = &flow.flow().turn;
    assert!(saw_b && turn.player.active() == Some(A) && turn.phase == PhaseKind::PrecombatMain);
    assert_eq!(
        visible_hand(&engine, A, B),
        6,
        "the opponent's draw is continuously visible"
    );
    // Keep the same recipient's handle bindings across the removal and the
    // later hidden draw, so equal counts cannot conceal different members.
    let mut observer = ViewerProjection::new(A, 19);
    let known_hand = |engine: &MagicEngine, observer: &mut ViewerProjection| {
        engine
            .project_with(observer)
            .zones
            .into_iter()
            .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(B))
            .unwrap()
            .cards
            .into_iter()
            .map(|card| card.handle)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let revealed_members = known_hand(&engine, &mut observer);
    assert_eq!(revealed_members.len(), 6);
    let bear_definition = engine.card_pack().id_for_oracle(BEAR).unwrap();
    let rights = |engine: &MagicEngine| {
        engine.recipient_hidden_rights(A).unwrap()[&B]
            .hand_members
            .clone()
    };
    assert_eq!(rights(&engine).get(&bear_definition), Some(&6));
    let land = object_in(&engine, Some(A), ZoneKind::Hand, ISLAND);
    assert!(matches!(
        submit(
            &mut engine,
            &mut id,
            A,
            MagicCommand::PlayLand { object: land }
        ),
        MagicOutcome::Committed(_)
    ));
    tap_mana(&mut engine, &mut id, A, ISLAND, 2);
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, BOOMERANG);
    let MagicOutcome::Suspended(choice) = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("Boomerang target choice")
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Telepathy", "pending removal target");
    }
    let source = object_in(&engine, None, ZoneKind::Battlefield, TELEPATHY);
    let command = choice
        .choose_single(vizier_magic_wire::Target::Object(source))
        .unwrap();
    engine
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("target choice is bound to the recipient");
    let outcome = submit(&mut engine, &mut id, A, command);
    finish_payment(&mut engine, &mut id, outcome);
    for _ in 0..2 {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(
        visible_hand(&engine, A, B),
        6,
        "cards revealed continuously remain known while they stay in hand"
    );
    assert_eq!(known_hand(&engine, &mut observer), revealed_members);
    let remembered = rights(&engine);
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered.get(&bear_definition), Some(&6));
    let view = engine.project(B);
    let hand = view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(A))
        .unwrap();
    assert!(
        hand.cards.len() < crate::common::region(&engine, A, ZoneKind::Hand).len(),
        "unrelated cards in the controller's hand remain hidden"
    );
    let source_definition = engine.card_pack().id_for_oracle(TELEPATHY).unwrap();
    assert!(
        hand.cards
            .iter()
            .all(|card| card.definition == source_definition),
        "returning a public permanent must not reveal unrelated hand cards"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Telepathy", "after removal");
    }
    // The next draw occurs after the continuous effect has ended: it must not
    // turn an unknown new card into an identity the observer saw earlier.
    for _ in 0..80 {
        let flow = engine.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        let active = turn.player.active().unwrap();
        if active == B && turn.phase == PhaseKind::PrecombatMain {
            break;
        }
        if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let defender = if active == A { B } else { A };
            assert!(matches!(
                submit(
                    &mut engine,
                    &mut id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender,
                        bands: Vec::new(),
                        attacker_defenders: Vec::new(),
                    }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(
                pass(&mut engine, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
    }
    let flow = engine.state().active_flow_context().unwrap();
    assert_eq!(flow.flow().turn.player.active(), Some(B));
    assert_eq!(flow.flow().turn.phase, PhaseKind::PrecombatMain);
    assert_eq!(crate::common::region(&engine, B, ZoneKind::Hand).len(), 7);
    assert_eq!(visible_hand(&engine, A, B), 6, "a later draw stays hidden");
    assert_eq!(known_hand(&engine, &mut observer), revealed_members);
    let remembered = rights(&engine);
    assert_eq!(remembered.len(), 1);
    assert_eq!(remembered.get(&bear_definition), Some(&6));
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, "Telepathy", "later hidden draw");
    }
}
