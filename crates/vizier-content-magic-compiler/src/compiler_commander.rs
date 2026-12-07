//! Self-referential Commander deck-construction permissions, not play effects.
#[cfg(test)]
use crate::CardDeckRestriction;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

#[cfg(any(test, feature = "oracle-grammar"))]
pub(super) fn matches_source(card_name: &str, clause: &str) -> bool {
    clause
        .strip_suffix(" can be your commander.")
        .is_some_and(|subject| subject == card_name || subject == "This card")
}

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.deck-permission.commander",
            mechanic: "deck.can-be-commander",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-commander.jsonl"],
        }])
        .expect("commander permission has a source fixture")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn permissions_survive_artifact_roundtrip_and_render_from_typed_metadata() {
        let source = include_str!("../../../fixtures/cards/registered-commander.jsonl");
        let rules = crate::default_ruleset().unwrap();
        let compiled = source
            .lines()
            .map(|line| crate::compile_oracle_fixture(line, &rules).unwrap())
            .collect::<Vec<_>>();
        assert!(compiled.iter().all(|card| {
            card.abilities.is_empty()
                && card
                    .card
                    .deck_restrictions
                    .contains(&CardDeckRestriction::CanBeCommander)
        }));
        let evidence = crate::draft_evidence(&compiled).unwrap();
        let bytes =
            crate::compile_oracle_fixture_artifact_with_ruleset(source, &evidence, &rules).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        for card in &loaded.catalog.cards {
            assert!(
                card.deck_restrictions
                    .contains(&CardDeckRestriction::CanBeCommander)
            );
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(card.id);
            assert!(report.is_complete());
            let name = &loaded
                .catalog
                .registries
                .card_names
                .get(card.name)
                .unwrap()
                .external_id;
            assert_eq!(
                report.plain_text(&loaded.catalog).unwrap(),
                format!("{name} can be your commander.")
            );
        }
    }

    pub(crate) fn recognizes_only_the_sources_unconditional_permission() {
        for name in ["Generic Leader", "Another Leader, the Wise"] {
            assert!(matches_source(
                name,
                &format!("{name} can be your commander.")
            ));
            assert!(matches_source(name, "This card can be your commander."));
            for clause in [
                "Someone Else can be your commander.",
                "This card can't be your commander.",
                "This card can be your commander if you control a creature.",
                "This card can be your commander. Draw a card.",
            ] {
                assert!(!matches_source(name, clause), "{clause}");
            }
        }
    }
}
