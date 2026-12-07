use super::*;

pub(crate) fn only_exact_unconditional_self_named_permission_is_recognized() {
    for name in ["Generic Copy Subject", "Another Subject, the Many"] {
        assert!(matches_source(
            name,
            &format!("A deck can have any number of cards named {name}.")
        ));
        for clause in [
            "A deck can have any number of cards named Somebody Else.",
            "A deck can have up to seven cards named Generic Copy Subject.",
            "A deck can have any number of cards named Generic Copy Subject if you control a Rat.",
            "A deck can have any number of cards named Generic Copy Subject. Draw a card.",
        ] {
            assert!(!matches_source(name, clause), "{clause}");
        }
    }
}

pub(crate) fn permission_roundtrips_hashes_and_renders_from_catalog_metadata() {
    let source = include_str!("../../../../fixtures/cards/registered-deck-copies.jsonl");
    let rules = crate::default_ruleset().unwrap();
    let compiled = source
        .lines()
        .map(|line| crate::compile_oracle_fixture(line, &rules).unwrap())
        .collect::<Vec<_>>();
    for card in &compiled {
        assert!(card.abilities.is_empty());
        assert!(
            card.card
                .deck_restrictions
                .contains(&CardDeckRestriction::UnlimitedCopies)
        );
        assert!(card.coverage.diagnostics.is_empty());
    }
    let evidence = crate::draft_evidence(&compiled).unwrap();
    let bytes =
        crate::compile_oracle_fixture_artifact_with_ruleset(source, &evidence, &rules).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    for card in &loaded.catalog.cards {
        assert!(
            card.deck_restrictions
                .contains(&CardDeckRestriction::UnlimitedCopies)
        );
        let name = &loaded
            .catalog
            .registries
            .card_names
            .get(card.name)
            .unwrap()
            .external_id;
        let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(card.id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(
            text,
            format!("A deck can have any number of cards named {name}.")
        );
    }
    let mut mutant = loaded.catalog.clone();
    mutant.cards[0].deck_restrictions.clear();
    assert_ne!(loaded.catalog.canonical_hash(), mutant.canonical_hash());
}
