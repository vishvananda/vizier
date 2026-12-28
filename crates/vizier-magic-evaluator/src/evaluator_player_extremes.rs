//! One number over several players, and over what each of them controls.
//!
//! The players are those of the game, so a read visits a bounded ring. A
//! group read makes one pass over its selection.

use std::collections::BTreeMap;

use vizier_rules::{ObjectReduction, PlayerMeasure, PlayerScope, QueryKind, Register};

use crate::state::TargetRef;

use super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value, object_set_value,
    player_value,
};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    let missing = || EvaluationError::MissingStateQuery(kind);
    let value = match (kind, inputs) {
        (QueryKind::PlayerExtreme, [reference, scope, measure, reduction]) => {
            let reference = player_value(registers, reference.index)?;
            let scope = tag(registers, *scope)?
                .and_then(PlayerScope::from_tag)
                .ok_or_else(missing)?;
            let measure = tag(registers, *measure)?
                .and_then(PlayerMeasure::from_tag)
                .ok_or_else(missing)?;
            let reduction = tag(registers, *reduction)?
                .and_then(ObjectReduction::from_tag)
                .ok_or_else(missing)?;
            let players = queries
                .players_in_scope(reference, scope)
                .ok_or_else(missing)?;
            let values = players
                .into_iter()
                .map(|player| queries.player_measure(player, measure))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(missing)?;
            reduce(&values, reduction).ok_or_else(missing)?
        }
        (QueryKind::PlayerCounterExtreme, [reference, scope, counter, reduction]) => {
            let reference = player_value(registers, reference.index)?;
            let scope = tag(registers, *scope)?
                .and_then(PlayerScope::from_tag)
                .ok_or_else(missing)?;
            let counter = int_value(registers, counter.index)?;
            let reduction = tag(registers, *reduction)?
                .and_then(ObjectReduction::from_tag)
                .ok_or_else(missing)?;
            let values = queries
                .players_in_scope(reference, scope)
                .ok_or_else(missing)?
                .into_iter()
                .map(|player| queries.object_counter_count(&TargetRef::Player(player), counter))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(missing)?;
            reduce(&values, reduction).ok_or_else(missing)?
        }
        (QueryKind::PlayerGroupExtreme, [objects, reference, scope, reduction]) => {
            let reference = player_value(registers, reference.index)?;
            let scope = tag(registers, *scope)?
                .and_then(PlayerScope::from_tag)
                .ok_or_else(missing)?;
            let reduction = tag(registers, *reduction)?
                .and_then(ObjectReduction::from_tag)
                .ok_or_else(missing)?;
            let mut controlled = BTreeMap::new();
            for object in object_set_value(registers, objects.index)? {
                if let Some(controller) = queries.object_controller(object) {
                    *controlled.entry(controller).or_insert(0_i64) += 1;
                }
            }
            let values = queries
                .players_in_scope(reference, scope)
                .ok_or_else(missing)?
                .into_iter()
                .map(|player| controlled.get(&player).copied().unwrap_or(0))
                .collect::<Vec<_>>();
            reduce(&values, reduction).ok_or_else(missing)?
        }
        (QueryKind::OpponentsCardsDrawnThisTurn, [player]) => queries
            .opponents_cards_drawn_this_turn(player_value(registers, player.index)?)
            .ok_or_else(missing)?,
        _ => return Ok(false),
    };
    registers.insert(out.index, RuntimeValue::Int(value));
    Ok(true)
}

fn tag(registers: &RegisterFile, register: Register) -> Result<Option<u8>, EvaluationError> {
    Ok(u8::try_from(int_value(registers, register.index)?).ok())
}

/// No value is zero (rule 107.2). A count of distinct values has no meaning
/// here.
fn reduce(values: &[i64], reduction: ObjectReduction) -> Option<i64> {
    match reduction {
        ObjectReduction::Sum => values
            .iter()
            .try_fold(0_i64, |total, value| total.checked_add(*value)),
        ObjectReduction::Maximum => Some(values.iter().copied().max().unwrap_or(0)),
        ObjectReduction::Minimum => Some(values.iter().copied().min().unwrap_or(0)),
        ObjectReduction::CountDistinct | ObjectReduction::LargestGroup => None,
    }
}
