//! Object rules read over one shared predicate, on printed text.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

/// Rule 605.1a: a land with a nonmana activated ability is one test.
#[test]
fn a_nonmana_ability_test_of_two_members_is_read() {
    assert_eq!(
        refusals(
            "Artifact",
            "Each land with an activated ability that isn't a mana ability doesn't untap during its controller's untap step.",
        ),
        Vec::<String>::new(),
    );
}

/// Rule 613.1f: the rule that bans a keyword holds the loss beside it.
#[test]
fn a_banned_keyword_holds_its_loss() {
    for (type_line, text) in [
        (
            "Enchantment Creature — Human Wizard",
            "Creatures you control have flying.\nCreatures your opponents control lose flying and can't have or gain flying.",
        ),
        ("Creature — Construct", "This creature can't be equipped."),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}
