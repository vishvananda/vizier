//! "Spend only mana produced by creatures to cast this spell" and "You can't
//! spend mana to cast this spell" (rule 601.2h). The spell states the rule by
//! a static restriction that the payment reads.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};
use vizier_content_magic::{ManaProducer, SpellManaSource};
use vizier_rules::RestrictionKind;

use super::super::static_ability::NodeStatic;
use super::{Lowered, Lowering, NodeAbility, NodeCapability, TYPE};

/// The producer that the filter names, and no other test beside it.
fn producer(filter: &ir::ObjectFilter) -> Option<ManaProducer> {
    use ir::ObjectFilter as Filter;
    if matches!(filter, Filter::CardType(CardType::Creature)) {
        return Some(ManaProducer::Creature);
    }
    let Filter::AllOf(parts) = filter else {
        return None;
    };
    matches!(
        parts.as_slice(),
        [
            Filter::Supertype(SuperType::Basic),
            Filter::CardType(CardType::Land)
        ]
    )
    .then_some(ManaProducer::BasicLand)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    filter: &ir::ManaPaymentFilter,
) -> Lowered<NodeAbility> {
    let source = match filter {
        ir::ManaPaymentFilter::None => Some(SpellManaSource::NoMana),
        ir::ManaPaymentFilter::ProducedBy(filter) => producer(filter).map(SpellManaSource::Only),
        ir::ManaPaymentFilter::Colors(_) => None,
    };
    let Some(source) = source else {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("restriction on the mana that pays a spell"),
        ));
    };
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        grant: None,
        effects: Vec::new(),
        program: crate::compiler_effects::constant_restriction_program(
            vec![source.operand()],
            RestrictionKind::SpellPaidOnlyWith,
        ),
        zones: Some(vec![
            crate::AbilityZone::Hand,
            crate::AbilityZone::Library,
            crate::AbilityZone::Graveyard,
            crate::AbilityZone::Exile,
            crate::AbilityZone::Stack,
        ]),
        additional_costs: Vec::new(),
        event_body: None,
    }))
}
