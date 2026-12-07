use crate::{TriggerControllerScope, TriggerEventKind, TriggerObservationCondition};

pub(crate) fn assert_flurry_contract() {
    flurry_effects_compile_render_and_roundtrip();
    flurry_metadata_does_not_supply_a_trigger();
    flurry_rendering_refuses_a_different_trigger_condition();
}

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f177",
        "name": "Generic Spell Adept", "layout": "normal", "mana_cost": "{2}{R}",
        "type_line": "Creature — Monk", "power": "2", "toughness": "3",
        "oracle_text": text, "keywords": keywords,
    })
    .to_string()
}

fn flurry_effects_compile_render_and_roundtrip() {
    let base = crate::default_ruleset().unwrap();
    for body in [
        "put a +1/+1 counter on this creature. Scry 1.",
        "put two +1/+1 counters on this creature. Scry 2.",
        "this creature deals 1 damage to each opponent.",
        "this creature deals 7 damage to each opponent and you gain 3 life.",
        "Generic Spell Adept deals 4 damage to each opponent.",
        "create a 1/1 white Bird creature token with flying.",
        "draw a card.",
        "you gain 4 life.",
        "this creature gets +2/+1 until end of turn.",
    ] {
        for label in ["Flurry — ", ""] {
            let text = format!("{label}Whenever you cast your second spell each turn, {body}");
            let json = source(&text, &["Flurry"]);
            let card = crate::compile_oracle_fixture(&json, &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(card.abilities.len(), 1);
            let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.event, TriggerEventKind::SpellCast);
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            assert_eq!(
                trigger.observation_condition,
                Some(TriggerObservationCondition::SpellCastOrdinal(2))
            );
            assert!(trigger.additional_events.is_empty());
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {:?}", report.errors);
            let rendered = report.plain_text(&loaded.catalog).unwrap();
            assert_eq!(
                rendered,
                text.replace("two +1/+1", "2 +1/+1")
                    .replace("Generic Spell Adept deals", "this creature deals")
            );
        }
    }
}

fn flurry_metadata_does_not_supply_a_trigger() {
    let base = crate::default_ruleset().unwrap();
    for body in ["Flurry", "Flurry —", ""] {
        let result = crate::compile_oracle_fixture(&source(body, &["Flurry"]), &base);
        if body.is_empty() {
            assert!(result.unwrap().abilities.is_empty());
        } else {
            assert!(result.is_err());
        }
    }
    let text = "Flurry — Whenever you cast your second spell each turn, draw a card.";
    let card = crate::compile_oracle_fixture(&source(text, &[]), &base).unwrap();
    assert_eq!(
        card.abilities.len(),
        1,
        "ability word needs no keyword metadata"
    );
}

fn flurry_rendering_refuses_a_different_trigger_condition() {
    let text = "Flurry — Whenever you cast your second spell each turn, put a +1/+1 counter on this creature. Scry 1.";
    let json = source(text, &["Flurry", "Scry"]);
    let card = crate::compile_oracle_fixture(&json, &crate::default_ruleset().unwrap()).unwrap();
    let evidence = crate::draft_evidence(&[card]).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&json, &evidence).unwrap();
    let loaded = crate::load_cardpack(&bytes).unwrap();
    for field in 0..4 {
        let mut catalog = loaded.catalog.clone();
        let trigger = catalog.abilities[0].trigger.as_mut().unwrap();
        match field {
            0 => {
                trigger.observation_condition =
                    Some(vizier_content_magic::TriggerObservationCondition::SpellCastOrdinal(3));
            }
            1 => trigger.controller_scope = TriggerControllerScope::Any,
            2 => trigger.additional_events = vec![TriggerEventKind::SpellCopied],
            3 => trigger.observation_condition = None,
            _ => unreachable!(),
        }
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            !report.is_complete(),
            "mutant {field} must not render as flurry"
        );
    }
}
