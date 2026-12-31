use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DRAGON: &str = "c995bc01-f278-4088-9ae2-1b50f87b2a61";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BASIC: &str = "05d24b0c-904a-46b6-b42a-96a4d91a0dd4";
const DUAL: &str = "d5ad26cc-2bdb-46b7-b8bf-dd099d5fa09b";
const COLORED: &str = "16052b52-ade1-406f-a06b-ce7ea607fb63";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("obsidian_charmaw.jsonl"));
    let mut rows = vec![
        (DRAGON, A, ZoneKind::Hand),
        (BASIC, B, ZoneKind::Battlefield),
        (DUAL, B, ZoneKind::Battlefield),
        (COLORED, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, owner, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: owner == B && zone == ZoneKind::Battlefield,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([58; 16]),
        [58; 32],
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
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "obsidian-charmaw", stage);
    }
}

fn pay(game: &mut MagicEngine) {
    // Both the tapped basic and the tapped two-ability land contribute one.
    let object = object_in(game, Some(A), ZoneKind::Hand, DRAGON);
    let mut id = 100;
    let command = MagicCommand::CastSpell { object };
    let MagicOutcome::SuspendedPayment(payment) = issued(game, &mut id, A, &command) else {
        panic!("expected mana payment");
    };
    views(game, "payment");
    let pending = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, pending),
        MagicOutcome::Committed(_)
    ));
    object_in(game, None, ZoneKind::Stack, DRAGON);
}

fn destroy(game: &mut MagicEngine, selected: &str, other: &str) {
    let mut id = 200;
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, &mut id),
        MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
    ));
    views(game, "entry target");
    let decision = game.pending_target_decision().expect("entry target");
    assert_eq!(decision.authority, A);
    assert_eq!(decision.groups.len(), 1);
    assert_eq!(decision.groups[0].legal_targets.len(), 2);
    let basic = object_in(game, None, ZoneKind::Battlefield, BASIC);
    assert!(decision.choose_single(Target::Object(basic)).is_none());
    let land = object_in(game, None, ZoneKind::Battlefield, selected);
    let command = decision.choose_single(Target::Object(land)).unwrap();
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    assert!(region(game, B, ZoneKind::Graveyard).is_empty());
    for viewer in [A, B] {
        let mut copy = root(game, viewer).expect("trigger on stack");
        let mut next = 300;
        resolve(&mut copy, &mut next);
        views(&copy, "resolved");
        object_in(&copy, None, ZoneKind::Battlefield, DRAGON);
        object_in(&copy, None, ZoneKind::Battlefield, other);
        object_in(&copy, None, ZoneKind::Battlefield, BASIC);
        object_in(&copy, Some(B), ZoneKind::Graveyard, selected);
        assert_eq!(region(&copy, B, ZoneKind::Graveyard).len(), 1);
    }
}

#[test]
fn tapped_lands_reduce_cost_and_nonbasic_targets_are_independent() {
    let game = fixture();
    for viewer in [A, B] {
        let mut caster = root(&game, viewer).expect("initial root");
        pay(&mut caster);
        for (seat, selected, other) in [(A, COLORED, DUAL), (B, DUAL, COLORED)] {
            let mut stack = root(&caster, seat).expect("paid spell");
            destroy(&mut stack, selected, other);
        }
    }
}
