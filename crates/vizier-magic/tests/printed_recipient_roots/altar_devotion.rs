//! Devotion before layers 4 and 7 and a mana activation inside payment.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("altar_devotion.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ALTAR: &str = "17d41bbf-6a84-48c4-baac-e45f8ed86b78";
const TYMARET: &str = "64b4e91f-83a4-4b3f-87d4-8c48907e628d";
const RHONAS: &str = "5d2acd3e-4782-42e3-bcd5-80f8b439cc28";
const OATH: &str = "ea168acc-22a1-4ba5-affd-fb813b93535a";
const SHATTER: &str = "84d32e68-72b9-432d-a023-7bc6a26b8ad0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(permanents: &[(&str, PlayerId)], removal: bool) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let card = |oracle: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(ALTAR, A, ZoneKind::Battlefield)];
    cards.extend(
        permanents
            .iter()
            .map(|&(oracle, player)| card(oracle, player, ZoneKind::Battlefield)),
    );
    for player in [A, B] {
        cards.extend((0..3).map(|_| card(MOUNTAIN, player, ZoneKind::Library)));
    }
    if removal {
        cards.push(card(SHATTER, A, ZoneKind::Hand));
        cards.push(card(FOREST, A, ZoneKind::Battlefield));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([83; 16]),
        [83; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn check_mana(game: &MagicEngine, kind: ManaKind, life: i64) {
    let flow = game.state().active_flow_context().unwrap();
    let players = &flow.instance().players;
    assert_eq!(players[&A].life.get(), life);
    assert_eq!(players[&B].life.get(), 20);
    assert!(players[&B].mana.is_empty());
    let [unit] = players[&A].mana.as_slice() else {
        panic!("one unit");
    };
    assert_eq!(unit.kind, kind);
    assert_eq!(unit.amount.get(), 1);
    let altar = object_in(game, None, ZoneKind::Battlefield, ALTAR);
    assert!(flow.objects().any(|(id, object)| {
        id == altar && matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped)
    }));
}

#[test]
fn chosen_mana_and_conditional_life_in_both_recipient_roots() {
    for (kind, permanents, life) in [
        (ManaKind::White, vec![(RHONAS, A)], 21),
        (ManaKind::Blue, vec![(OATH, A)], 21),
        (ManaKind::Black, vec![(TYMARET, A)], 21),
        (ManaKind::Red, vec![(RHONAS, B), (OATH, B)], 20),
        (
            ManaKind::Green,
            vec![(TYMARET, A), (RHONAS, A), (OATH, A)],
            21,
        ),
    ] {
        let game = fixture(&permanents, false);
        for viewer in [A, B] {
            let mut independent = root(&game, viewer).unwrap();
            let source = object_in(&independent, None, ZoneKind::Battlefield, ALTAR);
            let command = MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 1,
                    mana_kind: Some(kind.into()),
                    counters_removed: None,
                    sacrifice: None,
                },
            };
            let mut id = 1;
            let result = issued(&mut independent, &mut id, A, &command);
            assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
            check_mana(&independent, kind, life);
            for recipient in [A, B] {
                check_mana(&root(&independent, recipient).unwrap(), kind, life);
            }
        }
    }
}

fn toughness(game: &MagicEngine) -> i64 {
    let demigod = object_in(game, None, ZoneKind::Battlefield, TYMARET);
    game.current_characteristics(demigod)
        .unwrap()
        .toughness
        .unwrap()
        .get()
}

#[test]
fn mana_payment_and_source_removal_recompute_devotion_in_both_roots() {
    let game = fixture(&[(TYMARET, A)], true);
    assert_eq!(toughness(&game), 3);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert_eq!(toughness(&copy), 3);
        let object = object_in(&copy, Some(A), ZoneKind::Hand, SHATTER);
        let source = object_in(&copy, None, ZoneKind::Battlefield, ALTAR);
        let mut id = 1;
        let command = MagicCommand::CastSpell { object };
        let MagicOutcome::Suspended(choice) = issued(&mut copy, &mut id, A, &command) else {
            panic!("expected artifact target");
        };
        for recipient in [A, B] {
            view_roundtrip_and_root(&copy, recipient, "altar", "target");
        }
        let target = choice.choose_single(Target::Object(source)).unwrap();
        id = copy.pending_command_id().unwrap().0;
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut copy, &mut id, A, &target) else {
            panic!("expected payment from Forest and Altar");
        };
        for recipient in [A, B] {
            view_roundtrip_and_root(&copy, recipient, "altar", "payment");
        }
        let pending = copy.pending_command_id().unwrap();
        let paid = issued_payment(&mut copy, &payment, pending);
        assert!(matches!(paid, MagicOutcome::Committed(_)));
        id = pending.0 + 1;
        // Red must come from the artifact. Its own activation gains life,
        // and tapping leaves the static contribution in force.
        for recipient in [A, B] {
            let on_stack = root(&copy, recipient).unwrap();
            let flow = on_stack.state().active_flow_context().unwrap();
            assert_eq!(flow.instance().players[&A].life.get(), 21);
            assert_eq!(toughness(&on_stack), 3);
        }
        resolve(&mut copy, &mut id);
        for recipient in [A, B] {
            let after = root(&copy, recipient).unwrap();
            object_in(&after, Some(A), ZoneKind::Graveyard, ALTAR);
            assert_eq!(toughness(&after), 2);
        }
    }
}
