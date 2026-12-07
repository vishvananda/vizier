use crate::{
    EffectSpec, GrantedKeyword, ReminderPolicy, RulesTextRenderer, build_catalog,
    compile_json_line, default_ruleset, ruleset_for_cards,
};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009801",
        "name":"Generic Backup Subject", "layout":"normal", "type_line":"Creature",
        "power":"2", "toughness":"3", "oracle_text":text, "keywords":keywords})
    .to_string()
}

pub(crate) fn printed_order_amounts_and_ability_kinds() {
    let base = default_ruleset().unwrap();
    let text = "Haste\nBackup 2\nFlying\nBackup 1\nLifelink\n{T}: Draw a card.\nWhen this creature enters, draw a card.";
    let card = compile_json_line(
        &source(text, &["Backup", "Haste", "Flying", "Lifelink"]),
        &base,
    )
    .unwrap();
    let backups = card
        .abilities
        .iter()
        .filter(|a| a.mechanic_id == "keyword.backup")
        .collect::<Vec<_>>();
    assert_eq!(backups.len(), 2);
    for (ability, amount, keywords) in [
        (
            backups[0],
            2,
            vec![GrantedKeyword::Flying, GrantedKeyword::Lifelink],
        ),
        (backups[1], 1, vec![GrantedKeyword::Lifelink]),
    ] {
        assert_eq!(
            ability.spec.effects,
            vec![EffectSpec::Backup {
                amount,
                keywords,
                abilities: vec![5, 6]
            }]
        );
        assert_eq!(
            vizier_content_magic::backup::decode_resolution(&ability.program),
            Some((amount, true))
        );
        assert_eq!(
            ability.continuous_programs.len(),
            if amount == 2 { 4 } else { 3 }
        );
    }
    let linked = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    build_catalog(vec![card], &linked).unwrap();
}

pub(crate) fn printed_forms_render_and_roundtrip() {
    let base = default_ruleset().unwrap();
    for (text, keywords, expected) in [
        ("Backup 0", vec!["Backup"], "Backup 0"),
        (
            "Backup 1\nIslandwalk",
            vec!["Backup", "Islandwalk"],
            "Backup 1\nIslandwalk",
        ),
        (
            "Backup 3\nFlying, vigilance",
            vec!["Backup", "Flying", "Vigilance"],
            "Backup 3\nFlying, Vigilance",
        ),
        (
            "Backup 1 (When this creature enters, put a +1/+1 counter on target creature. If that's another creature, it gains the following ability until end of turn.)\nFlying",
            vec!["Backup", "Flying"],
            "Backup 1\nFlying",
        ),
        ("Backup 2\nLifelink", vec!["Lifelink"], "Backup 2\nLifelink"),
    ] {
        let json = source(text, &keywords);
        let card = compile_json_line(&json, &base).unwrap();
        let mut registry_cards = vec![card.clone()];
        if text.contains("Islandwalk") {
            let substitute =
                source("Swampwalk", &["Swampwalk"]).replace("000000009801", "000000009802");
            registry_cards.push(compile_json_line(&substitute, &base).unwrap());
        }
        let linked = ruleset_for_cards(&base, &registry_cards).unwrap();
        let catalog = build_catalog(registry_cards, &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), expected);
        let definition = &catalog.cards[0];
        let face = catalog.face(definition.default_face).unwrap();
        let substitutions = if text.contains("Islandwalk") {
            vec![vizier_content_magic::RulesTextSubstitution::BasicLandType {
                from: vizier_content_magic::BasicLandType::Island,
                to: vizier_content_magic::BasicLandType::Swamp,
            }]
        } else {
            Vec::new()
        };
        let current = RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_current(
            face.name,
            &face.abilities,
            &definition.keywords,
            &substitutions,
        );
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(
            current.plain_text(&catalog).unwrap(),
            expected.replace("Islandwalk", "Swampwalk")
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

pub(crate) fn malformed_and_unprinted_backup_refuse() {
    let base = default_ruleset().unwrap();
    for text in [
        "Backup",
        "Backup -1",
        "Backup 1 whenever it attacks",
        "Backup 1. Draw a card.",
        "Backup 1\nFlash",
        "",
    ] {
        assert!(
            compile_json_line(&source(text, &["Backup"]), &base).is_err(),
            "{text}"
        );
    }
    let mut program = vizier_content_magic::backup::resolution_program(1, true);
    program.operations.remove(0);
    assert!(vizier_content_magic::backup::decode_resolution(&program).is_none());
    assert!(
        vizier_content_magic::backup::decode_resolution(
            &vizier_content_magic::backup::resolution_program(-1, true)
        )
        .is_none()
    );
    assert_eq!(vizier_rules::ActionKind::Backup.tag(), 181);
}

pub(crate) fn rules_text_preserves_each_backup_keyword_boundary() {
    let base = default_ruleset().unwrap();
    let oracle = "Haste\nBackup 2\nFlying\nBackup 1\nLifelink";
    let card = compile_json_line(
        &source(oracle, &["Backup", "Haste", "Flying", "Lifelink"]),
        &base,
    )
    .unwrap();
    let linked = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let mut catalog = build_catalog(vec![card], &linked).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
    let backup = catalog
        .abilities
        .iter_mut()
        .find(|ability| ability.ordinal == 1)
        .unwrap();
    backup.trigger.as_mut().unwrap().exclude_source = true;
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(!report.is_complete());
}

pub(crate) fn independent_grants_encode_and_refuse_near_misses() {
    let program = crate::compiler_ability_grant::independent_contribution(2);
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&program),
        Ok(vizier_content_magic::StaticOperation::GrantAbility {
            independent: true,
            only_if_no_rampage: false,
            ordinal: 2
        })
    ));
    let coalesced = crate::compiler_static::targeted_grant_ability_program(2, false);
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&coalesced),
        Ok(vizier_content_magic::StaticOperation::GrantAbility {
            independent: false,
            ..
        })
    ));
    assert_eq!(
        vizier_rules::ContributionKind::GrantAbilityInstance.tag(),
        42
    );
    assert_eq!(
        vizier_rules::ContributionKind::from_tag(44),
        Some(vizier_rules::ContributionKind::ProtectionFromCapturedColors)
    );
    assert!(vizier_rules::ContributionKind::from_tag(u8::MAX).is_none());
    let mut mutant = program;
    if let vizier_rules::Operation::ConstBool { value, .. } = &mut mutant.operations[1] {
        *value = true;
    }
    assert!(vizier_content_magic::decode_static_operation(&mutant).is_err());
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn printed_bola_slinger_backup_grants_its_targeted_attack_trigger() {
    let text = "Backup 1 (When this creature enters, put a +1/+1 counter on target creature. If that's another creature, it gains the following ability until end of turn.)\nWhenever this creature attacks, tap target artifact or creature an opponent controls.";
    let source = serde_json::json!({
        "oracle_id":"6ff995f9-080d-4316-8fbe-39bf195db91b", "name":"Bola Slinger",
        "layout":"normal", "mana_cost":"{3}{W}", "type_line":"Creature — Cat Soldier",
        "power":"2", "toughness":"2", "oracle_text":text, "keywords":["Backup"]
    })
    .to_string();
    let compiled = compile_json_line(&source, &default_ruleset().unwrap())
        .expect("complete printed Bola Slinger");
    assert_eq!(compiled.abilities.len(), 2);
    assert!(matches!(compiled.abilities[0].spec.effects.as_slice(),
        [EffectSpec::Backup { amount: 1, keywords, abilities }] if keywords.is_empty() && abilities.as_slice() == [1]));
    let attack = &compiled.abilities[1];
    assert_eq!(
        attack.spec.trigger.as_ref().unwrap().event,
        crate::TriggerEventKind::AttackersDeclared
    );
    assert!(matches!(&attack.spec.targets[0].predicate,
        crate::TargetSpecPredicate::OpponentPermanentTypes(kinds)
            if kinds.as_slice() == [crate::PermanentType::Artifact, crate::PermanentType::Creature]));
    assert!(matches!(
        attack.spec.effects.as_slice(),
        [EffectSpec::SetTapped {
            tapped: true,
            recipient: crate::EffectRecipient::Target
        }]
    ));
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&pack.catalog).unwrap(),
        "Backup 1\nWhenever this creature attacks, tap target artifact or creature an opponent controls."
    );
    assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
}
