//! Printed Mayhem permission and optional alternative mana cost (CR 702.187).
use crate::CardCoverage;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayhemSpec {
    pub mana_cost: Option<crate::ManaCostExpr>,
}

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.mayhem",
            mechanic: "casting.mayhem",
            recognizer: (),
            fixtures: &["fixtures/cards/registered-mayhem.jsonl"],
        }])
        .expect("Mayhem has syntax fixtures")
    })
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage.syntax_forms.insert("keyword.mayhem".into());
    coverage.mechanic_ids.insert("casting.mayhem".into());
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn typed_permission_roundtrips_and_renders_both_forms() {
        let source = include_str!("../../../fixtures/cards/registered-mayhem.jsonl");
        let rules = crate::default_ruleset().unwrap();
        let cards = source
            .lines()
            .map(|s| crate::compile_json_line(s, &rules).unwrap())
            .collect::<Vec<_>>();
        for card in &cards {
            assert!(card.card.faces[0].mayhem.is_some());
            assert!(card.card.keywords.is_empty());
        }
        let evidence = crate::draft_evidence(&cards).unwrap();
        let bytes = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        let renderer = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None);
        let mut texts = loaded
            .catalog
            .cards
            .iter()
            .map(|card| {
                renderer
                    .render_card(card.id)
                    .plain_text(&loaded.catalog)
                    .unwrap()
            })
            .collect::<Vec<_>>();
        texts.sort();
        assert_eq!(texts, vec!["Mayhem", "Mayhem {1}{R}"]);
    }
}
