use crate::{ReminderPolicy, RulesTextRenderer};

fn source(text: &str, spell: bool) -> String {
    let mut source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b055",
        "name":"Generic Haunt Subject", "layout":"normal", "mana_cost":"{1}{W}",
        "type_line":if spell {"Sorcery"} else {"Creature"}, "oracle_text":text, "keywords":["Haunt"]});
    if !spell {
        source["power"] = "2".into();
        source["toughness"] = "3".into();
    }
    source.to_string()
}

#[test]
fn haunt_compiles_renders_and_artifact_roundtrips() {
    let base = crate::default_ruleset().unwrap();
    let cry = r#"{"oracle_id":"2b455d6a-dfee-4828-8873-094caf85c584","name":"Cry of Contrition","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Target player discards a card.\nHaunt (When this spell card is put into a graveyard after resolving, exile it haunting target creature.)\nWhen the creature this card haunts dies, target player discards a card.","keywords":["Haunt"]}"#;
    let exact = crate::compile_oracle_fixture(cry, &base).expect("exact printed Cry of Contrition");
    assert!(exact.coverage.diagnostics.is_empty());
    let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&exact)).unwrap();
    let catalog = crate::build_catalog(vec![exact.clone()], &rules).unwrap();
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Target player discards a card.\nHaunt\nWhen the creature this card haunts dies, target player discards a card."
    );
    let mut mutant = catalog.clone();
    let death = mutant
        .abilities
        .iter_mut()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies)
            })
        })
        .expect("haunted creature death payoff");
    death.targets[0].chooser =
        vizier_content_magic::TargetChooser::OpponentChosenByAbilityController;
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
    let evidence = crate::draft_evidence(&[exact]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(cry, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    for (spell, text, count) in [
        (
            true,
            "Target player discards a card.\nHaunt\nWhen the creature this card haunts dies, target player discards a card.",
            3,
        ),
        (false, "Haunt", 1),
        (
            true,
            "Destroy target enchantment.\nHaunt\nWhen the creature this card haunts dies, destroy target enchantment.",
            3,
        ),
        (
            false,
            "Haunt\nWhen this creature enters or the creature it haunts dies, destroy target enchantment.",
            3,
        ),
    ] {
        let json = source(text, spell);
        let card = crate::compile_oracle_fixture(&json, &base).unwrap();
        assert!(
            card.coverage.diagnostics.is_empty(),
            "{:?}",
            card.coverage.diagnostics
        );
        assert_eq!(card.abilities.len(), count);
        assert!(
            card.abilities
                .iter()
                .any(|ability| ability.program == vizier_content_magic::haunt_program::program())
        );
        let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &rules).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "{:?}\n{:?}",
            report.errors,
            catalog.abilities
        );
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

#[test]
fn printed_seize_the_soul_compiles_renders_and_roundtrips() {
    let source = r#"{"id": "29bf245f-e8e0-4d32-8cd7-06d832609910", "oracle_id": "91557f08-15b1-4e3e-90fd-cec35ed0868a", "name": "Seize the Soul", "layout": "normal", "mana_cost": "{2}{B}{B}", "type_line": "Instant", "oracle_text": "Destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.\nHaunt (When this spell card is put into a graveyard after resolving, exile it haunting target creature.)\nWhen the creature this card haunts dies, destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.", "colors": ["B"], "color_identity": ["B"], "keywords": ["Haunt"], "set": "gpt", "collector_number": "61"}"#;
    let base = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(source, &base).expect("complete printed Seize");
    assert!(
        compiled.coverage.diagnostics.is_empty(),
        "{:?}",
        compiled.coverage.diagnostics
    );
    let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled.clone()], &rules).unwrap();
    let death = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies)
            })
        })
        .expect("linked death trigger");
    let program = catalog
        .program(death.programs.resolution.expect("death program"))
        .unwrap();
    assert_eq!(program.kind, vizier_rules::ProgramKind::TriggerResolution);
    assert_eq!(
        death.captures, program.captures,
        "catalog preserves the bound controller capture"
    );
    assert!(matches!(
        program.captures.as_slice(),
        [vizier_rules::CaptureSpec {
            kind: vizier_rules::CaptureKind::ControllerAtCreation,
            ..
        }]
    ));
    assert!(matches!(
        program.operations.as_slice(),
        [
            vizier_rules::Operation::Capture { .. },
            vizier_rules::Operation::ValidateTarget { .. },
            vizier_rules::Operation::ConstBool { value: true, .. },
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DestroyObject,
                ..
            },
            vizier_rules::Operation::ConstInt { value: 1, .. },
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::CreateToken,
                ..
            },
            vizier_rules::Operation::Return,
        ]
    ));
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).unwrap(),
        "Destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.\nHaunt\nWhen the creature this card haunts dies, destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying."
    );
    let mut mutant = catalog.clone();
    let death = mutant
        .abilities
        .iter_mut()
        .find(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.observation_condition
                    == Some(vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies)
            })
        })
        .unwrap();
    death.targets[0].chooser =
        vizier_content_magic::TargetChooser::OpponentChosenByAbilityController;
    assert!(
        !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
            .render_card(mutant.cards[0].id)
            .is_complete()
    );
    for mutation in 0..2 {
        let mut mutant = catalog.clone();
        let death = mutant
            .abilities
            .iter_mut()
            .find(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.observation_condition
                        == Some(
                            vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies,
                        )
                })
            })
            .unwrap();
        match mutation {
            0 => death.captures.clear(),
            1 => death.captures[0].kind = vizier_rules::CaptureKind::ChosenValue,
            _ => unreachable!(),
        }
        assert!(
            !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
                .render_card(mutant.cards[0].id)
                .is_complete(),
            "capture mutation {mutation}"
        );
    }
    let evidence = crate::draft_evidence(&[compiled]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
}

#[test]
fn haunt_rejects_near_miss_syntax_and_render_mutants() {
    let base = crate::default_ruleset().unwrap();
    for text in ["Haunt 2", "Haunt target creature", "Haunt extra"] {
        assert!(crate::compile_oracle_fixture(&source(text, false), &base).is_err());
    }
    for text in [
        "When the creature it haunts enters, destroy target enchantment.",
        "When this creature enters or another creature dies, destroy target enchantment.",
        "When the creature another card haunts dies, destroy target enchantment.",
    ] {
        let card = source(&format!("Haunt\n{text}"), false);
        let compiled = crate::compile_oracle_fixture(&card, &base);
        if let Ok(compiled) = compiled {
            assert!(
                compiled
                    .abilities
                    .iter()
                    .all(|ability| { !ability.mechanic_id.starts_with("haunt.") })
            );
        }
    }
    for payoff in [
        "When the creature this card haunts dies, target player discards a card at random.",
        "When the creature another card haunts dies, target player discards a card.",
    ] {
        let text = format!("Target player discards a card.\nHaunt\n{payoff}");
        let compiled = crate::compile_oracle_fixture(&source(&text, true), &base);
        if let Ok(compiled) = compiled {
            assert!(
                compiled
                    .abilities
                    .iter()
                    .all(|a| a.mechanic_id != "haunt.death_discard")
            );
        }
    }
    let card = crate::compile_oracle_fixture(&source("Haunt", false), &base).unwrap();
    let rules = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    for mutation in 0..3 {
        let mut mutant = catalog.clone();
        let ability = &mut mutant.abilities[0];
        match mutation {
            0 => ability.trigger.as_mut().unwrap().captures.clear(),
            1 => {
                ability.targets[0].chooser =
                    vizier_content_magic::TargetChooser::OpponentChosenByAbilityController;
            }
            _ => {
                ability.targets[0].maximum_source_counter =
                    Some(vizier_content_magic::CounterKind::PlusOnePlusOne);
            }
        }
        assert!(
            !RulesTextRenderer::new(&mutant, ReminderPolicy::None)
                .render_card(mutant.cards[0].id)
                .is_complete()
        );
    }
}

pub(crate) fn assert_support() {
    haunt_compiles_renders_and_artifact_roundtrips();
    haunt_rejects_near_miss_syntax_and_render_mutants();
}
