//! What the spell or land that a static play permission allows gets (rules
//! 400.7a, 601.3 and 611.2): an ability or a keyword. It follows the rows of
//! the permission in the same program, so that the ability that states the
//! permission also states the gift.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{Operation, Program, Register, RestrictionKind, ValueType};

use crate::GrantedKeyword;

/// The gift of one permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayGift {
    /// The ability that the permission ability links with
    /// `PLAY_RIDER_LINK_ROLE`, for as long as the permanent exists.
    Ability,
    /// A keyword until end of turn.
    KeywordThisTurn(GrantedKeyword),
}

const ABILITY_FORM: i64 = 1;
const KEYWORD_FORM: i64 = 2;
/// `permission` with a gift. `None` for a program without a final return and
/// for one that states a price or a gift already.
#[must_use]
pub fn with_play_rider(mut permission: Program, gift: PlayGift) -> Option<Program> {
    if !permission.required_capabilities.is_empty() || split_play_rider(&permission).is_some() {
        return None;
    }
    if !matches!(permission.operations.pop(), Some(Operation::Return)) {
        return None;
    }
    let next = u16::try_from(
        permission
            .operations
            .iter()
            .filter(|operation| matches!(operation, Operation::ConstSubtype { .. }))
            .count(),
    )
    .ok()?;
    let (form, value) = match gift {
        PlayGift::Ability => (ABILITY_FORM, 0),
        PlayGift::KeywordThisTurn(keyword) => (KEYWORD_FORM, keyword.runtime_tag()),
    };
    let form_register = Register::new(next, ValueType::Int);
    let value_register = Register::new(next.checked_add(1)?, ValueType::Int);
    permission.operations.extend([
        Operation::ConstInt {
            out: form_register,
            value: form,
        },
        Operation::ConstInt {
            out: value_register,
            value,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::PlayRider,
            inputs: vec![form_register, value_register],
        },
        Operation::Return,
    ]);
    Some(permission)
}

/// The instructions of a permission before its gift, and the gift. `None`
/// for a body that ends with no gift.
pub(crate) fn split_rider_body(body: &[Operation]) -> Option<(&[Operation], PlayGift)> {
    let [
        rows @ ..,
        Operation::ConstInt {
            out: form_register,
            value: form,
        },
        Operation::ConstInt {
            out: value_register,
            value,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::PlayRider,
            inputs: operands,
        },
    ] = body
    else {
        return None;
    };
    if operands.as_slice() != [*form_register, *value_register] {
        return None;
    }
    let gift = match *form {
        ABILITY_FORM if *value == 0 => PlayGift::Ability,
        KEYWORD_FORM => PlayGift::KeywordThisTurn(GrantedKeyword::from_runtime_tag(*value)?),
        _ => return None,
    };
    Some((rows, gift))
}

fn split_play_rider(program: &Program) -> Option<PlayGift> {
    let (Operation::Return, body) = program.operations.split_last()? else {
        return None;
    };
    split_rider_body(body).map(|(_, gift)| gift)
}

/// The gift that a permission program states.
#[must_use]
pub fn decode_play_rider(program: &Program) -> Option<PlayGift> {
    if !crate::has_static_play_permission(program) {
        return None;
    }
    split_play_rider(program)
}
