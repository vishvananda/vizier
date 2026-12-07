//! Destruction picks among the destroyable members of the minimum-power set.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, unannounced};

use ir::{
    EventSpec, EventZone, Expr, Instruction::Effect, ObjectFilter as Filter, ObjectKind, ObjectSet,
    Operation, PlayerRef, PlayerSet, TurnPoint, ZoneScope,
};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                point: TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            }
        )
    {
        return None;
    }
    let [
        Effect {
            result,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: Filter::Not(excluded),
                        },
                    count: ir::Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
        },
        Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::Selected(chosen),
                    regeneration: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != chosen.0
        || !constraints.is_empty()
        || !matches!(
            excluded.as_ref(),
            Filter::HasKeyword(ir::Keyword::Indestructible)
        )
        || !least_power_creatures(objects)
    {
        return None;
    }
    Some((
        crate::compiler_extremal_destruction::upkeep_least_power_destruction(),
        "trigger.upkeep_choose_extremal_destruction",
        "choice.extremal_permanent_destruction",
    ))
}

fn least_power_creatures(objects: &ObjectSet) -> bool {
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    let ([Filter::CardType(CardType::Creature), property]
    | [property, Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return false;
    };
    let Filter::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value:
                    Expr::Aggregate {
                        aggregation: ir::Aggregation::Minimum,
                        objects,
                        property: ir::Property::Power,
                    },
            },
    } = property
    else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: Filter::CardType(CardType::Creature),
        }
    )
}
