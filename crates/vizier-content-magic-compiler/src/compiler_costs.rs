use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, Operation, Program,
    ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{EffectSpec, ManaColor, ManaValueOutput};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::AddControllerManaFromObjectManaValue {
        output,
        object_index,
        additional,
        spend_restrictions,
    } = effect
    else {
        return None;
    };
    let color = match output {
        ManaValueOutput::Fixed(color) => *color,
        ManaValueOutput::Combination(colors)
            if *additional == 0 && spend_restrictions.is_empty() =>
        {
            return lower_mana_value_combination(*object_index, *colors);
        }
        ManaValueOutput::ChosenColor if spend_restrictions.len() == 1 => {
            return Some(lower_chosen_color_mana(*object_index, *additional));
        }
        ManaValueOutput::Combination(_) | ManaValueOutput::ChosenColor => return None,
    };
    let controller = Register::new(0, ValueType::Player);
    let objects = (0..=*object_index)
        .map(|index| Register::new(index + 1, ValueType::Object))
        .collect::<Vec<_>>();
    let object = objects[usize::from(*object_index)];
    let amount = Register::new(object_index + 2, ValueType::Int);
    let resource = Register::new(object_index + 3, ValueType::Int);
    let additional_value = Register::new(object_index + 4, ValueType::Int);
    let adjusted_amount = Register::new(object_index + 5, ValueType::Int);
    let mut operations = vec![
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectManaValue,
            inputs: vec![object],
        },
        Operation::ConstInt {
            out: resource,
            value: color as i64,
        },
    ];
    let final_amount = if *additional == 0 {
        amount
    } else {
        operations.extend([
            Operation::ConstInt {
                out: additional_value,
                value: i64::from(*additional),
            },
            Operation::CheckedAdd {
                out: adjusted_amount,
                left: amount,
                right: additional_value,
            },
        ]);
        adjusted_amount
    };
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs: vec![controller, resource, final_amount],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let mut parameters = vec![controller];
    parameters.extend(objects);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations,
    })
}

fn lower_chosen_color_mana(object_index: u16, additional: u32) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let objects = (0..=object_index)
        .map(|index| Register::new(index + 1, ValueType::Object))
        .collect::<Vec<_>>();
    let object = objects[usize::from(object_index)];
    let mana_value = Register::new(object_index + 2, ValueType::Int);
    let extra = Register::new(object_index + 3, ValueType::Int);
    let amount = Register::new(object_index + 4, ValueType::Int);
    let options = Register::new(object_index + 5, ValueType::DecisionOptionSet);
    let color = Register::new(object_index + 6, ValueType::Color);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: std::iter::once(controller).chain(objects).collect(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ProduceColoredMana),
        ]),
        operations: vec![
            Operation::Query {
                out: mana_value,
                kind: QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::ConstInt {
                out: extra,
                value: i64::from(additional),
            },
            Operation::CheckedAdd {
                out: amount,
                left: mana_value,
                right: extra,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::ColorOptions,
                inputs: Vec::new(),
                maximum: 5,
            },
            Operation::Choose {
                out: color,
                player: controller,
                options,
                kind: DecisionKind::Color,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::ProduceColoredMana,
                inputs: vec![controller, color, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn lower_mana_value_combination(
    object_index: u16,
    [first_color, second_color]: [ManaColor; 2],
) -> Option<Program> {
    if first_color == second_color
        || first_color == ManaColor::Colorless
        || second_color == ManaColor::Colorless
    {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let objects = (0..=object_index)
        .map(|index| Register::new(index + 1, ValueType::Object))
        .collect::<Vec<_>>();
    let object = objects[usize::from(object_index)];
    let chosen_amount = Register::new(object_index + 2, ValueType::Int);
    let amount = Register::new(object_index + 3, ValueType::Int);
    let first_resource = Register::new(object_index + 4, ValueType::Int);
    let remainder = Register::new(object_index + 5, ValueType::Int);
    let second_resource = Register::new(object_index + 6, ValueType::Int);
    let mut parameters = std::iter::once(controller)
        .chain(objects)
        .collect::<Vec<_>>();
    parameters.push(chosen_amount);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::AddResource),
        ]),
        operations: vec![
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::ConstInt {
                out: first_resource,
                value: first_color as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![controller, first_resource, chosen_amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::CheckedSubtract {
                out: remainder,
                left: amount,
                right: chosen_amount,
            },
            Operation::ConstInt {
                out: second_resource,
                value: second_color as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![controller, second_resource, remainder],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
mod tests {
    use vizier_rules::{ActionKind, DecisionKind, Operation, QueryKind, SelectorKind};

    use crate::{
        AdditionalCostSpec, ManaColor, PermanentType, TargetSpecPredicate, default_ruleset,
    };

    #[test]
    fn compiles_sacrifice_cost_and_linked_mana_value_effect() {
        crate::compiler_sacrifice_or_pay::tests::compiles_a_spell_with_the_sacrifice_or_pay_cost();
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000702","name":"Generic Sacrifice","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd an amount of {B} equal to the sacrificed creature's mana value."}"#;
        let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
            .expect("sacrifice-for-mana spell");
        let ability = &compiled.abilities[0];
        assert!(ability.spec.effects.is_empty());
        assert!(matches!(ability.spec.additional_costs.as_slice(),
            [AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types))]
                if types == &[PermanentType::Creature]));
        assert!(ability.spec.resolution_mana_spend_restrictions.is_empty());
        let program = &ability.program;
        let [paid] = program
            .parameters
            .iter()
            .filter(|p| p.value_type == vizier_rules::ValueType::Object)
            .collect::<Vec<_>>()[..]
        else {
            panic!("one sacrificed object");
        };
        let has_payment=program.operations.iter().any(|op| {
            let Operation::ApplyAction {kind:ActionKind::AddResource, inputs, ..}=op else {return false;};
            let [_, kind, amount]=inputs.as_slice() else {return false;};
            program.operations.iter().any(|op| matches!(op,Operation::ConstInt {out,value} if out==kind && *value==ManaColor::Black as i64))
                && program.operations.iter().any(|op| matches!(op,Operation::Query {kind:QueryKind::ObjectManaValue,out,inputs} if out==amount && inputs==&[*paid]))
        });
        assert!(has_payment, "{program:?}");
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
    }

    #[test]
    fn compiles_chosen_color_adjusted_mana_with_a_spend_restriction() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000703","name":"Generic Metamorphosis","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana of any one color, where X is 1 plus the sacrificed creature's mana value. Spend this mana only to cast creature spells."}"#;
        let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
            .expect("chosen-color sacrifice-for-mana spell");
        let ability = &compiled.abilities[0];
        assert!(ability.modes.is_empty());
        assert_eq!(
            ability.spec.resolution_mana_spend_restrictions,
            [crate::ManaSpendRestrictionSpec::cast_card_type(
                crate::RegionCardType::Permanent(PermanentType::Creature)
            )]
        );
        assert!(matches!(
            ability.program.operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::ObjectManaValue,
                    ..
                },
                Operation::ConstInt { value: 1, .. },
                Operation::CheckedAdd { .. },
                Operation::Select {
                    selector: SelectorKind::ColorOptions,
                    ..
                },
                Operation::Choose {
                    kind: DecisionKind::Color,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::ProduceColoredMana,
                    ..
                },
                Operation::Return,
            ]
        ));
    }
}
