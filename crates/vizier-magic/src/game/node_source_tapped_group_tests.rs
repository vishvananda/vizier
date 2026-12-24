//! Group effects follow their source's tap state (rules 604.1 and 611.3).
use super::test_support::{
    CARDS, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::{MagicCommand, ManaAbilityActivation};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-00000000f871";
const ALLY: &str = "00000000-0000-4000-8000-00000000f872";

#[test]
fn source_tap_turns_off_the_controlled_group_bonus() {
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Tap Guard","layout":"normal","mana_cost":"{0}","colors":["R"],"type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"As long as this creature is untapped, green creatures you control get +1/+1.\n{T}: Add {C}."});
    let ally = serde_json::json!({"oracle_id":ALLY,"name":"Green Creature","layout":"normal","mana_cost":"{0}","colors":["G"],"type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""});
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{source}\n{ally}\n{forest}"));
    let (mut engine, _, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId([127; 16]), pack, &[SOURCE, ALLY], &[ALLY]);
    driver.enter_main(&mut engine);
    let power = |engine: &crate::MagicEngine, id| {
        engine
            .current_characteristics(id)
            .unwrap()
            .power
            .unwrap()
            .get()
    };
    assert_eq!(power(&engine, first[1]), 3);
    assert_eq!(power(&engine, second[0]), 2);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: first[0],
                ability_ordinal: 1,
                mana_kind: None,
                counters_removed: None,
                sacrifice: None,
            },
        },
    );
    assert_eq!(power(&engine, first[1]), 2);
    assert_eq!(power(&engine, second[0]), 2);
    assert_recipient_roots(&engine);
}
