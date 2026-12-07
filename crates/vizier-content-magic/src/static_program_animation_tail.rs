fn decode_animate_basic_land(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: power_register,
            value: power,
        },
        Operation::ConstInt {
            out: toughness_register,
            value: toughness,
        },
        Operation::ConstInt {
            out: color_register,
            value: color,
        },
        Operation::EmitContribution {
            kind: ContributionKind::Animate,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if inputs.as_slice() != [*power_register, *toughness_register, *color_register] {
        return Err(StaticProgramError);
    }
    let color = match *color {
        -1 => None,
        value => Some(protection_color(value)?),
    };
    Ok(Some(StaticOperation::AnimateBasicLand {
        power: *power,
        toughness: *toughness,
        color,
    }))
}
fn decode_attachment_combat_operation(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let operation = match *kind {
        RestrictionKind::BlockableOnlyByWalls => StaticOperation::BlockableOnlyByWalls,
        RestrictionKind::MustBeBlockedIfAble => StaticOperation::MustBeBlockedIfAble,
        RestrictionKind::MustBeBlockedByAllAble => StaticOperation::MustBeBlockedByAllAble,
        RestrictionKind::MustBeBlockedByAllFlying => StaticOperation::MustBeBlockedByAllFlying,
        RestrictionKind::CanAttackAsThoughNoDefender => {
            StaticOperation::CanAttackAsThoughNoDefender
        }
        RestrictionKind::CanAttackAsThoughHaste => StaticOperation::CanAttackAsThoughHaste,
        RestrictionKind::CantAttackUnlessControllerSacrificesLand => {
            StaticOperation::CantAttackUnlessControllerSacrificesLand
        }
        RestrictionKind::CanAttackAsThoughHasteUnlessEnteredThisTurn => {
            StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn
        }
        _ => return Ok(None),
    };
    inputs
        .is_empty()
        .then_some(Some(operation))
        .ok_or(StaticProgramError)
}
