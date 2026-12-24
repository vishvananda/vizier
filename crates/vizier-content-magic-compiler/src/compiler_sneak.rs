//! Printed sneak costs are face metadata, not activated abilities (CR 702.190).
use crate::source::NormalizedCard;
use crate::{CardCoverage, Diagnostic, UnsupportedReason};

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.sneak_mana".to_owned());
    coverage.mechanic_ids.insert("casting.sneak".to_owned());
}

pub(super) fn validate_source_keyword(card: &NormalizedCard, coverage: &mut CardCoverage) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Sneak"))
        && card.faces.iter().all(|face| face.sneak_cost.is_none())
    {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Sneak requires a printed alternative cost".to_owned(),
        });
    }
}

pub(super) fn registered_cost_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::new(vec![SyntaxForm {
            id: "mtg.frame.sneak.mana",
            mechanic: "casting.sneak",

            recognizer: (),
            fixtures: &["fixtures/cards/registered-splice-sneak-disturb.jsonl"],
        }])
        .expect("sneak frame registration has fixtures")
    })
}
pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registered_cost_registry())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_sneak_regressions() {
        printed_costs_compile_roundtrip_and_render_for_every_spell_type();
        malformed_and_duplicate_sneak_costs_are_rejected();
    }
    fn printed_costs_compile_roundtrip_and_render_for_every_spell_type() {
        for kind in ["Creature — Ninja", "Sorcery", "Instant", "Artifact"] {
            for cost in ["{0}", "{U}", "{3}{W/B}", "{X}{R}"] {
                let creature = kind.starts_with("Creature");
                let source = serde_json::json!({
                    "oracle_id":"00000000-0000-4000-8000-00000000a190",
                    "name":"Generic Sneak Subject", "layout":"normal", "mana_cost":"{5}",
                    "type_line":kind, "oracle_text":format!("Sneak {cost}"),
                    "power":creature.then_some("2"), "toughness":creature.then_some("3"), "keywords":["Sneak"]
                }).to_string();
                let compiled =
                    crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
                assert_eq!(
                    compiled.card.faces[0].sneak_cost,
                    Some(
                        crate::catalog_builder::parse_mana_cost(
                            &crate::source::parse_mana_cost(cost).unwrap(),
                        )
                        .unwrap(),
                    )
                );
                let evidence = crate::draft_evidence(&[compiled]).unwrap();
                let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
                let pack = crate::load_cardpack(&artifact).unwrap();
                assert!(pack.catalog.faces[0].sneak_cost.is_some());
                let report =
                    crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                        .render_card(pack.catalog.cards[0].id);
                assert!(
                    report.errors.is_empty(),
                    "{kind} {cost}: {:?}",
                    report.errors
                );
                assert_eq!(
                    report.plain_text(&pack.catalog).unwrap(),
                    format!("Sneak {cost}")
                );
            }
        }
    }
    fn malformed_and_duplicate_sneak_costs_are_rejected() {
        for text in [
            "Sneak",
            "Sneaky {U}",
            "Sneak U",
            "Sneak {U}: Draw a card.",
            "Sneak {U}\nSneak {R}",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a190", "name":"Generic Sneak Subject", "layout":"normal", "mana_cost":"{5}", "type_line":"Creature", "oracle_text":text,"power":"2","toughness":"3","keywords":["Sneak"]}).to_string();
            assert!(
                crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).is_err(),
                "{text}"
            );
        }
    }
}

#[cfg(test)]
mod integration_tests {
    #[test]
    fn sneak_escape_and_splice_keep_distinct_catalog_markers() {
        for extras in [
            "",
            "\nEscape—{2}{U}, Exile three other cards from your graveyard.",
            "\nSplice onto Arcane {U}",
            "\nEscape—{2}{U}, Exile three other cards from your graveyard.\nSplice onto Arcane {U}",
        ] {
            let text = format!("Sneak {{U}}\nDraw a card.{extras}");
            let source = serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000a191",
                "name":"Generic Alternative Cost Subject", "layout":"normal",
                "mana_cost":"{2}{U}", "type_line":"Instant — Arcane",
                "oracle_text":text
            })
            .to_string();
            let card = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
                .unwrap_or_else(|error| panic!("compile {text:?}: {error:?}"));
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let face = &pack.catalog.faces[0];
            assert!(face.sneak_cost.is_some());
            assert_eq!(face.escape.is_some(), extras.contains("Escape"));
            assert_eq!(!face.splice.is_empty(), extras.contains("Splice"));
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        }
    }
}
