use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

use crate::{ManaColor, MassDamageSelector, NumberExpr, NumberVariable};

pub(super) fn basic_land_colors(subtypes: &[String]) -> Vec<ManaColor> {
    [
        ("Plains", ManaColor::White),
        ("Island", ManaColor::Blue),
        ("Swamp", ManaColor::Black),
        ("Mountain", ManaColor::Red),
        ("Forest", ManaColor::Green),
    ]
    .into_iter()
    .filter_map(|(subtype, color)| {
        subtypes
            .iter()
            .any(|value| value == subtype)
            .then_some(color)
    })
    .collect()
}

pub(super) fn parse_color(value: &str) -> Option<ManaColor> {
    match value {
        "W" => Some(ManaColor::White),
        "U" => Some(ManaColor::Blue),
        "B" => Some(ManaColor::Black),
        "R" => Some(ManaColor::Red),
        "G" => Some(ManaColor::Green),
        "C" => Some(ManaColor::Colorless),
        _ => None,
    }
}

pub(super) fn targeted_draw(count_value: &NumberExpr, validate_target: bool) -> Program {
    if *count_value == NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower) {
        let mut program = vizier_content_text::draw_program(
            vizier_content_text::IntegerOperand::Constant(0),
            validate_target.then_some(1),
        );
        replace_count_with_paid_power(&mut program, usize::from(validate_target));
        return program;
    }
    let amount = match count_value {
        NumberExpr::Constant(value) => vizier_content_text::IntegerOperand::Constant(*value),
        NumberExpr::Variable(NumberVariable::ChosenX) => {
            vizier_content_text::IntegerOperand::Parameter
        }
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Add(_, _)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => {
            unreachable!("unsupported draw expressions are rejected before lowering")
        }
    };
    vizier_content_text::draw_program(amount, validate_target.then_some(1))
}

/// Replace an announced count with the nonnegative power of the paid object.
/// Resolution binds the object register from the existing ordered cost receipt.
pub(super) fn replace_count_with_paid_power(program: &mut Program, index: usize) {
    let Operation::ConstInt { out: amount, .. } = program.operations[index] else {
        unreachable!("constant count instruction")
    };
    let paid = Register::new(2, ValueType::Object);
    let power = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    program.parameters.push(paid);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations.splice(
        index..=index,
        [
            Operation::Query {
                out: power,
                kind: vizier_rules::QueryKind::ObjectPower,
                inputs: vec![paid],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: power,
                right: zero,
            },
        ],
    );
}

pub(super) fn player_draw_trigger(count: u32) -> Program {
    let mut program = targeted_draw(&NumberExpr::Constant(i64::from(count)), false);
    program.kind = ProgramKind::TriggerResolution;
    program
}

pub(super) fn targeted_life_gain(amount_value: &NumberExpr) -> Program {
    life_gain(amount_value, true)
}

fn life_gain(amount_value: &NumberExpr, validate_target: bool) -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    if !validate_target {
        parameters.push(Register::new(2, ValueType::Ability));
    }
    if validate_target {
        operations.push(Operation::ValidateTarget {
            target: player,
            target_spec: 1,
        });
    }
    let operand = match amount_value {
        NumberExpr::Constant(value) => vizier_content_text::IntegerOperand::Constant(*value),
        NumberExpr::Variable(NumberVariable::ChosenX) => {
            parameters.push(amount);
            vizier_content_text::IntegerOperand::Parameter
        }
        NumberExpr::Variable(
            NumberVariable::Star
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        )
        | NumberExpr::Add(_, _)
        | NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | crate::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | crate::NumberQuery::ControlledPermanentColorCount
            | crate::NumberQuery::SelectedManaSymbols { .. }
            | crate::NumberQuery::ControlledBasicLandTypeCount
            | crate::NumberQuery::GraveyardCardTypeCount(_)
            | crate::NumberQuery::TimesKicked(_)
            | crate::NumberQuery::ControllerOpponentsAttackedThisCombat
            | crate::NumberQuery::ControllerAttackingCreatureCount
            | crate::NumberQuery::ControlledColoredCreaturesCount(_)
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => {
            unreachable!("unsupported life-gain expressions are rejected before lowering")
        }
    };
    operations.extend(vizier_content_text::life_change_operations(
        player, amount, operand,
    ));
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: if validate_target {
            BTreeSet::from([Capability::TargetValidation, Capability::LifeChangeProposal])
        } else {
            BTreeSet::from([Capability::LifeChangeProposal])
        },
        operations,
    }
}

pub(super) fn controller_life_gain(amount_value: &NumberExpr) -> Program {
    life_gain(amount_value, false)
}

pub(super) fn object_value_change(
    recipient: crate::EffectRecipient,
    value: crate::ObjectNumericValue,
    proposal: ProposalKind,
    divisor: u32,
) -> Option<Program> {
    if divisor == 0 || !matches!(proposal, ProposalKind::Damage | ProposalKind::LifeChange) {
        return None;
    }
    let object = Register::new(0, ValueType::Object);
    let recipient = Register::new(
        1,
        match recipient {
            crate::EffectRecipient::Target => ValueType::Target,
            crate::EffectRecipient::AbilityController => ValueType::Player,
            _ => return None,
        },
    );
    let amount = Register::new(2, ValueType::Int);
    let mut capabilities = BTreeSet::from([
        Capability::StateQuery,
        match proposal {
            ProposalKind::Damage => Capability::DamageProposal,
            _ => Capability::LifeChangeProposal,
        },
    ]);
    let mut operations = Vec::new();
    if recipient.value_type == ValueType::Target {
        capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target: recipient,
            target_spec: 1,
        });
    }
    operations.push(Operation::Query {
        out: amount,
        kind: match value {
            crate::ObjectNumericValue::Power => vizier_rules::QueryKind::ObjectPower,
            crate::ObjectNumericValue::Toughness => vizier_rules::QueryKind::ObjectToughness,
            crate::ObjectNumericValue::ManaValue => vizier_rules::QueryKind::ObjectManaValue,
        },
        inputs: vec![object],
    });
    let amount = if divisor == 1 {
        amount
    } else {
        let denominator = Register::new(3, ValueType::Int);
        let quotient = Register::new(4, ValueType::Int);
        operations.push(Operation::ConstInt {
            out: denominator,
            value: i64::from(divisor),
        });
        operations.push(Operation::CheckedDivide {
            out: quotient,
            dividend: amount,
            divisor: denominator,
            rounding: vizier_rules::IntegerDivisionRounding::Floor,
        });
        quotient
    };
    let amount = if proposal == ProposalKind::Damage {
        let zero = Register::new(5, ValueType::Int);
        let nonnegative = Register::new(6, ValueType::Int);
        operations.push(Operation::ConstInt {
            out: zero,
            value: 0,
        });
        operations.push(Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left: amount,
            right: zero,
        });
        nonnegative
    } else {
        amount
    };
    operations.extend([
        Operation::ProposeEvent {
            kind: proposal,
            inputs: vec![recipient, amount],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, recipient],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}

pub(super) use vizier_content_magic::mass_damage_program::{
    program as mass_damage, selected_program as selected_mass_damage,
};

pub(super) fn conditional_mass_damage(
    normal_amount: &NumberExpr,
    upgraded_amount: &NumberExpr,
    selector: &MassDamageSelector,
) -> Program {
    let player = Register::new(30, ValueType::Player);
    let condition = Register::new(31, ValueType::Bool);
    let normal = mass_damage(normal_amount, selector);
    let upgraded = mass_damage(upgraded_amount, selector);
    let mut required_capabilities = normal.required_capabilities;
    required_capabilities.extend(upgraded.required_capabilities);
    required_capabilities.insert(Capability::StateQuery);
    let mut normal_operations = normal.operations;
    let mut upgraded_operations = upgraded.operations;
    assert!(matches!(normal_operations.pop(), Some(Operation::Return)));
    assert!(matches!(upgraded_operations.pop(), Some(Operation::Return)));
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities,
        operations: vec![
            Operation::Query {
                out: condition,
                kind: vizier_rules::QueryKind::PlayerControlsSnowSwamp,
                inputs: vec![player],
            },
            Operation::If {
                condition,
                then_operations: upgraded_operations,
                else_operations: normal_operations,
            },
            Operation::Return,
        ],
    }
}

// Magic treats a negative calculated damage amount as zero (CR 107.1b).
