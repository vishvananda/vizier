use vizier_rules::{Operation, RestrictionKind};

use super::{StaticRestriction, StaticRestrictionError, UntapRestrictionSubject};

pub(super) fn decode(
    operations: &[Operation],
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        Operation::ConstInt {
            out: subject_register,
            value: subject,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if *kind != RestrictionKind::DoesNotUntapIfAttackedDuringControllersLastTurn
        || inputs.as_slice() != [*subject_register]
    {
        return None;
    }
    let subject = match *subject {
        1 => UntapRestrictionSubject::SourceIfAttackedDuringControllersLastTurn,
        2 => UntapRestrictionSubject::AttachedObjectIfAttackedDuringControllersLastTurn,
        _ => return Some(Err(StaticRestrictionError)),
    };
    Some(Ok(
        StaticRestriction::DoesNotUntapDuringControllersUntapStep { subject },
    ))
}
