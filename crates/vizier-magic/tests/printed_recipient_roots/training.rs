//! Attack declaration observes the printed Advocate's changing power layer.
use crate::common::{pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const SOURCES: &str = include_str!("training-sources.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ADVOCATE: &str = "ded2fc21-1a69-48f8-865a-467e21b2758b";
const TORENS: &str = "2cb96408-9195-4e41-ad9a-f8c74fbad083";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const RIDER: &str = "e1ca5c24-bbd8-4eed-bb2b-17163f90e72b";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

#[derive(Clone, Copy)]
struct Case {
    trainee: &'static str,
    other: &'static str,
    before: (i64, i64),
    declared: (i64, i64),
    final_power: i64,
    triggers: usize,
}

fn object(engine: &MagicEngine, name: &str) -> vizier_core::ObjectId {
    object_in(engine, None, ZoneKind::Battlefield, name)
}

fn power(engine: &MagicEngine, name: &str) -> i64 {
    engine
        .current_characteristics(object(engine, name))
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn tapped_and_counters(engine: &MagicEngine, name: &str) -> (bool, i64) {
    let id = object(engine, name);
    let context = engine.state().active_flow_context().unwrap();
    let state = context.objects().find(|(found, _)| *found == id).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("not a permanent")
    };
    (
        permanent.tapped,
        state.counters.values().map(|value| value.get()).sum(),
    )
}

fn stack_count(engine: &MagicEngine) -> usize {
    let context = engine.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn assert_before(engine: &MagicEngine, case: Case) {
    assert_eq!(
        (power(engine, case.trainee), power(engine, case.other)),
        case.before
    );
    assert_eq!(tapped_and_counters(engine, ADVOCATE), (false, 0));
    assert_eq!(tapped_and_counters(engine, case.trainee), (false, 0));
    assert_eq!(stack_count(engine), 0);
}

fn declare(engine: &mut MagicEngine, id: &mut u64, case: Case) {
    let attackers = [case.trainee, case.other, ADVOCATE].map(|name| object(engine, name));
    let outcome = submit(
        engine,
        id,
        A,
        MagicCommand::DeclareAttackers {
            attackers: attackers.to_vec(),
            defender: B,
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "declaration: {outcome:?}"
    );
}

fn assert_declared(engine: &MagicEngine, case: Case) {
    assert_eq!(tapped_and_counters(engine, ADVOCATE), (true, 0));
    assert_eq!(tapped_and_counters(engine, case.trainee), (true, 0));
    assert_eq!(
        (power(engine, case.trainee), power(engine, case.other)),
        case.declared
    );
    assert_eq!(
        stack_count(engine),
        case.triggers,
        "one Training trigger iff the post-tap power is greater"
    );
}

fn assert_resolved(engine: &MagicEngine, case: Case) {
    assert_eq!(stack_count(engine), 0);
    assert_eq!(power(engine, case.trainee), case.final_power);
    assert_eq!(
        tapped_and_counters(engine, case.trainee),
        (
            true,
            i64::try_from(case.triggers).expect("fixture trigger count")
        )
    );
    assert_eq!(tapped_and_counters(engine, ADVOCATE), (true, 0));
}

fn resolve_if_triggered(engine: &mut MagicEngine, id: &mut u64, case: Case) {
    for _ in 0..2 {
        let outcome = pass(engine, id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "priority: {outcome:?}"
        );
    }
    assert_resolved(engine, case);
}

#[test]
fn printed_training_reads_post_declaration_power_through_both_recipient_roots() {
    let cases = [
        Case {
            trainee: TORENS,
            other: GIANT,
            before: (3, 3),
            declared: (2, 3),
            final_power: 3,
            triggers: 1,
        },
        Case {
            trainee: RIDER,
            other: BEAR,
            before: (2, 3),
            declared: (2, 2),
            final_power: 2,
            triggers: 0,
        },
    ];
    for case in cases {
        let pack = wire_pack(SOURCES);
        let cards = [case.trainee, case.other, ADVOCATE]
            .into_iter()
            .map(|name| PuzzleCard {
                definition: pack.id_for_oracle(name).unwrap(),
                owner: A,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([91; 16]),
            [91; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut id = 1;
        for _ in 0..8 {
            if engine
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .step
                == Some(StepKind::DeclareAttackers)
            {
                break;
            }
            let outcome = pass(&mut engine, &mut id);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "advance: {outcome:?}"
            );
        }
        assert_eq!(
            engine
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .step,
            Some(StepKind::DeclareAttackers)
        );
        assert_before(&engine, case);
        let mut branches = [
            root(&engine, A).expect("attacker root before declaration"),
            root(&engine, B).expect("defender root before declaration"),
        ];
        for (index, branch) in branches.iter_mut().enumerate() {
            assert_before(branch, case);
            let mut branch_id = 1000 + index as u64 * 100;
            declare(branch, &mut branch_id, case);
            assert_declared(branch, case);
            for viewer in [A, B] {
                let mut resolved_root = root(branch, viewer).expect("root after declaration");
                assert_declared(&resolved_root, case);
                let mut resolved_id = 2000 + index as u64 * 100 + u64::from(viewer.0) * 10;
                resolve_if_triggered(&mut resolved_root, &mut resolved_id, case);
            }
            resolve_if_triggered(branch, &mut branch_id, case);
        }
        assert_before(&engine, case);
        declare(&mut engine, &mut id, case);
        assert_declared(&engine, case);
        resolve_if_triggered(&mut engine, &mut id, case);
        for viewer in [A, B] {
            let restored = root(&engine, viewer).expect("root after resolution");
            assert_resolved(&restored, case);
        }
    }
}
