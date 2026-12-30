use super::{
    DurationKind, EffectDuration, NumberExpr, NumberVariable, Operation, Register, ValueType,
};

pub(super) fn scalar_register(
    value: &NumberExpr,
    chosen_x: Register,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
) -> Register {
    match value {
        NumberExpr::Constant(value) => {
            let register = Register::new(*next_register, ValueType::Int);
            *next_register = next_register.checked_add(1).expect("scalar register count");
            operations.push(Operation::ConstInt {
                out: register,
                value: *value,
            });
            register
        }
        NumberExpr::Variable(NumberVariable::ChosenX) => chosen_x,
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
            | crate::NumberQuery::ControllerHandCardCount
            | crate::NumberQuery::ControllerCommanderColorCount
            | crate::NumberQuery::ControlledCreatureCount
            | crate::NumberQuery::AdditionalCostObjectPower
            | crate::NumberQuery::GrantingObjectCounterCount(_)
            | crate::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Subtract(_, _) => {
            unreachable!("unsupported pump expressions are rejected before lowering")
        }
    }
}

pub(crate) fn duration_kind(duration: EffectDuration) -> DurationKind {
    match duration {
        EffectDuration::UntilEndOfTurn => DurationKind::UntilEndOfTurn,
        EffectDuration::UntilEndOfCombat => DurationKind::UntilEndOfCombat,
        EffectDuration::WhileSource => DurationKind::WhileSource,
        EffectDuration::WhileSourceRemainsTapped => DurationKind::WhileSourceRemainsTapped,
        EffectDuration::WhileConditions(conditions) => DurationKind::WhileConditions(conditions),
        EffectDuration::UntilNextStep { player, step } => {
            DurationKind::UntilNextStep { player, step }
        }
        EffectDuration::UntilNextTurn { player } => DurationKind::UntilNextTurn { player },
        EffectDuration::Permanent => DurationKind::Permanent,
    }
}

pub(super) fn capture_characteristic_values(
    power_toughness: Option<(i64, i64)>,
    color: Option<crate::ManaColor>,
    next_register: &mut u16,
    operations: &mut Vec<Operation>,
    captures: &mut Vec<vizier_rules::CaptureSpec>,
) {
    use super::{POWER_CAPTURE, TOUGHNESS_CAPTURE};
    use vizier_rules::{CaptureKind, CaptureSpec};
    let values = power_toughness
        .into_iter()
        .flat_map(|(power, toughness)| [(POWER_CAPTURE, power), (TOUGHNESS_CAPTURE, toughness)])
        .chain(color.map(|color| (3, color as i64)));
    let mut pending_values = Vec::new();
    for (tag, value) in values {
        let out = Register::new(*next_register, ValueType::Int);
        *next_register += 1;
        operations.push(Operation::ConstInt { out, value });
        pending_values.push((tag, out));
        captures.push(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
    }
    for (tag, value) in pending_values {
        operations.push(Operation::Capture {
            capture_tag: tag,
            value,
        });
    }
}
