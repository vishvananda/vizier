//! Lower the typed proliferate action and its draw composition.

use crate::{EffectRecipient, EffectSpec, NumberExpr, NumberVariable};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, ProposalKind, Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    let EffectSpec::Proliferate { times } = effect else {
        return None;
    };
    program(times, kind, None)
}

pub(super) fn lower_composed(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(draw_count),
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::Proliferate { times },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (*draw_count > 0).then_some(())?;
    program(times, spec.kind, Some(*draw_count))
}

fn program(times: &NumberExpr, kind: crate::AbilityKind, draw: Option<i64>) -> Option<Program> {
    let program_kind = match kind {
        crate::AbilityKind::Spell | crate::AbilityKind::Activated => ProgramKind::Resolution,
        crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
        crate::AbilityKind::Static => return None,
    };
    let controller = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let mut parameters = vec![controller];
    let mut operations = Vec::new();
    match times {
        NumberExpr::Constant(value) if *value >= 0 => operations.push(Operation::ConstInt {
            out: count,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(count),
        _ => return None,
    }
    if let Some(draw_count) = draw {
        let drawn = Register::new(2, ValueType::Int);
        operations.push(Operation::ConstInt {
            out: drawn,
            value: draw_count,
        });
        operations.push(Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![controller, drawn],
        });
    }
    operations.push(Operation::ApplyAction {
        kind: ActionKind::Proliferate,
        inputs: vec![controller, count],
        continuation_slot: Some(0),
        item_bound: MAXIMUM_BOUNDED_ITEMS,
    });
    operations.push(Operation::Return);
    let mut required_capabilities = BTreeSet::from([
        Capability::PlayerDecision,
        Capability::CounterChangeProposal,
        Capability::CoreAction(ActionKind::Proliferate),
    ]);
    if draw.is_some() {
        required_capabilities.insert(Capability::DrawProposal);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: program_kind,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{compile_json_line, default_ruleset};
    use vizier_rules::{ActionKind, Capability, Operation, ProposalKind, ValueType};

    pub(crate) fn proliferate_then_draw_lowers_draw_after_the_choice() {
        let ruleset = default_ruleset().expect("ruleset");
        for type_line in ["Instant", "Sorcery"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-0000-0000-000000009036",
                "name": "Generic Proliferate Draw Spell",
                "layout": "normal",
                "mana_cost": "{2}{U}",
                "type_line": type_line,
                "oracle_text": "Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)\nDraw a card.",
            }).to_string();
            let card = compile_json_line(&source, &ruleset).expect("proliferate then draw");
            let ability = &card.abilities[0];
            assert!(
                matches!(
                    ability.program.operations.as_slice(),
                    [
                        Operation::ConstInt { value: 1, .. },
                        Operation::ApplyAction {
                            kind: ActionKind::Proliferate,
                            continuation_slot: Some(0),
                            ..
                        },
                        Operation::ConstInt { value: 1, .. },
                        Operation::ProposeEvent {
                            kind: ProposalKind::Draw,
                            ..
                        },
                        Operation::Return,
                    ]
                ),
                "exactly one draw follows the proliferate continuation"
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            crate::catalog_ability_shapes(&loaded.catalog).unwrap();
            let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .unwrap();
            assert_eq!(text, "Proliferate.\nDraw a card.");
        }
    }

    pub(crate) fn generic_proliferate_spell_compiles_to_typed_action() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000009034","name":"Generic Proliferate Spell","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)"}"#;
        let card = compile_json_line(source, &default_ruleset().expect("ruleset"))
            .expect("generic proliferate spell");
        assert!(
            card.abilities[0]
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::Proliferate))
        );
    }

    pub(crate) fn exemplar_oracle_forms_compile_without_card_identity_dispatch() {
        let texts = [
            (
                "Expansion Algorithm",
                "{X}{U}{U}",
                "Sorcery",
                "Proliferate X times. (To proliferate, choose any number of permanents and/or players, then give each another counter of each kind already there.)",
            ),
            (
                "Vivisurgeon's Insight",
                "{3}{U}{U}",
                "Sorcery",
                "Draw three cards. Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)",
            ),
            (
                "Karn's Bastion",
                "",
                "Land",
                "{T}: Add {C}.\n{4}, {T}: Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)",
            ),
            (
                "Martyr for the Cause",
                "{1}{W}",
                "Creature — Human Soldier",
                "When this creature dies, proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)",
            ),
        ];
        let ruleset = default_ruleset().expect("ruleset");
        for (index, (name, mana_cost, type_line, oracle_text)) in texts.into_iter().enumerate() {
            let source = serde_json::json!({
                "oracle_id": format!("00000000-0000-0000-0000-00000000904{index}"),
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": type_line,
                "oracle_text": oracle_text,
                "keywords": ["Proliferate"],
                "power": (index == 3).then_some("2"),
                "toughness": (index == 3).then_some("2"),
            });
            let card = compile_json_line(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let ability = card
                .abilities
                .iter()
                .find(|ability| {
                    ability
                        .program
                        .required_capabilities
                        .contains(&Capability::CoreAction(ActionKind::Proliferate))
                })
                .unwrap_or_else(|| panic!("{name}: missing proliferate action"));
            let steps = crate::compiler_drk_capability_tests::steps(ability);
            assert_eq!(
                steps.last(),
                Some(&crate::compiler_drk_capability_tests::Step::Action(
                    ActionKind::Proliferate
                )),
                "{name}"
            );
            assert_eq!(
                steps.first() == Some(&crate::compiler_drk_capability_tests::Step::Int(3)),
                index == 1,
                "{name}"
            );
            if index == 0 {
                let action_inputs = ability
                    .program
                    .operations
                    .iter()
                    .find_map(|operation| {
                        if let Operation::ApplyAction {
                            kind: ActionKind::Proliferate,
                            inputs,
                            ..
                        } = operation
                        {
                            Some(inputs)
                        } else {
                            None
                        }
                    })
                    .expect("proliferate action");
                assert_eq!(action_inputs.len(), 2);
                assert_eq!(action_inputs[1].value_type, ValueType::Int);
                assert!(ability.program.parameters.contains(&action_inputs[1]));
            }
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
            let expected = match index {
                0 => "Proliferate X times.",
                1 => "Draw three cards. Proliferate.",
                2 => "{T}: Add {C}.\n{4}, {T}: Proliferate.",
                3 => "When this creature dies, proliferate.",
                _ => unreachable!(),
            };
            assert_eq!(rendered, expected, "{name}");
        }
    }

    pub(crate) fn generic_proliferate_rules_text_is_decoded_from_the_action() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000009035","name":"Generic Proliferate Spell","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Proliferate."}"#;
        let ruleset = default_ruleset().expect("ruleset");
        let compiled = compile_json_line(source, &ruleset).expect("compiled");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let text = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rules text");
        assert_eq!(text, "Proliferate.");
    }
}
