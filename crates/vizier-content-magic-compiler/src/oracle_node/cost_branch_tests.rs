use super::*;
use serde_json::json;

#[test]
fn perch_gift_compiles_with_ordered_typed_effects() {
    use vizier_rules::{CapturedRuleKind, ProposalKind};
    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"295fe873-ecb5-4d5e-a73c-3af6c478afc5", "name":"Perch Protection",
        "layout":"normal", "mana_cost":"{4}{W}{W}", "type_line":"Instant", "keywords":["Gift"],
        "oracle_text":"Gift an extra turn (You may promise an opponent a gift as you cast this spell. If you do, they take an extra turn after this one.)\nCreate four 2/2 blue Bird creature tokens with flying. If the gift was promised, all permanents you control phase out, and until your next turn, your life total can't change and you gain protection from everything.\nExile Perch Protection."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert_eq!(card.card.faces[0].gift, Some(GiftKind::ExtraTurn));
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::Query {
                        kind: QueryKind::GiftWasPromised,
                        ..
                    }
                )
            })
        })
        .unwrap();
    let [
        Operation::Query { .. },
        Operation::If {
            then_operations: delivery,
            ..
        },
        Operation::If {
            then_operations: promised,
            else_operations: unpromised,
            ..
        },
        Operation::Return,
    ] = ability.program.operations.as_slice()
    else {
        panic!("gift program: {:?}", ability.program.operations)
    };
    assert!(delivery.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::GrantExtraTurn,
            ..
        }
    )));
    for branch in [promised, unpromised] {
        assert!(branch.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )));
        let (create_pos, create_inputs) = branch
            .iter()
            .enumerate()
            .find_map(|(index, op)| {
                if let Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                } = op
                {
                    Some((index, inputs))
                } else {
                    None
                }
            })
            .unwrap();
        let (move_pos, move_inputs) = branch
            .iter()
            .enumerate()
            .find_map(|(index, op)| {
                if let Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs,
                } = op
                {
                    Some((index, inputs))
                } else {
                    None
                }
            })
            .unwrap();
        assert!(create_pos < move_pos);
        assert_eq!(move_inputs[0], ability.program.parameters[0]);
        assert_eq!(move_inputs[2], create_inputs[1]);
        assert!(branch.iter().any(
            |op| matches!(op, Operation::ConstInt { out, value: 4 } if *out == create_inputs[2])
        ));
        assert!(branch.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )));
    }
    assert!(promised.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::PhaseOutControlledPermanents,
            ..
        }
    )));
    let token_pos = promised
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            )
        })
        .unwrap();
    let phase_pos = promised
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::PhaseOutControlledPermanents,
                    ..
                }
            )
        })
        .unwrap();
    let move_pos = promised
        .iter()
        .position(|op| {
            matches!(
                op,
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .unwrap();
    assert!(token_pos < phase_pos && phase_pos < move_pos);
    for rule in [
        CapturedRuleKind::PlayerLifeTotalLocked,
        CapturedRuleKind::PlayerProtectionFromEverything,
    ] {
        assert!(
            promised.iter().any(
                |op| matches!(op, Operation::ConstCapturedRule { value, .. } if *value == rule)
            )
        );
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn player_rules_refuse_unknown_change() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/perch-v240.json")).unwrap();
    let mut operation = fixture[0]["args"]["ability"]["args"]["promised"]["args"]["body"]
        ["instructions"][2]["args"]["operation"]
        .clone();
    let lower = |value: serde_json::Value| {
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &operation
        else {
            panic!("continuous effect")
        };
        let effect = super::super::super::continuous::Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        super::super::super::continuous::create(
            &mut Lowering::default(),
            &mut super::super::super::bindings::Scope::default(),
            &operation,
            &effect,
        )
        .is_ok()
    };
    assert!(lower(operation.clone()));
    operation["args"]["changes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"Rule", "args":{"CombatDamage":"NoAssignment"}}));
    assert!(!lower(operation));
}

#[test]
fn phase_out_requires_the_controller_and_the_entire_controlled_set() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/perch-v240.json")).unwrap();
    let mut operation = fixture[0]["args"]["ability"]["args"]["promised"]["args"]["body"]
        ["instructions"][1]["args"]["operation"]
        .clone();
    let lower = |value: serde_json::Value| {
        let operation: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::KeywordEach {
            actor,
            objects,
            action,
        } = &operation
        else {
            panic!("keyword action")
        };
        let mut scope = super::super::super::bindings::Scope::default();
        let result = super::super::super::keyword_action::lower_keyword_each(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            actor,
            objects,
            action,
        );
        (
            result.is_ok(),
            scope.emitter.finish(vizier_rules::ProgramKind::Resolution),
        )
    };
    let (ok, program) = lower(operation.clone());
    assert!(ok);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::PhaseOutControlledPermanents,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            ..
        }
    )));
    operation["args"]["actor"]["args"] = json!({"kind":"Active"});
    assert!(!lower(operation.clone()).0);
    operation["args"]["actor"]["args"] = json!({"kind":"AbilityController"});
    // Every permanent is not the controller's set: the general form selects
    // the set once and phases it out as one group (rule 702.26).
    operation["args"]["objects"]["args"]["filter"] = json!({"kind":"Any"});
    let (ok, program) = lower(operation);
    assert!(ok);
    let actions = program
        .operations
        .iter()
        .filter_map(|op| {
            if let Operation::ApplyAction { kind, .. } = op {
                Some(*kind)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(actions, [ActionKind::PhaseOutObjects]);
}

#[test]
fn spell_source_is_a_target_value_beside_an_announced_target() {
    use super::super::super::bindings::{Resolution, Scope};
    let mut scope = Scope {
        resolution: Resolution::Spell,
        whole_spell_form: true,
        ..Scope::default()
    };
    let source = super::super::super::objects::lower_object(
        &mut Lowering::default(),
        &mut scope,
        &ir::ObjectRef::Source,
    )
    .unwrap();
    assert_eq!(source.value_type, ValueType::Target);
    assert_eq!(scope.spell_source_target(), Some(source));
    let mut targeted = Scope {
        resolution: Resolution::Spell,
        whole_spell_form: true,
        ..Scope::default()
    };
    let announced = targeted.emitter.target(ValueType::Target);
    targeted.bindings.bind_target(0, 0, announced, true);
    // The source is read as an object, and the target keeps its register.
    let source = super::super::super::objects::lower_object(
        &mut Lowering::default(),
        &mut targeted,
        &ir::ObjectRef::Source,
    )
    .unwrap();
    assert_eq!(source.value_type, ValueType::Target);
    assert_ne!(source, announced);
    let mut mode = Scope {
        spell_mode: true,
        ..Scope::default()
    };
    assert!(
        super::super::super::objects::lower_object(
            &mut Lowering::default(),
            &mut mode,
            &ir::ObjectRef::Source,
        )
        .is_err()
    );
}

fn spell(amount: i64) -> ir::Ability {
    serde_json::from_value(json!({"kind":"Spell", "args":{
        "announcement":{"modes":null,"targets":[]},
        "body":{"instructions":[{"kind":"Effect","args":{
            "result":u32::MAX,
            "operation":{"kind":"Draw","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "amount":{"kind":"Constant","args":amount}
            }}
        }}]}
    }}))
    .unwrap()
}

fn cost(threshold: u16) -> ir::Cost {
    serde_json::from_value(json!({"parts":[{"Teamwork":threshold}]})).unwrap()
}

/// Rules 601.2b and 601.2c: the casting fact is fixed before the targets, so
/// arms that differ beside their programs are two forms, each with its own.
fn two_forms(
    body: &NodeBody,
    fact: crate::CastingBranchSpec,
    unpaid: &ir::Ability,
    paid: &ir::Ability,
    implicit_source: bool,
) -> (vizier_rules::Program, vizier_rules::Program) {
    let forms = body.modes.as_ref().expect("two forms");
    assert_eq!(forms.casting_form, Some(frame::CastingForm::Branch(fact)));
    assert_eq!((forms.minimum, forms.maximum), (1, 1));
    let [first, second] = forms.modes.as_slice() else {
        panic!("two forms: {:?}", forms.modes);
    };
    let form = |ability| {
        frame::spell_form(&mut Lowering::default(), ability, implicit_source).expect("one form")
    };
    let (without, with) = (form(unpaid), form(paid));
    assert_eq!(first.targets, without.targets);
    assert_eq!(second.targets, with.targets);
    assert_eq!(first.program, without.program);
    (second.program.clone(), with.program)
}

fn gift_delivery() -> ir::Program {
    serde_json::from_value(json!({"instructions":[{"kind":"Effect","args":{
        "result":u32::MAX,
        "operation":{"kind":"Draw","args":{
            "players":{"kind":"One","args":{"kind":"GiftedPlayer"}},
            "amount":{"kind":"Constant","args":1}
        }}
    }}]}))
    .unwrap()
}

#[test]
fn teamwork_queries_the_locked_payment_and_keeps_both_programs() {
    let paid = spell(2);
    let unpaid = spell(3);
    let (threshold, body) =
        teamwork(&mut Lowering::default(), &paid, &cost(4), &paid, &unpaid).unwrap();
    assert_eq!(threshold, 4);
    let [
        Operation::Query {
            out,
            kind: QueryKind::SpellUsedTeamwork,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = body.program.operations.as_slice()
    else {
        panic!("teamwork branch: {:?}", body.program.operations);
    };
    assert!(inputs.is_empty());
    assert_eq!(out, condition);
    assert!(
        then_operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 2, .. }))
    );
    assert!(
        else_operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { value: 3, .. }))
    );
    crate::default_ruleset()
        .unwrap()
        .verify(&body.program)
        .unwrap();
}

#[test]
fn teamwork_preserves_the_resumable_draw_then_discard_contract() {
    let paid = spell(3);
    let mut value = serde_json::to_value(spell(3)).unwrap();
    value["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "kind":"Effect", "args": {"result":u32::MAX - 1,
                "operation":{"kind":"Discard", "args":{
                    "players":{"kind":"One","args":{"kind":"AbilityController"}},
                    "amount":{"kind":"Constant","args":1}, "random":false
                }}
            }
        }));
    let unpaid: ir::Ability = serde_json::from_value(value).unwrap();
    let (_, body) = teamwork(&mut Lowering::default(), &paid, &cost(2), &paid, &unpaid).unwrap();
    assert_eq!(
        vizier_content_magic::decode_teamwork_draw_discard(&body.program),
        Some((3, 1))
    );
    crate::default_ruleset()
        .unwrap()
        .verify(&body.program)
        .unwrap();
}

#[test]
fn gift_delivery_precedes_the_selected_body_and_only_follows_a_promise() {
    let paid = spell(2);
    let unpaid = spell(3);
    let NodeAbility::Group(group) = gift_card(
        &mut Lowering::default(),
        &paid,
        &[gift_delivery()],
        &paid,
        &unpaid,
    )
    .unwrap() else {
        panic!("gift group");
    };
    assert_eq!(
        group.declaration,
        Some(NodeDeclaration::Gift(vizier_content_magic::GiftKind::Card))
    );
    let NodeAbility::Spell(body) = &group.parts[0].ability else {
        panic!("gift spell")
    };
    let [
        Operation::Query {
            out,
            kind: QueryKind::GiftWasPromised,
            ..
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::If {
            condition: selection,
            ..
        },
        Operation::Return,
    ] = body.program.operations.as_slice()
    else {
        panic!("gift program: {:?}", body.program.operations);
    };
    assert_eq!(out, condition);
    assert_eq!(condition, selection);
    assert!(else_operations.is_empty());
    assert!(matches!(
        then_operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::GiftRecipient,
                ..
            },
            Operation::ConstInt { value: 1, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::RecordGivenGift,
                ..
            }
        ]
    ));
    crate::default_ruleset()
        .unwrap()
        .verify(&body.program)
        .unwrap();
}

#[test]
fn token_and_extra_turn_deliveries_use_the_promised_recipient() {
    let face: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/octomancer-v240-face.json")).unwrap();
    let ability: ir::Ability = serde_json::from_value(
        face["readings"][0]["card"]["abilities"][0]["args"]["ability"].clone(),
    )
    .unwrap();
    let ir::Ability::Gift { gift, .. } = ability else {
        panic!("gift fixture")
    };
    let extra: ir::Program =
        serde_json::from_value(json!({"instructions":[{"kind":"Effect","args":{
            "result":u32::MAX, "operation":{"kind":"Keyword","args":{
                "actor":{"kind":"One","args":{"kind":"GiftedPlayer"}},
                "action":{"TakeExtraTurn":{"times":null}}
            }}
        }}]}))
        .unwrap();
    for (delivery, expected) in [
        (&gift[0], vizier_content_magic::GiftKind::Octopus),
        (&extra, vizier_content_magic::GiftKind::ExtraTurn),
    ] {
        let body = spell(2);
        let NodeAbility::Group(group) = gift_card(
            &mut Lowering::default(),
            &body,
            std::slice::from_ref(delivery),
            &body,
            &body,
        )
        .unwrap() else {
            panic!("gift group")
        };
        assert_eq!(group.declaration, Some(NodeDeclaration::Gift(expected)));
        let NodeAbility::Spell(body) = &group.parts[0].ability else {
            panic!("gift spell")
        };
        let Operation::If {
            then_operations, ..
        } = &body.program.operations[1]
        else {
            panic!("delivery")
        };
        let Operation::Query {
            out: recipient,
            kind: QueryKind::GiftRecipient,
            ..
        } = then_operations[0]
        else {
            panic!("recipient")
        };
        assert!(then_operations.iter().any(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            } = op
            {
                return inputs.get(1) == Some(&recipient);
            }
            if let Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs,
                ..
            } = op
            {
                return inputs == &[recipient];
            }
            false
        }));
        assert_eq!(
            body.tokens.len(),
            usize::from(expected == vizier_content_magic::GiftKind::Octopus)
        );
        crate::default_ruleset()
            .unwrap()
            .verify(&body.program)
            .unwrap();
    }
}

#[test]
fn incompatible_branch_bindings_and_gift_deliveries_are_refused() {
    let paid = spell(2);
    let mut targeted = serde_json::to_value(spell(3)).unwrap();
    targeted["args"]["announcement"]["targets"] = json!([{
        "slot":0,"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
        "count":{"Exactly":{"kind":"Constant","args":1}},
        "filter":{"kind":"CardType","args":"Creature"},"players":null,
        "distribute":null,"constraints":[],"chooser":null
    }]);
    let targeted: ir::Ability = serde_json::from_value(targeted).unwrap();
    let (_, body) = teamwork(&mut Lowering::default(), &paid, &cost(2), &paid, &targeted).unwrap();
    let (program, alone) = two_forms(
        &body,
        crate::CastingBranchSpec::Teamwork,
        &targeted,
        &paid,
        false,
    );
    assert_eq!(program, alone);
    assert!(gift_card(&mut Lowering::default(), &paid, &[], &paid, &paid).is_err());
    let wrong: ir::Cost = serde_json::from_value(json!({"parts":[]})).unwrap();
    assert!(teamwork(&mut Lowering::default(), &paid, &wrong, &paid, &paid).is_err());
}

#[test]
fn teamwork_binds_only_the_supported_conditional_mana_value() {
    let mut paid = serde_json::to_value(spell(2)).unwrap();
    paid["args"]["announcement"]["targets"] = json!([{
        "slot":0,"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
        "count":{"Exactly":{"kind":"Constant","args":1}},
        "filter":{"kind":"CardType","args":"Creature"},"players":null,
        "distribute":null,"constraints":[],"chooser":null
    }]);
    let mut unpaid = paid.clone();
    unpaid["args"]["announcement"]["targets"][0]["filter"] = json!({
        "kind":"AllOf", "args":[{"kind":"CardType","args":"Creature"},
        {"kind":"Property","args":{"property":"ManaValue","test":{
            "kind":"Compare","args":{"comparison":"LessOrEqual", "value":{"kind":"Constant","args":3}}
        }}}]
    });
    let paid: ir::Ability = serde_json::from_value(paid).unwrap();
    let unpaid: ir::Ability = serde_json::from_value(unpaid.clone()).unwrap();
    let (_, body) = teamwork(&mut Lowering::default(), &paid, &cost(2), &paid, &unpaid).unwrap();
    assert!(matches!(&body.targets[0].predicate,
        crate::TargetSpecPredicate::TeamworkConditionalManaValue { types, maximum: 3 }
        if types == &[crate::PermanentType::Creature]));
    let mut invalid = serde_json::to_value(&unpaid).unwrap();
    invalid["args"]["announcement"]["targets"][0]["filter"]["args"][1]["args"]["test"]["args"]["comparison"] =
        json!("GreaterOrEqual");
    let invalid: ir::Ability = serde_json::from_value(invalid).unwrap();
    // No target predicate of the engine reads this bound from the election.
    let (_, body) = teamwork(&mut Lowering::default(), &paid, &cost(2), &paid, &invalid).unwrap();
    let (program, alone) = two_forms(
        &body,
        crate::CastingBranchSpec::Teamwork,
        &invalid,
        &paid,
        false,
    );
    assert_eq!(program, alone);
}

#[test]
fn printed_teamwork_compiles_with_real_payment_and_branch_metadata() {
    use crate::oracle_node::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, mana, text, threshold) in [
        (
            "6897f9e0-f654-4c0a-9fda-2ad4e264bf9a",
            "Cruel Alliance",
            "{2}{B}",
            "Teamwork 2 (As an additional cost to cast this spell, you may tap any number of creatures you control with total power 2 or more.)\nExile target creature with mana value 3 or less. If this spell was cast using teamwork, instead exile target creature and you gain 3 life.",
            2,
        ),
        (
            "8025313d-048d-4a43-bc01-22398939a7e7",
            "Heroic Teamwork",
            "{2}{W}",
            "Teamwork 3 (As an additional cost to cast this spell, you may tap any number of creatures you control with total power 3 or more.)\nOne or two target creatures each get +2/+1 until end of turn. If this spell was cast using teamwork, draw a card.",
            3,
        ),
    ] {
        let card = serde_json::from_value(json!({
            "oracle_id":id,"name":name,"layout":"normal","mana_cost":mana,
            "type_line":"Instant","keywords":["Teamwork"],"oracle_text":text
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {result:?}");
        let lowered = result.unwrap();
        assert!(
            lowered
                .abilities
                .iter()
                .any(
                    |ability| vizier_content_magic::decode_teamwork(&ability.program)
                        == Some(threshold)
                )
        );
        assert!(
            lowered
                .abilities
                .iter()
                .any(
                    |ability| ability.program.operations.iter().any(|op| matches!(
                        op,
                        Operation::Query {
                            kind: QueryKind::SpellUsedTeamwork,
                            ..
                        }
                    ))
                )
        );
        let spell = lowered
            .abilities
            .iter()
            .find(|ability| {
                ability.program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::Query {
                            kind: QueryKind::SpellUsedTeamwork,
                            ..
                        }
                    )
                })
            })
            .unwrap();
        let [
            Operation::Query { out, inputs, .. },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] = spell.program.operations.as_slice()
        else {
            panic!("teamwork branch")
        };
        assert!(inputs.is_empty());
        assert_eq!(out, condition);
        assert!(!else_operations.is_empty());
        let (amount, kind) = if threshold == 2 {
            (3, ProposalKind::LifeChange)
        } else {
            (1, ProposalKind::Draw)
        };
        let amount_register = then_operations
            .iter()
            .find_map(|op| {
                if let Operation::ProposeEvent {
                    kind: actual,
                    inputs,
                } = op
                    && *actual == kind
                {
                    inputs.get(1)
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("{name}: missing {kind:?} in {then_operations:?}"));
        assert!(then_operations.iter().any(
            |op| matches!(op, Operation::ConstInt { out, value } if out == amount_register && *value == amount)
        ), "{name}: {then_operations:?}");
        if threshold == 2 {
            assert!(matches!(
                &spell.spec.targets[0].predicate,
                crate::TargetSpecPredicate::TeamworkConditionalManaValue { maximum: 3, .. }
            ));
        } else {
            assert!(!spell.continuous_programs.is_empty());
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&lowered)).unwrap();
        let catalog = crate::build_catalog(vec![lowered], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{name}: {:?}", rendered.errors);
        let expected = crate::compiler_reminder::strip(text).unwrap();
        assert_eq!(
            rendered.plain_text(&catalog).unwrap(),
            expected
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

#[test]
fn gift_compilation_preserves_the_conditional_spell_target() {
    use crate::oracle_node::CompilePath;
    let card = serde_json::from_value(json!({
        "oracle_id":"f1993767-1d07-49c8-b8dc-04ec9840a999",
        "name":"Long River's Pull", "layout":"normal", "mana_cost":"{1}{U}",
        "type_line":"Instant", "keywords":["Gift"],
        "oracle_text":"Gift a card (You may promise an opponent a gift as you cast this spell. If you do, they draw a card before its other effects.)\nCounter target creature spell. If the gift was promised, instead counter target spell."
    })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    let ability = &compiled.abilities[0];
    assert!(matches!(&ability.spec.targets[0].predicate,
        crate::TargetSpecPredicate::GiftConditionalSpellTypes(types) if types == &["Creature"]));
    assert!(matches!(
        ability.program.operations.first(),
        Some(Operation::Query {
            kind: QueryKind::GiftWasPromised,
            ..
        })
    ));
    let [
        _,
        Operation::If {
            then_operations: delivery,
            ..
        },
        Operation::If {
            then_operations: promised,
            else_operations: unpromised,
            ..
        },
        Operation::Return,
    ] = ability.program.operations.as_slice()
    else {
        panic!("gift branch program: {:?}", ability.program.operations);
    };
    assert!(delivery.iter().any(|op| matches!(
        op,
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            ..
        }
    )));
    for branch in [promised, unpromised] {
        assert!(branch.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                ..
            }
        )));
    }
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    crate::build_catalog(vec![compiled], &linked).unwrap();
}

#[test]
fn gift_gives_a_different_paid_target_restriction_its_own_form() {
    let ordinary = json!({"kind":"Spell", "args":{
        "announcement":{"modes":null,"targets":[{
            "slot":0,"kind":{"Object":{"kind":"Spell","zones":["Stack"]}},
            "count":{"Exactly":{"kind":"Constant","args":1}},
            "filter":{"kind":"CardType","args":"Creature"},
            "players":null,"chooser":null,"distribute":null,"constraints":[]}]},
        "body":{"instructions":[{"kind":"Effect","args":{"result":u32::MAX,
            "operation":{"kind":"Counter","args":{
                "objects":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}},
                "destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"destination_when":null}}}}]}
    }});
    let mut paid = ordinary.clone();
    paid["args"]["announcement"]["targets"][0]["filter"]["args"] = json!("Artifact");
    let ordinary: ir::Ability = serde_json::from_value(ordinary).unwrap();
    let paid: ir::Ability = serde_json::from_value(paid).unwrap();
    let NodeAbility::Group(group) = gift_card(
        &mut Lowering::default(),
        &ordinary,
        &[gift_delivery()],
        &paid,
        &ordinary,
    )
    .unwrap() else {
        panic!("gift group");
    };
    let NodeAbility::Spell(body) = &group.parts[0].ability else {
        panic!("gift spell");
    };
    let (promised, alone) = two_forms(body, crate::CastingBranchSpec::Gift, &ordinary, &paid, true);
    assert_ne!(
        body.modes.as_ref().unwrap().modes[0].targets,
        body.modes.as_ref().unwrap().modes[1].targets
    );
    // Only the promised form delivers, before its own instructions.
    assert!(matches!(
        promised.operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::GiftRecipient,
                ..
            },
            Operation::ConstInt { value: 1, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            },
            Operation::ApplyAction {
                kind: ActionKind::RecordGivenGift,
                ..
            },
            rest @ ..
        ] if rest == alone.operations.as_slice()
    ));
    // A second delivery has no owner.
    assert!(
        gift_card(
            &mut Lowering::default(),
            &ordinary,
            &[gift_delivery(), gift_delivery()],
            &paid,
            &ordinary,
        )
        .is_err()
    );
}

#[test]
fn nocturnal_hunger_normal_compilation_links_food_and_the_promise() {
    use crate::oracle_node::CompilePath;
    let card = serde_json::from_value(json!({
        "oracle_id":"ed7f64d1-69ba-40f5-9863-3edba10e23c7",
        "name":"Nocturnal Hunger", "layout":"normal", "mana_cost":"{2}{B}",
        "type_line":"Instant", "keywords":["Gift"],
        "oracle_text":"Gift a Food (You may promise an opponent a gift as you cast this spell. If you do, they create a Food token before its other effects. It's an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")\nDestroy target creature. If the gift wasn't promised, you lose 2 life."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let reader = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = reader.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node);
    let compiled = result.unwrap();
    assert_eq!(
        compiled.card.faces[0].gift,
        Some(vizier_content_magic::GiftKind::Food)
    );
    let ability = &compiled.abilities[0];
    assert_eq!(ability.referenced_tokens().count(), 1);
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: QueryKind::GiftWasPromised,
            ..
        }
    )));
}

#[test]
fn gift_spell_prohibition_compiles_and_links_its_promised_contribution() {
    use crate::oracle_node::CompilePath;
    let card = serde_json::from_value(json!({
        "oracle_id":"ef71ef07-8a35-41ec-a851-d95e9e3a221b",
        "name":"Bilbo's Gambit", "layout":"normal", "mana_cost":"{1}{W}",
        "type_line":"Instant", "keywords":["Gift"],
        "oracle_text":"Gift a Treasure (You may promise an opponent a gift as you cast this spell. If you do, they create a Treasure token before its other effects. It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")\nReturn target spell to its owner's hand. If the gift was promised, players can't cast spells this turn."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let compiled = result.unwrap();
    assert_eq!(
        compiled.card.faces[0].gift,
        Some(vizier_content_magic::GiftKind::Treasure)
    );
    let ability = &compiled.abilities[0];
    assert_eq!(ability.referenced_tokens().count(), 1);
    assert_eq!(ability.continuous_programs.len(), 1);
    assert!(matches!(
        vizier_content_magic::decode_player_rule_contribution(&ability.continuous_programs[0]),
        Some((
            0,
            vizier_content_magic::PlayerRuleContribution::Restriction(
                vizier_content_magic::StaticRestriction::Prohibition { .. }
            )
        ))
    ));
    let Some(Operation::If {
        then_operations,
        else_operations,
        ..
    }) = ability
        .program
        .operations
        .iter()
        .rev()
        .find(|op| matches!(op, Operation::If { .. }))
    else {
        panic!("gift branch")
    };
    assert!(then_operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    assert!(!else_operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn temporary_player_prohibition_takes_each_subject_and_spell_filter() {
    use super::super::super::bindings::Scope;
    use super::super::super::continuous::{self, Effect};
    let base = json!({"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"}, "affected":{"Players":{"kind":"All"}},
        "changes":[{"kind":"PlayerRule","args":{"Prohibit":{"CastSpell":{"filter":{"kind":"Any"},"from":null}}}}],
        "duration":"EndOfTurn", "evaluation":"LiveObjects"
    }});
    for edit in 0..3 {
        let mut value = base.clone();
        if edit == 1 {
            value["args"]["affected"]["Players"] =
                json!({"kind":"One","args":{"kind":"AbilityController"}});
        }
        if edit == 2 {
            value["args"]["changes"][0]["args"]["Prohibit"]["CastSpell"]["filter"] =
                json!({"kind":"CardType","args":"Creature"});
        }
        let op: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &op
        else {
            panic!("continuous")
        };
        let effect = Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        let result = continuous::create(
            &mut Lowering::default(),
            &mut Scope::default(),
            &op,
            &effect,
        );
        assert!(result.is_ok(), "edit {edit}: {result:?}");
    }
}

#[test]
fn prevention_payment_refuses_unbound_target_and_changed_event_or_timing() {
    use super::super::super::bindings::{Resolution, Scope};
    use super::super::super::continuous::{self, Effect};
    let base:serde_json::Value=serde_json::from_str(r#"{"kind":"CreateContinuousEffect","args":{
        "source":{"kind":"Source"}, "affected":{"Players":{"kind":"One","args":{"kind":"AbilityController"}}},
        "changes":[{"kind":"PlayerRule","args":{"SpecialAction":{
            "body":{"kind":"List","args":[{"kind":"Program","args":{"instructions":[{"kind":"Effect","args":{
                "result":1,"operation":{"kind":"CreateReplacement","args":{
                    "event":{"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Target":{"slot":0,"index":0}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
                    "limit":{"TotalDamage":{"kind":"Constant","args":1}},"duration":"EndOfTurn",
                    "body":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}]}
                }}
            }}]}}]},
            "cost":{"kind":"List","args":[{"kind":"Term","args":{"family":"ManaSymbol","form":"ManaCostGeneric","operands":[{"kind":"Integer","args":1}]}}]},
            "during":null,"instant_speed":true,"limit":null
        }}}], "duration":"EndOfTurn", "evaluation":"LiveObjects"
    }}"#).unwrap();
    for edit in 0..4 {
        let mut value = base.clone();
        let rule = &mut value["args"]["changes"][0]["args"]["SpecialAction"];
        if edit == 1 {
            rule["instant_speed"] = json!(false);
        }
        if edit == 2 {
            rule["body"]["args"][0]["args"]["instructions"][0]["args"]["operation"]["args"]["event"]
                ["Damage"]["kind"] = json!("Combat");
        }
        let op: ir::Operation = serde_json::from_value(value).unwrap();
        let ir::Operation::CreateContinuousEffect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        } = &op
        else {
            panic!("continuous")
        };
        let effect = Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        };
        let mut scope = Scope {
            resolution: Resolution::Spell,
            ..Scope::default()
        };
        if edit != 3 {
            let target = scope.emitter.target(ValueType::Target);
            scope.bindings.bind_target(0, 0, target, false);
        }
        assert_eq!(
            continuous::create(&mut Lowering::default(), &mut scope, &op, &effect).is_ok(),
            edit == 0,
            "edit {edit}"
        );
    }
}

#[test]
fn targeted_madness_binds_only_the_paid_program() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for value in [
        json!({
            "oracle_id": "b8647f54-f50b-4bc6-bd44-fda25ef189fa",
            "name": "Welcome to the Fold",
            "layout": "normal",
            "type_line": "Sorcery",
            "mana_cost": "{2}{U}{U}",
            "keywords": ["Madness"],
            "oracle_text": "Madness {X}{U}{U} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nGain control of target creature if its toughness is 2 or less. If this spell's madness cost was paid, instead gain control of that creature if its toughness is X or less.",
        }),
        json!({
            "oracle_id": "f3ae58ed-8ef7-4e0a-945f-1f622157236b",
            "name": "Avacyn's Judgment",
            "layout": "normal",
            "type_line": "Sorcery",
            "mana_cost": "{1}{R}",
            "keywords": ["Madness"],
            "oracle_text": "Madness {X}{R} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nAvacyn's Judgment deals 2 damage divided as you choose among any number of targets. If this spell's madness cost was paid, it deals X damage divided as you choose among those permanents and/or players instead.",
        }),
    ] {
        let source: crate::CardSource = serde_json::from_value(value).unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node);
        let card = result.unwrap_or_else(|_| panic!("{:?}", grammar.audit_nodes(&source)));
        let spell = card
            .abilities
            .iter()
            .find(|ability| ability.spec.mode_choice.is_some())
            .unwrap();
        let forms = spell.spec.mode_choice.as_ref().unwrap();
        assert_eq!(
            forms.extension.branch,
            Some(crate::CastingBranchSpec::Madness)
        );
        assert_eq!(spell.modes.len(), 2);
        for (index, mode) in spell.modes.iter().enumerate() {
            assert_eq!(mode.targets.len(), 1);
            assert_eq!(
                mode.program
                    .parameters
                    .iter()
                    .filter(|p| p.value_type == ValueType::Int)
                    .count(),
                index
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn madness_counted_branch_compiles_the_printed_program() {
    use crate::oracle_node::CompilePath;
    let source = crate::published_test_sources::supported_source()
        .lines()
        .find(|line| line.contains("\"a1fc4269-f3e4-4a59-849d-aa1727eef23a\""))
        .unwrap();
    let source = serde_json::from_str(source).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let spell = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_rules::decode_alternative_counted_tokens_and_life(&ability.program).is_some()
        })
        .unwrap();
    assert_eq!(
        vizier_rules::decode_alternative_counted_tokens_and_life(&spell.program),
        Some((vizier_rules::AlternativeCountCost::Madness, 3, true))
    );
    assert_eq!(spell.tokens.len(), 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn madness_counted_branch_rejects_distinct_counts() {
    let face: serde_json::Value =
        serde_json::from_str(include_str!("../testdata/floorboards-s236-face.json")).unwrap();
    let mut ability = face["readings"][0]["card"]["abilities"][0].clone();
    ability["args"]["ability"]["args"]["paid"]["args"]["body"]["instructions"][1]["args"]["operation"]
        ["args"]["amount"] = json!({"kind":"Constant","args":2});
    let parsed: ir::Ability = serde_json::from_value(ability).unwrap();
    let ir::Ability::WithPresentation { ability, .. } = parsed else {
        panic!("presentation")
    };
    let ir::Ability::CostBranch {
        cost, paid, unpaid, ..
    } = ability.as_ref()
    else {
        panic!("branch")
    };
    assert!(madness(&mut Lowering::default(), &ability, cost, paid, unpaid).is_err());
}
