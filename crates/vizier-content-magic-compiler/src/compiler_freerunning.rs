//! Printed Freerunning permission and optional alternative mana cost (CR 702.173).
use crate::CardCoverage;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.freerunning",
            mechanic: "casting.freerunning",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-freerunning.jsonl"],
        }])
        .expect("Freerunning has syntax fixtures")
    })
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage.syntax_forms.insert("keyword.freerunning".into());
    coverage.mechanic_ids.insert("casting.freerunning".into());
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
                && source.subject == crate::FrameSyntaxSubject::FreerunningCost
        })
        .and_then(|source| u32::try_from(source.clause_index).ok())
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn returned_permanent_is_part_of_the_alternative_cost_only() {
        use vizier_content_magic::{AdditionalCostDefinition, NumberExpr, TargetPredicate};

        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000007175",
            "name":"Returned Scout", "layout":"normal", "mana_cost":"{4}{U}",
            "type_line":"Instant", "keywords":["Freerunning"],
            "oracle_text":"Freerunning—Return a blue creature you control to its owner's hand.\nDraw a card."
        }).to_string();
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(&source, &rules).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let catalog = &loaded.catalog;
        let face = &catalog.faces[0];
        assert!(
            catalog
                .cost(face.freerunning_cost.unwrap())
                .unwrap()
                .symbols
                .is_empty()
        );
        assert!(matches!(
            face.freerunning_additional_costs.as_slice(),
            [AdditionalCostDefinition::ReturnPermanentsToHand {
                predicate: TargetPredicate::PermanentTypeColors { .. },
                count: NumberExpr::Constant(1),
            }]
        ));
        assert!(
            face.abilities.iter().all(|id| catalog
                .ability(*id)
                .unwrap()
                .additional_costs
                .is_empty())
        );
        let rendered = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(catalog)
            .unwrap();
        assert!(rendered.contains("Freerunning—Return a blue creature you control"));
    }

    pub(crate) fn printed_costs_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for cost in ["{0}", "{3}{B}", "{X}{U}", "{W/U}", "{B/P}"] {
            let text = format!("Freerunning {cost}");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007173", "name":"Generic Freerunning Subject", "layout":"normal", "mana_cost":"{9}", "type_line":"Creature — Robot", "oracle_text": format!("{text} (You may cast this spell for its freerunning cost if you dealt combat damage to a player this turn with an Assassin or commander.)"), "power":"3", "toughness":"3", "keywords":["Freerunning"]}).to_string();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            assert_eq!(
                card.card.faces[0].freerunning_cost.as_ref().unwrap(),
                &crate::catalog_builder::parse_mana_cost(
                    &crate::source::parse_mana_cost(cost).unwrap(),
                )
                .unwrap()
            );
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert!(loaded.catalog.faces[0].freerunning_cost.is_some());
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
                "Freerunning {1}{U}\nDraw three cards.",
                vec!["Freerunning"],
            ),
            (
                "Creature — Robot",
                "Flying\nFreerunning {1}{U}",
                vec!["Flying", "Freerunning"],
            ),
            (
                "Creature — Robot",
                "Freerunning {1}{U}\nFlying",
                vec!["Freerunning", "Flying"],
            ),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007174", "name":"Generic Freerunning Ordering Subject", "layout":"normal", "mana_cost":"{5}{U}", "type_line":kind, "oracle_text":text, "power":"3", "toughness":"3", "keywords":keywords}).to_string();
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
}
