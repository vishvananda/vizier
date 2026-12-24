use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000e118",
        "name": "Generic Skulking Subject", "layout": "normal",
        "type_line": "Creature — Soldier", "mana_cost": "{2}{R}",
        "oracle_text": text, "power": "2", "toughness": "2", "keywords": keywords,
    })
    .to_string()
}

pub(crate) fn oracle_forms_roundtrip_and_render_without_source_text() {
    let base = default_ruleset().unwrap();
    for (text, keywords, expected) in [
        ("Skulk", vec!["Skulk"], "Skulk"),
        (
            "Skulk (This creature can't be blocked by creatures with greater power.)",
            vec!["Skulk"],
            "Skulk",
        ),
        ("Flying, skulk", vec!["Flying", "Skulk"], "Flying, Skulk"),
    ] {
        let source = source(text, &keywords);
        let compiled = compile_json_line(&source, &base).unwrap();
        assert_eq!(compiled.card.keywords, keywords);
        assert!(compiled.abilities.is_empty());
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let catalog = &loaded.catalog;
        let id = catalog.cards[0].id;
        let plain = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(id);
        assert!(plain.is_complete(), "{:?}", plain.errors);
        assert_eq!(plain.plain_text(catalog).unwrap(), expected);
        let reminder = RulesTextRenderer::new(catalog, ReminderPolicy::Standard).render_card(id);
        assert!(reminder.is_complete(), "{:?}", reminder.errors);
        let rendered = reminder.plain_text(catalog).unwrap();
        assert!(rendered.contains("creatures with greater power."));
    }
}

pub(crate) fn stable_tag_grants_targets_and_near_miss_share_one_keyword() {
    let keyword = crate::GrantedKeyword::Skulk;
    assert_eq!(keyword.oracle_name(), "Skulk");
    assert_eq!(keyword.runtime_tag(), 31);
    assert_eq!(crate::GrantedKeyword::from_runtime_tag(31), Some(keyword));
    assert_eq!(
        crate::GrantedKeyword::from_runtime_tag(38),
        Some(crate::GrantedKeyword::Flash)
    );
    assert_eq!(crate::GrantedKeyword::from_runtime_tag(39), None);
    assert_eq!(
        crate::GrantedKeyword::from_runtime_tag(29),
        Some(crate::GrantedKeyword::Wither)
    );
    assert_eq!(
        crate::compiler_static::parse_granted_keyword("skulk"),
        Some(keyword)
    );
    let base = default_ruleset().unwrap();
    assert!(compile_json_line(&source("Skulks", &["Skulk"]), &base).is_err());
    let targeted = compile_json_line(
        &source(
            "{T}: This creature deals 1 damage to target creature with skulk.",
            &[],
        ),
        &base,
    )
    .unwrap();
    assert_eq!(
        targeted.abilities[0].spec.targets[0].predicate,
        crate::TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate: vizier_rules::ObjectPredicate::All(vec![
                vizier_rules::ObjectPredicate::CardTypes(
                    crate::PermanentType::Creature.runtime_bit()
                ),
                vizier_rules::ObjectPredicate::Keyword(keyword.runtime_tag()),
            ]),
            inputs: vec![],
        }
    );
    let granted = compile_json_line(
        &source("{T}: Target creature gains skulk until end of turn.", &[]),
        &base,
    )
    .unwrap();
    assert_eq!(
        granted.abilities[0].keywords,
        [crate::GrantedKeyword::Skulk]
    );
    let evidence = crate::draft_evidence(&[granted]).unwrap();
    let text = source("{T}: Target creature gains skulk until end of turn.", &[]);
    let bytes = crate::compile_cardpack_artifact(&text, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&loaded.catalog).unwrap(),
        "{T}: Target creature gains skulk until end of turn."
    );
}
