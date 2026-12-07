use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DecisionKind, IR_VERSION, Operation, Program,
    ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityAst, AdditionalCostSpec, EffectSpec, ManaColor, ManaSpendRestrictionSpec,
    ManaValueOutput, PermanentType, SpellEffectSpec, TargetSpecPredicate,
};

pub(super) fn fixed_mana_value_spell(
    sacrificed_type: PermanentType,
    color: ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    mana_value_spell(
        sacrificed_type,
        vec![object_mana_value_effect(color, 0, Vec::new())],
    )
}

pub(super) fn chosen_color_mana_value_spell(
    sacrificed_type: PermanentType,
    additional: u32,
    restriction: ManaSpendRestrictionSpec,
) -> (AbilityAst, &'static str, &'static str) {
    mana_value_spell(
        sacrificed_type,
        vec![EffectSpec::AddControllerManaFromObjectManaValue {
            output: ManaValueOutput::ChosenColor,
            object_index: 0,
            additional,
            spend_restrictions: vec![restriction],
        }],
    )
}

fn mana_value_spell(
    sacrificed_type: PermanentType,
    effects: Vec<EffectSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: vec![AdditionalCostSpec::Sacrifice(
                TargetSpecPredicate::PermanentTypes(vec![sacrificed_type]),
            )],
            targets: Vec::new(),
            target_count_cost_increase: None,
            mode_choice: None,
            effects,
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.additional_sacrifice_for_mana_value",
        "cost.sacrifice_permanent_and_mana.add_mana_value",
    )
}

pub(super) fn mana_value_combination_ast(
    sacrificed_type: PermanentType,
    colors: [ManaColor; 2],
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: vec![AdditionalCostSpec::Sacrifice(
                TargetSpecPredicate::PermanentTypes(vec![sacrificed_type]),
            )],
            targets: Vec::new(),
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::AddControllerManaFromObjectManaValue {
                output: ManaValueOutput::Combination(colors),
                object_index: 0,
                additional: 0,
                spend_restrictions: Vec::new(),
            }],
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.additional_sacrifice_for_mana_value_combination",
        "cost.object_mana_value_combination",
    )
}

fn object_mana_value_effect(
    color: ManaColor,
    additional: u32,
    spend_restrictions: Vec<ManaSpendRestrictionSpec>,
) -> EffectSpec {
    EffectSpec::AddControllerManaFromObjectManaValue {
        output: ManaValueOutput::Fixed(color),
        object_index: 0,
        additional,
        spend_restrictions,
    }
}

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
        AdditionalCostSpec, EffectSpec, ManaColor, ManaValueOutput, PermanentType,
        TargetSpecPredicate, default_ruleset,
    };

    #[test]
    fn compiles_sacrifice_cost_and_linked_mana_value_effect() {
        crate::compiler_sacrifice_or_pay::tests::compiles_a_spell_with_the_sacrifice_or_pay_cost();
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000702","name":"Generic Sacrifice","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nAdd an amount of {B} equal to the sacrificed creature's mana value."}"#;
        let compiled = crate::compile_oracle_fixture(source, &default_ruleset().expect("ruleset"))
            .expect("sacrifice-for-mana spell");
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [EffectSpec::AddControllerManaFromObjectManaValue {
                output: ManaValueOutput::Fixed(ManaColor::Black),
                object_index: 0,
                additional: 0,
                spend_restrictions,
            }] if spend_restrictions.is_empty()
        ));
        assert!(matches!(
            &compiled.abilities[0].spec.additional_costs[0],
            AdditionalCostSpec::Sacrifice(TargetSpecPredicate::PermanentTypes(types))
                if types == &[PermanentType::Creature]
        ));
        assert!(matches!(
            &compiled.abilities[0].spec.effects[0],
            EffectSpec::AddControllerManaFromObjectManaValue {
                output: ManaValueOutput::Fixed(ManaColor::Black),
                object_index: 0,
                additional: 0,
                spend_restrictions,
            } if spend_restrictions.is_empty()
        ));
        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::ObjectManaValue,
                    ..
                },
                Operation::ConstInt { .. },
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    ..
                },
                Operation::Return,
            ]
        ));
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
        assert!(matches!(
            ability.spec.resolution_mana_spend_restrictions.as_slice(),
            [crate::ManaSpendRestrictionSpec::CastSpellWithPermanentType(
                PermanentType::Creature
            )]
        ));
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
