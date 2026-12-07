//! Printed Prowl permission and optional alternative mana cost (CR 702.76).
use crate::CardCoverage;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.prowl",
            mechanic: "casting.prowl",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-prowl.jsonl"],
        }])
        .expect("Prowl has syntax fixtures")
    })
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage.syntax_forms.insert("keyword.prowl".into());
    coverage.mechanic_ids.insert("casting.prowl".into());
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
                && source.subject == crate::FrameSyntaxSubject::ProwlCost
        })
        .and_then(|source| u32::try_from(source.clause_index).ok())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_costs_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for cost in ["{0}", "{3}{B}", "{X}{U}", "{W/U}", "{B/P}"] {
            let text = format!("Prowl {cost}");
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007173", "name":"Generic Prowl Subject", "layout":"normal", "mana_cost":"{9}", "type_line":"Creature — Robot", "oracle_text": text, "power":"3", "toughness":"3", "keywords":["Prowl"]}).to_string();
            let card = crate::compile_json_line(&source, &rules).unwrap();
            assert_eq!(
                card.card.faces[0].prowl_cost.as_ref().unwrap(),
                &crate::catalog_builder::parse_mana_cost(
                    &crate::source::parse_mana_cost(cost).unwrap(),
                )
                .unwrap()
            );
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert!(loaded.catalog.faces[0].prowl_cost.is_some());
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(rendered, text);
        }
        for (kind, text, keywords) in [
            ("Sorcery", "Prowl {1}{U}\nDraw three cards.", vec!["Prowl"]),
            (
                "Creature — Robot",
                "Flying\nProwl {1}{U}",
                vec!["Flying", "Prowl"],
            ),
            (
                "Creature — Robot",
                "Prowl {1}{U}\nFlying",
                vec!["Prowl", "Flying"],
            ),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000007174", "name":"Generic Prowl Ordering Subject", "layout":"normal", "mana_cost":"{5}{U}", "type_line":kind, "oracle_text":text, "power":"3", "toughness":"3", "keywords":keywords}).to_string();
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

#[cfg(test)]
pub(crate) mod exemplar_tests {
    pub(crate) fn exemplar_oracle_clauses_compile_and_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        let source = include_str!("../../../fixtures/cards/registered-prowl.jsonl");
        let cards = source
            .lines()
            .map(|line| crate::compile_json_line(line, &rules).unwrap())
            .collect::<Vec<_>>();
        let evidence = crate::draft_evidence(&cards).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        for card in &loaded.catalog.cards {
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(card.id);
            assert!(report.is_complete(), "{:?}", report.errors);
        }
    }
}
