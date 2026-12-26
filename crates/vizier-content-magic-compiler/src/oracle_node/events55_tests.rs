//! Triggers whose conditions and bodies read the object of their event.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn an_intervening_condition_reads_a_number_of_the_entering_creature() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "Whenever another creature you control enters, if it has greater power than this \
             creature, put a +1/+1 counter on this creature.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn another_spell_of_an_own_cast_is_another_than_the_source() {
    assert_eq!(
        refusals(
            "Creature — Human",
            "When you cast this spell, if you've cast another spell this turn, copy this spell.",
        ),
        Vec::<String>::new()
    );
}
