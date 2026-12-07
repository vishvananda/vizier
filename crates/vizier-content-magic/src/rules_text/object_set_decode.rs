//! Decode a bounded battlefield selection and its conditional per-object action.

use vizier_rules::{
    ActionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::schedule_decode::action;
use crate::{ExpansionCode, ManaColor, PermanentType, RegionCardType, TargetControllerRelation};

#[derive(Clone, Default)]
pub(super) struct Selection {
    pub types: Vec<PermanentType>,
    pub color: Option<crate::ManaColor>,
    pub color_negated: bool,
    pub subtypes: Vec<(String, bool)>,
    pub(super) controller: Option<TargetControllerRelation>,
    pub excluded_source: Option<Register>,
    pub nontoken: bool,
    pub tapped: Option<bool>,
    pub expansion: Option<ExpansionCode>,
}

impl Selection {
    pub(super) fn controlled(&self) -> bool {
        self.controller == Some(TargetControllerRelation::SourceController)
    }

    pub(super) fn opponents(&self) -> bool {
        self.controller == Some(TargetControllerRelation::OpponentOfSourceController)
    }
}

pub(super) struct Destruction {
    pub selection: Selection,
    pub conditions: Vec<(QueryKind, bool)>,
    pub regeneration: bool,
}

pub(super) fn destruction(program: &Program) -> Option<Destruction> {
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return None;
    }
    let mut operations = program.operations.as_slice();
    let (player, attack_group, registered_turn) = match program.parameters.as_slice() {
        [] => (None, None, None),
        [player] => (Some(*player), None, None),
        [player, attackers] if attackers.value_type == ValueType::ObjectSet => {
            (Some(*player), Some(*attackers), None)
        }
        [player, attackers, timestamp]
            if attackers.value_type == ValueType::ObjectSet
                && timestamp.value_type == ValueType::Int =>
        {
            (Some(*player), Some(*attackers), Some(*timestamp))
        }
        _ => return None,
    };
    if player.is_some_and(|player| player.value_type != ValueType::Player) {
        return None;
    }
    let (selection, selected) = selection_with_color(&mut operations, player)?;
    if selection.color.is_some() {
        return None;
    }
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    if *collection != selected || item.value_type != ValueType::Object {
        return None;
    }
    let (conditions, regeneration) =
        conditional_destroy(operations, *item, player, attack_group, registered_turn)?;
    if attack_group.is_some() && !conditions.contains(&(QueryKind::ObjectInSet, false))
        || registered_turn.is_some()
            && conditions.as_slice()
                != [
                    (QueryKind::ObjectContinuouslyControlledSinceTimestamp, true),
                    (QueryKind::ObjectInSet, false),
                ]
    {
        return None;
    }
    Some(Destruction {
        selection,
        conditions,
        regeneration,
    })
}

pub(super) fn selection(
    operations: &mut &[Operation],
    player: Register,
) -> Option<(Selection, Register)> {
    let (selection, register) = selection_with_color(operations, Some(player))?;
    selection.color.is_none().then_some((selection, register))
}

pub(super) fn selection_with_color(
    operations: &mut &[Operation],
    player: Option<Register>,
) -> Option<(Selection, Register)> {
    selection_with_source(operations, player, None)
}

pub(super) fn selection_with_source(
    operations: &mut &[Operation],
    player: Option<Register>,
    source: Option<Register>,
) -> Option<(Selection, Register)> {
    decode_selection(operations, player, source, SelectionContext::Ordinary)
}

pub(super) fn step_counter_selection(
    operations: &mut &[Operation],
    player: Register,
    source: Register,
) -> Option<(Selection, Register)> {
    decode_selection(
        operations,
        Some(player),
        Some(source),
        SelectionContext::StepCounters,
    )
}

pub(super) fn counted_selection(
    operations: &mut &[Operation],
    player: Register,
) -> Option<(Selection, Register)> {
    decode_selection(operations, Some(player), None, SelectionContext::Count)
}

pub(super) fn draw_count_selection(
    operations: &mut &[Operation],
    player: Register,
    source: Option<Register>,
) -> Option<(Selection, Register)> {
    decode_selection(
        operations,
        Some(player),
        source,
        SelectionContext::DrawCount,
    )
}

pub(super) fn card_region_members(
    operations: &mut &[Operation],
    expected_kind: RegionKind,
    expected_owner: Option<Register>,
) -> Option<(Vec<RegionCardType>, Register)> {
    let Operation::ResolveRegion {
        out: region,
        kind,
        owner,
    } = take(operations)?
    else {
        return None;
    };
    if *kind != expected_kind || *owner != expected_owner || region.value_type != ValueType::Region
    {
        return None;
    }
    let (mask, _, selected) = region_members(operations, *region, false)?;
    Some((region_card_types(mask), selected))
}

pub(super) fn region_card_types(mask: u8) -> Vec<RegionCardType> {
    RegionCardType::ALL
        .into_iter()
        .filter(|kind| mask & kind.runtime_bit() != 0)
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelectionContext {
    Ordinary,
    StepCounters,
    Count,
    DrawCount,
}

fn decode_selection(
    operations: &mut &[Operation],
    player: Option<Register>,
    source: Option<Register>,
    context: SelectionContext,
) -> Option<(Selection, Register)> {
    let Operation::ResolveRegion {
        out: region,
        kind: RegionKind::Battlefield,
        owner: None,
    } = take(operations)?
    else {
        return None;
    };
    if region.value_type != ValueType::Region {
        return None;
    }
    let (mask, excluded_color, objects) = region_members(
        operations,
        *region,
        context == SelectionContext::StepCounters,
    )?;
    let selection = Selection {
        types: PermanentType::ALL
            .into_iter()
            .filter(|ty| mask & ty.runtime_bit() != 0)
            .collect(),
        color: excluded_color,
        color_negated: excluded_color.is_some(),
        ..Selection::default()
    };
    if selection
        .types
        .iter()
        .fold(0, |bits, ty| bits | ty.runtime_bit())
        != mask
    {
        return None;
    }
    filter_selection(operations, player, source, context, selection, objects)
}

pub(super) fn result_selection(
    operations: &mut &[Operation],
    mut objects: Register,
    player: Register,
    source: Option<Register>,
) -> Option<(Selection, Register)> {
    let mut selection = Selection::default();
    if let [
        Operation::ConstInt { out: mask, value },
        operation @ Operation::Select {
            selector: SelectorKind::ObjectsInSetByCardType,
            ..
        },
        rest @ ..,
    ] = *operations
        && mask.value_type == ValueType::Int
        && let Some(filtered) = select(
            operation,
            SelectorKind::ObjectsInSetByCardType,
            &[objects, *mask],
        )
    {
        let mask = u8::try_from(*value).ok()?;
        selection.types = PermanentType::ALL
            .into_iter()
            .filter(|kind| mask & kind.runtime_bit() != 0)
            .collect();
        if selection
            .types
            .iter()
            .fold(0, |bits, kind| bits | kind.runtime_bit())
            != mask
            || mask == 0
        {
            return None;
        }
        objects = filtered;
        *operations = rest;
    }
    filter_selection(
        operations,
        Some(player),
        source,
        SelectionContext::DrawCount,
        selection,
        objects,
    )
}

fn filter_selection(
    operations: &mut &[Operation],
    player: Option<Register>,
    source: Option<Register>,
    context: SelectionContext,
    mut selection: Selection,
    mut objects: Register,
) -> Option<(Selection, Register)> {
    while !operations.is_empty()
        && !matches!(
            operations.first(),
            Some(
                Operation::ConstBool { .. }
                    | Operation::ForEach { .. }
                    | Operation::Simultaneous { .. }
                    | Operation::Query {
                        kind: QueryKind::ObjectSetSize,
                        ..
                    }
            )
        )
    {
        if context == SelectionContext::DrawCount && starts_numeric_filter(operations) {
            break;
        }
        objects = match take(operations)? {
            operation @ Operation::Select {
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                ..
            } if selection.controller.is_none() => {
                selection.controller = Some(TargetControllerRelation::SourceController);
                select(
                    operation,
                    SelectorKind::ObjectsInSetControlledByPlayer,
                    &[objects, player?],
                )?
            }
            operation @ Operation::Select {
                selector: SelectorKind::ObjectsInSetControlledByOpponent,
                ..
            } if matches!(
                context,
                SelectionContext::StepCounters | SelectionContext::DrawCount
            ) && selection.controller.is_none() =>
            {
                selection.controller = Some(TargetControllerRelation::OpponentOfSourceController);
                select(
                    operation,
                    SelectorKind::ObjectsInSetControlledByOpponent,
                    &[objects, player?],
                )?
            }
            operation @ Operation::Select {
                selector: SelectorKind::ObjectsInSetWithoutTokens,
                ..
            } if !selection.nontoken => {
                selection.nontoken = true;
                select(
                    operation,
                    SelectorKind::ObjectsInSetWithoutTokens,
                    &[objects],
                )?
            }
            operation @ Operation::Select {
                selector: SelectorKind::ObjectsInSetUntapped,
                ..
            } if selection.tapped.is_none() => {
                selection.tapped = Some(false);
                select(operation, SelectorKind::ObjectsInSetUntapped, &[objects])?
            }
            operation @ Operation::Select {
                selector: SelectorKind::ObjectsInSetTapped,
                ..
            } if matches!(
                context,
                SelectionContext::Count | SelectionContext::DrawCount
            ) && selection.tapped.is_none() =>
            {
                selection.tapped = Some(true);
                select(operation, SelectorKind::ObjectsInSetTapped, &[objects])?
            }
            operation @ Operation::Select {
                selector: SelectorKind::ObjectsInSetOtherThanObject,
                ..
            } if selection.excluded_source.is_none() => {
                let source = source?;
                selection.excluded_source = Some(source);
                select(
                    operation,
                    SelectorKind::ObjectsInSetOtherThanObject,
                    &[objects, source],
                )?
            }
            Operation::ConstSubtype {
                out: subtype,
                value,
            } if subtype.value_type == ValueType::Subtype => {
                let operation = take(operations)?;
                let Operation::Select { selector, .. } = operation else {
                    return None;
                };
                let included = match selector {
                    SelectorKind::ObjectsInSetWithSubtype => true,
                    SelectorKind::ObjectsInSetWithoutSubtype => false,
                    _ => return None,
                };
                selection.subtypes.push((value.clone(), included));
                select(operation, *selector, &[objects, *subtype])?
            }
            Operation::ConstInt { out: color, value }
                if color.value_type == ValueType::Int
                    && selection.color.is_none()
                    && matches!(
                        operations.first(),
                        Some(Operation::Select {
                            selector: SelectorKind::ObjectsInSetWithColor,
                            ..
                        })
                    ) =>
            {
                let raw = u8::try_from(*value).ok()?;
                selection.color = Some(if raw == 0 {
                    crate::ManaColor::Colorless
                } else {
                    crate::ManaColor::from_runtime_bit(raw)?
                });
                select(
                    take(operations)?,
                    SelectorKind::ObjectsInSetWithColor,
                    &[objects, *color],
                )?
            }
            Operation::ConstInt {
                out: expansion,
                value,
            } if expansion.value_type == ValueType::Int && selection.expansion.is_none() => {
                selection.expansion =
                    Some(ExpansionCode::from_raw(u64::try_from(*value).ok()?).ok()?);
                select(
                    take(operations)?,
                    SelectorKind::ObjectsInSetWithOriginalExpansion,
                    &[objects, *expansion],
                )?
            }
            _ => return None,
        };
    }
    Some((selection, objects))
}

fn region_members(
    operations: &mut &[Operation],
    region: Register,
    allow_negated_color: bool,
) -> Option<(u8, Option<ManaColor>, Register)> {
    let operation = take(operations)?;
    let Operation::ConstInt { out: mask, value } = operation else {
        let objects = select(operation, SelectorKind::ObjectsInRegion, &[region])?;
        return Some((0, None, objects));
    };
    let bits = u8::try_from(*value).ok().filter(|bits| *bits != 0)?;
    if mask.value_type != ValueType::Int {
        return None;
    }
    let operation = take(operations)?;
    if allow_negated_color && let Operation::ConstInt { out: color, value } = operation {
        if color.value_type != ValueType::Int {
            return None;
        }
        let excluded = ManaColor::from_runtime_bit(u8::try_from(*value).ok()?)?;
        let objects = select(
            take(operations)?,
            SelectorKind::ObjectsInRegionByCardTypeWithoutColor,
            &[region, *mask, *color],
        )?;
        return Some((bits, Some(excluded), objects));
    }
    let objects = select(
        operation,
        SelectorKind::ObjectsInRegionByCardType,
        &[region, *mask],
    )?;
    Some((bits, None, objects))
}

fn starts_numeric_filter(operations: &[Operation]) -> bool {
    matches!(operations, [Operation::ConstBool { .. }, ..])
        || matches!(
            operations,
            [
                Operation::ConstInt { .. },
                Operation::ConstInt { .. },
                Operation::Select {
                    selector: SelectorKind::ObjectsInSetByPower,
                    ..
                },
                ..
            ]
        )
}

fn conditional_destroy(
    mut operations: &[Operation],
    object: Register,
    player: Option<Register>,
    attack_group: Option<Register>,
    registered_turn: Option<Register>,
) -> Option<(Vec<(QueryKind, bool)>, bool)> {
    let mut conditions = Vec::new();
    while let [
        Operation::Query { out, kind, inputs },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations
    {
        if out.value_type != ValueType::Bool || out != condition {
            return None;
        }
        match kind {
            QueryKind::ObjectAttackedThisTurn | QueryKind::ObjectCouldAttackThisTurn
                if inputs.as_slice() == [object] => {}
            QueryKind::ObjectInSet
                if attack_group.is_some_and(|group| inputs.as_slice() == [object, group]) => {}
            QueryKind::ObjectContinuouslyControlledBySinceTurnStart
                if player.is_some_and(|player| inputs.as_slice() == [object, player]) => {}
            QueryKind::ObjectContinuouslyControlledSinceTimestamp
                if player
                    .zip(registered_turn)
                    .is_some_and(|(player, timestamp)| {
                        inputs.as_slice() == [object, player, timestamp]
                    }) => {}
            _ => return None,
        }
        let positive = match (then_operations.is_empty(), else_operations.is_empty()) {
            (false, true) => {
                operations = then_operations;
                true
            }
            (true, false) => {
                operations = else_operations;
                false
            }
            _ => return None,
        };
        conditions.push((*kind, positive));
    }
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstBool {
            out: regeneration,
            value,
        },
        operation,
    ] = operations
    else {
        return None;
    };
    (input == &object
        && target.value_type == ValueType::Target
        && regeneration.value_type == ValueType::Bool
        && action(
            operation,
            ActionKind::DestroyObject,
            &[*target, *regeneration],
        ))
    .then_some((conditions, *value))
}

fn select(operation: &Operation, kind: SelectorKind, expected: &[Register]) -> Option<Register> {
    match operation {
        Operation::Select {
            out,
            selector,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        } if *selector == kind && inputs == expected && out.value_type == ValueType::ObjectSet => {
            Some(*out)
        }
        _ => None,
    }
}

fn take<'a>(operations: &mut &'a [Operation]) -> Option<&'a Operation> {
    let (operation, rest) = operations.split_first()?;
    *operations = rest;
    Some(operation)
}
