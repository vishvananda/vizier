use crate::common::{issued, pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, VisibleActionKind,
};

const SOURCE: &str = include_str!("tromokratis.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KRAKEN: &str = "9aa2f27b-4c00-44c1-8bc4-014350f05b6d";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn hexproof(game: &MagicEngine) -> bool {
    let keyword = game.card_pack().keyword_id("Hexproof").unwrap();
    game.current_characteristics(permanent(game, KRAKEN))
        .unwrap()
        .keywords
        .contains(&keyword)
}

fn pass_until(game: &mut MagicEngine, id: &mut u64, reached: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..24 {
        if reached(game) {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat boundary was not reached");
}

fn fixture(attacker: &str, defender: &str, tapped: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (attacker, A, ZoneKind::Battlefield, false),
        (defender, B, ZoneKind::Battlefield, false),
        (CRAB, B, ZoneKind::Battlefield, tapped),
        (FOREST, B, ZoneKind::Battlefield, false),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, player, ZoneKind::Library, false),
            3,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, tapped)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [73; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    pass_until(&mut game, &mut id, |game| {
        game.project(A)
            .actions
            .iter()
            .any(|action| action.kind == VisibleActionKind::DeclareAttackers)
    });
    assert!(hexproof(&game));
    for viewer in [A, B] {
        assert!(hexproof(&root(&game, viewer).unwrap()));
    }
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![permanent(&game, attacker)],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    assert!(matches!(
        issued(&mut game, &mut id, A, &attack),
        MagicOutcome::Committed(_)
    ));
    pass_until(&mut game, &mut id, |game| {
        game.project(B)
            .actions
            .iter()
            .any(|action| action.kind == VisibleActionKind::DeclareBlockers)
    });
    (game, id)
}

fn blocks(game: &MagicEngine, attacker: &str, blockers: &[&str]) -> MagicCommand {
    MagicCommand::DeclareBlockers {
        blocks: blockers
            .iter()
            .map(|blocker| BlockAssignment {
                blocker: permanent(game, blocker),
                attacker: permanent(game, attacker),
            })
            .collect(),
    }
}

fn check_declaration(mut game: MagicEngine, mut id: u64, tapped: bool) {
    assert!(!hexproof(&game));
    let view = game.project(B);
    let preview = view
        .actions
        .iter()
        .find(|action| action.kind == VisibleActionKind::DeclareBlockers)
        .and_then(|action| action.preview.as_ref())
        .unwrap();
    assert_eq!(
        preview
            .blocks
            .iter()
            .filter(|b| !b.groups.is_empty())
            .count(),
        if tapped { 0 } else { 2 }
    );
    assert!(preview.blocks.iter().all(|b| b.required_count == 0));
    let partial = blocks(&game, KRAKEN, &[BEAR]);
    let before = game.state().canonical_hash();
    assert!(matches!(
        submit(&mut game, &mut id, B, partial),
        MagicOutcome::Rejected(CommandRejection::IllegalBlocker)
    ));
    assert_eq!(game.state().canonical_hash(), before);
    // submit advances only on commit, but the rejected declaration also
    // occupies its command ID. Both legal branches need a fresh ID.
    id += 1;
    if !tapped {
        let complete = blocks(&game, KRAKEN, &[BEAR, CRAB]);
        let mut copy = game.clone();
        let mut next = id;
        assert!(matches!(
            issued(&mut copy, &mut next, B, &complete),
            MagicOutcome::Committed(_)
        ));
        let context = copy.state().active_flow_context().unwrap();
        assert_eq!(context.flow().combat.as_ref().unwrap().blockers.len(), 2);
    }
    let empty = blocks(&game, KRAKEN, &[]);
    assert!(matches!(
        issued(&mut game, &mut id, B, &empty),
        MagicOutcome::Committed(_)
    ));
    pass_until(&mut game, &mut id, |game| {
        game.project(A).turn.phase != PhaseKind::Combat
    });
    assert!(hexproof(&game));
}

#[test]
fn tromokratis_all_or_none_in_both_roots() {
    for tapped in [false, true] {
        let (game, id) = fixture(KRAKEN, BEAR, tapped);
        for viewer in [A, B] {
            check_declaration(root(&game, viewer).unwrap(), id, tapped);
        }
        check_declaration(game, id, tapped);
    }
}

#[test]
fn tromokratis_loses_hexproof_only_when_actually_blocking() {
    let (game, id) = fixture(BEAR, KRAKEN, false);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert!(hexproof(&copy));
        let block = blocks(&copy, BEAR, &[KRAKEN]);
        let mut next = id;
        assert!(matches!(
            issued(&mut copy, &mut next, B, &block),
            MagicOutcome::Committed(_)
        ));
        assert!(!hexproof(&copy));
        pass_until(&mut copy, &mut next, |game| {
            game.project(A).turn.phase != PhaseKind::Combat
        });
        assert!(hexproof(&copy));
    }
}
