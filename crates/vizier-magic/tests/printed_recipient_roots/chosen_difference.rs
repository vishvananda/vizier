//! Resolution choices bind the same number for the draw and both pumps.
use crate::common::{issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";

fn fixture(creatures: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(SPELL, A, ZoneKind::Hand),
        card(CRAB, B, ZoneKind::Battlefield),
    ];
    for creature in creatures {
        cards.push(card(creature, A, ZoneKind::Battlefield));
    }
    for _ in 0..5 {
        cards.push(card(FOREST, A, ZoneKind::Battlefield));
        for player in [A, B] {
            cards.push(card(BEAR, player, ZoneKind::Library));
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([94; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            &pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

const SOURCE: &str = include_str!("chosen_difference.jsonl");
const SPELL: &str = "04cc9177-1ffc-4ac8-a64d-7995b4f33d23";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";

fn stats(game: &MagicEngine, oracle: &str, power: i64, toughness: i64, granted: bool) {
    let stats = game
        .current_characteristics(permanent(game, oracle))
        .unwrap();
    let trample = game
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Trample")
        .unwrap();
    assert_eq!(stats.power.unwrap().get(), power);
    assert_eq!(stats.toughness.unwrap().get(), toughness);
    assert_eq!(stats.keywords.contains(&trample), granted);
}

fn resolve_to_choice(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::SuspendedPayment(payment) = &outcome else {
        panic!("expected spell payment {outcome:?}");
    };
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        &issued_payment(game, payment, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
    assert!(matches!(
        &issued(game, id, A, &MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = issued(game, id, B, &MagicCommand::PassPriority);
    assert!(
        matches!(&outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
}

fn choose_pair(game: &mut MagicEngine) {
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(
        (pending.player, pending.minimum, pending.maximum),
        (A, 2, 2)
    );
    assert_eq!(pending.candidates.len(), 3);
    let bear = permanent(game, BEAR);
    let thopter = permanent(game, THOPTER);
    let mut id = game.pending_command_id().unwrap().0;
    for objects in [
        vec![bear],
        vec![bear, bear],
        vec![bear, permanent(game, CRAB)],
    ] {
        let mut control = game.clone();
        let rejected = submit(
            &mut control,
            &mut id,
            A,
            MagicCommand::ChooseObjectGroup {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                objects,
            },
        );
        assert!(
            matches!(&rejected, MagicOutcome::Rejected(_)),
            "{rejected:?}"
        );
        assert_eq!(
            game.state().canonical_hash(),
            control.state().canonical_hash()
        );
    }
    let command = pending.choose(vec![thopter, bear]).unwrap();
    let before = region(game, A, ZoneKind::Hand).len();
    let outcome = issued(game, &mut id, A, &command);
    assert!(
        matches!(&outcome, MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    assert_eq!(region(game, A, ZoneKind::Hand).len(), before + 2);
    stats(game, BEAR, 4, 4, true);
    stats(game, THOPTER, 2, 4, true);
    stats(game, MEMNITE, 1, 1, false);
}

#[test]
fn chosen_difference_roundtrips_wait_and_locked_pumps() {
    let (initial, id) = fixture(&[BEAR, THOPTER, MEMNITE]);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut next = id;
        resolve_to_choice(&mut game, &mut next);
        assert!(
            root_with_graph(&game, A, |graph| {
                graph.pending_object_group.as_mut().unwrap().minimum = 0;
            })
            .is_err()
        );
        assert!(
            root_with_graph(&game, B, |graph| {
                assert!(graph.pending_object_group.is_none());
            })
            .is_err()
        );
        let mut waiting = root(&game, A).unwrap();
        choose_pair(&mut waiting);
        choose_pair(&mut game);
        for player in [A, B] {
            let restored = root(&game, player).unwrap();
            stats(&restored, BEAR, 4, 4, true);
            stats(&restored, THOPTER, 2, 4, true);
            stats(&restored, MEMNITE, 1, 1, false);
        }
    }
}

#[test]
fn singleton_has_zero_difference_but_still_tramples() {
    let (mut game, mut id) = fixture(&[BEAR]);
    resolve_to_choice(&mut game, &mut id);
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!((pending.minimum, pending.maximum), (1, 1));
    let before = region(&game, A, ZoneKind::Hand);
    let command = pending.choose(vec![permanent(&game, BEAR)]).unwrap();
    id = game.pending_command_id().unwrap().0;
    let outcome = issued(&mut game, &mut id, A, &command);
    assert!(
        matches!(&outcome, MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    assert_eq!(region(&game, A, ZoneKind::Hand), before);
    for viewer in [A, B] {
        stats(&root(&game, viewer).unwrap(), BEAR, 2, 2, true);
    }
}
