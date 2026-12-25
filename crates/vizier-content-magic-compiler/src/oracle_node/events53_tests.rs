//! Events, turn history and the objects that they name.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn the_owner_of_the_card_that_an_event_moved_is_read() {
    for text in [
        "Whenever a nonblack card is put into a player's graveyard from anywhere, that player \
         loses 1 life.",
        "{1}{U}{B}: Whenever a card is put into an opponent's graveyard from anywhere this turn, \
         that player loses 1 life.",
    ] {
        assert_eq!(
            refusals("Enchantment", text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    // A card that left a graveyard has no captured successor here.
    let left = refusals(
        "Enchantment",
        "Whenever a card leaves your graveyard, its owner loses 1 life.",
    );
    assert!(
        left.iter()
            .any(|refusal| refusal.contains("the object of this event at its observer")),
        "{left:?}"
    );
}
