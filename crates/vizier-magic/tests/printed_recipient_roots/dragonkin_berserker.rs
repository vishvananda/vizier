//! Boast, including a discount applied to another permanent (CR 702.142a).
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BERSERKER: &str = "06b77a80-4968-4385-960a-fb66bb4faa94";
const LIBERATOR: &str = "b0b93253-6432-401e-9a01-94c41fb72c10";
const DRAGON: &str = "711eea87-0fa3-46e0-a42b-fa5a86455f04";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture(land: &str, lands: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("dragonkin_berserker.jsonl"));
    let mut rows = vec![
        (BERSERKER, A, ZoneKind::Battlefield),
        (LIBERATOR, A, ZoneKind::Battlefield),
        (DRAGON, A, ZoneKind::Battlefield),
        (DRAGON, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), lands));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId(*b"boast-discount01"),
        [38; 32],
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
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    resolve(game, id);
    resolve(game, id);
    let command = MagicCommand::DeclareAttackers {
        attackers: vec![permanent(game, BERSERKER), permanent(game, LIBERATOR)],
        defender: B,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::Committed(_)
    ));
}

fn boast(game: &MagicEngine, oracle: &str) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: permanent(game, oracle),
            ability_ordinal: if oracle == BERSERKER { 2 } else { 0 },
        },
    }
}

fn denied(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let command = boast(game, oracle);
    let before = game.state().canonical_hash();
    assert!(matches!(
        submit(game, id, A, command),
        MagicOutcome::Rejected(CommandRejection::CannotPay)
    ));
    assert_eq!(game.state().canonical_hash(), before);
}

fn tapped_mountains(game: &MagicEngine) -> usize {
    let land = game.card_pack().id_for_oracle(MOUNTAIN).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .filter(|(_, state)| {
            matches!(&state.role, ObjectRole::Permanent(row) if row.tapped)
                && state
                    .representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    == Some(land)
        })
        .count()
}

fn pay(game: &mut MagicEngine) -> u64 {
    let payment = game.pending_payment().expect("announced Boast");
    assert_eq!(payment.authority, A);
    let id = game.pending_command_id().unwrap();
    let next = id.0 + 1;
    assert!(matches!(
        issued_payment(game, &payment, id),
        MagicOutcome::Committed(_)
    ));
    next
}

fn activate(game: &mut MagicEngine, id: &mut u64, oracle: &str, tapped: usize) {
    let command = boast(game, oracle);
    assert!(matches!(
        issued(game, id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, oracle, "paying for Boast");
    }
    let mut payer = root(game, A).expect("payment root");
    let mut next = pay(&mut payer);
    assert_eq!(tapped_mountains(&payer), tapped);
    resolve(&mut payer, &mut next);
    denied(&mut payer, &mut next, oracle);

    *id = pay(game);
    assert_eq!(tapped_mountains(game), tapped);
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("Boast on stack");
        let mut next = 500;
        resolve(&mut copy, &mut next);
        denied(&mut copy, &mut next, oracle);
    }
    resolve(game, id);
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("resolved token");
        denied(&mut copy, &mut 600, oracle);
    }
}

#[test]
fn boast_discount_recounts_the_new_dragon_for_another_ability() {
    let (mut game, mut id) = fixture(MOUNTAIN, 5);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("before attack");
        denied(&mut copy, &mut 100, BERSERKER);
    }
    attack(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("declared attackers");
        let mut next = 200;
        // One friendly Dragon makes the first price {3}{R}. The new Dragon
        // makes the Liberator cost just {R}.
        activate(&mut copy, &mut next, BERSERKER, 4);
        activate(&mut copy, &mut next, LIBERATOR, 5);
    }
}

#[test]
fn boast_rejects_opposing_dragons_and_missing_red_in_both_roots() {
    for (land, lands) in [(MOUNTAIN, 3), (FOREST, 4)] {
        let (mut game, mut id) = fixture(land, lands);
        attack(&mut game, &mut id);
        denied(&mut game, &mut id, BERSERKER);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).expect("unpayable Boast");
            denied(&mut copy, &mut 300, BERSERKER);
        }
    }
}
