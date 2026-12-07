//! Printed Vildin-Pack Alpha's entry trigger and independent recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ALPHA: &str = "64720167-b88b-47f7-bfc1-d5e005c9fd68";
const ORDINARY: &str = "29b22d41-4c6e-46de-8553-983d05f12f0f";
const BOUND: &str = "73a3b9a1-37a0-469a-9557-8c118a1ee78f";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn power(game: &MagicEngine, object: ObjectId) -> i64 {
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}
fn main_for(game: &MagicEngine, player: PlayerId) -> bool {
    let context = game.state().active_flow_context().unwrap();
    let turn = &context.flow().turn;
    turn.player.active() == Some(player)
        && turn.phase == PhaseKind::PrecombatMain
        && turn.step.is_none()
}
fn step(game: &mut MagicEngine, id: &mut u64) {
    let flow = game.state().active_flow_context().unwrap();
    if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
        && flow.flow().priority == PriorityState::Unavailable
    {
        let attacker = flow.flow().turn.player.active().expect("active player");
        let defender = if attacker == A { B } else { A };
        let result = submit(
            game,
            id,
            attacker,
            MagicCommand::DeclareAttackers {
                attackers: Vec::new(),
                defender,
                bands: Vec::new(),
                attacker_defenders: Vec::new(),
            },
        );
        assert!(
            matches!(result, MagicOutcome::Committed(_)),
            "empty attack: {result:?}"
        );
        return;
    }
    let result = pass(game, id);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "{result:?}"
    );
}
fn ready() -> (MagicEngine, u64, ObjectId) {
    let pack = wire_pack(include_str!("geier-sources.jsonl"));
    let mut cards = vec![
        (ALPHA, A, ZoneKind::Battlefield),
        (ORDINARY, A, ZoneKind::Hand),
        (BOUND, A, ZoneKind::Hand),
        (BOUND, A, ZoneKind::Hand),
    ];
    cards.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 5));
    cards.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        cards.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 8));
    }
    let cards = cards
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
        MatchId([145; 16]),
        [145; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let alpha = object_in(&game, None, ZoneKind::Battlefield, ALPHA);
    let mut id = 1;
    // No one casts a spell: the printed front-face upkeep trigger transforms it.
    for _ in 0..180 {
        if power(&game, alpha) == 4 && main_for(&game, A) {
            return (game, id, alpha);
        }
        assert!(game.pending_value_decision().is_none());
        step(&mut game, &mut id);
    }
    panic!("printed upkeep did not produce Alpha before A's main phase");
}
fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let result = submit(game, id, A, MagicCommand::CastSpell { object });
    finish_payment(game, id, result);
}
fn resolve_entrant(game: &mut MagicEngine, id: &mut u64, oracle: &str) -> ObjectId {
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        let definition = game.card_pack().id_for_oracle(oracle).unwrap();
        let found = flow
            .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap()
            .iter()
            .copied()
            .find(|object| {
                flow.objects().any(|(id, row)| {
                    id == *object
                        && row.representation.card_like().and_then(
                            vizier_magic_wire::state::CardLikeRepresentation::card_definition,
                        ) == Some(definition)
                })
            });
        if let Some(object) = found {
            return object;
        }
        step(game, id);
    }
    panic!("entrant did not resolve")
}
fn choose(game: &mut MagicEngine, answer: bool) -> MagicOutcome {
    let choice = game
        .pending_value_decision()
        .expect("optional transformation");
    assert_eq!(choice.authority, A);
    let mut id = game.pending_command_id().unwrap().0;
    submit(
        game,
        &mut id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(answer),
        },
    )
}

#[test]
fn printed_alpha_optional_transform_preserves_entrant_through_both_roots() {
    let (mut game, mut id, _) = ready();
    tap_mana(&mut game, &mut id, A, FOREST, 2);
    cast(&mut game, &mut id, ORDINARY);
    let entrant = resolve_entrant(&mut game, &mut id, ORDINARY);
    assert_eq!(power(&game, entrant), 2);
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            break;
        }
        step(&mut game, &mut id);
    }
    let choice = game
        .pending_value_decision()
        .expect("printed ordinary transform choice");
    assert_eq!(choice.authority, A);
    assert!(choice.candidates.contains(&DecisionValue::Bool(true)));
    assert!(choice.candidates.contains(&DecisionValue::Bool(false)));
    // The deciding recipient can resume; the other recipient's graph does not
    // contain the private pending value choice and must refuse reconstruction.
    view_roundtrip_and_root(&game, A, "geier", "ordinary entrant pending choice");
    view_roundtrip_and_root(&game, B, "geier", "ordinary entrant pending choice");
    assert!(matches!(
        root(&game, B),
        Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
    ));
    for (answer, expected_power) in [(false, 2), (true, 4)] {
        let mut copy = root(&game, A).expect("deciding recipient root");
        let root_entrant = object_in(&copy, None, ZoneKind::Battlefield, ORDINARY);
        let root_alpha = object_in(&copy, None, ZoneKind::Battlefield, ALPHA);
        assert!(matches!(
            choose(&mut copy, answer),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(
            object_in(&copy, None, ZoneKind::Battlefield, ORDINARY),
            root_entrant
        );
        assert_eq!(
            object_in(&copy, None, ZoneKind::Battlefield, ALPHA),
            root_alpha
        );
        assert_eq!(power(&copy, root_entrant), expected_power);
        for viewer in [A, B] {
            view_roundtrip_and_root(&copy, viewer, "geier", "ordinary transform resolved");
            let reconstructed = root(&copy, viewer).expect("resolved recipient root");
            let entrant = object_in(&reconstructed, None, ZoneKind::Battlefield, ORDINARY);
            assert_eq!(power(&reconstructed, entrant), expected_power);
            assert_eq!(
                power(
                    &reconstructed,
                    object_in(&reconstructed, None, ZoneKind::Battlefield, ALPHA)
                ),
                4
            );
        }
    }
}

#[test]
fn printed_alpha_never_offers_transform_for_daybound_or_nightbound_entry() {
    let (mut game, mut id, _) = ready();
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    cast(&mut game, &mut id, BOUND);
    let first = resolve_entrant(&mut game, &mut id, BOUND);
    assert_eq!(power(&game, first), 2);
    for _ in 0..4 {
        assert!(game.pending_value_decision().is_none());
        step(&mut game, &mut id);
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "geier", "daybound no decision");
        let copy = root(&game, viewer).expect("daybound root");
        assert!(copy.pending_value_decision().is_none());
        assert_eq!(
            power(&copy, object_in(&copy, None, ZoneKind::Battlefield, BOUND)),
            2
        );
        assert_eq!(
            power(&copy, object_in(&copy, None, ZoneKind::Battlefield, ALPHA)),
            4
        );
    }
    // One A spell followed by a spell-free B turn makes it night. The same
    // printed source remains Vildin-Pack Alpha across that transition.
    let mut left_main = false;
    for _ in 0..180 {
        if !main_for(&game, A) {
            left_main = true;
        }
        if left_main && main_for(&game, A) && power(&game, first) == 6 {
            break;
        }
        assert!(game.pending_value_decision().is_none());
        step(&mut game, &mut id);
    }
    assert_eq!(power(&game, first), 6);
    assert!(main_for(&game, A));
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    cast(&mut game, &mut id, BOUND);
    // Resolve the second copy and verify its own new incarnation, not just the
    // earlier already-nightbound Werewolf.
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        let def = game.card_pack().id_for_oracle(BOUND).unwrap();
        let rows: Vec<_> = flow
            .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap()
            .iter()
            .copied()
            .filter(|object| {
                flow.objects().any(|(id, row)| {
                    id == *object
                        && row.representation.card_like().and_then(
                            vizier_magic_wire::state::CardLikeRepresentation::card_definition,
                        ) == Some(def)
                })
            })
            .collect();
        if rows.len() == 2 {
            let second = *rows.iter().find(|object| **object != first).unwrap();
            assert_eq!(power(&game, second), 6);
            for _ in 0..4 {
                assert!(game.pending_value_decision().is_none());
                step(&mut game, &mut id);
            }
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "geier", "nightbound no decision");
                let copy = root(&game, viewer).expect("nightbound root");
                assert!(copy.pending_value_decision().is_none());
                let flow = copy.state().active_flow_context().unwrap();
                let definition = copy.card_pack().id_for_oracle(BOUND).unwrap();
                let rooted: Vec<_> = flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied().filter(|object| {
                    flow.objects().any(|(id, row)| id == *object && row.representation.card_like().and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition))
                }).collect();
                assert_eq!(rooted.len(), 2);
                assert_ne!(rooted[0], rooted[1]);
                assert!(rooted.iter().all(|object| power(&copy, *object) == 6));
                assert_eq!(
                    power(&copy, object_in(&copy, None, ZoneKind::Battlefield, ALPHA)),
                    4
                );
            }
            return;
        }
        step(&mut game, &mut id);
    }
    panic!("second nightbound Werewolf did not enter")
}
