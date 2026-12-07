//! Printed Gift election, phasing, and player protection through recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PERCH: &str = "295fe873-ecb5-4d5e-a73c-3af6c478afc5";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const POET: &str = "37731c49-1238-4e0e-8993-204e36c1f4ee";
const SOURCES: &str = include_str!("perch-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (PERCH, A, ZoneKind::Hand),
        (SHOCK, B, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (POET, B, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 5));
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
    let mut engine = MagicEngine::new_puzzle(
        MatchId([169; 16]),
        [169; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut engine, &mut id, A, PLAINS, 6);
    (engine, id)
}

fn elect(engine: &mut MagicEngine, id: &mut u64, promised: bool) {
    let card = object_in(engine, Some(A), ZoneKind::Hand, PERCH);
    let MagicOutcome::Suspended(decision) =
        submit(engine, id, A, MagicCommand::CastSpell { object: card })
    else {
        panic!("real Gift election");
    };
    assert_eq!(decision.player, A);
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "Perch", "gift election");
    }
    let mut chosen = root(engine, A).expect("gift chooser root");
    let mut command = chosen.pending_command_id().unwrap().0;
    let restored = chosen
        .pending_gift_decision()
        .expect("restored Gift election");
    let outcome = submit(
        &mut chosen,
        &mut command,
        A,
        MagicCommand::ChooseTargets {
            decision_id: restored.id,
            decision_revision: restored.expected_revision,
            groups: vec![TargetSelection {
                group_id: 0,
                targets: if promised {
                    vec![Target::Player(B)]
                } else {
                    vec![]
                },
                divisions: vec![],
            }],
        },
    );
    finish_payment(&mut chosen, &mut command, outcome);
    resolve(&mut chosen, &mut command);
    *engine = chosen;
    *id = command;
}

fn assert_token_phasing(engine: &MagicEngine, promised: bool) {
    let flow = engine.state().active_flow_context().unwrap();
    let tokens = flow
        .objects()
        .filter_map(|(_, object)| {
            if !object.is_token() {
                return None;
            }
            let ObjectRole::Permanent(permanent) = &object.role else {
                return None;
            };
            Some(permanent)
        })
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 4, "the actual spell creates four Birds");
    assert!(
        tokens
            .iter()
            .all(|token| token.base_controller == A && token.phased_out == promised)
    );
}

#[test]
fn printed_perch_gift_phasing_and_player_protection_survive_recipient_roots() {
    for promised in [false, true] {
        let (mut engine, mut id) = fixture();
        elect(&mut engine, &mut id, promised);
        object_in(&engine, None, ZoneKind::Exile, PERCH);
        assert_token_phasing(&engine, promised);
        for viewer in [A, B] {
            view_roundtrip_and_root(&engine, viewer, "Perch", "after resolution");
            let mut replay = root(&engine, viewer).expect("completed public root");
            assert_token_phasing(&replay, promised);
            let mut command = 2000 + u64::from(viewer.0) * 100;
            assert!(matches!(
                pass(&mut replay, &mut command),
                MagicOutcome::Committed(_)
            ));
            tap_mana(&mut replay, &mut command, B, MOUNTAIN, 1);
            let shock = object_in(&replay, Some(B), ZoneKind::Hand, SHOCK);
            let MagicOutcome::Suspended(choice) = submit(
                &mut replay,
                &mut command,
                B,
                MagicCommand::CastSpell { object: shock },
            ) else {
                panic!("Shock target choice");
            };
            assert_eq!(choice.choose_single(Target::Player(A)).is_none(), promised);
            assert!(
                choice.choose_single(Target::Player(B)).is_some(),
                "other player stays targetable"
            );
            let target = if promised { B } else { A };
            command = replay.pending_command_id().unwrap().0;
            let outcome = submit(
                &mut replay,
                &mut command,
                B,
                choice.choose_single(Target::Player(target)).unwrap(),
            );
            finish_payment(&mut replay, &mut command, outcome);
            resolve(&mut replay, &mut command);
            assert_eq!(
                replay.state().root_instance().players[&target].life.get(),
                18
            );
            if promised {
                assert_eq!(replay.state().root_instance().players[&A].life.get(), 20);
            }

            // A separate replay casts the same Shock at B's Bear. Poet's
            // non-targeted life loss tests the lock independently of protection.
            let mut drain = root(&engine, viewer).expect("independent loss root");
            let mut command = 3000 + u64::from(viewer.0) * 100;
            assert!(matches!(
                pass(&mut drain, &mut command),
                MagicOutcome::Committed(_)
            ));
            tap_mana(&mut drain, &mut command, B, MOUNTAIN, 1);
            let bear_definition = drain.card_pack().id_for_oracle(BEAR).unwrap();
            let flow = drain.state().active_flow_context().unwrap();
            let bear = flow
                .objects()
                .find_map(|(id, object)| {
                    let matches_bear = object.representation.card_like().and_then(
                        vizier_magic_wire::state::CardLikeRepresentation::card_definition,
                    ) == Some(bear_definition);
                    (matches_bear
                        && matches!(&object.role,
                    ObjectRole::Permanent(permanent) if permanent.base_controller == B))
                    .then_some(id)
                })
                .expect("B's real Bear");
            let shock = object_in(&drain, Some(B), ZoneKind::Hand, SHOCK);
            let MagicOutcome::Suspended(choice) = submit(
                &mut drain,
                &mut command,
                B,
                MagicCommand::CastSpell { object: shock },
            ) else {
                panic!("Shock's creature choice");
            };
            command = drain.pending_command_id().unwrap().0;
            let outcome = submit(
                &mut drain,
                &mut command,
                B,
                choice.choose_single(Target::Object(bear)).unwrap(),
            );
            finish_payment(&mut drain, &mut command, outcome);
            resolve(&mut drain, &mut command); // Poet's non-targeted trigger.
            assert_eq!(
                drain.state().root_instance().players[&A].life.get(),
                if promised { 20 } else { 19 }
            );
            assert_eq!(drain.state().root_instance().players[&B].life.get(), 21);
            resolve(&mut drain, &mut command); // Shock.
        }
    }
}
