//! Flicker follows committed zone transitions and preserves entry control.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FATE: &str = "d5b9d250-92f5-40d8-b962-4ae4adb466c8";
const CLOUD: &str = "c72dcda8-7e2f-4731-88a1-72021e4aaf03";
const HOST: &str = "00000000-0000-4000-8000-00000000ca41";
const AURA: &str = "00000000-0000-4000-8000-00000000ca42";
const PLAINS: &str = "00000000-0000-4000-8000-00000000ca43";

#[test]
fn node_flicker_returns_the_new_incarnation_to_the_printed_controller() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Flicker of Fate","layout":"normal","mana_cost":"{{1}}{{W}}","type_line":"Instant","oracle_text":"Exile target creature or enchantment, then return it to the battlefield under its owner's control."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Cloudshift","layout":"normal","mana_cost":"{{W}}","type_line":"Instant","oracle_text":"Exile target creature you control, then return that card to the battlefield under your control."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Entering Host","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"This creature enters tapped."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Control Aura","layout":"normal","mana_cost":"{{0}}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Plains","layout":"normal","type_line":"Basic Land — Plains","oracle_text":""}}"#
        ),
        FATE, CLOUD, HOST, AURA, PLAINS
    );
    for (spell, expected_controller, mana) in [(FATE, B, 2), (CLOUD, A, 1)] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone, attached_to| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to,
        };
        let cards = vec![
            place(HOST, B, ZoneKind::Battlefield, None),
            place(AURA, A, ZoneKind::Battlefield, Some(0)),
            place(spell, A, ZoneKind::Hand, None),
            place(PLAINS, A, ZoneKind::Battlefield, None),
            place(PLAINS, A, ZoneKind::Battlefield, None),
            place(PLAINS, A, ZoneKind::Library, None),
            place(PLAINS, B, ZoneKind::Library, None),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([105; 16]),
            [105; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let before = object_in(&engine, None, ZoneKind::Battlefield, HOST);
        assert_eq!(
            engine.current_characteristics(before).unwrap().controller,
            Some(A)
        );
        for _ in 0..mana {
            let activation = engine.available_mana_abilities(A)[0];
            driver.commit(
                &mut engine,
                A,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let card = object_in(&engine, Some(A), ZoneKind::Hand, spell);
        driver.cast_target(&mut engine, A, card, Target::Object(before));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let after = object_in(&engine, None, ZoneKind::Battlefield, HOST);
        assert_ne!(before, after);
        assert_eq!(
            engine.current_characteristics(after).unwrap().controller,
            Some(expected_controller)
        );
        let ObjectRole::Permanent(permanent) = &engine.state.active_object(after).unwrap().role
        else {
            panic!("returned permanent")
        };
        assert!(permanent.tapped, "its entry replacement still applies");
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}
