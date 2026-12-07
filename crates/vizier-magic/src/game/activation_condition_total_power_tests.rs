use super::*;
use crate::game::test_support::{CARDS, change_power, move_to_zone, setup_battlefield};
use vizier_core::MatchId;

const SOURCE: &str = "00000000-0000-4000-8000-000000007811";
const BODY: &str = "00000000-0000-4000-8000-000000007812";
const ARTIFACT: &str = "00000000-0000-4000-8000-000000007813";
const SOURCES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007811","name":"Generic Threshold","layout":"normal","type_line":"Creature","oracle_text":"Formidable — {T}: Add {C}{C}{C}. Activate only if creatures you control have total power 8 or greater.","keywords":["Formidable"],"power":"2","toughness":"4"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007812","name":"Generic Power","layout":"normal","type_line":"Creature","oracle_text":"","power":"3","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007813","name":"Generic Noncreature","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}.","power":"9","toughness":"9"}"#,
);

pub(crate) fn current_total_qualifies_controller_type_zone_and_phasing() {
    let (mut engine, _, _, own, _) = setup_battlefield(
        MatchId([78; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        &[SOURCE, BODY, BODY, ARTIFACT],
        &[BODY],
    );
    let player = PlayerId(1);
    let ability = engine
        .pack
        .abilities(engine.pack.id_for_oracle(SOURCE).unwrap())
        .into_iter()
        .find(|a| a.activation.is_some())
        .unwrap()
        .clone();
    assert_eq!(total(engine.rules_query(), player), Ok(8));
    assert!(engine.activation_limits_hold(
        player,
        crate::game::AbilityActivation {
            source: own[0],
            ability_ordinal: ability.ordinal
        },
        &ability
    ));
    change_power(&mut engine, own[1], -4);
    assert_eq!(total(engine.rules_query(), player), Ok(4));
    assert!(!engine.activation_limits_hold(
        player,
        crate::game::AbilityActivation {
            source: own[0],
            ability_ordinal: ability.ordinal
        },
        &ability
    ));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(own[1]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert_eq!(total(engine.rules_query(), player), Ok(5));
    move_to_zone(
        &mut engine,
        own[2],
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        9,
    );
    assert_eq!(total(engine.rules_query(), player), Ok(2));
    assert_eq!(total(engine.rules_query(), PlayerId(2)), Ok(3));
    assert_eq!(total(engine.rules_query(), PlayerId(3)), Ok(0));
}
