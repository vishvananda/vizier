use super::matches_source_clause;

pub(crate) fn graveyard_discard_permission_requires_the_complete_additional_cost_clause() {
    assert!(matches_source_clause(
        "You may cast this card from your graveyard by discarding a card in addition to paying its other costs."
    ));
    assert!(matches_source_clause(
        "You may cast this card from your graveyard by discarding two cards in addition to paying its other costs."
    ));
    for near_miss in [
        "You may cast this card from your graveyard by discarding a card.",
        "You may cast this card from your hand by discarding a card in addition to paying its other costs.",
        "You may cast this card from your graveyard by discarding three cards in addition to paying its other costs.",
        "You may cast this card from your graveyard by discarding two cards.",
        "You may cast this card from your graveyard by discarding two cards at random in addition to paying its other costs.",
    ] {
        assert!(!matches_source_clause(near_miss), "{near_miss}");
    }
}
