use crate::{
    AbilityAst, AbilityZone, CoverageStatus, EffectSpec, ReminderPolicy, RulesTextRenderer,
    TriggerEffect, TriggerPlayer, TriggerSubject,
};

fn source(text: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000017692",
        "name": "Generic Entry Loss Subject", "layout": "normal",
        "mana_cost": "{1}{B}", "type_line": "Creature — Zombie",
        "power": "3", "toughness": "2", "oracle_text": text,
        "keywords": if text.starts_with("Flying") { vec!["Flying"] } else { vec![] },
    })
    .to_string()
}

pub(crate) fn entry_loss_compiles_lowers_and_renders_printed_amounts() {
    let base = crate::default_ruleset().unwrap();
    for (amount, flying) in [(1, false), (2, false), (3, false), (5, true), (12, false)] {
        let text = format!(
            "{}When this creature enters, you lose {amount} life.",
            if flying { "Flying\n" } else { "" }
        );
        let card = crate::compile_oracle_fixture(&source(&text), &base).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let ability = card.abilities.last().unwrap();
        assert!(matches!(
            &ability.ast,
            AbilityAst::TriggeredEffects { trigger, targets, effects, .. }
                if targets.is_empty()
                    && trigger.subject == TriggerSubject::Source
                    && trigger.from_zone.is_none()
                    && trigger.to_zone == Some(AbilityZone::Battlefield)
                    && matches!(effects.as_slice(), [EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::LoseLife {
                            player: TriggerPlayer::AbilityController, amount: parsed,
                        }
                    }] if *parsed == amount)
        ));
        assert_eq!(
            ability.program,
            crate::compiler_effects::player_effect_trigger(
                -amount,
                false,
                vizier_rules::ProposalKind::LifeChange,
            )
        );
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

pub(crate) fn entry_loss_artifact_roundtrip_preserves_trigger_and_rendering() {
    let text = "When this creature enters, you lose 3 life.";
    let input = source(text);
    let card = crate::compile_oracle_fixture(&input, &crate::default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&input, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    let trigger = loaded.catalog.abilities[0].trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, TriggerSubject::Source);
    assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
    let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
}
