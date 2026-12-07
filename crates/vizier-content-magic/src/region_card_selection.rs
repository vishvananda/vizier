//! Decode the canonical optional region-card choice without executing it.
use vizier_rules::{ActionKind, Operation, Program, RegionKind, Register, ValueType};

/// Public operands of a single optional region-card selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionCardSelection {
    pub source: RegionKind,
    pub destination: RegionKind,
    pub card_types: u8,
}

/// Refuse changed owners, operands, continuations, bounds and extra effects.
#[must_use]
pub fn decode_region_card_selection(program: &Program) -> Option<RegionCardSelection> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ResolveRegion {
            out: source,
            kind: source_kind,
            owner: Some(source_owner),
        },
        Operation::ResolveRegion {
            out: destination,
            kind: destination_kind,
            owner: destination_owner,
        },
        Operation::ConstInt { out: types, value },
        Operation::ApplyAction {
            kind: ActionKind::RegionCardSelection,
            inputs,
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let card_types = u8::try_from(*value).ok()?;
    if *player != Register::new(0, ValueType::Player)
        || *source != Register::new(7, ValueType::Region)
        || *destination != Register::new(8, ValueType::Region)
        || *types != Register::new(9, ValueType::Int)
        || source_owner != player
        || *destination_owner != (*destination_kind != RegionKind::Battlefield).then_some(*player)
        || inputs.as_slice() != [*player, *source, *destination, *types]
        || !program.captures.is_empty()
        || card_types == 0
        || card_types & !0x1f != 0
    {
        return None;
    }
    Some(RegionCardSelection {
        source: *source_kind,
        destination: *destination_kind,
        card_types,
    })
}
