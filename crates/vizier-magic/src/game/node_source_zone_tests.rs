//! A zone-filtered source is its exact incarnation, not an ability target.
use super::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARD: &str = "00000000-0000-4000-8000-00000000ca70";
const FOREST: &str = "00000000-0000-4000-8000-00000000ca71";
const DRAW: &str = "00000000-0000-4000-8000-00000000ca72";

#[test]
fn source_zone_filter_keeps_later_instructions_after_departure() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Exile Witness","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Creature — Mutant","power":"2","toughness":"1","oracle_text":"{{0}}: Put this card from exile onto the battlefield tapped. Activate only as a sorcery."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Draw Witness","layout":"normal","type_line":"Basic Land — Plains","oracle_text":""}}"#
        ),
        CARD, FOREST, DRAW
    );
    // 0 stays in exile, 1 moves away, 2 moves away and back as a new object.
    for departure in 0..=2 {
        // Add an independently verified follow-on draw to the node program:
        // it demonstrates that a missing source does not abort a later effect.
        let base = node_fixture_pack(&source);
        let mut catalog = base.catalog().clone();
        let mut programs = catalog.programs.iter().cloned().collect::<Vec<_>>();
        let candidates = programs
            .iter_mut()
            .filter(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::Select {
                            selector: vizier_rules::SelectorKind::ObjectsInSetInRegion,
                            ..
                        }
                    )
                })
            })
            .collect::<Vec<_>>();
        let [program] = candidates
            .try_into()
            .unwrap_or_else(|_| panic!("one source-zone program"));
        let controller = *program
            .parameters
            .iter()
            .find(|register| register.value_type == vizier_rules::ValueType::Player)
            .unwrap();
        assert!(matches!(
            program.operations.pop(),
            Some(vizier_rules::Operation::Return)
        ));
        let amount = vizier_rules::Register::new(100, vizier_rules::ValueType::Int);
        program
            .required_capabilities
            .insert(vizier_rules::Capability::DrawProposal);
        program.operations.extend([
            vizier_rules::Operation::ConstInt {
                out: amount,
                value: 1,
            },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                inputs: vec![controller, amount],
            },
            vizier_rules::Operation::Return,
        ]);
        catalog.programs = programs.into();
        let pack = crate::CardPack::from_compiled_catalog(
            catalog,
            base.ruleset().clone(),
            vizier_core::Hash256([107; 32]),
        )
        .unwrap();
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(CARD, A, ZoneKind::Graveyard),
            place(DRAW, A, ZoneKind::Library),
            place(FOREST, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([107; 16]),
            [107; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        // Puzzle setup uses an owner-scoped exile location. Move this card
        // into the engine's shared exile as a fixture transition instead.
        let grave = object_in(&engine, Some(A), ZoneKind::Graveyard, CARD);
        move_to_zone(
            &mut engine,
            grave,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            driver.next_command,
        );
        driver.next_command += 1;
        let original = object_in(&engine, None, ZoneKind::Exile, CARD);
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: original,
                    ability_ordinal: 0,
                },
            },
        );
        if departure > 0 {
            move_to_zone(
                &mut engine,
                original,
                ZoneKind::Graveyard,
                Some(A),
                ObjectRole::ZoneCard,
                driver.next_command,
            );
            driver.next_command += 1;
            if departure == 2 {
                let grave = object_in(&engine, Some(A), ZoneKind::Graveyard, CARD);
                move_to_zone(
                    &mut engine,
                    grave,
                    ZoneKind::Exile,
                    None,
                    ObjectRole::ZoneCard,
                    driver.next_command,
                );
                driver.next_command += 1;
                assert_ne!(object_in(&engine, None, ZoneKind::Exile, CARD), original);
            }
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        object_in(&engine, Some(A), ZoneKind::Hand, DRAW);
        if departure == 0 {
            let returned = object_in(&engine, None, ZoneKind::Battlefield, CARD);
            assert_ne!(returned, original);
            let ObjectRole::Permanent(permanent) =
                &engine.state.active_object(returned).unwrap().role
            else {
                panic!("permanent")
            };
            assert!(permanent.tapped);
        } else if departure == 1 {
            object_in(&engine, Some(A), ZoneKind::Graveyard, CARD);
        } else {
            object_in(&engine, None, ZoneKind::Exile, CARD);
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
