//! Public contiguous number choices stored on the source object.

use oracle_ir_grammar::model::ir::{
    self, Ability, ChoiceCount, EventSpec, Expr, Instruction, ObjectFilter, ObjectRef, Operand,
    Operation, PlayerRef, PlayerSet, ReplacementActive, ReplacementEvent, TurnPoint, ValueKind,
};

use super::{Lowered, single_operation};
use crate::compiler_stored_integer;

pub(in crate::compiler) fn has_unique_entry(abilities: &[Ability]) -> bool {
    abilities
        .iter()
        .filter(|ability| {
            let mut ability = *ability;
            while let Ability::WithPresentation { ability: inner, .. } = ability {
                ability = inner;
            }
            matches!(
                ability,
                Ability::Replacement {
                    active: ReplacementActive::SourceEntering,
                    event: ReplacementEvent::Enter {
                        objects: ObjectFilter::SameObject(ObjectRef::Source),
                    },
                    body,
                } if range(body).is_some()
            )
        })
        .take(2)
        .count()
        == 1
}

pub(super) fn entry(body: &ir::Program) -> Option<Lowered> {
    let (minimum, maximum) = range(body)?;
    Some(compiler_stored_integer::entry_choice(minimum, maximum))
}

pub(super) fn upkeep(event: &EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: PlayerSet::One(PlayerRef::AbilityController),
        }
    ) {
        return None;
    }
    let [
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (minimum, maximum) = range(body)?;
    Some(compiler_stored_integer::upkeep_choice(minimum, maximum))
}

pub(super) fn characteristics(changes: &[ir::Change]) -> Option<Lowered> {
    let [
        ir::Change::SetBasePowerToughness {
            power: Some(Expr::ChosenNumber),
            toughness: Some(Expr::Subtract(total, chosen)),
        },
    ] = changes
    else {
        return None;
    };
    let (Expr::Constant(total), Expr::ChosenNumber) = (total.as_ref(), chosen.as_ref()) else {
        return None;
    };
    Some(compiler_stored_integer::characteristic_definition(*total))
}

fn range(body: &ir::Program) -> Option<(i64, i64)> {
    let Operation::ChooseValue {
        choosers: PlayerSet::One(PlayerRef::AbilityController),
        kind: ValueKind::Number,
        terms,
    } = single_operation(body)?
    else {
        return None;
    };
    if !matches!(terms.count, ChoiceCount::Exactly(Expr::Constant(1)))
        || !terms.except.is_empty()
        || terms.ordered
        || terms.random
        || terms.secret
        || terms.unchosen
    {
        return None;
    }
    let (Operand::Integer(minimum), rest) = terms.options.split_first()? else {
        return None;
    };
    let maximum = rest.iter().try_fold(*minimum, |previous, option| {
        let Operand::Integer(value) = option else {
            return None;
        };
        (previous.checked_add(1)? == *value).then_some(*value)
    })?;
    Some((*minimum, maximum))
}
