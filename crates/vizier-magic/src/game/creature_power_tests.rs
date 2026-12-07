use super::*;
use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{CARDS, change_power, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::MatchId;

const SMALL: &str = "00000000-0000-4000-8000-000000007411";
const LARGE: &str = "00000000-0000-4000-8000-000000007412";
const ATTACKER: &str = "00000000-0000-4000-8000-000000007413";
const SOURCES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007411","name":"Generic Small","layout":"normal","type_line":"Creature","oracle_text":"","power":"3","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007412","name":"Generic Large","layout":"normal","type_line":"Creature","oracle_text":"","power":"4","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007413","name":"Generic Conditional Attacker","layout":"normal","type_line":"Creature","oracle_text":"Ferocious — Whenever this creature attacks while you control a creature with power 4 or greater, you gain 2 life.","keywords":["Ferocious"],"power":"2","toughness":"2"}"#,
);

pub(crate) fn current_power_controller_zone_and_phasing_decide_the_shared_query() {
    let (mut engine, _, _, own, enemy) = setup_battlefield(
        MatchId([74; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        &[SMALL, LARGE],
        &[LARGE],
    );
    let player = PlayerId(1);
    assert_eq!(count(engine.rules_query(), player, 4), Ok(1));
    assert_eq!(count(engine.rules_query(), player, 5), Ok(0));
    assert_eq!(
        engine
            .rules_query()
            .controlled_creatures_power_at_least_count(player, 4),
        Some(1)
    );
    change_power(&mut engine, own[0], 1);
    assert_eq!(count(engine.rules_query(), player, 4), Ok(2));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(own[1]).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(count(engine.rules_query(), player, 4), Ok(1));
    move_to_zone(
        &mut engine,
        own[0],
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        9,
    );
    assert_eq!(count(engine.rules_query(), player, 4), Ok(0));
    assert_eq!(count(engine.rules_query(), PlayerId(2), 4), Ok(1));
    assert_eq!(enemy.len(), 1);
}

pub(crate) fn attacks_while_is_an_observation_condition_without_a_resolution_recheck() {
    let (mut engine, _, _, own, _) = setup_battlefield(
        MatchId([75; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        &[ATTACKER, LARGE],
        &[],
    );
    let observe = |engine: &crate::game::MagicEngine| {
        crate::game::combat_partition::observe_attackers(
            engine,
            &[own[0]],
            PlayerId(2),
            engine.state.next_event,
        )
        .unwrap()
    };
    assert_eq!(observe(&engine).len(), 1);
    let definition = engine.pack.id_for_oracle(ATTACKER).unwrap();
    let ability = engine
        .pack
        .abilities(definition)
        .into_iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap();
    let trigger = ability.trigger.as_ref().unwrap();
    assert!(trigger.condition_program.is_none());
    assert!(trigger.intervening_condition.is_none());
    move_to_zone(
        &mut engine,
        own[1],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        9,
    );
    assert!(observe(&engine).is_empty());
}
