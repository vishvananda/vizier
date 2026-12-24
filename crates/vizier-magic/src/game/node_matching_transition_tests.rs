//! Foundation proof for matching committed move successors in a named zone.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_rules::{ObjectPredicate, Operation, Register, SelectorKind, ValueType};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "d5b9d250-92f5-40d8-b962-4ae4adb466c8";
const HUMAN: &str = "00000000-0000-4000-8000-00000000cb01";
const ELF: &str = "00000000-0000-4000-8000-00000000cb02";
const PLAINS: &str = "00000000-0000-4000-8000-00000000cb04";

#[test]
fn zone_checked_arrivals_are_filtered_by_their_new_characteristics() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Flicker of Fate","layout":"normal","mana_cost":"{{1}}{{W}}","type_line":"Instant","oracle_text":"Exile target creature or enchantment, then return it to the battlefield under its owner's control."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Human Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Elf Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Plains","layout":"normal","type_line":"Basic Land — Plains","oracle_text":""}}"#
        ),
        SPELL, HUMAN, ELF, PLAINS
    );
    let base = node_fixture_pack(&source);
    for mode in 0..3 {
        let subtype = mode == 1;
        // Test-only continuation: filter the real node-compiled flicker receipt
        // before its return. The modified program is verified by CardPack.
        let mut catalog = base.catalog().clone();
        let mut programs = catalog.programs.iter().cloned().collect::<Vec<_>>();
        let program = programs
            .iter_mut()
            .find(|program| {
                program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::Select {
                            selector: SelectorKind::ObjectsInSetInRegion,
                            ..
                        }
                    )
                })
            })
            .unwrap();
        let index = program
            .operations
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::Select {
                        selector: SelectorKind::ObjectsInSetInRegion,
                        ..
                    }
                )
            })
            .unwrap();
        let Operation::Select {
            out: zone_set,
            maximum,
            ..
        } = program.operations[index]
        else {
            unreachable!()
        };
        let selected = Register::new(100, ValueType::ObjectSet);
        let mut inputs = Vec::new();
        let predicate = if subtype {
            let input = Register::new(101, ValueType::Subtype);
            program.operations.insert(
                index + 1,
                Operation::ConstSubtype {
                    out: input,
                    value: "Human".into(),
                },
            );
            inputs.push(input);
            ObjectPredicate::Subtype(0)
        } else {
            let kind = if mode == 0 {
                vizier_content_magic::PermanentType::Creature
            } else {
                vizier_content_magic::PermanentType::Enchantment
            };
            ObjectPredicate::CardTypes(kind.runtime_bit())
        };
        let next = index + 1 + usize::from(subtype);
        program.operations.insert(
            next,
            Operation::SelectMatching {
                out: selected,
                objects: zone_set,
                predicate,
                inputs,
                maximum,
            },
        );
        let Operation::Simultaneous { operations, .. } = &mut program.operations[next + 1] else {
            panic!("flicker return")
        };
        let [Operation::ForEach { collection, .. }] = operations.as_mut_slice() else {
            panic!("flicker return iteration")
        };
        assert_eq!(*collection, zone_set);
        *collection = selected;
        catalog.programs = programs.into();
        let pack = crate::CardPack::from_compiled_catalog(
            catalog,
            base.ruleset().clone(),
            Hash256([113 + mode; 32]),
        )
        .unwrap();
        for (target, matches) in [(HUMAN, mode != 2), (ELF, mode == 0)] {
            let place = |id, owner, zone| PuzzleCard {
                definition: pack.id_for_oracle(id).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            };
            let cards = vec![
                place(target, B, ZoneKind::Battlefield),
                place(SPELL, A, ZoneKind::Hand),
                place(PLAINS, A, ZoneKind::Battlefield),
                place(PLAINS, A, ZoneKind::Battlefield),
                place(PLAINS, A, ZoneKind::Library),
                place(PLAINS, B, ZoneKind::Library),
            ];
            let mut engine = MagicEngine::new_puzzle(
                MatchId([113; 16]),
                [113; 32],
                pack.clone(),
                &PuzzleSetup {
                    life: [20, 20],
                    cards,
                },
            )
            .unwrap();
            let mut driver = Driver::new();
            driver.enter_main(&mut engine);
            let original = object_in(&engine, None, ZoneKind::Battlefield, target);
            for _ in 0..2 {
                let activation = engine.available_mana_abilities(A)[0];
                driver.commit(
                    &mut engine,
                    A,
                    MagicCommand::ActivateManaAbility { activation },
                );
            }
            let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
            driver.cast_target(&mut engine, A, spell, Target::Object(original));
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            driver.resolve(&mut engine);
            let zone = if matches {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Exile
            };
            let arrived = object_in(&engine, None, zone, target);
            assert_ne!(
                original, arrived,
                "the filter reads the committed successor"
            );
            if matches {
                assert_eq!(
                    engine.current_characteristics(arrived).unwrap().controller,
                    Some(B)
                );
            }
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
        }
    }
}
