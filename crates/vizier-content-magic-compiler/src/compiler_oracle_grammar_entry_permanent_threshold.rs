//! Normalize the battlefield set in an entry-tap exception.

use oracle_ir_grammar::model::{ir, mtg_types::SuperType};
use vizier_content_magic::{EntryPermanentCountBound, EntryPermanentThreshold, EntryTapException};

use super::super::{Lowered, target_move::permanent_type};

pub(super) fn lower(condition: &ir::Condition) -> Option<Lowered> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(count),
            },
    } = condition
    else {
        return None;
    };
    let count = u16::try_from(*count).ok()?;
    let bound = match comparison {
        ir::Comparison::GreaterOrEqual => EntryPermanentCountBound::AtLeast(count),
        ir::Comparison::LessOrEqual => EntryPermanentCountBound::AtMost(count),
        _ => return None,
    };
    let threshold = controlled_set(objects, bound)?;
    Some(crate::compiler_static::enters_tapped_unless(Some(
        EntryTapException::ControlledPermanentThreshold(threshold),
    )))
}

fn controlled_set(
    objects: &ir::ObjectSet,
    bound: EntryPermanentCountBound,
) -> Option<EntryPermanentThreshold> {
    use ir::{EventZone::Battlefield, ObjectFilter, ObjectRef, PlayerRef, PlayerSet, ZoneScope};

    let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let mut controller_bound = match scope {
        ZoneScope::Shared(Battlefield) => false,
        ZoneScope::Players {
            zone: Battlefield,
            players: PlayerSet::One(PlayerRef::AbilityController),
        } => true,
        _ => return None,
    };
    let filters = match filter {
        ObjectFilter::AllOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut card_type = None;
    let mut basic_only = false;
    let mut exclude_source = false;
    for filter in filters {
        match filter {
            ObjectFilter::CardType(kind) if card_type.is_none() => {
                card_type = Some(permanent_type(kind)?);
            }
            ObjectFilter::Supertype(SuperType::Basic) if !basic_only => {
                basic_only = true;
            }
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                if !controller_bound =>
            {
                controller_bound = true;
            }
            ObjectFilter::Not(inner)
                if !exclude_source
                    && matches!(inner.as_ref(), ObjectFilter::SameObject(ObjectRef::Source)) =>
            {
                exclude_source = true;
            }
            _ => return None,
        }
    }
    controller_bound.then_some(EntryPermanentThreshold {
        card_type: card_type?,
        basic_only,
        exclude_source,
        bound,
    })
}
