//! What an entry sacrifice or exile takes (CR 614.1c).

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{DevourQuality, EntryExiledCards};

pub(super) fn sacrificed(filter: &ir::ObjectFilter) -> Option<DevourQuality> {
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some(DevourQuality::Permanent);
    }
    if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
        return Some(DevourQuality::Creature);
    }
    if let ir::ObjectFilter::AnyOf(parts) = filter
        && let [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::CardType(CardType::Planeswalker),
        ] = parts.as_slice()
    {
        return Some(DevourQuality::CreatureOrPlaneswalker);
    }
    if untapped_forests(filter) {
        return Some(DevourQuality::UntappedForest);
    }
    None
}

pub(super) fn exiled(filter: &ir::ObjectFilter) -> Option<EntryExiledCards> {
    if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
        return Some(EntryExiledCards::Creature);
    }
    if let ir::ObjectFilter::AnyOf(parts) = filter
        && let [
            ir::ObjectFilter::CardType(CardType::Instant),
            ir::ObjectFilter::CardType(CardType::Sorcery),
        ] = parts.as_slice()
    {
        return Some(EntryExiledCards::InstantOrSorcery);
    }
    None
}

pub(super) fn untapped_forests(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    matches!(
        parts.as_slice(),
        [
            ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Forest),
            ir::ObjectFilter::Not(tapped),
        ] if matches!(tapped.as_ref(), ir::ObjectFilter::Tapped)
    )
}
