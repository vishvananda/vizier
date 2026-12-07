use super::super::test_support::{object_in, setup_battlefield};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

const RULE: &str = "00000000-0000-4000-8000-000000000874";
const CREATURE: &str = "00000000-0000-4000-8000-000000000875";
const ARTIFACT: &str = "00000000-0000-4000-8000-000000000876";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000874","name":"Generic Opponent Entry Rule","layout":"normal","mana_cost":"{2}","type_line":"Enchantment","oracle_text":"Creatures your opponents control enter tapped."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000875","name":"Generic Opposing Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000876","name":"Generic Opposing Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"This artifact enters tapped."}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
);

pub(in crate::game) fn assert_opponent_only_creatures_enter_tapped_while_own_and_other_types_do_not()
 {
    let (engine, _, _, _, _) = setup_battlefield(
        MatchId([87; 16]),
        CARDS,
        &[RULE, CREATURE, ARTIFACT],
        &[CREATURE, ARTIFACT],
    );
    let creature = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let artifact = object_in(&engine, None, ZoneKind::Battlefield, ARTIFACT);
    let query = engine.rules_query();
    assert!(
        query
            .permanent_types_enter_tapped(creature, PlayerId(2), None)
            .expect("opposing creature")
    );
    assert!(
        !query
            .permanent_types_enter_tapped(creature, PlayerId(1), None)
            .expect("own creature")
    );
    assert!(
        !query
            .permanent_types_enter_tapped(artifact, PlayerId(2), None)
            .expect("opposing artifact")
    );
}
