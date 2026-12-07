use crate::{SourceTapCondition, TriggerControllerScope, TriggerStep};

pub(crate) fn survival_compiles_renders_and_roundtrips_typed_effects() {
    let base = crate::default_ruleset().unwrap();
    for (subject, instruction) in [
        ("this creature", "you gain 2 life."),
        ("this creature", "you gain 7 life."),
        ("this creature", "draw a card."),
        ("this creature", "put a +1/+1 counter on target creature."),
        ("Generic Survivor", "manifest dread."),
        (
            "Generic Survivor",
            "you may put a permanent card from your hand onto the battlefield.",
        ),
        ("Generic Survivor, Friend", "you gain 3 life."),
    ] {
        for labelled in [false, true] {
            let text = format!(
                "{}At the beginning of your second main phase, if {subject} is tapped, {instruction}",
                if labelled { "Survival — " } else { "" }
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000009901", "name": "Generic Survivor, Friend",
                "layout": "normal", "type_line": "Creature — Survivor", "power": "3", "toughness": "4",
                "oracle_text": text, "keywords": if labelled { vec!["Survival"] } else { vec![] }
            }).to_string();
            let card = crate::compile_oracle_fixture(&source, &base)
                .unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(card.abilities.len(), 1);
            assert!(card.card.keywords.is_empty());
            let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.step, Some(TriggerStep::SecondMainPhase));
            assert_eq!(trigger.source_tap_condition, SourceTapCondition::Tapped);
            assert_eq!(
                trigger.controller_scope,
                TriggerControllerScope::SourceController
            );
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
            crate::catalog_ability_shapes(&catalog).expect("typed decode");
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let decoded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(decoded.catalog, catalog);
            assert_eq!(crate::encode_cardpack(&decoded).unwrap(), bytes);
        }
    }
}

pub(crate) fn second_main_phase_has_a_stable_wire_tag() {
    assert_eq!(TriggerStep::from_tag(7), Some(TriggerStep::SecondMainPhase));
    assert_eq!(TriggerStep::SecondMainPhase.tag(), 7);
    assert_eq!(TriggerStep::from_tag(255), None);
}
