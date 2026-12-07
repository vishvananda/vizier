use crate::{AbilityAst, EffectPrimitive, EffectSpec, ManaKindSource};

pub(crate) fn fixed_or_chosen_color_compiles_costs_colors_and_round_trips() {
    let ruleset = crate::default_ruleset().unwrap();
    for (index, color) in ["W", "U", "B", "R", "G", "C"].into_iter().enumerate() {
        let excluded = ["white", "blue", "black", "red", "green", "white"][index];
        let oracle = format!(
            "This land enters tapped. As it enters, choose a color other than {excluded}.\n{{T}}: Add {{{color}}} or one mana of the chosen color."
        );
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 2000 + index),
            "name": "Generic Color Choice Land", "layout": "normal", "type_line": "Land",
            "oracle_text": oracle,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        assert_eq!(card.abilities.len(), 3);
        let ability = &card.abilities[2];
        let AbilityAst::ActivatedEffects {
            activation,
            effects,
            ..
        } = &ability.ast
        else {
            panic!("activated mana ability");
        };
        assert!(activation.mana_ability && activation.taps_source);
        assert!(
            matches!(effects.as_slice(), [EffectSpec::Primitive(EffectPrimitive::ProduceResources {
            choices, stored_kind: Some(ManaKindSource::ChosenColor), ..
        })] if choices.len() == 1 && choices[0].len() == 1 && choices[0][0] as usize == index)
        );
        assert_eq!(
            ability.program,
            vizier_content_magic::chosen_color_mana_choice::program(
                vizier_content_magic::MANA_KINDS[index]
            )
        );
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .unwrap();
        assert_eq!(
            rendered,
            format!(
                "This land enters tapped.\nAs this land enters, choose a color other than {excluded}.\n{{T}}: Add {{{color}}} or one mana of the chosen color."
            )
        );
    }
    for cost in ["{T}", "{1}, {T}", "{U}", "Sacrifice this artifact"] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000002110",
            "name":"Generic Fixed Color Source", "layout":"normal", "type_line":"Artifact",
            "oracle_text":format!("As this artifact enters, choose a color.\n{cost}: Add {{G}} or one mana of the chosen color."),
        });
        let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .unwrap_or_else(|error| panic!("{cost}: {error:?}"));
        let AbilityAst::ActivatedEffects { activation, .. } = &card.abilities[1].ast else {
            panic!("activation");
        };
        assert!(activation.mana_ability);
        assert_eq!(activation.taps_source, cost.contains("{T}"));
        assert_eq!(
            activation.source_disposition,
            if cost.starts_with("Sacrifice") {
                crate::ActivationSourceDisposition::Sacrifice
            } else {
                crate::ActivationSourceDisposition::None
            }
        );
    }
}

pub(crate) fn fixed_or_chosen_color_refuses_other_amounts_references_and_trailing_text() {
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "Add {R}{R} or one mana of the chosen color.",
        "Add {R} or two mana of the chosen color.",
        "Add {R} or one mana of the last chosen color.",
        "Add {R} or one mana of any color.",
        "Add {R} or one mana of the chosen color. Draw a card.",
    ] {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000002111",
            "name":"Generic Fixed Color Source", "layout":"normal", "type_line":"Artifact",
            "oracle_text":format!("As this artifact enters, choose a color.\n{{T}}: {text}"),
        });
        if let Ok(card) = crate::compile_oracle_fixture(&source.to_string(), &ruleset) {
            assert!(
                card.abilities
                    .iter()
                    .all(
                        |ability| ability.spec.effects.iter().all(|effect| !matches!(
                            effect,
                            EffectSpec::Primitive(EffectPrimitive::ProduceResources {
                                stored_kind: Some(ManaKindSource::ChosenColor),
                                ..
                            })
                        ))
                    ),
                "{text}"
            );
        }
    }
}
