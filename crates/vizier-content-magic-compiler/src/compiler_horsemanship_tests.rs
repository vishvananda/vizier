use crate::{ReminderPolicy, RulesTextRenderer, compile_json_line, default_ruleset};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a731",
        "name": "Generic Mounted Subject", "layout": "normal",
        "type_line": "Creature — Human Soldier", "mana_cost": "{2}{W}",
        "oracle_text": text, "power": "2", "toughness": "2", "keywords": keywords,
    })
    .to_string()
}

pub(crate) fn oracle_forms_roundtrip_and_render() {
    let base = default_ruleset().unwrap();
    for (text, keywords, expected) in [
        ("Horsemanship", vec!["Horsemanship"], "Horsemanship"),
        (
            "Horsemanship (This creature can't be blocked except by creatures with horsemanship.)",
            vec!["Horsemanship"],
            "Horsemanship",
        ),
        (
            "Flying, horsemanship",
            vec!["Flying", "Horsemanship"],
            "Flying, Horsemanship",
        ),
    ] {
        let source = source(text, &keywords);
        let compiled = compile_json_line(&source, &base).unwrap();
        assert!(
            compiled
                .card
                .keywords
                .iter()
                .any(|keyword| keyword == "Horsemanship")
        );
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
        assert!(
            rendered
                .contains("This creature can't be blocked except by creatures with horsemanship.")
        );
    }
}

pub(crate) fn stable_grant_tag_and_near_miss() {
    let keyword = crate::GrantedKeyword::Horsemanship;
    assert_eq!(keyword.oracle_name(), "Horsemanship");
    assert_eq!(keyword.runtime_tag(), 26);
    assert_eq!(crate::GrantedKeyword::from_runtime_tag(26), Some(keyword));
    assert_eq!(
        crate::GrantedKeyword::from_runtime_tag(24),
        Some(crate::GrantedKeyword::Infect)
    );
    assert_eq!(
        crate::compiler_static::parse_granted_keyword("horsemanship"),
        Some(keyword)
    );
    assert!(
        compile_json_line(
            &source("Horsemanships", &["Horsemanship"]),
            &default_ruleset().unwrap()
        )
        .is_err()
    );
}

/// The shared keyword vocabulary also lowers restrictions and temporary grants.
pub(crate) fn target_and_grant_use_the_same_keyword() {
    let base = default_ruleset().unwrap();
    let targeted = compile_json_line(
        &source(
            "{T}: This creature deals 1 damage to target creature with horsemanship.",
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
                vizier_rules::ObjectPredicate::Keyword(
                    crate::GrantedKeyword::Horsemanship.runtime_tag()
                ),
            ]),
            inputs: vec![],
        }
    );
    let granted = compile_json_line(
        &source(
            "{T}: Target creature gains horsemanship until end of turn.",
            &[],
        ),
        &base,
    )
    .unwrap();
    assert_eq!(
        granted.abilities[0].keywords,
        [crate::GrantedKeyword::Horsemanship]
    );
}
