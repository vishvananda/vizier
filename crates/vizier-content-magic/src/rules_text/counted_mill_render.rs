//! Recognize a bounded, simultaneous top-of-library move using a shared count.
use super::{AmountTerm, CountedAmount, CountedSet, decode_operand, invocation};
use crate::DefinitionCatalog;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Operation, Program, RegionKind, Register, ValueType};

pub(in crate::rules_text) fn decode(
    catalog: &DefinitionCatalog,
    program: &Program,
) -> Option<CountedAmount> {
    let (bindings, mut operations) = invocation(program, Some(ValueType::Player))?;
    let player = bindings.target?;
    let mut operands: Vec<(Register, AmountTerm)> = Vec::new();
    loop {
        if let [(amount, term)] = operands.as_slice()
            && term.any_set(|_| true)
            && bindings.source.is_some() == term.any_set(CountedSet::excludes_source)
            && moves_top_cards(operations, player, *amount)
        {
            return Some(CountedAmount(operands.pop()?.1));
        }
        decode_operand(catalog, &mut operations, bindings, &mut operands, false)?;
    }
}

fn moves_top_cards(operations: &[Operation], player: Register, amount: Register) -> bool {
    let [
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(library_owner),
        },
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(graveyard_owner),
        },
        select @ Operation::Select { out: cards, .. },
        move_cards @ Operation::Simultaneous {
            operations: batch, ..
        },
        Operation::Return,
    ] = operations
    else {
        return false;
    };
    let [
        Operation::ForEach {
            item,
            operations: body,
            ..
        },
    ] = batch.as_slice()
    else {
        return false;
    };
    let [
        Operation::AsTarget { out: target, .. },
        Operation::ProposeEvent { .. },
    ] = body.as_slice()
    else {
        return false;
    };
    if [*library_owner, *graveyard_owner] != [player; 2]
        || [library.value_type, graveyard.value_type] != [ValueType::Region; 2]
        || [cards.value_type, item.value_type, target.value_type]
            != [ValueType::ObjectSet, ValueType::Object, ValueType::Target]
    {
        return false;
    }
    let mut registers = [*cards, *item, *target].into_iter();
    vizier_content_text::top_region_move::move_operations(
        [*library, *graveyard],
        player,
        amount,
        MAXIMUM_BOUNDED_ITEMS,
        Some(player),
        |_| registers.next().expect("three move registers"),
    )
    .iter()
    .eq([select, move_cards])
}
