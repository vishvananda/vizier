//! Public discover, private cast announcement, and the dependent instruction.
use crate::common::{
    PublicWait, advance_quietly, issued, issued_payment, pass, region, submit,
    view_roundtrip_and_root, view_roundtrip_public_wait, wire_pack,
};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, SimulationError,
};

const SOURCE: &str = include_str!("discover_result.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LODE: &str = "a49900b3-cc34-428f-806d-71861dc8059d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";
const TWIN: &str = "c0cb1f37-1679-42c7-a794-81e088157eeb";
const COLOSSUS: &str = "1b09d0cf-403c-4a15-aeee-602a1bdaf0c1";
const HALVAR: &str = "acfc3e07-757f-4ccf-a65e-bee07ce87f40";

#[track_caller]
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn fixture(pack: &CardPack, library: &[&str]) -> MagicEngine {
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(LODE, A, ZoneKind::Hand)];
    cards.extend((0..7).map(|_| card(MOUNTAIN, A, ZoneKind::Battlefield)));
    cards.extend(
        library
            .iter()
            .map(|oracle| card(oracle, A, ZoneKind::Library)),
    );
    cards.extend((0..3).map(|_| card(FOREST, B, ZoneKind::Library)));
    let mut game = MagicEngine::new_puzzle(
        MatchId([111; 16]),
        [111; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap().flow();
        if flow.turn.phase == PhaseKind::PrecombatMain && flow.turn.step.is_none() {
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    game
}

fn tokens(game: &MagicEngine, expected: usize, tapped: bool) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    let mut tokens = Vec::new();
    for (id, object) in flow.objects().filter(|(_, object)| object.is_token()) {
        let ObjectRole::Permanent(permanent) = &object.role else {
            panic!("token outside the battlefield");
        };
        assert_eq!(permanent.base_controller, A);
        assert_eq!(permanent.tapped, tapped);
        assert!(game.effective_mana_ability_definition(id, 0).is_some());
        tokens.push(id);
    }
    assert_eq!(tokens.len(), expected);
    tokens
}

fn both(game: &MagicEngine, count: usize) {
    tokens(game, count, true);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("independent recipient");
        tokens(&copy, count, true);
    }
}

fn start(game: &mut MagicEngine) -> MagicOutcome {
    both(game, 0);
    let mut id = 100;
    tap_mana(game, &mut id, A, MOUNTAIN, 7);
    let object = object_in(game, Some(A), ZoneKind::Hand, LODE);
    let outcome = issued(game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        for viewer in [A, B] {
            view_roundtrip_and_root(game, viewer, LODE, "payment");
        }
        let pending = game.pending_command_id().unwrap();
        committed(&issued_payment(game, &payment, pending));
        id = pending.0 + 1;
    } else {
        committed(&outcome);
    }
    both(game, 0);
    committed(&pass(game, &mut id));
    pass(game, &mut id)
}

fn waiting(pack: &CardPack, oracle: &str) -> MagicEngine {
    let mut game = fixture(pack, &[oracle, oracle]);
    let outcome = start(&mut game);
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::Committed(_)
        ) && game.pending_object_choice_decision().is_some(),
        "{outcome:?}"
    );
    tokens(&game, 0, true);
    for viewer in [A, B] {
        view_roundtrip_public_wait(&game, viewer, LODE, "exiled hit", PublicWait::Cascade);
    }
    game
}

fn answer(game: &mut MagicEngine, oracle: &str, cast: bool) -> MagicOutcome {
    let choice = game.pending_object_choice_decision().unwrap();
    let hit = object_in(game, None, ZoneKind::Exile, oracle);
    assert_eq!(choice.candidates, [hit]);
    assert_eq!(choice.authority, A);
    let command = if cast {
        choice.choose(hit).unwrap()
    } else {
        choice.cancel()
    };
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &command)
}

fn finished(game: &MagicEngine, count: usize) {
    assert!(game.pending_object_choice_decision().is_none());
    object_in(game, Some(A), ZoneKind::Graveyard, LODE);
    let flow = game.state().active_flow_context().unwrap();
    assert!(
        flow.objects_in(flow.location(ZoneKind::Exile, None).unwrap())
            .unwrap()
            .is_empty()
    );
    both(game, count);
}

#[test]
fn cast_and_decline_from_both_discover_roots() {
    let pack = wire_pack(SOURCE);
    for (oracle, amount) in [(BEARS, 8), (MEMNITE, 10), (TWIN, 0)] {
        let game = waiting(&pack, oracle);
        for viewer in [A, B] {
            let mut hand = root(&game, viewer).unwrap();
            committed(&answer(&mut hand, oracle, false));
            finished(&hand, amount);
            object_in(&hand, Some(A), ZoneKind::Hand, oracle);
            if oracle != TWIN {
                let mut cast = root(&game, viewer).unwrap();
                committed(&answer(&mut cast, oracle, true));
                finished(&cast, amount);
                object_in(&cast, None, ZoneKind::Stack, oracle);
                let mut id = 300;
                committed(&pass(&mut cast, &mut id));
                committed(&pass(&mut cast, &mut id));
                object_in(&cast, None, ZoneKind::Battlefield, oracle);
                finished(&cast, amount);
            }
        }
    }
}

#[test]
fn chosen_spell_face_does_not_replace_the_discovered_card() {
    let pack = wire_pack(SOURCE);
    let game = waiting(&pack, HALVAR);
    for viewer in [A, B] {
        let mut selected = root(&game, viewer).unwrap();
        let outcome = answer(&mut selected, HALVAR, true);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedModes(_)),
            "{outcome:?}"
        );
        tokens(&selected, 0, true);
        assert!(matches!(
            root(&selected, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        for (index, mana_value) in [(0, 4), (1, 2)] {
            let mut copy = root(&selected, A).expect("chooser can resume either spell face");
            let modes = copy.pending_mode_decision().unwrap();
            assert_eq!(modes.modes.len(), 2);
            let command = modes.choose_modes(vec![modes.modes[index]]).unwrap();
            let mut id = copy.pending_command_id().unwrap().0;
            committed(&issued(&mut copy, &mut id, A, &command));
            finished(&copy, 6);
            let spell = object_in(&copy, None, ZoneKind::Stack, HALVAR);
            assert_eq!(copy.current_mana_value(spell).unwrap().get(), mana_value);
        }
    }
}

#[test]
fn uncastable_hit_and_library_exhaustion() {
    let pack = wire_pack(SOURCE);
    for (oracle, amount) in [(Some(MURDER), 7), (Some(COLOSSUS), 0), (None, 0)] {
        let mut game = fixture(&pack, oracle.as_slice());
        committed(&start(&mut game));
        finished(&game, amount);
        if let Some(oracle) = oracle {
            let destination = if oracle == MURDER {
                ZoneKind::Hand
            } else {
                ZoneKind::Library
            };
            object_in(&game, Some(A), destination, oracle);
        }
    }
}

#[test]
fn last_exiled_land_counts_only_for_the_record_under_701_57c() {
    let pack = wire_pack(SOURCE);
    let mut game = fixture(&pack, &[FOREST]);
    committed(&start(&mut game));
    finished(&game, 10);
    assert!(region(&game, A, ZoneKind::Hand).is_empty());
    object_in(&game, Some(A), ZoneKind::Library, FOREST);
}

#[test]
fn tapped_treasures_pay_one_of_each_color_and_are_sacrificed() {
    let pack = wire_pack(SOURCE);
    let mut game = waiting(&pack, BEARS);
    committed(&answer(&mut game, BEARS, false));
    let initial = tokens(&game, 8, true);
    let mut id = 400;
    let activate = |source, kind: ManaKind| MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: Some(kind.into()),
            counters_removed: None,
            sacrifice: None,
        },
    };
    let before = game.state().canonical_hash();
    assert!(matches!(
        submit(&mut game, &mut id, A, activate(initial[0], ManaKind::Green)),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    id += 1;
    // Progress through ordinary turns to A's next first main phase.
    let mut seen_b = false;
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap().flow();
        seen_b |= flow.turn.normal_turn_player == B;
        if seen_b
            && flow.turn.normal_turn_player == A
            && flow.turn.phase == PhaseKind::PrecombatMain
            && flow.turn.step.is_none()
        {
            break;
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
    assert!(seen_b);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let ready = tokens(&copy, 8, false);
        let mut next = 700;
        for (source, kind) in ready.into_iter().zip([
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ]) {
            committed(&issued(&mut copy, &mut next, A, &activate(source, kind)));
            assert!(copy.state().active_object(source).is_none());
            let mana = &copy.state().active_instance().players.get(&A).unwrap().mana;
            assert_eq!(
                mana.iter()
                    .filter(|unit| unit.kind == kind)
                    .map(|unit| unit.amount.get())
                    .sum::<i64>(),
                1
            );
        }
        tokens(&copy, 3, false);
    }
}
