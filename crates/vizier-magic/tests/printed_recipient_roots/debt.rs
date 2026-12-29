//! Debt's retained spell, shield use and control through independent wire roots.
use crate::common::{pass, region, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DEBT: &str = "7a5cfc97-89cf-43bc-8e48-f8bf7a0c5fcd";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const OTHER: &str = "4d1885d1-212e-47ae-865f-e6dc4148ddf2";
const FLICKER: &str = "d5b9d250-92f5-40d8-b962-4ae4adb466c8";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn held_shield() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("debt-sources.jsonl"));
    let mut rows = vec![
        (DEBT, A, ZoneKind::Hand),
        (MURDER, A, ZoneKind::Hand),
        (FLICKER, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (OTHER, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 5));
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
        MatchId([77; 16]),
        [77; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, PLAINS, 3);
    let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    cast_target(&mut game, &mut id, A, DEBT, target);
    resolve(&mut game, &mut id);
    assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 1);
    assert_eq!(
        game.current_characteristics(target).unwrap().controller,
        Some(B)
    );
    (game, id)
}

fn destroy(game: &mut MagicEngine, id: &mut u64, target_oracle: &str) {
    tap_mana(game, id, A, SWAMP, 3);
    let target = object_in(game, None, ZoneKind::Battlefield, target_oracle);
    cast_target(game, id, A, MURDER, target);
    resolve(game, id);
}

fn assert_regenerated(game: &MagicEngine, controller: PlayerId) {
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        game.current_characteristics(bear).unwrap().controller,
        Some(controller)
    );
    let flow = game.state().active_flow_context().unwrap();
    assert!(flow.objects().any(|(id, state)| id == bear
        && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped)));
}

#[test]
fn printed_debt_retained_shield_continues_from_both_serialized_roots() {
    let (mut native, mut id) = held_shield();
    for viewer in [A, B] {
        let mut branch =
            root(&native, viewer).expect("serialized root with retained spell and shield");
        let mut bid = 9000 + u64::from(viewer.0) * 100;
        destroy(&mut branch, &mut bid, BEAR);
        assert_regenerated(&branch, B);
        resolve(&mut branch, &mut bid);
        assert_regenerated(&branch, A);
        root(&branch, viewer).expect("serialized root after trigger resolves");
    }
    destroy(&mut native, &mut id, BEAR);
    assert_regenerated(&native, B);
    resolve(&mut native, &mut id);
    assert_regenerated(&native, A);
}

#[test]
fn printed_debt_does_not_trigger_on_unrelated_destruction() {
    let (mut native, mut id) = held_shield();
    for viewer in [A, B] {
        let mut branch = root(&native, viewer).expect("serialized shield root");
        let mut bid = 9500 + u64::from(viewer.0) * 100;
        destroy(&mut branch, &mut bid, OTHER);
        let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(
            branch.current_characteristics(bear).unwrap().controller,
            Some(B)
        );
        assert_eq!(region(&branch, B, ZoneKind::Graveyard).len(), 1);
    }
    destroy(&mut native, &mut id, OTHER);
    let bear = object_in(&native, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        native.current_characteristics(bear).unwrap().controller,
        Some(B)
    );
    assert_eq!(region(&native, B, ZoneKind::Graveyard).len(), 1);
}

#[test]
fn printed_debt_rejects_forged_shield_source_controller_and_receipt() {
    use vizier_magic_wire::{SemanticCostSource, state::TypedValue};
    let (native, _) = held_shield();
    for viewer in [A, B] {
        let forged_controller = root_with_graph(&native, viewer, |graph| {
            let shield = graph
                .effects
                .iter_mut()
                .find(|effect| {
                    matches!(
                        effect.captured.as_slice(),
                        [TypedValue::Object(_), TypedValue::AbilityDefinition(_)]
                    )
                })
                .expect("linked shield");
            shield.controller = Some(B);
        });
        assert!(forged_controller.is_err(), "forged shield controller");
        let forged_child = root_with_graph(&native, viewer, |graph| {
            let shield = graph
                .effects
                .iter_mut()
                .find(|effect| {
                    matches!(
                        effect.captured.as_slice(),
                        [TypedValue::Object(_), TypedValue::AbilityDefinition(_)]
                    )
                })
                .expect("linked shield");
            let TypedValue::AbilityDefinition(child) = &mut shield.captured[1] else {
                panic!("child");
            };
            *child = native
                .card_pack()
                .catalog()
                .abilities
                .iter()
                .find(|ability| ability.id != *child)
                .expect("other ability")
                .id;
        });
        assert!(forged_child.is_err(), "substituted linked child");
        let erased_receipt = root_with_graph(&native, viewer, |graph| {
            let shield = graph
                .effects
                .iter_mut()
                .find(|effect| {
                    matches!(
                        effect.captured.as_slice(),
                        [TypedValue::Object(_), TypedValue::AbilityDefinition(_)]
                    )
                })
                .expect("linked shield");
            shield.captured.pop();
        });
        assert!(erased_receipt.is_err(), "missing linked child");
        let forged_source_and_receipt = root_with_graph(&native, viewer, |graph| {
            let shield = graph
                .effects
                .iter_mut()
                .find(|effect| {
                    matches!(
                        effect.captured.as_slice(),
                        [TypedValue::Object(_), TypedValue::AbilityDefinition(_)]
                    )
                })
                .expect("linked shield");
            let TypedValue::Object(target) = &shield.captured[0] else {
                panic!("target");
            };
            shield.source = SemanticCostSource::Object(*target);
            shield.captured.pop();
        });
        assert!(
            forged_source_and_receipt.is_err(),
            "substituted source with missing child"
        );
    }
}

fn blink_then_destroy(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, PLAINS, 2);
    let before = object_in(game, None, ZoneKind::Battlefield, BEAR);
    cast_target(game, id, A, FLICKER, before);
    resolve(game, id);
    let returned = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert_ne!(before, returned, "blink creates a new occurrence");
    assert_eq!(
        game.current_characteristics(returned).unwrap().controller,
        Some(B)
    );
    destroy(game, id, BEAR);
    assert_eq!(
        region(game, B, ZoneKind::Graveyard).len(),
        1,
        "the old occurrence's shield must not protect the returned creature"
    );
}

#[test]
fn printed_debt_shield_does_not_follow_blinked_creature_from_either_root() {
    let (mut native, mut id) = held_shield();
    for viewer in [A, B] {
        let mut branch = root(&native, viewer).expect("serialized shield root");
        let mut bid = 10000 + u64::from(viewer.0) * 100;
        blink_then_destroy(&mut branch, &mut bid);
    }
    blink_then_destroy(&mut native, &mut id);
}
