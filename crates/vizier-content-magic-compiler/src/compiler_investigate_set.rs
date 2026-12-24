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
            crate::compiler::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
                .unwrap();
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
        let linked = crate::ruleset_for_cards(
            &crate::default_ruleset().unwrap(),
            std::slice::from_ref(&compiled),
        )
        .unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).unwrap().trim(),
            "Investigate. Creatures your opponents control get -2/-0 until end of turn. If any of them are suspected, they're no longer suspected."
        );
    }
}
