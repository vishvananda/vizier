//! A card that gives convoke, delve or improvise to spells turns on the
//! payment search of a pack that holds no card with the printed keyword
//! (rules 702.51, 702.66 and 702.126).

use super::test_support::oracle_fixture_pack;

const CHIEF_ENGINEER: &str = r#"{"oracle_id":"02dbb6f8-ef84-4156-87dc-34033e64fdb7","name":"Chief Engineer","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Vedalken Artificer","oracle_text":"Artifact spells you cast have convoke.","power":"1","toughness":"3","keywords":[],"colors":["U"]}"#;
const INSPIRING_STATUARY: &str = r#"{"oracle_id":"78b2b68d-6e27-49f3-8373-6e19faf6f679","name":"Inspiring Statuary","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Nonartifact spells you cast have improvise.","keywords":[],"colors":[]}"#;
const TEVAL: &str = r#"{"oracle_id":"9d49bd24-28c6-4488-be5a-f1fb89d8697f","name":"Teval, Arbiter of Virtue","layout":"normal","mana_cost":"{2}{W}{B}{G}","type_line":"Legendary Creature — Spirit Dragon","oracle_text":"Flying, lifelink\nSpells you cast have delve.\nWhenever you cast a spell, you lose life equal to its mana value.","power":"6","toughness":"6","keywords":["Flying","Lifelink"],"colors":["B","G","W"]}"#;

#[test]
fn each_giver_turns_on_only_its_own_payment_search() {
    for (source, expected) in [
        (CHIEF_ENGINEER, [true, false, false]),
        (TEVAL, [false, true, false]),
        (INSPIRING_STATUARY, [false, false, true]),
    ] {
        let pack = oracle_fixture_pack(source);
        assert_eq!(
            [pack.has_convoke(), pack.has_delve(), pack.has_improvise()],
            expected,
            "{source}"
        );
    }
}
