//! Chandra's captured tokens and unrelated tokens across recipient roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::created_tokens::{issued_swords, tap_exact};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CHANDRA: &str = "0c2a9131-f3d7-4f71-8bcc-3c169574b2e3";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const TIMELY: &str = "64f4f0ed-e924-459e-86a4-8202fae6ef3e";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";

fn fixture() -> (MagicEngine, u64) {
    let source = include_str!("chandra_restock_sources.jsonl")
        .lines()
        .chain(
            include_str!("timely-sources.jsonl")
                .lines()
                .filter(|line| [TIMELY, BEAR, SWORDS].iter().any(|id| line.contains(*id))),
        )
        .collect::<Vec<_>>()
        .join("\n");
    let pack = wire_pack(&source);
    let catalog = pack.catalog();
    let card = catalog.card(pack.id_for_oracle(CHANDRA).unwrap()).unwrap();
    let producer = catalog.ability_on_face(card.default_face, 0).unwrap();
    let linked = catalog
        .linked_ability_pair(producer)
        .expect("delayed linked ability");
    let payload = catalog
        .ability(linked)
        .unwrap()
        .programs
        .resolution
        .unwrap();
    assert_eq!(
        *catalog.program(payload).unwrap(),
        vizier_content_magic::captured_set_exile_program()
    );
    let mut rows = vec![
        (CHANDRA, A, ZoneKind::Hand),
        (TIMELY, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SWORDS, A, ZoneKind::Hand), 2));
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 5));
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([187; 16]),
        [187; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn tokens(game: &MagicEngine, subtype: &str) -> Vec<ObjectId> {
    let subtype = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(subtype)
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|id| {
            flow.objects()
                .any(|(object, state)| object == *id && state.is_token())
                && game
                    .current_characteristics(*id)
                    .unwrap()
                    .type_line
                    .subtypes
                    .contains(&subtype)
        })
        .collect()
}

fn cast_from_view(game: &mut MagicEngine, id: &mut u64, object: ObjectId) {
    match issued(game, id, A, &MagicCommand::CastSpell { object }) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let parent = game.pending_command_id().expect("payment parent command");
            assert_eq!(parent.0, *id);
            assert!(matches!(
                issued_payment(game, &payment, parent),
                MagicOutcome::Committed(_)
            ));
            *id += 1;
        }
        other => panic!("unexpected cast {other:?}"),
    }
}

fn prepared() -> (MagicEngine, u64) {
    let (initial, _) = fixture();
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "chandra captured exile", "initial");
    }
    let mut game = root(&initial, A).expect("initial serialized root");
    let mut id = 1000;
    tap_exact(&mut game, &mut id, A, PLAINS, 3);
    let timely = object_in(&game, Some(A), ZoneKind::Hand, TIMELY);
    cast_from_view(&mut game, &mut id, timely);
    resolve(&mut game, &mut id);
    assert_eq!(tokens(&game, "Soldier").len(), 3);
    tap_exact(&mut game, &mut id, A, MOUNTAIN, 6);
    let chandra = object_in(&game, Some(A), ZoneKind::Hand, CHANDRA);
    cast_from_view(&mut game, &mut id, chandra);
    resolve(&mut game, &mut id);
    let chandra = object_in(&game, None, ZoneKind::Battlefield, CHANDRA);
    let activate = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: chandra,
            ability_ordinal: 0,
        },
    };
    assert!(matches!(
        issued(&mut game, &mut id, A, &activate),
        MagicOutcome::Committed(_)
    ));
    resolve(&mut game, &mut id);
    assert_eq!(tokens(&game, "Elemental").len(), 2);
    assert_eq!(tokens(&game, "Soldier").len(), 3);
    (game, id)
}

fn reach_end(game: &mut MagicEngine, id: &mut u64) {
    let mut saw_delayed_trigger = false;
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::End) {
            if game.project(A).stack.is_empty() {
                assert!(
                    saw_delayed_trigger,
                    "the scheduled trigger must be placed and resolved"
                );
                return;
            }
            if !saw_delayed_trigger {
                for viewer in [A, B] {
                    view_roundtrip_and_root(
                        game,
                        viewer,
                        "chandra captured exile",
                        "delayed trigger on stack",
                    );
                }
            }
            saw_delayed_trigger = true;
        }
        if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let player = flow.flow().turn.player.active().unwrap();
            let command = MagicCommand::DeclareAttackers {
                attackers: Vec::new(),
                defender: if player == A { B } else { A },
                bands: Vec::new(),
                attacker_defenders: Vec::new(),
            };
            assert!(matches!(
                issued(game, id, player, &command),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("end step did not resolve");
}

#[test]
fn printed_chandra_exiles_only_remaining_created_tokens_in_recipient_roots() {
    for removed in [0, 1, 2] {
        let (mut game, mut id) = prepared();
        for _ in 0..removed {
            tap_exact(&mut game, &mut id, A, PLAINS, 1);
            let target = tokens(&game, "Elemental")[0];
            issued_swords(&mut game, &mut id, target);
            resolve(&mut game, &mut id);
            assert!(!tokens(&game, "Elemental").contains(&target));
        }
        assert_eq!(tokens(&game, "Elemental").len(), 2 - removed);
        assert_eq!(tokens(&game, "Soldier").len(), 3);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "chandra captured exile", "after departure");
            let mut branch = root(&game, viewer).expect("serialized delayed-effect root");
            let remaining = tokens(&branch, "Elemental");
            let soldiers = tokens(&branch, "Soldier");
            assert_eq!(remaining.len(), 2 - removed);
            assert_eq!(soldiers.len(), 3);
            let mut branch_id = 2000;
            reach_end(&mut branch, &mut branch_id);
            assert!(tokens(&branch, "Elemental").is_empty());
            assert_eq!(tokens(&branch, "Soldier"), soldiers);
            for observer in [A, B] {
                view_roundtrip_and_root(
                    &branch,
                    observer,
                    "chandra captured exile",
                    "end step resolved",
                );
            }
        }
    }
}
