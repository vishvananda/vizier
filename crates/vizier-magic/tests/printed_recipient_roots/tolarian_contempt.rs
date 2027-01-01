//! Printed counter and owner decisions from independent recipient roots.
use crate::common::{advance_quietly, issued, issued_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_content_magic::CounterKind;
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, TargetSelection, counter_kind_id,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "831623c9-8279-439e-a42b-ac47cacdb058";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const OWN: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("tolarian_contempt.jsonl"));
    let rows = [
        (SOURCE, A, ZoneKind::Hand),
        (OWN, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (FOREST, B, ZoneKind::Battlefield),
    ];
    let cards = rows
        .into_iter()
        .chain(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 5))
        .chain(
            [A, B]
                .into_iter()
                .flat_map(|owner| std::iter::repeat_n((ISLAND, owner, ZoneKind::Library), 3)),
        )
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
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..16 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PrecombatMain
        {
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("opening root");
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, SOURCE);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        id = game.pending_command_id().unwrap().0;
        committed(&issued_payment(&mut game, &payment, ClientCommandId(id)));
        id += 1;
    } else {
        committed(&outcome);
    }
    resolve(&mut game, &mut id);
    (game, id)
}

fn count(game: &MagicEngine, object: ObjectId) -> i64 {
    game.state()
        .active_object(object)
        .unwrap()
        .counters
        .get(&counter_kind_id(CounterKind::Rejection))
        .map_or(0, |n| n.get())
}

fn markers(game: &MagicEngine, amount: i64) {
    for (name, expected) in [
        (BEAR, amount),
        (CRAB, amount),
        (OWN, 0),
        (FOREST, 0),
        (SOURCE, 0),
    ] {
        assert_eq!(
            count(game, object_in(game, None, ZoneKind::Battlefield, name)),
            expected
        );
    }
}

fn target(game: &mut MagicEngine, take: bool) {
    let decision = game.pending_target_decision().expect("end step targets");
    assert_eq!(decision.authority, A);
    let [group] = decision.groups.as_slice() else {
        panic!("one opponent");
    };
    assert_eq!(
        group.id,
        vizier_content_magic::opponent_target_groups::player_group(B).unwrap()
    );
    assert_eq!((group.minimum, group.maximum), (0, 1));
    let permanent = |name| Target::Object(object_in(game, None, ZoneKind::Battlefield, name));
    let (bear, crab, own) = (permanent(BEAR), permanent(CRAB), permanent(OWN));
    assert_eq!(group.legal_targets.len(), 2);
    assert!(group.legal_targets.contains(&bear));
    assert!(group.legal_targets.contains(&crab));
    let answer = |targets| MagicCommand::ChooseTargets {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets,
            divisions: Vec::new(),
        }],
    };
    let mut id = game.pending_command_id().unwrap().0;
    for targets in [vec![own], vec![bear, crab]] {
        let mut copy = game.clone();
        let before = copy.state().canonical_hash();
        assert!(matches!(
            submit(&mut copy, &mut id, A, answer(targets)),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(copy.state().canonical_hash(), before);
    }
    let command = answer(if take { vec![bear] } else { vec![] });
    committed(&issued(game, &mut id, A, &command));
}

fn place(game: &mut MagicEngine, top: bool) {
    let pending = game.pending_object_group_decision().expect("library end");
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
    assert_eq!(pending.authority, B);
    assert_eq!(pending.candidates, [bear]);
    assert_eq!(
        (pending.minimum, pending.maximum, pending.ordered),
        (0, 1, false)
    );
    assert!(pending.choose(vec![crab]).is_none());
    let command = pending
        .choose(if top { vec![bear] } else { Vec::new() })
        .unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    committed(&issued(game, &mut id, B, &command));
    let moved = object_in(game, Some(B), ZoneKind::Library, BEAR);
    assert_ne!(moved, bear);
    assert_eq!(count(game, moved), 0);
    assert_eq!(count(game, crab), 1);
    let library = region(game, B, ZoneKind::Library);
    assert_eq!(
        if top { library.last() } else { library.first() },
        Some(&moved)
    );
}

fn resolve_to_choice(game: &mut MagicEngine) {
    let mut id = 900;
    committed(&pass(game, &mut id));
    let outcome = pass(game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedObjectGroup(_) | MagicOutcome::Committed(_)
        ) && game.pending_object_group_decision().is_some(),
        "{outcome:?}"
    );
}

#[test]
fn printed_counter_batch_and_owner_positions_resume_from_both_views() {
    let (mut game, mut id) = fixture();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("entry trigger");
        markers(&copy, 0);
        let mut next = 200;
        resolve(&mut copy, &mut next);
        markers(&copy, 1);
    }
    resolve(&mut game, &mut id);
    markers(&game, 1);
    for _ in 0..24 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PostcombatMain
        {
            break;
        }
        committed(&advance_quietly(&mut game, &mut id));
    }
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase,
        PhaseKind::PostcombatMain
    );
    for (viewer, top) in [(A, true), (B, false)] {
        let mut copy = root(&game, viewer).expect("before end step");
        markers(&copy, 1);
        let mut next = 300;
        resolve(&mut copy, &mut next);
        target(&mut copy, true);
        resolve_to_choice(&mut copy);
        place(&mut copy, top);
    }
    resolve(&mut game, &mut id);
    let mut decline = root(&game, A).expect("target chooser");
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    target(&mut decline, false);
    let mut next = 400;
    resolve(&mut decline, &mut next);
    assert!(decline.open_decision().is_none());
    markers(&decline, 1);
    target(&mut game, true);
    for (viewer, top) in [(A, false), (B, true)] {
        let mut copy = root(&game, viewer).expect("announced target");
        resolve_to_choice(&mut copy);
        place(&mut copy, top);
    }
    resolve_to_choice(&mut game);
    assert!(matches!(
        root(&game, A),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut owner = root(&game, B).expect("owner decision");
    place(&mut owner, false);
    place(&mut game, true);
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("after move");
        let moved = object_in(&copy, Some(B), ZoneKind::Library, BEAR);
        assert_eq!(count(&copy, moved), 0);
        assert_eq!(region(&copy, B, ZoneKind::Library).last(), Some(&moved));
    }
}
