use crate::{
    ReminderPolicy, RulesTextBlockSource, RulesTextRenderer, compile_json_line, default_ruleset,
};

fn pack(text: &str) -> crate::LoadedCardPack {
    let keywords = ["Flying", "Prowess", "Vigilance", "Trample", "Ward"]
        .into_iter()
        .filter(|keyword| {
            text.to_ascii_lowercase()
                .contains(&keyword.to_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f001",
        "name": "Generic Prowess Subject",
        "layout": "normal",
        "mana_cost": "{3}{R}{W}",
        "type_line": "Creature — Hero",
        "oracle_text": text,
        "keywords": keywords,
        "power": "4",
        "toughness": "4"
    })
    .to_string();
    let compiled = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    loaded
}

pub(crate) fn duplicate_prowess_roundtrips_and_respects_reminder_policy() {
    ward_prowess_roundtrips_and_respects_reminder_policy();
    for (text, count) in [
        ("Flying, vigilance, prowess, prowess", 2),
        ("Prowess, prowess", 2),
        ("Prowess, prowess, prowess", 3),
    ] {
        let loaded = pack(text);
        let catalog = &loaded.catalog;
        let face = &catalog.faces[0];
        assert_eq!(face.abilities.len(), count);
        let renderer = RulesTextRenderer::new(catalog, ReminderPolicy::None);
        let report = renderer.render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(catalog).unwrap(), text);
        let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
        assert!(current.is_complete(), "{:?}", current.errors);
        assert_eq!(current.blocks, report.blocks);
        let block = report.blocks.last().unwrap();
        assert!(
            matches!(&block.source,
                RulesTextBlockSource::AbilityGroup(ids) if ids == &face.abilities
            ) || matches!(&block.source,
                RulesTextBlockSource::MixedClause { keywords, abilities }
                    if keywords.len() == 2 && abilities == &face.abilities
            )
        );
        let report = RulesTextRenderer::new(catalog, ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let explained = report.plain_text(catalog).unwrap();
        let repetition = if count == 2 { "twice" } else { "3 times" };
        assert!(explained.contains(&format!(
            "Prowess, prowess{} (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn {repetition}.)",
            if count == 3 { ", prowess" } else { "" }
        )), "{explained}");
    }
}

fn ward_prowess_roundtrips_and_respects_reminder_policy() {
    for text in [
        "Trample, ward {2}, prowess, prowess",
        "Ward {4}, prowess, prowess, prowess",
        "Prowess, ward {W}{U}, prowess",
        "Ward {2}, prowess",
    ] {
        let loaded = pack(text);
        let catalog = &loaded.catalog;
        let face = &catalog.faces[0];
        for policy in [ReminderPolicy::None, ReminderPolicy::Standard] {
            let renderer = RulesTextRenderer::new(catalog, policy);
            let report = renderer.render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let actual = report.plain_text(catalog).unwrap();
            let reminder = if policy == ReminderPolicy::None {
                ""
            } else if text.to_ascii_lowercase().matches("prowess").count() > 1 {
                " (Each instance of prowess triggers separately.)"
            } else {
                " (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)"
            };
            let expected = if policy == ReminderPolicy::Standard {
                text.replace("Trample", "Trample (This creature can deal excess combat damage to the player or planeswalker it's attacking.)")
            } else {
                text.to_owned()
            };
            assert_eq!(actual, format!("{expected}{reminder}"));
            let current = renderer.render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{:?}", current.errors);
            assert_eq!(current.blocks, report.blocks);
        }
    }
}

pub(crate) fn separate_prowess_clauses_preserve_ability_positions() {
    let loaded = pack("Prowess\nFlying\nProwess");
    let catalog = &loaded.catalog;
    let report =
        RulesTextRenderer::new(catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(catalog).unwrap(),
        "Prowess\nFlying\nProwess"
    );
    assert_eq!(report.blocks.len(), 3);
}

pub(crate) fn duplicate_prowess_refuses_changed_trigger_pump_and_duration() {
    for text in [
        "Flying, vigilance, prowess, prowess",
        "Trample, ward {2}, prowess, prowess",
    ] {
        assert_changed_prowess_is_refused(text);
    }
}

fn assert_changed_prowess_is_refused(text: &str) {
    let loaded = pack(text);
    for mutant in 0..6 {
        let mut catalog = loaded.catalog.clone();
        let ability = &mut catalog.abilities[1];
        if mutant == 0 {
            ability.trigger.as_mut().unwrap().controller_scope = crate::TriggerControllerScope::Any;
        } else if mutant == 1 {
            ability.trigger.as_mut().unwrap().object_filter = None;
        } else if mutant == 4 {
            ability
                .traits
                .insert(crate::AbilityTrait::OptionalResolution);
        } else if mutant == 5 {
            ability.captures.clear();
        } else {
            let id = ability.programs.resolution.unwrap();
            let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
            if mutant == 2 {
                let operation = program
                    .operations
                    .iter_mut()
                    .find(|operation| {
                        matches!(
                            operation,
                            vizier_rules::Operation::ConstInt { value: 1, .. }
                        )
                    })
                    .unwrap();
                if let vizier_rules::Operation::ConstInt { value, .. } = operation {
                    *value = 2;
                }
            } else {
                let operation = program
                    .operations
                    .iter_mut()
                    .find(|operation| {
                        matches!(operation, vizier_rules::Operation::ConstDuration { .. })
                    })
                    .unwrap();
                if let vizier_rules::Operation::ConstDuration { value, .. } = operation {
                    *value = vizier_rules::DurationKind::Permanent;
                }
            }
        }
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(!report.is_complete(), "accepted mutant {mutant}");
    }
}
