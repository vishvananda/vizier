use crate::{
    AbilityAst, ReminderPolicy, RulesTextRenderer, build_catalog, compile_oracle_fixture,
    default_ruleset, ruleset_for_cards,
};

pub(crate) fn chosen_color_mana_compiles_costs_and_renders_from_typed_ir() {
    let ruleset = default_ruleset().unwrap();
    for (kind, subject, stats) in [
        ("Artifact", "artifact", false),
        ("Creature — Druid", "creature", true),
        ("Land", "land", false),
    ] {
        for cost in ["{T}", "{1}, {T}", "{U}", "Sacrifice this artifact"] {
            let cost = cost.replace("this artifact", &format!("this {subject}"));
            let oracle = format!(
                "As this {subject} enters, choose a color.\n{cost}: Add one mana of the chosen color."
            );
            let mut source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000001901",
                "name": "Generic Choice Source", "layout": "normal", "type_line": kind,
                "oracle_text": oracle,
            });
            if stats {
                source["power"] = "1".into();
                source["toughness"] = "3".into();
            }
            let card = compile_oracle_fixture(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("{oracle}: {error:?}"));
            let mana = card.abilities.last().unwrap();
            let AbilityAst::ActivatedEffects {
                activation,
                effects,
                ..
            } = &mana.ast
            else {
                panic!("activation");
            };
            assert!(activation.mana_ability);
            assert!(activation.mana_kind_choices.is_empty());
            assert!(
                matches!(effects.as_slice(), [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                choices, recipient: crate::ResourceRecipient::ActivatingPlayer,
                stored_kind: Some(crate::ManaKindSource::ChosenColor),
                dynamic_count: None, validation: false,
            })] if choices.is_empty())
            );
            assert_eq!(mana.program, super::lower());
            let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = build_catalog(vec![card], &linked).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(rendered, oracle);
        }
    }
}
