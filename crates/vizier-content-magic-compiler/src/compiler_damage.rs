use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison,
    IntegerDivisionRounding, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{
    DamageLifeGainLimit, EffectRecipient, EffectSpec, SpellEffectSpec, TargetCountCostIncreaseSpec,
    TargetMoveSpec, TargetSpec,
};
use crate::{
    AbilityAst, ManaCostExpr, ManaSymbol, NumberExpr, NumberVariable, TargetSpecPredicate,
    ZoneMoveDestination, ZoneMovePlacement,
};
include!("compiler_damage_hand_and_land.rs");
#[path = "compiler_damage_ashes.rs"]
mod ashes;
#[cfg(feature = "oracle-grammar")]
pub(crate) use ashes::exile_two_then_damage_controller;
#[cfg(test)]
#[path = "compiler_damage_costs_tests.rs"]
mod costs_tests;
#[path = "compiler_damage_dying_exile.rs"]
pub(crate) mod dying_exile;
#[path = "compiler_damage_numbers.rs"]
mod numbers;
#[path = "compiler_damage_numeric.rs"]
mod numeric;
use numbers::{next_int_register, number_expression_register};
#[path = "compiler_damage_power_target.rs"]
pub(crate) mod power_target;
#[path = "compiler_damage_snow.rs"]
mod snow;
#[path = "compiler_damage_validation.rs"]
mod validation;
pub(crate) use validation::validate_ast;
pub(crate) fn divided_damage_components(
    amount: NumberExpr,
    predicate: TargetSpecPredicate,
    life_gain: Option<NumberExpr>,
) -> (Vec<TargetSpec>, Vec<EffectSpec>) {
    let mut targets = vec![TargetSpec {
        count_binding: crate::TargetCountBinding::Fixed,
        minimum: 0,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        predicate,
        distinct: true,
        chooser: crate::TargetChooser::AbilityController,
    }];
    let mut effects = vec![EffectSpec::DividedDamage { amount }];
    if let Some(life_gain) = life_gain {
        targets.push(TargetSpec {
            count_binding: crate::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::OpponentPlayer,
            distinct: true,
            chooser: crate::TargetChooser::AbilityController,
        });
        effects.push(EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: life_gain,
            recipient: EffectRecipient::Target,
        }));
    }
    (targets, effects)
}
pub(super) fn variable_mana_damage_life_gain(
    variable_mana_requirement: crate::ManaKindSet,
    limit: DamageLifeGainLimit,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::Any,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::GainLifeEqualToDamageDealt {
                    recipient: EffectRecipient::AbilityController,
                    limit,
                },
            ],
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: Some(variable_mana_requirement),
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.ordered_effects",
        "effects.ordered",
    )
}
pub(crate) fn destruction_count_damage(subtype: &str) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![TargetSpec {
                count_binding: crate::TargetCountBinding::ExactlyChosenX,
                minimum: 0,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                predicate: TargetSpecPredicate::PermanentSubtype(subtype.to_owned()),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            target_count_cost_increase: None,
            mode_choice: None,
            effects: vec![EffectSpec::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount],
            duration: None,
            casting_restriction: None,
            variable_mana_requirement: None,
            variable_maximum: None,
            variable_definition: None,
            resolution_payment: None,
            resolution_sacrifice: None,
            resolution_object_choice: None,
        }),
        "spell.ordered_effects",
        "effects.ordered",
    )
}
pub(crate) fn evenly_divided_damage(
    cost: ManaCostExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::SpellEffects(SpellEffectSpec {
            additional_costs: Vec::new(),
            targets: vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 0,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                predicate: TargetSpecPredicate::Any,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            target_count_cost_increase: Some(TargetCountCostIncreaseSpec {
                free_targets: 1,
                cost,
            }),
            mode_choice: None,
            effects: vec![EffectSpec::EvenlyDividedDamage {
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipients: crate::EvenlyDividedDamageRecipients::LegalTargets,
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
        "damage.chosen_x_divided_evenly",
        "damage.even_division",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    if matches!(
        effect,
        EffectSpec::EvenlyDividedDamage {
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipients: crate::EvenlyDividedDamageRecipients::LegalTargets,
        }
    ) {
        return Some(evenly_divided_damage_program());
    }
    None
}

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if let Some(program) = snow::lower_conditional_mass_damage(spec) {
        return Some(program);
    }
    if let Some(program) = lower_controlled_basic_land_damage(spec) {
        return Some(program);
    }
    if let [target_spec] = spec.targets.as_slice()
        && target_spec.minimum == 1
        && target_spec.maximum == 1
        && target_spec.distinct
        && target_spec.predicate == TargetSpecPredicate::Player
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::RevealTargetHandAndDealDamageForWhiteCards]
        )
    {
        return Some(target_hand_white_damage_program());
    }
    if let Some(program) = ashes::lower_effects(spec) {
        return Some(program);
    }
    if let Some(program) = power_target::lower(spec) {
        return Some(program);
    }
    if let [target_spec] = spec.targets.as_slice()
        && target_spec.minimum == 1
        && target_spec.maximum == 1
        && target_spec.distinct
        && matches!(
            spec.effects.as_slice(),
            [
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::Star),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::Star),
                    recipient: EffectRecipient::Source,
                })
            ]
        )
    {
        return Some(targeted_power_exchange_program());
    }
    if spec.targets.len() > 1
        && spec
            .targets
            .iter()
            .all(|target| target.minimum == 1 && target.maximum == 1 && target.distinct)
        && let [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
        ] = spec.effects.as_slice()
    {
        return Some(crate::compiler_effects::multi_targeted_damage(
            *amount,
            u32::try_from(spec.targets.len()).ok()?,
        ));
    }
    if let Some(program) = lower_divided_damage(spec) {
        return Some(program);
    }
    if let Some(program) = lower_half_chosen_x_damage(spec) {
        return Some(program);
    }
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::Target,
        }),
        EffectSpec::CantBeRegeneratedUntilEndOfTurn,
    ] = spec.effects.as_slice()
        && target_spec.minimum == 1
        && target_spec.maximum == 1
        && target_spec.distinct
    {
        return Some(
            crate::compiler_effects::targeted_damage_with_regeneration_prohibition(*amount),
        );
    }
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(damage_amount),
            recipient: EffectRecipient::Target,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(life_amount),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
        && target_spec.minimum == 1
        && target_spec.maximum == 1
        && target_spec.distinct
    {
        return Some(crate::compiler_effects::targeted_damage_and_life_gain(
            *damage_amount,
            *life_amount,
        ));
    }
    if let Some(program) = dying_exile::lower(spec) {
        return Some(program);
    }
    if let Some(program) = numeric::lower(&spec.effects, target_spec) {
        return Some(program);
    }
    if let Some(program) = numeric::lower_simple_target_damage(&spec.effects, target_spec) {
        return Some(program);
    }
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount]
    ) {
        return (target_spec.maximum <= MAXIMUM_BOUNDED_ITEMS && target_spec.distinct)
            .then(|| destruction_count_damage_program(target_spec.maximum));
    }
    if target_spec.minimum != 1 || target_spec.maximum != 1 || !target_spec.distinct {
        return None;
    }
    if matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: EffectRecipient::Target,
            }),
            EffectSpec::GainLifeEqualToDamageDealt {
                recipient: EffectRecipient::AbilityController,
                ..
            },
        ]
    ) {
        return Some(damage_result_life_gain_program());
    }
    None
}

fn lower_half_chosen_x_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let activation = spec.activation.as_ref()?;
    if activation.mana_cost.as_ref()?.symbols != [ManaSymbol::Variable] {
        return None;
    }
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || target_spec.predicate != TargetSpecPredicate::Any
    {
        return None;
    }
    if !matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: EffectRecipient::Target,
            }),
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: EffectRecipient::AbilityController,
            })
        ]
    ) {
        return None;
    }
    Some(half_chosen_x_damage_program())
}

fn half_chosen_x_damage_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let chosen_x = Register::new(2, ValueType::Int);
    let divisor = Register::new(3, ValueType::Int);
    let rounded_down = Register::new(4, ValueType::Int);
    let rounded_up = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller, chosen_x],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: divisor,
                value: 2,
            },
            Operation::CheckedDivide {
                out: rounded_down,
                dividend: chosen_x,
                divisor,
                rounding: IntegerDivisionRounding::Floor,
            },
            Operation::CheckedDivide {
                out: rounded_up,
                dividend: chosen_x,
                divisor,
                rounding: IntegerDivisionRounding::Ceiling,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, rounded_down],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![controller, rounded_up],
            },
            Operation::Return,
        ],
    }
}

fn targeted_power_exchange_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let source_target = Register::new(2, ValueType::Target);
    let source_power = Register::new(3, ValueType::Int);
    let target_power = Register::new(4, ValueType::Int);
    let target_object = Register::new(5, ValueType::Object);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, target],
        captures: vec![vizier_rules::CaptureSpec {
            tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::Query {
                out: source_power,
                kind: QueryKind::ObjectPower,
                inputs: vec![source],
            },
            Operation::Capture {
                capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                value: source,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, source_power],
            },
            Operation::Query {
                out: target_power,
                kind: QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_object,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::Capture {
                capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                value: target_object,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![source_target, target_power],
            },
            Operation::Return,
        ],
    }
}

fn lower_divided_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let divided = spec.effects.iter().find_map(|effect| match effect {
        EffectSpec::DividedDamage { amount } => Some(amount),
        _ => None,
    })?;
    let damage_target = spec.targets.first()?;
    if damage_target.minimum != 0
        || damage_target.maximum != MAXIMUM_BOUNDED_ITEMS
        || !damage_target.distinct
    {
        return None;
    }
    let life_gain = match spec.effects.as_slice() {
        [EffectSpec::DividedDamage { .. }] => None,
        [
            EffectSpec::DividedDamage { .. },
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount,
                recipient: EffectRecipient::Target,
            }),
        ] => {
            let target = spec.targets.get(1)?;
            if target.minimum != 1
                || target.maximum != 1
                || !target.distinct
                || target.predicate != TargetSpecPredicate::OpponentPlayer
            {
                return None;
            }
            Some(amount)
        }
        _ => return None,
    };
    let ability = Register::new(0, ValueType::Ability);
    let chosen_x = Register::new(1, ValueType::Int);
    let mut next_register = 2;
    let mut parameters = vec![ability];
    let mut operations = Vec::new();
    let amount = number_expression_register(
        divided,
        chosen_x,
        &mut next_register,
        &mut operations,
        &mut parameters,
    )?;
    let targets = next_int_register(&mut next_register, ValueType::TargetSet);
    let group = next_int_register(&mut next_register, ValueType::Int);
    let target = next_int_register(&mut next_register, ValueType::Target);
    operations.push(Operation::ConstInt {
        out: group,
        value: 1,
    });
    operations.extend([
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, group],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![Operation::ForEach {
                collection: targets,
                item: target,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, ability, group, amount],
                }],
            }],
        },
    ]);
    if let Some(life_gain) = life_gain {
        let life_amount = number_expression_register(
            life_gain,
            chosen_x,
            &mut next_register,
            &mut operations,
            &mut parameters,
        )?;
        let life_group = next_int_register(&mut next_register, ValueType::Int);
        let life_targets = next_int_register(&mut next_register, ValueType::TargetSet);
        let life_target = next_int_register(&mut next_register, ValueType::Target);
        let player = next_int_register(&mut next_register, ValueType::Player);
        operations.push(Operation::ConstInt {
            out: life_group,
            value: 2,
        });
        operations.push(Operation::Select {
            out: life_targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, life_group],
            maximum: 1,
        });
        operations.push(Operation::ForEach {
            collection: life_targets,
            item: life_target,
            maximum: 1,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: player,
                    kind: QueryKind::TargetController,
                    inputs: vec![life_target],
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, life_amount],
                },
            ],
        });
    }
    operations.push(Operation::Return);
    let mut required_capabilities =
        BTreeSet::from([Capability::CandidateSelection, Capability::DamageProposal]);
    if life_gain.is_some() {
        required_capabilities.insert(Capability::LifeChangeProposal);
        required_capabilities.insert(Capability::StateQuery);
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

/// Chosen-X damage to one target that a creature recipient cannot have
/// prevented or redirected away.
fn unpreventable_creature_damage_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let action = ActionKind::DealTargetDamageUnpreventableIfCreature;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn destruction_count_damage_program(maximum: u16) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let action = ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![targets],
                continuation_slot: None,
                item_bound: maximum,
            },
            Operation::Return,
        ],
    }
}

/// The mana kind that also caps life this ability gains from its own damage.
pub(super) fn variable_mana_life_gain_bound(spec: &crate::AbilitySpec) -> Option<crate::ManaKind> {
    spec.effects.iter().find_map(|effect| match effect {
        EffectSpec::GainLifeEqualToDamageDealt {
            limit: DamageLifeGainLimit::DamagedRecipientAndManaSpentOnVariable(spent),
            ..
        } => Some(*spent),
        _ => None,
    })
}

fn damage_result_life_gain_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let player = Register::new(2, ValueType::Player);
    let result = Register::new(3, ValueType::DamageResult);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient),
        ]),
        operations: vec![
            Operation::ProposeEventWithResult {
                out: result,
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ApplyAction {
                kind: ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
                inputs: vec![player, result, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn evenly_divided_damage_program() -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let amount = Register::new(1, ValueType::Int);
    let targets = Register::new(2, ValueType::TargetSet);
    let target_count = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let has_targets = Register::new(5, ValueType::Bool);
    let share = Register::new(6, ValueType::Int);
    let target = Register::new(7, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: target_count,
                kind: QueryKind::TargetSetSize,
                inputs: vec![targets],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: has_targets,
                left: target_count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: has_targets,
                then_operations: vec![
                    Operation::CheckedDivide {
                        out: share,
                        dividend: amount,
                        divisor: target_count,
                        rounding: IntegerDivisionRounding::Floor,
                    },
                    Operation::Simultaneous {
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                        operations: vec![Operation::ForEach {
                            collection: targets,
                            item: target,
                            maximum: MAXIMUM_BOUNDED_ITEMS,
                            authority: IterationAuthority::FiniteCollection,
                            operations: vec![Operation::ProposeEvent {
                                kind: ProposalKind::Damage,
                                inputs: vec![target, share],
                            }],
                        }],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) fn assert_incinerate_compiles_to_damage_and_regeneration_prohibition() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let incinerate = crate::compile_oracle_fixture(
        r#"{"oracle_id":"d8fd7a34-8418-4e98-b79b-119c4348c667","name":"Incinerate","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Incinerate deals 3 damage to any target. A creature dealt damage this way can't be regenerated this turn.","colors":["R"],"keywords":[]}"#,
        &ruleset,
    )
    .expect("targeted damage with regeneration prohibition");
    assert_eq!(
        incinerate.abilities[0].spec.effects,
        vec![
            crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: crate::NumberExpr::Constant(3),
                recipient: crate::EffectRecipient::Target,
            }),
            crate::EffectSpec::CantBeRegeneratedUntilEndOfTurn,
        ]
    );
    assert!(incinerate.abilities[0].continuous_programs.is_empty());
    assert!(
        incinerate.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Select {
                        selector: vizier_rules::SelectorKind::ObjectsDealtDamage,
                        ..
                    }
                )
            })
    );
}

#[cfg(test)]
mod tests {
    use vizier_rules::Operation;

    use super::*;

    #[test]
    fn chosen_x_damage_and_exile_compiles_for_arbitrary_source_name() {
        dying_exile::assert_foundation();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000208","name":"Generic Banishment","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"Generic Banishment deals X damage to any target. If it's a creature, it can't be regenerated this turn, and if it would die this turn, exile it instead.","colors":["R"],"keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("damage-and-exile spell");
        let AbilityAst::SpellEffects(spell) = &compiled.abilities[0].ast else {
            panic!("damage-and-exile should use generic ordered spell effects")
        };
        assert_eq!(
            spell.effects,
            vec![
                EffectSpec::CreateDyingCreatureExileReplacement {
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::CantBeRegeneratedUntilEndOfTurn,
            ]
        );
        let operations = &compiled.abilities[0].program.operations;
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CreateDyingCreatureExileReplacement,
                ..
            }
        )));
        assert!(operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )));
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
        crate::compiler_target_prevention::assert_warning_compiles_to_targeted_combat_prevention();
        activated_half_x_damage_uses_floor_and_ceiling_without_card_identity();
        crate::compiler::assert_goblin_grenade_compiles_and_renders();
    }

    fn activated_half_x_damage_uses_floor_and_ceiling_without_card_identity() {
        let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000227","name":"Generic Banshee","layout":"normal","mana_cost":"{3}{B}{B}","type_line":"Creature — Spirit","oracle_text":"{X}, {T}: This creature deals half X damage, rounded down, to any target, and half X damage, rounded up, to you.","power":"0","toughness":"1"}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("activated half-X damage");
        let ability = compiled.abilities.first().expect("activated ability");
        assert_eq!(
            ability.mechanic_id,
            "damage.half_chosen_x_target_and_controller"
        );
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::CheckedDivide {
                rounding: vizier_rules::IntegerDivisionRounding::Floor,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            Operation::CheckedDivide {
                rounding: vizier_rules::IntegerDivisionRounding::Ceiling,
                ..
            }
        )));
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::AbilityController,
                })
            ]
        ));
    }

    #[test]
    fn black_x_damage_and_life_gain_requires_its_linked_restriction() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let complete = r#"{"oracle_id":"00000000-0000-4000-8000-000000000224","name":"Generic Siphon","layout":"normal","mana_cost":"{X}{1}{B}","type_line":"Sorcery","oracle_text":"Spend only black mana on X.\nGeneric Siphon deals X damage to any target. You gain life equal to the damage dealt, but not more life than the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness."}"#;
        let compiled =
            crate::compile_oracle_fixture(complete, &ruleset).expect("linked damage spell");
        assert_eq!(compiled.abilities.len(), 1);
        assert_eq!(
            compiled.abilities[0].spec.variable_mana_requirement,
            Some(crate::ManaKindSet::singleton(crate::ManaKind::Black))
        );
        let AbilityAst::SpellEffects(spell) = &compiled.abilities[0].ast else {
            panic!("linked damage spell should use generic ordered effects")
        };
        assert_eq!(
            spell.effects,
            vec![
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Variable(NumberVariable::ChosenX),
                    recipient: EffectRecipient::Target,
                }),
                EffectSpec::GainLifeEqualToDamageDealt {
                    recipient: EffectRecipient::AbilityController,
                    limit: DamageLifeGainLimit::DamagedRecipientBeforeDamage,
                },
            ]
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ProposeEventWithResult {
                        kind: ProposalKind::Damage,
                        ..
                    }
                ))
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
                        ..
                    }
                ))
        );
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );

        let mixed_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000226","name":"Generic Soul Burn","layout":"normal","mana_cost":"{X}{B}{R}","type_line":"Sorcery","oracle_text":"Spend only black and/or red mana on X.\nGeneric Soul Burn deals X damage to any target. You gain life equal to the damage dealt, but not more than the amount of {B} spent on X, the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness."}"#;
        let mixed = crate::compile_oracle_fixture(
            mixed_source,
            &crate::default_ruleset().expect("ruleset"),
        )
        .expect("mixed-mana damage spell");
        let mixed_ability = &mixed.abilities[0];
        assert_eq!(
            mixed_ability.spec.variable_mana_requirement,
            Some(crate::ManaKindSet::from_kinds([
                crate::ManaKind::Black,
                crate::ManaKind::Red,
            ]))
        );
        assert!(matches!(
            mixed_ability.spec.effects.as_slice(),
            [
                EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { .. }),
                EffectSpec::GainLifeEqualToDamageDealt {
                    limit: DamageLifeGainLimit::DamagedRecipientAndManaSpentOnVariable(
                        crate::ManaKind::Black,
                    ),
                    ..
                }
            ]
        ));
        assert_eq!(
            crate::compiler_damage::variable_mana_life_gain_bound(&mixed_ability.spec),
            Some(crate::ManaKind::Black)
        );
        assert_eq!(
            mixed_ability.program.operations, compiled.abilities[0].program.operations,
            "the extra bound is an ability fact, not a second program shape"
        );

        let incomplete = r#"{"oracle_id":"00000000-0000-4000-8000-000000000225","name":"Generic Siphon","layout":"normal","mana_cost":"{X}{1}{B}","type_line":"Sorcery","oracle_text":"Generic Siphon deals X damage to any target. You gain life equal to the damage dealt, but not more than the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness."}"#;
        assert!(crate::compile_oracle_fixture(incomplete, &ruleset).is_err());
    }

    fn assert_chosen_division_spells_compile_and_verify() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (oracle_id, name, mana_cost, type_line, oracle_text) in [
            (
                "025939a0-424a-41bf-8fc9-2ef9ea5485f7",
                "Fire Covenant",
                "{1}{B}{R}",
                "Instant",
                "As an additional cost to cast this spell, pay X life.\nFire Covenant deals X damage divided as you choose among any number of target creatures.",
            ),
            (
                "333809cb-e196-45f2-8a67-31374438e56e",
                "Fiery Justice",
                "{R}{G}{W}",
                "Sorcery",
                "Fiery Justice deals 5 damage divided as you choose among any number of targets. Target opponent gains 5 life.",
            ),
            (
                "d2110083-b30f-43f1-9352-7536f5e19d3c",
                "Meteor Shower",
                "{X}{X}{R}",
                "Sorcery",
                "Meteor Shower deals X plus 1 damage divided as you choose among any number of targets.",
            ),
        ] {
            let oracle_text = oracle_text.replace('\n', "\\n");
            let source = format!(
                r#"{{"oracle_id":"{oracle_id}","name":"{name}","layout":"normal","mana_cost":"{mana_cost}","type_line":"{type_line}","oracle_text":"{oracle_text}"}}"#
            );
            let compiled = crate::compile_oracle_fixture(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{name} should compile: {error:?}"));
            assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
            assert!(matches!(
                compiled.abilities[0].spec.effects.first(),
                Some(EffectSpec::DividedDamage { .. })
            ));
        }
        assert_chosen_division_reads_its_own_numbers();
    }

    /// The clause's numbers come from the Oracle text, not from the cards that
    /// first needed them.
    fn assert_chosen_division_reads_its_own_numbers() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let summed = r#"{"oracle_id":"00000000-0000-4000-8000-000000000152","name":"Generic Shower","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"Generic Shower deals X plus 3 damage divided as you choose among any number of targets."}"#;
        let compiled = crate::compile_oracle_fixture(summed, &ruleset).expect("summed division");
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [EffectSpec::DividedDamage {
                amount: NumberExpr::Add(left, right),
            }] if **left == NumberExpr::Variable(NumberVariable::ChosenX)
                && **right == NumberExpr::Constant(3)
        ));

        let life = r#"{"oracle_id":"00000000-0000-4000-8000-000000000153","name":"Generic Recompense","layout":"normal","mana_cost":"{R}{G}{W}","type_line":"Sorcery","oracle_text":"Generic Recompense deals 4 damage divided as you choose among any number of targets. Target opponent gains 2 life."}"#;
        let compiled =
            crate::compile_oracle_fixture(life, &ruleset).expect("division with life gain");
        assert!(matches!(
            compiled.abilities[0].spec.effects.as_slice(),
            [
                EffectSpec::DividedDamage {
                    amount: NumberExpr::Constant(4),
                },
                EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                    amount: NumberExpr::Constant(2),
                    recipient: EffectRecipient::Target,
                }),
            ]
        ));

        let paid = r#"{"oracle_id":"00000000-0000-4000-8000-000000000154","name":"Generic Covenant","layout":"normal","mana_cost":"{1}{B}{R}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, pay 2 life.\nGeneric Covenant deals 2 damage divided as you choose among any number of target creatures."}"#;
        let compiled = crate::compile_oracle_fixture(paid, &ruleset).expect("constant life cost");
        assert_eq!(
            compiled.abilities[0].spec.additional_costs,
            vec![crate::AdditionalCostSpec::PayLife(NumberExpr::Constant(2))]
        );
    }

    #[test]
    fn evenly_divided_damage_composes_target_count_cost() {
        costs_tests::assert_assigned_x_damage_oracle_sources_compile();
        costs_tests::assert_x_damage_cards_keep_their_additional_costs_in_the_typed_ability();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000145","name":"Generic Division","layout":"normal","mana_cost":"{X}{R}","type_line":"Sorcery","oracle_text":"This spell costs {1} more to cast for each target beyond the first.\nGeneric Division deals X damage divided evenly, rounded down, among any number of targets.","colors":["R"],"keywords":[]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
                .expect("evenly divided damage");
        assert!(matches!(
            &compiled.abilities[0].ast,
            AbilityAst::SpellEffects(spell)
                if matches!(spell.effects.as_slice(), [EffectSpec::EvenlyDividedDamage { .. }])
                    && spell.target_count_cost_increase.is_some()
        ));
        let program = &compiled.abilities[0].program;
        assert_eq!(
            program
                .parameters
                .iter()
                .map(|parameter| parameter.value_type)
                .collect::<Vec<_>>(),
            vec![ValueType::Ability, ValueType::Int]
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::LegalTargets,
                ..
            }
        )));
        assert!(
            program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
        assert_chosen_division_spells_compile_and_verify();
        crate::compiler_triggered_divided_damage::tests::links_optional_artifact_sacrifice_to_triggered_divided_damage();
        crate::compiler_triggered_entry_divided_damage::tests::compiles_entry_divided_damage_as_a_trigger();
    }

    #[test]
    fn mountain_destruction_damage_parses_without_source_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"4c15889e-3172-413b-b805-a2b7ad05f636","name":"Generic Landslide","layout":"normal","mana_cost":"{X}{U}{U}{U}","type_line":"Sorcery","oracle_text":"Destroy X target Mountains. Generic Landslide deals damage to each creature and each player equal to the number of Mountains put into a graveyard this way."}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("mountain damage");
        let AbilityAst::SpellEffects(spec) = &compiled.abilities[0].ast else {
            panic!("mountain destruction damage should use ordinary spell effects")
        };
        assert_eq!(
            spec.effects,
            vec![EffectSpec::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount]
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| {
                    matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount,
                    ..
                }
            )
                })
        );
        assert!(
            compiled.abilities[0]
                .program
                .operations
                .iter()
                .all(|operation| !matches!(operation, Operation::NativeCall { .. }))
        );
        assert_eq!(compiled.abilities.len(), 1);
    }
}
