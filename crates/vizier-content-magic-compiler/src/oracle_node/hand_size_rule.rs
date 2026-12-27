//! A maximum hand size that is a number of the game (rule 402.2). The engine
//! computes it when a rule asks for the size.
use oracle_ir_grammar::model::ir;

use crate::MaximumHandSize;

pub(super) fn computed(value: &ir::Expr) -> Option<MaximumHandSize> {
    if let ir::Expr::CountCounters {
        information: ir::Information::CurrentOrLastKnown,
        kind: Some(kind),
        recipients,
    } = value
        && matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return super::vocabulary::resolved_counter(kind).map(MaximumHandSize::SourceCounters);
    }
    let ir::Expr::Subtract(base, types) = value else {
        return None;
    };
    let ir::Expr::Constant(base) = base.as_ref() else {
        return None;
    };
    graveyard_card_types(types)
        .then(|| u16::try_from(*base).ok())
        .flatten()
        .map(MaximumHandSize::LessGraveyardCardTypes)
}

/// "The number of card types among cards in your graveyard".
fn graveyard_card_types(value: &ir::Expr) -> bool {
    let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::CardTypes,
    } = value
    else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::Any,
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
        }
    )
}
