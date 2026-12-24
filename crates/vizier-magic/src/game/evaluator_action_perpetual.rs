//! Read the operands of the perpetual changes of digital cards.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::GrantedKeyword;
use vizier_rules::{ActionKind, PerpetualCharacteristic, Register};

use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, object_set_value,
    subtype_value,
};
use crate::game::perpetual::{Intensified, PerpetualRequest};
use crate::state::GameInt;

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = || EvaluationError::UnsupportedAction(kind);
    let number = |register: &Register| int_value(registers, register.index).map(GameInt::new);
    let (objects, change) = if kind == ActionKind::PerpetualPowerToughness {
        let [objects, power, toughness] = inputs else {
            return Err(unsupported());
        };
        let change = PerpetualRequest::PowerToughness {
            power: number(power)?,
            toughness: number(toughness)?,
        };
        (objects, change)
    } else if kind == ActionKind::PerpetualCharacteristic {
        let [objects, characteristic, value] = inputs else {
            return Err(unsupported());
        };
        let change = PerpetualCharacteristic::from_tag(int_value(registers, characteristic.index)?)
            .and_then(|characteristic| {
                let value = int_value(registers, value.index).ok()?;
                changed(characteristic, value)
            })
            .ok_or_else(unsupported)?;
        (objects, change)
    } else {
        let [objects, operand] = inputs else {
            return Err(unsupported());
        };
        let change = if kind == ActionKind::PerpetualKeyword {
            PerpetualRequest::Keyword(
                GrantedKeyword::from_runtime_tag(int_value(registers, operand.index)?)
                    .ok_or_else(unsupported)?,
            )
        } else if kind == ActionKind::PerpetualCost {
            PerpetualRequest::GenericCost(number(operand)?)
        } else if kind == ActionKind::PerpetualAnyMana {
            PerpetualRequest::AnyManaToCast
        } else if kind == ActionKind::PerpetualSubtype {
            PerpetualRequest::Subtype(subtype_value(registers, operand.index)?.to_owned())
        } else if kind == ActionKind::PerpetualAbility {
            PerpetualRequest::Companion(
                u32::try_from(int_value(registers, operand.index)?).map_err(|_| unsupported())?,
            )
        } else {
            return Err(unsupported());
        };
        (objects, change)
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::PerpetualChange {
            objects: object_set_value(registers, objects.index)?.to_vec(),
            change,
        },
    ));
    Ok(())
}

fn intensify(amount: GameInt, cards: Intensified) -> PerpetualRequest {
    // Intensity only grows.
    PerpetualRequest::Intensify {
        amount: amount.max(GameInt::new(0)),
        cards,
    }
}

/// The change that a characteristic and its value name. `None` is a value
/// that the characteristic cannot take.
fn changed(characteristic: PerpetualCharacteristic, value: i64) -> Option<PerpetualRequest> {
    let mask = || {
        u8::try_from(value)
            .ok()
            .filter(|mask| (1..32).contains(mask))
    };
    let number = GameInt::new(value);
    Some(match characteristic {
        PerpetualCharacteristic::BasePower => PerpetualRequest::BasePower(number),
        PerpetualCharacteristic::BaseToughness => PerpetualRequest::BaseToughness(number),
        PerpetualCharacteristic::AddCardTypes => PerpetualRequest::CardTypes {
            set: false,
            mask: mask()?,
        },
        PerpetualCharacteristic::SetCardTypes => PerpetualRequest::CardTypes {
            set: true,
            mask: mask()?,
        },
        PerpetualCharacteristic::AddColors => PerpetualRequest::Colors {
            set: false,
            mask: mask()?,
        },
        PerpetualCharacteristic::SetColors => PerpetualRequest::Colors {
            set: true,
            mask: mask()?,
        },
        PerpetualCharacteristic::LoseAllAbilities => PerpetualRequest::LoseAllAbilities,
        PerpetualCharacteristic::LoseKeyword => {
            PerpetualRequest::LoseKeyword(GrantedKeyword::from_runtime_tag(value)?)
        }
        PerpetualCharacteristic::Intensify => intensify(number, Intensified::Listed),
        PerpetualCharacteristic::IntensifyNamesakes => intensify(number, Intensified::Namesakes),
        PerpetualCharacteristic::IntensifyChorus => intensify(number, Intensified::Chorus),
    })
}
