//! Printed Spectacle permission and optional alternative mana cost (CR 702.137).
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.spectacle",
            mechanic: "casting.spectacle",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-spectacle.jsonl"],
        }])
        .expect("Spectacle has syntax fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}

pub(crate) fn ordinal(card: &crate::CompiledCard, face_index: usize) -> Option<u32> {
    card.frame_syntax
        .iter()
        .map(vizier_content_text::syntax::Registered::value)
        .find(|source| {
            source.face_index == face_index
                && source.subject == crate::FrameSyntaxSubject::SpectacleCost
        })
        .and_then(|source| u32::try_from(source.clause_index).ok())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_costs_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for cost in ["{0}", "{3}{B}", "{X}{U}", "{W/U}", "{B/P}"] {
            let text = format!("Spectacle {cost}");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007137", "name":"Generic Spectacle Subject", "layout":"normal", "mana_cost":"{9}", "type_line":"Creature — Robot", "oracle_text": format!("{text} (You may cast this spell for its spectacle cost rather than its mana cost if an opponent lost life this turn.)"), "power":"3", "toughness":"3", "keywords":["Spectacle"]}).to_string();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            assert_eq!(
                card.card.faces[0].spectacle_cost.as_ref().unwrap(),
                &crate::catalog_builder::parse_mana_cost(
                    &crate::source::parse_mana_cost(cost).unwrap(),
                )
                .unwrap()
            );
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert!(loaded.catalog.faces[0].spectacle_cost.is_some());
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(rendered, text);
        }
        for (kind, text, keywords) in [
            (
                "Sorcery",
                "Spectacle {1}{U}\nDraw three cards.",
                vec!["Spectacle"],
            ),
            (
                "Creature — Robot",
                "Flying\nSpectacle {1}{U}",
                vec!["Flying", "Spectacle"],
            ),
            (
                "Creature — Robot",
                "Spectacle {1}{U}\nFlying",
                vec!["Spectacle", "Flying"],
            ),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007138", "name":"Generic Spectacle Ordering Subject", "layout":"normal", "mana_cost":"{5}{U}", "type_line":kind, "oracle_text":text, "power":"3", "toughness":"3", "keywords":keywords}).to_string();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(rendered, text);
        }
    }
    pub(crate) fn paid_entry_condition_roundtrips_and_renders_from_typed_ir() {
        let rules = crate::default_ruleset().unwrap();
        let source = include_str!("../../../fixtures/cards/registered-spectacle.jsonl");
        let cards = source
            .lines()
            .map(|line| crate::compile_json_line(line, &rules).unwrap())
            .collect::<Vec<_>>();
        let evidence = crate::draft_evidence(&cards).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        for (compiled, original) in cards.iter().zip(source.lines()) {
            let card = loaded
                .catalog
                .cards
                .iter()
                .find(|card| card.oracle_id == compiled.card.oracle_id)
                .unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(card.id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            let original: serde_json::Value = serde_json::from_str(original).unwrap();
            assert_eq!(rendered, original["oracle_text"].as_str().unwrap());
        }
        assert!(loaded.catalog.abilities.iter().any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.intervening_condition
                    == Some(crate::TriggerConditionDefinition::SourceSpectaclePaid)
            })
        }));
    }
}
