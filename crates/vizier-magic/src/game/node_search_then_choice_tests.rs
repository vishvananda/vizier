//! A library search and a later choice of one instruction list each pause the
//! resolution, and every player reads both pauses.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const ARMORY: &str = "00000000-0000-4000-8000-00000000f8a1";
const BLADE: &str = "00000000-0000-4000-8000-00000000f8a2";
const BEAR: &str = "00000000-0000-4000-8000-00000000f8a3";

#[test]
fn a_choice_after_a_search_keeps_the_found_card_at_both_pauses() {
    let armory = serde_json::json!({"oracle_id": ARMORY, "name": "Test Armory", "layout": "normal", "type_line": "Artifact", "oracle_text": "{T}: Search your library for an Equipment card, put it onto the battlefield, attach it to a creature you control, then shuffle.", "keywords": []});
    let blade = serde_json::json!({"oracle_id": BLADE, "name": "Test Blade", "layout": "normal", "mana_cost": "{1}", "type_line": "Artifact — Equipment", "oracle_text": "Equip {1}", "keywords": ["Equip"]});
    let bear = serde_json::json!({"oracle_id": BEAR, "name": "Test Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "2", "toughness": "2", "keywords": []});
    let pack = node_fixture_pack(&format!("{armory}\n{blade}\n{bear}"));
    for found in [true, false] {
        let card = |oracle: &str, zone| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PLAYER,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut engine = MagicEngine::new_puzzle(
            MatchId([0xe9; 16]),
            [0xe9; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards: vec![
                    card(ARMORY, ZoneKind::Battlefield),
                    card(BEAR, ZoneKind::Battlefield),
                    card(BEAR, ZoneKind::Battlefield),
                    card(BLADE, ZoneKind::Library),
                ],
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        let source = object_in(&engine, None, ZoneKind::Battlefield, ARMORY);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let search = loop {
            match driver.pass_holder(&mut engine) {
                MagicOutcome::SuspendedObjectGroup(decision) => break decision,
                MagicOutcome::Committed(_) => (),
                other => panic!("expected the library search: {other:?}"),
            }
        };
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let cards = if found {
            search.candidates.clone()
        } else {
            Vec::new()
        };
        let command = search.choose(cards).unwrap();
        let outcome = driver.submit(&mut engine, PLAYER, command, "search".to_owned());
        let MagicOutcome::SuspendedObjectGroup(host) = outcome else {
            panic!("expected the choice of a creature: {outcome:?}");
        };
        assert_eq!(host.candidates.len(), 2);
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        let command = host.choose(vec![host.candidates[0]]).unwrap();
        driver.commit(&mut engine, PLAYER, command);
        assert_recipient_roots(&engine);
    }
}
