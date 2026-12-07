use crate::{ReminderPolicy, RulesTextRenderer, default_ruleset, draft_evidence, load_cardpack};

pub(crate) fn role_variants_compile_render_and_round_trip() {
    for (i, text) in [
        "Create a Cursed Role token attached to target creature.",
        "Create a Royal Role token attached to target creature you control.",
        "Create a Wicked Role token attached to target creature you control.",
        "Create a Young Hero Role token attached to up to one target creature you control.",
        "When this creature dies, create a Young Hero Role token attached to up to one target creature you control.",
        "Tap target creature. Create a Cursed Role token attached to it.",
        "When this creature enters, create a Cursed Role token attached to it.",
    ]
    .into_iter()
    .enumerate()
    {
        let source = serde_json::json!({ "oracle_id": format!("00000000-0000-4000-8000-{:012}", 990+i), "name": "Generic Role Maker", "layout": "normal", "type_line": if text.starts_with("When") { "Creature — Human" } else { "Sorcery" }, "power": "3", "toughness": "3", "oracle_text": text, "keywords": ["Role token"] }).to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset")).expect("Role source");
        assert_eq!(compiled.tokens.len(), 1);
        assert_eq!(compiled.tokens[0].spec.subtypes, ["Aura", "Role"]);
        let evidence = draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = load_cardpack(&bytes).expect("round trip");
        let token = &pack.catalog.tokens[0];
        let token_report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_current(token.name, &token.abilities, &token.keywords, &[]);
        assert!(token_report.errors.is_empty(), "{:?}", token_report.errors);
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
        let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).expect("text"), text);
    }
}
