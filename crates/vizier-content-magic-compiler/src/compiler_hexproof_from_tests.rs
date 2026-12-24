use crate::{
    ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
    ruleset_for_cards,
};
use vizier_content_magic::HexproofFromQuality;

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ef31",
        "name": "Generic Qualified Subject", "layout": "normal",
        "type_line": "Creature — Scout", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

pub(crate) fn qualified_keywords_compile_without_unqualified_hexproof_and_render() {
    let base = default_ruleset().unwrap();
    for quality in HexproofFromQuality::ALL {
        for metadata in [vec![], vec!["Hexproof from", "Hexproof"]] {
            let text = quality.oracle_name();
            let compiled = compile_json_line(&source(text, &metadata), &base).unwrap();
            assert_eq!(compiled.card.keywords, [quality.oracle_name()]);
            assert!(compiled.abilities.is_empty());
            let linked = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &linked).unwrap();
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), quality.oracle_name());
            let standard = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            let qualifier = quality
                .oracle_name()
                .strip_prefix("Hexproof from ")
                .unwrap();
            assert!(standard.contains(&format!("{qualifier} spells or abilities")));
        }
    }
}

pub(crate) fn qualified_keyword_lists_preserve_plain_hexproof_only_when_printed() {
    let base = default_ruleset().unwrap();
    for (text, expected) in [
        (
            "Flying, hexproof from black",
            vec!["Flying", "Hexproof from black"],
        ),
        (
            "Hexproof from blue and from red",
            vec!["Hexproof from blue", "Hexproof from red"],
        ),
        (
            "Flying, hexproof from blue, hexproof from red",
            vec!["Flying", "Hexproof from blue", "Hexproof from red"],
        ),
        (
            "Hexproof\nHexproof from monocolored",
            vec!["Hexproof", "Hexproof from monocolored"],
        ),
        (
            "Hexproof, hexproof from monocolored",
            vec!["Hexproof", "Hexproof from monocolored"],
        ),
    ] {
        let input = source(text, &["Hexproof", "Hexproof from"]);
        let card_source = serde_json::from_str(&input).unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&card_source, &base);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{text}: {result:?}"
        );
        let compiled = result.unwrap();
        assert_eq!(compiled.card.keywords, expected);
        let linked = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        let metadata = vec!["Flying".into(), "Hexproof from".into(), "Hexproof".into()];
        assert_eq!(
            crate::normalize_oracle_for_comparison(text, &metadata).unwrap(),
            crate::normalize_oracle_for_comparison(&rendered, &metadata).unwrap()
        );
    }
    let metadata = vec!["Flying".into(), "Hexproof from".into()];
    let normalize = |text| crate::normalize_oracle_for_comparison(text, &metadata).unwrap();
    assert_eq!(
        normalize("Flying\nHexproof from monocolored"),
        normalize("Flying, Hexproof from monocolored")
    );
    assert_ne!(
        normalize("Flying\nHexproof from blue"),
        normalize("Flying, Hexproof from red")
    );
    assert_ne!(
        normalize("Flying\nHexproof from purple"),
        normalize("Flying, Hexproof from purple")
    );
    for text in [
        "Hexproof from",
        "Hexproof from purple",
        "Hexproof from monocolored spells",
        "Hexproofish from blue",
    ] {
        assert!(
            compile_json_line(&source(text, &["Hexproof", "Hexproof from"]), &base).is_err(),
            "{text}"
        );
    }
}
