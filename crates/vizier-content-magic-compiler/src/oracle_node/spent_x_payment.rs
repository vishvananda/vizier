use super::{Lowered, Lowering, NodeCapability, ir};
/// The optional player action yields a choice receipt. The action body is
/// lowered independently; the following conditional must consume that receipt.
pub(in crate::oracle_node) fn spent_x_instruction(
    lowering: &mut Lowering,
    scope: &mut super::super::Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    use crate::oracle_node::bindings::{Extent, Resolution, SpentXFaceDown as Stage};
    if let Some(Stage::Paid { payment, selected }) = scope.spent_x_face_down {
        let invalid = |l: &mut Lowering| {
            l.refuse(
                "Instruction",
                instruction,
                NodeCapability::Binding("paid private choice continuation"),
            )
        };
        let ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(receipt),
            then,
            otherwise,
        } = instruction
        else {
            return Some(Err(invalid(lowering)));
        };
        if receipt.0 != payment || !otherwise.instructions.is_empty() || !scope.final_step {
            return Some(Err(invalid(lowering)));
        }
        scope.spent_x_face_down = Some(Stage::Casting(selected));
        let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
        let result = crate::oracle_node::body::lower_program(lowering, scope, then);
        scope.extent = extent;
        return Some(result.and_then(|()| {
            if scope.spent_x_face_down != Some(Stage::Complete) {
                return Err(invalid(lowering));
            }
            scope.spent_x_face_down = None;
            scope.spent_x_consumed = true;
            Ok(())
        }));
    }
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                optional: true,
                cost,
            },
    } = instruction
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if scope.resolution != Resolution::Activated
        || scope.extent != Extent::Whole
        || !scope.variable_x
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || scope.spent_x_face_down.is_some()
    {
        return None;
    }
    // This cost owns its player-action body; claim it only when its first
    // instruction is the supported private choice node.
    if !matches!(body.instructions.first(), Some(ir::Instruction::Effect { operation, .. }) if crate::oracle_node::objects::spent_x_creature_choice(operation))
    {
        return None;
    }
    scope.spent_x_face_down = Some(Stage::Choosing);
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    let lowered = crate::oracle_node::body::lower_program(lowering, scope, body);
    scope.extent = extent;
    Some(lowered.and_then(|()| {
        let Some(Stage::Selected(selected)) = scope.spent_x_face_down else {
            return Err(lowering.refuse(
                "Cost",
                cost,
                NodeCapability::Binding("private creature choice"),
            ));
        };
        if result.0 == u32::MAX || result.0 == selected {
            return Err(lowering.refuse(
                "Cost",
                cost,
                NodeCapability::Binding("distinct payment receipt"),
            ));
        }
        scope.spent_x_face_down = Some(Stage::Paid {
            payment: result.0,
            selected,
        });
        Ok(())
    }))
}

#[cfg(test)]
mod spent_x_face_down_tests {
    use super::super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation};

    fn body() -> serde_json::Value {
        serde_json::from_str(r#"{"instructions":[
            {"kind":"Effect","args":{"result":1,"operation":{"kind":"PayCost","args":{
                "player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"PlayerAction":{
                    "player":{"kind":"AbilityController"},"body":{"instructions":[
                        {"kind":"Effect","args":{"result":0,"operation":{"kind":"ChooseObjects","args":{
                            "player":{"kind":"AbilityController"},"constraints":[],"count":{"AsManyAsCan":{"kind":"Constant","args":1}},
                            "objects":{"kind":"Zone","args":{"kind":"Card","scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Hand"}},
                                "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},{"kind":"ManaCostPayableWith","args":"SpentOnX"}]}}}
                        }}}}
                    ]}}
                }]}
            }}}},
            {"kind":"If","args":{"condition":{"kind":"PaymentChosen","args":1},"otherwise":{"instructions":[]},"then":{"instructions":[
                {"kind":"Effect","args":{"result":2,"operation":{"kind":"PlayCards","args":{
                    "action":"CastSpell","actor":{"kind":"One","args":{"kind":"AbilityController"}},
                    "cards":{"kind":"One","args":{"kind":"Result","args":{"result":0,"phase":"After","index":0}}},
                    "count":{"UpTo":{"kind":"Constant","args":1}},"group":null,
                    "terms":{"cast_filter":null,"condition":null,"cost":"Free","during":null,"effects":[],"face_down":{"artifact":false,"creature_type":null,"power":{"kind":"Constant","args":2},"toughness":{"kind":"Constant","args":2}},"flash":false,"into_exile":false,"limit":null,"may_look":false,"spend_as":null,"then":null}
                }}}},
                {"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"CreateReplacement","args":{
                    "body":{"instructions":[{"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"Keyword","args":{"action":{"TurnFaceUp":{"object":{"kind":"EventSubject"}}},"actor":{"kind":"One","args":{"kind":"AbilityController"}}}}}}]},
                    "duration":{"WhileCastPermanentMatches":{"cast":2,"filter":{"kind":"State","args":"FaceDown"}}},
                    "event":{"Either":[
                        {"Object":{"event":"AssignsCombatDamage","objects":{"kind":"SameObject","args":{"kind":"PermanentFromCast","args":2}}}},
                        {"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":"Any","source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"PermanentFromCast","args":2}},"subject":"Source"}},
                        {"Damage":{"grouping":"SourceRecipient","kind":"Any","recipients":{"Objects":{"kind":"SameObject","args":{"kind":"PermanentFromCast","args":2}}},"source_kind":"Any","sources":{"kind":"Any"},"subject":"Recipient"}},
                        {"Object":{"event":"BecomesTapped","objects":{"kind":"SameObject","args":{"kind":"PermanentFromCast","args":2}}}}
                    ]},"limit":"UntilExpired"
                }}}}
            ]}}}
        ]}"#).unwrap()
    }

    fn lower(value: serde_json::Value) -> Result<vizier_rules::Program, ()> {
        use crate::oracle_node::bindings::{Bindings, Resolution, Scope};
        let ast: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: Resolution::Activated,
            variable_x: true,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        crate::oracle_node::body::lower_program(&mut Lowering::default(), &mut scope, &ast)
            .map_err(|_| ())?;
        Ok(scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
    }

    #[test]
    fn spent_x_choice_binds_the_cast_and_replacement_receipts() {
        let program = lower(body()).unwrap();
        assert!(
            matches!(program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::MayCastCreatureCardFaceDown, inputs, continuation_slot: Some(0), .. }, Operation::Return] if inputs.len() == 1)
        );
        for (path, value) in [
            (
                "/instructions/0/args/operation/args/cost/parts/0/PlayerAction/body/instructions/0/args/operation/args/objects/args/filter/args/0/args",
                serde_json::json!("Artifact"),
            ),
            ("/instructions/1/args/condition/args", serde_json::json!(9)),
            (
                "/instructions/1/args/then/instructions/0/args/operation/args/cards/args/args/result",
                serde_json::json!(9),
            ),
            (
                "/instructions/1/args/then/instructions/1/args/operation/args/duration/WhileCastPermanentMatches/cast",
                serde_json::json!(9),
            ),
            (
                "/instructions/1/args/then/instructions/1/args/operation/args/event/Either/3/Object/event",
                serde_json::json!("AssignsCombatDamage"),
            ),
        ] {
            let mut altered = body();
            *altered.pointer_mut(path).unwrap() = value;
            assert!(lower(altered).is_err(), "{path}");
        }
        let mut truncated = body();
        truncated["instructions"].as_array_mut().unwrap().pop();
        assert!(lower(truncated).is_err());
    }

    #[test]
    fn illusionary_mask_compiles_to_the_deployed_action_and_admits() {
        let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"05ac866d-0405-4d25-986a-c10fcfc097e6","name":"Illusionary Mask","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{X}: You may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped. Activate only as a sorcery."}"#).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.program, lower(body()).unwrap());
        assert_eq!(
            ability.spec.activation.as_ref().unwrap().timing,
            crate::ActivationTiming::Sorcery
        );
        assert!(
            matches!(ability.program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::MayCastCreatureCardFaceDown, inputs, continuation_slot: Some(0), .. }, Operation::Return] if inputs.len() == 1)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
