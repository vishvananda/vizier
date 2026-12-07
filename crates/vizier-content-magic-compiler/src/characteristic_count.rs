use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CharacteristicExpression;

use crate::{AbilityAst, CharacteristicCount, EffectSpec};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, ContributionKind, IR_VERSION, Operation, Program,
    ProgramKind, QueryKind, Register, ValueType,
};

pub(super) fn definition_ast(
    power: CharacteristicExpression,
    toughness: Option<CharacteristicExpression>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
                definitions: crate::CharacteristicValues {
                    values: [Some(power), toughness],
                    keys: std::marker::PhantomData,
                },
            }),
            vec![crate::AbilityZone::Any],
        ),
        "static.power_toughness_equal_to_count",
        "continuous.characteristic_defining_power_toughness",
    )
}

pub(super) fn toughness_definition_ast(
    toughness: CharacteristicExpression,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
                definitions: crate::CharacteristicValues {
                    values: [None, Some(toughness)],
                    keys: std::marker::PhantomData,
                },
            }),
            vec![crate::AbilityZone::Any],
        ),
        "static.power_toughness_equal_to_count",
        "continuous.characteristic_defining_power_toughness",
    )
}

/// Oracle can use the part before a comma as a legendary card's self-reference.
/// Resolve it only at the subject boundary; never rewrite named-card counts.
pub(super) fn subject_name<'a>(card_name: &'a str, clause: &str) -> Option<&'a str> {
    let subject = clause.split_once("'s power")?.0;
    if subject == card_name {
        Some(card_name)
    } else {
        let short = card_name.split_once(',')?.0;
        (subject == short).then_some(short)
    }
}

pub(super) fn program(
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
) -> Program {
    assert!(power.is_some() || toughness.is_some());
    let source = Register::new(0, ValueType::Object);
    let mut builder = ExpressionBuilder {
        source,
        operations: Vec::new(),
        registers: BTreeMap::new(),
        queries_state: false,
    };
    let has_power = builder.constant_bool(power.is_some());
    let power = builder.lower(power.unwrap_or(&CharacteristicExpression::Constant(0)));
    let has_toughness = builder.constant_bool(toughness.is_some());
    let toughness = builder.lower(toughness.unwrap_or(&CharacteristicExpression::Constant(0)));
    builder.operations.push(Operation::EmitContribution {
        kind: ContributionKind::DefinePowerToughness,
        inputs: vec![has_power, power, has_toughness, toughness],
    });
    builder.operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: if builder.queries_state {
            BTreeSet::from([Capability::StateQuery])
        } else {
            BTreeSet::new()
        },
        operations: builder.operations,
    }
}

struct ExpressionBuilder {
    source: Register,
    operations: Vec<Operation>,
    registers: BTreeMap<CharacteristicExpression, Register>,
    queries_state: bool,
}

impl ExpressionBuilder {
    fn constant_bool(&mut self, value: bool) -> Register {
        let out = self.next_register(ValueType::Bool);
        self.operations.push(Operation::ConstBool { out, value });
        out
    }

    fn lower(&mut self, expression: &CharacteristicExpression) -> Register {
        if let Some(register) = self.registers.get(expression) {
            return *register;
        }
        let register = match expression {
            CharacteristicExpression::Constant(value) => {
                let out = self.next_register(ValueType::Int);
                self.operations
                    .push(Operation::ConstInt { out, value: *value });
                out
            }
            CharacteristicExpression::Count(count) => {
                let selector = self.lower(&CharacteristicExpression::Constant(count.runtime_tag()));
                let out = self.next_register(ValueType::Int);
                self.operations.push(Operation::Query {
                    out,
                    kind: QueryKind::ObjectCharacteristicCount,
                    inputs: vec![self.source, selector],
                });
                self.queries_state = true;
                out
            }
            CharacteristicExpression::OtherBattlefieldSubtype(subtype) => {
                let subtype_register = self.next_register(ValueType::Subtype);
                self.operations.push(Operation::ConstSubtype {
                    out: subtype_register,
                    value: subtype.clone(),
                });
                let out = self.next_register(ValueType::Int);
                self.operations.push(Operation::Query {
                    out,
                    kind: QueryKind::ObjectOtherBattlefieldSubtypeCount,
                    inputs: vec![self.source, subtype_register],
                });
                self.queries_state = true;
                out
            }
            CharacteristicExpression::Add(left, right) => {
                let left = self.lower(left);
                let right = self.lower(right);
                let out = self.next_register(ValueType::Int);
                self.operations
                    .push(Operation::CheckedAdd { out, left, right });
                out
            }
            CharacteristicExpression::Subtract(left, right) => {
                let left = self.lower(left);
                let right = self.lower(right);
                let out = self.next_register(ValueType::Int);
                self.operations
                    .push(Operation::CheckedSubtract { out, left, right });
                out
            }
            CharacteristicExpression::StoredInteger { slot, default } => {
                let slot = self.lower(&CharacteristicExpression::Constant(i64::from(*slot)));
                let default = self.lower(&CharacteristicExpression::Constant(*default));
                let out = self.next_register(ValueType::Int);
                self.operations.push(Operation::Query {
                    out,
                    kind: QueryKind::ObjectStoredInteger,
                    inputs: vec![self.source, slot, default],
                });
                self.queries_state = true;
                out
            }
            CharacteristicExpression::EntryLifePaid => {
                let out = self.next_register(ValueType::Int);
                self.operations.push(Operation::Query {
                    out,
                    kind: QueryKind::ObjectEntryLifePaid,
                    inputs: vec![self.source],
                });
                self.queries_state = true;
                out
            }
        };
        self.registers.insert(expression.clone(), register);
        register
    }

    fn next_register(&self, value_type: ValueType) -> Register {
        Register::new(
            u16::try_from(self.operations.len() + 1).expect("bounded characteristic expression"),
            value_type,
        )
    }
}

pub(crate) fn attacking_forest_count() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
                definitions: crate::CharacteristicValues {
                    values: [
                        Some(CharacteristicExpression::Count(
                            CharacteristicCount::SourceControllerOrAttackingDefenderForests,
                        )),
                        Some(CharacteristicExpression::Count(
                            CharacteristicCount::SourceControllerOrAttackingDefenderForests,
                        )),
                    ],
                    keys: std::marker::PhantomData,
                },
            }),
            vec![crate::AbilityZone::Any],
        ),
        "static.attacking_defender_or_controller_forest_count",
        "continuous.characteristic_defining_power_toughness",
    )
}
