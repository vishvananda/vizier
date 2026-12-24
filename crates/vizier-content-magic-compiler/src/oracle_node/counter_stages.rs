//! Payments repeated for each counter after a preparation (rule 608.2c).
//! The decision observes the counter total after replacement effects.

use super::{Frame, Lowered, Lowering, NodeBody, NodeCapability, activation, lower_spell};
use oracle_ir_grammar::model::ir;

pub(super) fn lower(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    if !matches!(
        frame,
        Frame::Triggered {
            reads_source: true,
            ..
        }
    ) || !announcement.targets.is_empty()
        || announcement.modes.is_some()
    {
        return None;
    }
    let [
        prefix @ ..,
        ir::Instruction::Effect {
            operation:
                ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
            result,
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let negated = super::super::flow::tests_payment(condition, result)?;
    let (paid, declined) = if negated {
        (otherwise, then)
    } else {
        (then, otherwise)
    };
    if (prefix.is_empty() && paid.instructions.is_empty() == declined.instructions.is_empty())
        || (!prefix.is_empty()
            && (paid.instructions.is_empty() || declined.instructions.is_empty()))
    {
        return None;
    }
    let [ir::CostPart::Repeated { part, times }] = cost.parts.as_slice() else {
        return None;
    };
    let (counter, crate::ability_spec::CounterCountSource::Source) =
        super::super::values::static_counter_measure(times)?
    else {
        return None;
    };
    let ir::CostPart::Mana(symbols) = part.as_ref() else {
        return None;
    };
    if symbols.is_empty()
        || !symbols.iter().all(|symbol| {
            matches!(
                symbol,
                ir::ManaSymbol::Generic(1..) | ir::ManaSymbol::Color(..)
            )
        })
    {
        return None;
    }
    Some((|| {
        let mut mana = Vec::new();
        for symbol in symbols {
            mana.extend(activation::lower_symbol(lowering, symbol)?);
        }
        // Lower each branch with its own register scope. No continuation,
        // captured value or secondary declaration may leak between them.
        let mut branch = |program: &ir::Program| {
            let lowered = lower_spell(lowering, frame, announcement, program)?;
            if lowered != NodeBody::from_program(lowered.program.clone())
                || lowered.program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            continuation_slot: Some(_),
                            ..
                        }
                    )
                })
            {
                return Err(lowering.refuse(
                    "Program",
                    program,
                    NodeCapability::Slot("payment stage metadata"),
                ));
            }
            Ok(lowered.program)
        };
        // With no preparation and a single nonempty branch, the ordinary
        // payment continuation runs that branch for the specified outcome.
        // It does not need empty preparation or alternate programs.
        let single_branch =
            prefix.is_empty() && (paid.instructions.is_empty() != declined.instructions.is_empty());
        let outcome = if single_branch && paid.instructions.is_empty() {
            crate::ResolutionPaymentOutcome::Declined
        } else {
            crate::ResolutionPaymentOutcome::Paid
        };
        let mut body = NodeBody::from_program(branch(
            if outcome == crate::ResolutionPaymentOutcome::Declined {
                declined
            } else {
                paid
            },
        )?);
        body.payment = Some(Box::new(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::PerSourceCounter {
                cost: crate::ManaCostExpr { symbols: mana },
                counter,
            },
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: outcome,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }));
        if !single_branch {
            let preparation = branch(&ir::Program {
                instructions: prefix.to_vec(),
            })?;
            let alternate = branch(declined)?;
            body.payment_branches = Some(Box::new((preparation, alternate)));
        }
        Ok(body)
    })())
}

#[cfg(test)]
mod tests {
    use super::super::super::CompilePath;
    use vizier_rules::{ActionKind, Operation};

    #[test]
    fn music_upkeep_payment_normal_path() {
        let source = crate::oracle_node::tests::probe_source(
            "Creature — Human Wizard",
            "At the beginning of your upkeep, destroy this creature unless you pay {1} for each music counter on it.",
        );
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
        let payment = ability
            .spec
            .trigger
            .as_ref()
            .unwrap()
            .resolution_payment
            .as_ref()
            .unwrap();
        assert!(
            matches!(&payment.cost, crate::ResolutionPaymentCostSpec::PerSourceCounter {
            counter: crate::CounterKind::Music, cost
        } if matches!(cost.symbols.as_slice(), [crate::ManaSymbol::Generic(1)]))
        );
        assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
        assert!(ability.payment_preparation_program.is_none());
        assert!(ability.payment_alternate_program.is_none());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let linked_ability = &catalog.abilities[0];
        let payment = linked_ability.resolution_payment.as_ref().unwrap();
        assert!(matches!(
            payment.cost,
            vizier_content_magic::ResolutionPaymentCost::PerSourceCounter {
                counter: crate::CounterKind::Music,
                ..
            }
        ));
        let executable = catalog
            .program(linked_ability.programs.resolution.unwrap())
            .unwrap();
        assert!(executable.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                ..
            }
        )));
        assert!(
            executable
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstBool { value: true, .. }))
        );
    }
}

#[cfg(test)]
mod operand_tests {
    use super::super::{Frame, captures};
    use super::{Lowering, ir};

    fn body() -> serde_json::Value {
        serde_json::json!({"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{
                "optional":true,"player":{"kind":"AbilityController"},"cost":{"parts":[
                    {"Repeated":{"part":{"Mana":[{"Generic":1}]},"times":{"kind":"CountCounters","args":{
                        "information":"CurrentOrLastKnown","kind":{"Named":"MusicCounter"},
                        "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}
                    }}}}
                ]}
            }}}},
            {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},
                "then":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295u32,"operation":{
                    "kind":"Destroy","args":{"objects":{"kind":"One","args":{"kind":"Source"}},"regeneration":true}
                }}}]},"otherwise":{"instructions":[]}}}
        ]})
    }

    #[test]
    fn repeated_counter_payment_refuses_unbound_quantity_and_receipt() {
        let mut frame = captures::unbound_trigger();
        if let Frame::Triggered { reads_source, .. } = &mut frame {
            *reads_source = true;
        }
        let announcement: ir::Announcement =
            serde_json::from_value(serde_json::json!({"modes":null,"targets":[]})).unwrap();
        let original = body();
        let program: ir::Program = serde_json::from_value(original.clone()).unwrap();
        assert!(
            super::lower(&mut Lowering::default(), frame, &announcement, &program)
                .unwrap()
                .is_ok()
        );
        for (pointer, value) in [
            (
                "/instructions/0/args/operation/args/cost/parts/0/Repeated/times/args/recipients/args/args/kind",
                serde_json::json!("EventSubject"),
            ),
            (
                "/instructions/1/args/condition/args/args",
                serde_json::json!(1),
            ),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(pointer).unwrap() = value;
            let program: ir::Program = serde_json::from_value(changed).unwrap();
            assert!(
                super::lower(&mut Lowering::default(), frame, &announcement, &program).is_none(),
                "{pointer}"
            );
        }
    }
}
