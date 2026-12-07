use crate::{AbilityAst, AbilityZone, EffectRecipient, EffectSpec, NumberExpr};

/// Cycling is an activated ability of the card in hand, not a battlefield
/// keyword. Its discard is paid before the draw ability goes on the stack.
pub(crate) fn hand_discard(mut activation: crate::ActivationSpec) -> crate::ActivationSpec {
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    activation.source_disposition = crate::ActivationSourceDisposition::Discard;
    activation
}

pub(crate) fn cycling(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            })],
            duration: None,
        },
        "keyword.cycling_mana",
        "card_flow.cycling",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn cycling_oracle_compiles_and_renders_from_typed_ability() {
        let base = default_ruleset().expect("ruleset");
        for (text, bare) in [
            (
                "Cycling {2} ({2}, Discard this card: Draw a card.)",
                "Cycling {2}",
            ),
            ("Cycling {U}", "Cycling {U}"),
            ("Cycling {1}{B}", "Cycling {1}{B}"),
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000c029","name":"Generic Cycler","layout":"normal","mana_cost":"{{3}}","type_line":"Creature — Beast","oracle_text":"{text}","power":"2","toughness":"2","keywords":["Cycling"]}}"#
            );
            let compiled = compile_json_line(&source, &base).expect("cycling Oracle text");
            let spec = &compiled.abilities[0].spec;
            assert_eq!(spec.active_zones, [AbilityZone::Hand]);
            assert_eq!(
                spec.activation
                    .as_ref()
                    .expect("cycling activation")
                    .source_disposition,
                crate::ActivationSourceDisposition::Discard
            );
            assert!(matches!(
                spec.effects.as_slice(),
                [EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                })]
            ));
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("card ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("plain text"), bare);
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&catalog)
                    .expect("reminder text")
                    .starts_with(bare)
            );
        }
        cycling_decoder_refuses_extra_behavior();
        let near_miss = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c02a","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Beast","oracle_text":"Recycling {2}","power":"2","toughness":"2","keywords":["Cycling"]}"#;
        assert!(compile_json_line(near_miss, &base).is_err());
    }

    fn cycling_decoder_refuses_extra_behavior() {
        use crate::decode_cycling;
        let base = default_ruleset().unwrap();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c029","name":"Generic Cycler","layout":"normal","type_line":"Creature — Beast","oracle_text":"Cycling {2}","power":"2","toughness":"2","keywords":["Cycling"]}"#;
        let compiled = compile_json_line(source, &base).unwrap();
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let mut catalog = build_catalog(vec![compiled], &ruleset).unwrap();
        let original = catalog.abilities[0].clone();
        assert!(decode_cycling(&catalog, &original).is_some());
        let mut wrong = original.clone();
        wrong.active_zones.zones = vec![crate::AbilityZone::Battlefield];
        assert!(decode_cycling(&catalog, &wrong).is_none());
        wrong = original.clone();
        wrong.activation.as_mut().unwrap().taps_source = true;
        assert!(decode_cycling(&catalog, &wrong).is_none());
        wrong = original.clone();
        wrong.activation.as_mut().unwrap().source_disposition =
            crate::ActivationSourceDisposition::None;
        assert!(decode_cycling(&catalog, &wrong).is_none());
        let program = original.programs.resolution.unwrap();
        for operation in &mut catalog.programs[program.index() as usize].operations {
            if let vizier_rules::Operation::ConstInt { value, .. } = operation {
                *value = 2;
            }
        }
        assert!(decode_cycling(&catalog, &original).is_none());
    }
}
