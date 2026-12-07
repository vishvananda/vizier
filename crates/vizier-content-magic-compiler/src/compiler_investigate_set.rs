//! Ordered token creation, a set modifier, and a set designation removal.
use crate::{
    AbilityKind, AbilitySpec, EffectDuration, EffectPrimitive, EffectSpec,
    ResolutionNumberExpression,
};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

/// Extract the existing continuous-effect owner without changing its operands.
pub(crate) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let [
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(1),
            token,
        },
        pump @ EffectSpec::Primitive(EffectPrimitive::ModifyCharacteristicsOfSet {
            selection,
            rider: None,
            ..
        }),
        clear @ EffectSpec::ForEachObjectSet {
            selector: crate::ability_spec::ObjectSetOperand::Region(selector),
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || *token != crate::compiler_investigate::clue()
        || selection.selector.as_ref() != Some(selector.as_ref())
        || *clear != crate::compiler_suspect::unsuspect_set(selector.as_ref().clone())
    {
        return None;
    }
    let mut primary = spec.clone();
    primary.effects = vec![pump.clone()];
    Some(primary)
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let primary = primary_spec(spec)?;
    let mut program = crate::compiler_continuous_effect::object_set_pump_resolution(
        &primary.effects[0],
        EffectDuration::UntilEndOfTurn,
        ProgramKind::Resolution,
    );
    let mut controllers = program
        .parameters
        .iter()
        .filter(|r| r.value_type == ValueType::Player)
        .copied();
    let controller = controllers.next()?;
    if controllers.next().is_some() {
        return None;
    }
    let next = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let definition = Register::new(next, ValueType::Definition);
    let mut registers = crate::compiler_object_set::RegisterAllocator::at(next.checked_add(1)?);
    let one = registers.next(ValueType::Int);
    program.parameters.push(definition);
    program.operations.splice(
        0..0,
        [
            Operation::ConstInt { out: one, value: 1 },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, controller, one],
            },
        ],
    );
    if !matches!(program.operations.pop(), Some(Operation::Return)) {
        return None;
    }
    let Some(Operation::ForEach { collection, .. }) = program.operations.last() else {
        return None;
    };
    let selected = *collection;
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    program.operations.push(Operation::ForEach {
        collection: selected,
        item: object,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: vizier_rules::IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ApplyAction {
                kind: ActionKind::RemoveSuspectedObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    });
    program.operations.push(Operation::Return);
    program.required_capabilities.extend([
        Capability::CreateTokenProposal,
        Capability::RegionQuery,
        Capability::CandidateSelection,
        Capability::CoreAction(ActionKind::RemoveSuspectedObject),
    ]);
    Some(program)
}

#[cfg(all(test, feature = "oracle-grammar"))]
mod tests {
    use vizier_rules::{ActionKind, Operation, ProposalKind};

    #[test]
    fn printed_investigate_set_modifier_and_removal_lower_in_order() {
        let source = include_str!("testdata/eliminate-impossible-source.jsonl");
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap()).unwrap();
        let program = &compiled.abilities[0].program;
        let create = program
            .operations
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
        let pump = program.operations.iter().position(|op| matches!(op, Operation::ForEach { operations, .. } if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::CreateContinuousEffect, .. })))).unwrap();
        let clear = program.operations.iter().position(|op| matches!(op, Operation::ForEach { operations, .. } if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::RemoveSuspectedObject, .. })))).unwrap();
        assert!(create < pump && pump < clear);
        let spec = &compiled.abilities[0].spec;
        assert!(super::primary_spec(spec).is_some());
        let mut wrong_order = spec.clone();
        wrong_order.effects.swap(0, 1);
        assert!(super::primary_spec(&wrong_order).is_none());
        let mut wrong_scope = spec.clone();
        let crate::EffectSpec::ForEachObjectSet {
            selector: crate::ability_spec::ObjectSetOperand::Region(selector),
            ..
        } = &mut wrong_scope.effects[2]
        else {
            panic!("expected set removal")
        };
        selector.controller = Some(crate::EffectRecipient::AbilityController);
        assert!(super::primary_spec(&wrong_scope).is_none());
        let mut untimed = spec.clone();
        untimed.duration = None;
        assert!(super::primary_spec(&untimed).is_none());
        let clear_set = match &program.operations[clear] {
            Operation::ForEach { collection, .. } => *collection,
            _ => unreachable!(),
        };
        let pump_set = match &program.operations[pump] {
            Operation::ForEach { collection, .. } => *collection,
            _ => unreachable!(),
        };
        assert_eq!(clear_set, pump_set);
        let linked = crate::ruleset_for_cards(
            &crate::default_ruleset().unwrap(),
            std::slice::from_ref(&compiled),
        )
        .unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        let exact = serde_json::from_str::<serde_json::Value>(source).unwrap();
        assert_eq!(
            rendered.plain_text(&catalog).unwrap().trim(),
            exact["oracle_text"].as_str().unwrap().trim()
        );
        for mutation in 0..3 {
            let mut wrong = catalog.clone();
            let affected = wrong.programs.iter_mut().find(|program| program.operations.iter().any(|op| matches!(op, Operation::ProposeEvent { kind: ProposalKind::CreateToken, .. })) && program.operations.iter().any(|op| matches!(op, Operation::ForEach { operations, .. } if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::RemoveSuspectedObject, .. }))))).unwrap();
            if mutation == 0 {
                affected.operations.swap(0, 1);
            } else if mutation == 1 {
                let selector = affected
                    .operations
                    .iter_mut()
                    .find_map(|op| match op {
                        Operation::Select {
                            selector:
                                kind @ vizier_rules::SelectorKind::ObjectsInSetControlledByOpponent,
                            ..
                        } => Some(kind),
                        _ => None,
                    })
                    .unwrap();
                *selector = vizier_rules::SelectorKind::ObjectsInSetControlledByPlayer;
            } else {
                let sets: Vec<_> = affected
                    .operations
                    .iter()
                    .filter_map(|op| match op {
                        Operation::Select {
                            selector: vizier_rules::SelectorKind::ObjectsInRegionByCardType,
                            out,
                            ..
                        } => Some(*out),
                        _ => None,
                    })
                    .collect();
                let unfiltered = sets[0];
                let clear_loop = affected.operations.iter_mut().find(|op| matches!(op, Operation::ForEach { operations, .. } if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::RemoveSuspectedObject, .. })))).unwrap();
                let Operation::ForEach { collection, .. } = clear_loop else {
                    unreachable!()
                };
                *collection = unfiltered;
            }
            assert!(
                !crate::RulesTextRenderer::new(&wrong, crate::ReminderPolicy::None)
                    .render_card(wrong.cards[0].id)
                    .is_complete()
            );
        }
    }
}
