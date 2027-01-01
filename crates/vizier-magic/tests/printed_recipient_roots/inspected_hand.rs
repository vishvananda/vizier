//! A private hand inspection followed by an optional cast during resolution.
use crate::common::{issued, issued_payment_with_picks, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MASS: &str = "facc2d6f-3f28-4b87-b643-44fdf939a2b5";
const ONI: &str = "4f515250-0f1f-4fb7-aa75-b703b81ccd4a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const NEGATE: &str = "3407fe41-fdd3-4119-8f70-4bc4590a379f";
const THALIA: &str = "9b7f1d05-707c-4ed3-9f0e-8ced1232c2ee";
const RITES: &str = "365548fb-5acc-4a8a-b20b-26d28b7d029f";

fn fixture(attack: &str, hand: &[&str], extra: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(include_str!("inspected_hand.jsonl"));
    let mut rows = vec![(attack, A, ZoneKind::Battlefield)];
    rows.extend(hand.iter().map(|&id| (id, B, ZoneKind::Hand)));
    rows.extend_from_slice(extra);
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn attack(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let attacker = object_in(game, None, ZoneKind::Battlefield, oracle);
    for step in [StepKind::DeclareAttackers, StepKind::DeclareBlockers] {
        for _ in 0..20 {
            let context = game.state().active_flow_context().unwrap();
            let flow = context.flow();
            if !matches!(flow.priority, PriorityState::Window { .. }) {
                assert_eq!(flow.turn.step, Some(step));
                break;
            }
            committed(&pass(game, id));
        }
        if step == StepKind::DeclareAttackers {
            committed(&issued(
                game,
                id,
                A,
                &MagicCommand::DeclareAttackers {
                    attacker_defenders: vec![],
                    attackers: vec![attacker],
                    defender: B,
                    bands: vec![],
                },
            ));
        } else {
            committed(&issued(
                game,
                id,
                B,
                &MagicCommand::DeclareBlockers { blocks: vec![] },
            ));
        }
    }
}

fn damage(game: &mut MagicEngine, id: &mut u64) {
    // First pass pair advances to damage. Both recipients can follow the
    // resulting trigger before its controller sees any card from the hand.
    resolve(game, id);
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            assert_eq!(graph.stack.len(), 1);
            assert!(graph.stack[0].spell.is_none());
            assert!(graph.visible_other_hands.is_empty());
            let hit = graph.players.iter().find(|p| p.id == B).unwrap();
            assert_eq!(hit.life.get(), 14);
        })
        .unwrap();
    }
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedValueChoice(_)
                | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    assert!(
        game.pending_value_decision().is_some() || game.pending_object_choice_decision().is_some(),
        "inspection must stop at a choice"
    );
}

fn private_root(game: &MagicEngine, seen: usize) -> MagicEngine {
    let waiting = root_with_graph(game, B, |graph| {
        assert!(graph.pending);
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.pending_value_choice.is_none());
        assert!(graph.pending_targets.is_none());
        assert!(graph.pending_payment.is_none());
        assert!(graph.draw_cast_source.is_none());
    });
    assert!(matches!(waiting, Err(SimulationError::IncompleteKnowledge)));
    root_with_graph(game, A, |graph| {
        assert!(graph.pending);
        let control = graph.decision_control.unwrap();
        assert_eq!((control.subject, control.authority), (A, A));
        assert_eq!(graph.visible_other_hands.len(), seen);
        if seen > 0 {
            let offer = graph.draw_cast_source.as_ref().unwrap();
            assert_eq!(offer.player, A);
            assert_eq!(offer.count, 1);
            assert_eq!(offer.drawn.len(), seen);
            assert!(
                graph
                    .visible_other_hands
                    .iter()
                    .all(|row| row.owner == B && offer.drawn.contains(&row.handle))
            );
        } else {
            assert!(graph.draw_cast_source.is_none());
        }
    })
    .unwrap()
}

fn answer(game: &mut MagicEngine, command: &MagicCommand) -> MagicOutcome {
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, command)
}

fn look(game: &mut MagicEngine, yes: bool) -> MagicOutcome {
    let decision = game.pending_value_decision().unwrap();
    assert_eq!(decision.authority, A);
    answer(
        game,
        &MagicCommand::ChooseValue {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            value: DecisionValue::Bool(yes),
        },
    )
}

fn choose(game: &mut MagicEngine, oracle: &str) -> MagicOutcome {
    let decision = game.pending_object_choice_decision().unwrap();
    assert_eq!((decision.player, decision.authority), (A, A));
    let card = object_in(game, Some(B), ZoneKind::Hand, oracle);
    answer(game, &decision.choose(card).unwrap())
}

fn decline(game: &mut MagicEngine) {
    let decision = game.pending_object_choice_decision().unwrap();
    committed(&answer(game, &decision.cancel()));
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        assert_eq!(
            region(&copy, B, ZoneKind::Hand).len(),
            region(game, B, ZoneKind::Hand).len()
        );
        assert!(copy.pending_command_id().is_none());
    }
}

fn spell_roots(game: &MagicEngine, oracle: &str) -> [MagicEngine; 2] {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    [A, B].map(|viewer| {
        root_with_graph(game, viewer, |graph| {
            assert!(!graph.pending);
            assert!(graph.draw_cast_source.is_none());
            assert_eq!(graph.stack.len(), 1);
            let spell = graph.stack[0].spell.as_ref().unwrap();
            assert_eq!(spell.owner, B);
            assert_eq!(spell.characteristics.controller, Some(A));
            assert_eq!(spell.representation.card_definition(), Some(definition));
        })
        .unwrap()
    })
}

#[test]
fn mindleech_mass_inspection_and_cast_have_distinct_refusals() {
    let mut game = fixture(MASS, &[BEAR, ISLAND], &[]);
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            assert!(!graph.pending);
        })
        .unwrap();
    }
    let mut id = 1;
    attack(&mut game, &mut id, MASS);
    damage(&mut game, &mut id);
    for mut inspection in [private_root(&game, 0), game] {
        let mut no = inspection.clone();
        committed(&look(&mut no, false));
        root_with_graph(&no, A, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            assert!(!graph.pending);
        })
        .unwrap();
        root(&no, B).unwrap();
        assert!(matches!(
            look(&mut inspection, true),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
        let mut chooser = private_root(&inspection, 2);
        let decision = chooser.pending_object_choice_decision().unwrap();
        assert_eq!(
            decision.candidates,
            [object_in(&chooser, Some(B), ZoneKind::Hand, BEAR)]
        );
        decline(&mut inspection);
        committed(&choose(&mut chooser, BEAR));
        for mut copy in spell_roots(&chooser, BEAR) {
            resolve(&mut copy, &mut 100);
            let definition = copy.card_pack().id_for_oracle(BEAR).unwrap();
            for viewer in [A, B] {
                root_with_graph(&copy, viewer, |graph| {
                    let bear = graph
                        .battlefield
                        .iter()
                        .find(|row| row.representation.card_definition() == Some(definition))
                        .unwrap();
                    assert_eq!(bear.owner, B);
                    assert_eq!(bear.characteristics.controller, Some(A));
                })
                .unwrap();
            }
        }
    }
}

#[test]
fn silent_blade_oni_target_is_chosen_by_the_casting_player() {
    let mut game = fixture(ONI, &[BOLT, NEGATE, ISLAND], &[]);
    let mut id = 1;
    attack(&mut game, &mut id, ONI);
    damage(&mut game, &mut id);
    for mut chooser in [private_root(&game, 3), game] {
        assert!(chooser.pending_value_decision().is_none());
        let decision = chooser.pending_object_choice_decision().unwrap();
        assert_eq!(
            decision.candidates,
            [object_in(&chooser, Some(B), ZoneKind::Hand, BOLT)]
        );
        let island = chooser.card_pack().id_for_oracle(ISLAND).unwrap();
        let forged = root_with_graph(&chooser, A, |graph| {
            let land = graph
                .visible_other_hands
                .iter()
                .find(|row| row.definition == island)
                .unwrap();
            graph.pending_object_choice.as_mut().unwrap().candidates[0] = land.handle;
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
        assert!(matches!(
            choose(&mut chooser, BOLT),
            MagicOutcome::Suspended(_)
        ));
        for mut targeting in [private_root(&chooser, 3), chooser] {
            let decision = targeting.pending_target_decision().unwrap();
            assert_eq!((decision.player, decision.authority), (A, A));
            let command = decision.choose_single(Target::Player(B)).unwrap();
            committed(&answer(&mut targeting, &command));
            for mut copy in spell_roots(&targeting, BOLT) {
                resolve(&mut copy, &mut 200);
                object_in(&copy, Some(B), ZoneKind::Graveyard, BOLT);
                for viewer in [A, B] {
                    root_with_graph(&copy, viewer, |graph| {
                        assert!(graph.stack.is_empty());
                        let hit = graph.players.iter().find(|p| p.id == B).unwrap();
                        assert_eq!(hit.life.get(), 11);
                    })
                    .unwrap();
                }
            }
        }
    }
}

#[test]
fn unaffordable_tax_and_missing_target_leave_only_the_decline() {
    let mut game = fixture(
        ONI,
        &[BOLT, NEGATE, ISLAND],
        &[
            (THALIA, B, ZoneKind::Battlefield),
            (ISLAND, B, ZoneKind::Battlefield),
        ],
    );
    let mut id = 1;
    attack(&mut game, &mut id, ONI);
    damage(&mut game, &mut id);
    for mut chooser in [private_root(&game, 3), game] {
        let decision = chooser.pending_object_choice_decision().unwrap();
        assert!(decision.candidates.is_empty());
        decline(&mut chooser);
        assert_eq!(region(&chooser, B, ZoneKind::Hand).len(), 3);
    }
}

#[test]
fn free_cast_retains_the_casters_creature_sacrifice() {
    // Only the announced occurrence may leave the inspected hand. Check
    // both the last card and a cast between two retained cards.
    for hand in [&[RITES][..], &[ISLAND, RITES, NEGATE][..]] {
        let mut game = fixture(
            ONI,
            hand,
            &[
                (BEAR, A, ZoneKind::Battlefield),
                (BEAR, B, ZoneKind::Battlefield),
            ],
        );
        let mut id = 1;
        attack(&mut game, &mut id, ONI);
        damage(&mut game, &mut id);
        let mut chooser = private_root(&game, hand.len());
        assert!(matches!(
            choose(&mut chooser, RITES),
            MagicOutcome::SuspendedPayment(_)
        ));
        for mut paying in [private_root(&chooser, hand.len()), chooser] {
            let source = object_in(&paying, Some(B), ZoneKind::Hand, RITES);
            let mut retained = region(&paying, B, ZoneKind::Hand);
            assert_eq!(retained.len(), hand.len());
            retained.retain(|card| *card != source);
            assert_eq!(retained.len() + 1, hand.len());
            let payment = paying.pending_payment().unwrap();
            assert_eq!((payment.player, payment.authority), (A, A));
            let attacker = object_in(&paying, None, ZoneKind::Battlefield, ONI);
            assert_eq!(payment.sacrifices.len(), 2);
            let id = paying.pending_command_id().unwrap();
            committed(&issued_payment_with_picks(
                &mut paying,
                &payment,
                id,
                &[attacker],
            ));
            assert_eq!(region(&paying, B, ZoneKind::Hand), retained);
            object_in(&paying, Some(A), ZoneKind::Graveyard, ONI);
            for mut copy in spell_roots(&paying, RITES) {
                resolve(&mut copy, &mut 300);
                object_in(&copy, Some(B), ZoneKind::Graveyard, RITES);
                for viewer in [A, B] {
                    let settled = root(&copy, viewer).unwrap();
                    assert_eq!(region(&settled, A, ZoneKind::Hand).len(), 2);
                    assert_eq!(region(&settled, B, ZoneKind::Hand).len(), retained.len());
                }
            }
        }
    }
}

#[test]
fn ninjutsu_returns_the_attacker_before_inspecting_the_damaged_hand() {
    let mut extra = vec![(ONI, A, ZoneKind::Hand), (SWAMP, A, ZoneKind::Battlefield)];
    extra.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 5));
    let mut game = fixture(BEAR, &[BOLT], &extra);
    let mut id = 1;
    attack(&mut game, &mut id, BEAR);
    let source = object_in(&game, Some(A), ZoneKind::Hand, ONI);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let MagicOutcome::SuspendedPayment(payment) = issued(&mut game, &mut id, A, &command) else {
        panic!("expected ninjutsu payment");
    };
    let returned = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let pending = game.pending_command_id().unwrap();
    committed(&issued_payment_with_picks(
        &mut game,
        &payment,
        pending,
        &[returned],
    ));
    for mut copy in [root(&game, A).unwrap(), root(&game, B).unwrap(), game] {
        object_in(&copy, Some(A), ZoneKind::Hand, BEAR);
        let mut id = 400;
        resolve(&mut copy, &mut id);
        object_in(&copy, None, ZoneKind::Battlefield, ONI);
        damage(&mut copy, &mut id);
        let mut chooser = private_root(&copy, 1);
        assert_eq!(
            chooser.pending_object_choice_decision().unwrap().candidates,
            [object_in(&chooser, Some(B), ZoneKind::Hand, BOLT)]
        );
        decline(&mut chooser);
    }
}
