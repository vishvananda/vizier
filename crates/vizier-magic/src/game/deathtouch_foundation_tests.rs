use super::test_support::{CARDS, setup_battlefield};
use vizier_core::{CheckedI64, MatchId};

pub(in crate::game) fn deathtouch_reduces_lethal_combat_assignment_to_one_only_for_its_source() {
    const TOUCHER: &str = "00000000-0000-4000-8000-00000000d721";
    const ORDINARY: &str = "00000000-0000-4000-8000-00000000d722";
    const VICTIM: &str = "00000000-0000-4000-8000-00000000d723";
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d721","name":"Generic Deathtouch Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Snake","oracle_text":"Deathtouch","power":"1","toughness":"1","keywords":["Deathtouch"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d722","name":"Generic Ordinary Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Snake","oracle_text":"","power":"1","toughness":"1","keywords":[]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000d723","name":"Generic Large Victim","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"0","toughness":"5","keywords":[]}"#,
    );
    let cards = format!("{CARDS}\n{cards}");
    let (engine, _, _, sources, victims) = setup_battlefield(
        MatchId(*b"death-touch-test"),
        &cards,
        &[TOUCHER, ORDINARY],
        &[VICTIM],
    );
    let victim = victims[0];
    assert_eq!(engine.lethal_damage(victim).unwrap(), CheckedI64::new(5));
    assert_eq!(
        engine.lethal_damage_from(sources[0], victim).unwrap(),
        CheckedI64::new(1),
    );
    assert_eq!(
        engine.lethal_damage_from(sources[1], victim).unwrap(),
        CheckedI64::new(5),
    );
}
