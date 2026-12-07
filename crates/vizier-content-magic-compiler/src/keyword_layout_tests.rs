use crate::{
    ReminderPolicy, RulesTextRenderer, default_ruleset, draft_evidence, load_cardpack,
    normalize_oracle_for_comparison,
};

fn pack(text: &str, keywords: &[&str]) -> crate::LoadedCardPack {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000001",
        "name": "Generic Keyword Layout Subject", "layout": "normal",
        "type_line": "Creature — Knight", "power": "2", "toughness": "2",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string();
    let ruleset = default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
    let evidence = draft_evidence(&[compiled]).expect("evidence");
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
    let loaded = load_cardpack(&bytes).expect("load");
    assert_eq!(crate::encode_cardpack(&loaded).expect("re-encode"), bytes);
    loaded
}

pub(super) fn assert_protection_order_preserves_canonical_and_current_text() {
    for (text, keywords) in [
        (
            "First strike, protection from red and from white\nInfect",
            vec!["First strike", "Protection", "Infect"],
        ),
        (
            "Protection from red\nFirst strike, infect",
            vec!["Protection", "First strike", "Infect"],
        ),
        (
            "First strike, vigilance\nProtection from red",
            vec!["First strike", "Vigilance", "Protection"],
        ),
        (
            "First strike, protection from red\nVigilance, infect",
            vec!["First strike", "Protection", "Vigilance", "Infect"],
        ),
        (
            "This creature can't block.\nFirst strike, infect",
            vec!["First strike", "Infect"],
        ),
    ] {
        let pack = pack(text, &keywords);
        let catalog = &pack.catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).expect("face");
        let keys = keywords.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let expected = normalize_oracle_for_comparison(text, &keys).expect("normalize");
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let renderer = RulesTextRenderer::new(catalog, policy);
            for report in [
                renderer.render_card(card.id).plain_text(catalog),
                renderer
                    .render_current(face.name, &face.abilities, &face.keywords, &[])
                    .plain_text(catalog),
            ] {
                let actual = report.expect("render");
                assert_eq!(
                    normalize_oracle_for_comparison(&actual, &keys).expect("normalize"),
                    expected,
                    "{text}: {actual}"
                );
            }
        }
    }
}

pub(super) fn assert_infect_reminder_respects_policy() {
    let pack = pack("Infect", &["Infect"]);
    let catalog = &pack.catalog;
    let card = &catalog.cards[0];
    for (policy, expected) in [
        (ReminderPolicy::None, "Infect"),
        (
            ReminderPolicy::Standard,
            "Infect (This creature deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)",
        ),
    ] {
        let renderer = RulesTextRenderer::new(catalog, policy);
        let report = renderer.render_card(card.id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(catalog).expect("text"), expected);
    }
}

#[test]
fn qualified_hexproof_preserves_printed_keyword_paragraphs() {
    for (text, keywords) in [
        (
            "First strike\nHexproof from black\nThis creature can't block.",
            vec!["First strike", "Hexproof from", "Hexproof"],
        ),
        (
            "Reach, hexproof from blue\nThis creature can't block.",
            vec!["Reach", "Hexproof from", "Hexproof"],
        ),
        (
            "First strike, hexproof from white\nThis creature can't block.",
            vec!["First strike", "Hexproof from", "Hexproof"],
        ),
        (
            "Flying, hexproof from monocolored\nThis creature can't block.",
            vec!["Flying", "Hexproof from", "Hexproof"],
        ),
        (
            "Flying, lifelink\nThis creature can't block.",
            vec!["Flying", "Lifelink"],
        ),
    ] {
        let pack = pack(text, &keywords);
        let catalog = &pack.catalog;
        let card = &catalog.cards[0];
        let face = catalog.face(card.default_face).unwrap();
        let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
        let printed = renderer.render_card(card.id);
        assert!(printed.is_complete(), "{text}: {:?}", printed.errors);
        assert_eq!(printed.plain_text(catalog).unwrap(), text);
        let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
        assert!(current.is_complete(), "{text}: {:?}", current.errors);
        assert_eq!(current.plain_text(catalog).unwrap(), text);
    }
}
