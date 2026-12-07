use super::*;

const DEVOID: &str = "00000000-0000-4000-8000-00000000d116";
const NEAR_MISS: &str = "00000000-0000-4000-8000-00000000d117";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000d116","name":"Generic Devoid Creature","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Eldrazi","oracle_text":"Devoid (This card has no color.)","power":"2","toughness":"2","keywords":["Devoid"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000d117","name":"Generic Colored Creature","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Eldrazi","oracle_text":"","power":"2","toughness":"2","keywords":["Devoid"]}"#,
);

pub(super) fn devoid_colors_a_colored_cost_card_in_hand_and_ignores_a_metadata_near_miss() {
    let pack = CardPack::from_json_lines(CARDS).expect("two generic cards compile");
    let devoid = pack.id_for_oracle(DEVOID).expect("devoid definition");
    let near_miss = pack.id_for_oracle(NEAR_MISS).expect("near miss definition");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"devoid-colors---"),
        [24; 32],
        pack,
        [(PlayerId(1), vec![devoid]), (PlayerId(2), vec![near_miss])],
        1,
    )
    .expect("engine");
    let devoid = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DEVOID);
    let near_miss = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, NEAR_MISS);
    assert_eq!(
        engine
            .current_characteristics(devoid)
            .expect("devoid card")
            .colors,
        vizier_content_magic::ColorSet::default(),
    );
    assert!(
        engine
            .current_characteristics(near_miss)
            .expect("near miss card")
            .colors
            .contains(vizier_content_magic::ManaColor::Red)
    );
}
