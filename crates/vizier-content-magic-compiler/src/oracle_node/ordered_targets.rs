//! A player target supplies both the card group's zone and its destination.
use super::frame::NodeBody;
use oracle_ir_grammar::model::ir;

pub(super) fn lower(announcement: &ir::Announcement, program: &ir::Program) -> Option<NodeBody> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let kind = player_graveyard(announcement, operation)?;
    Some(NodeBody {
        targets: crate::compiler_ordered_zones::player_graveyard_targets(kind),
        ..NodeBody::from_program(crate::compiler_ordered_zones::ordered_group(
            2,
            vizier_rules::RegionKind::Library,
        )?)
    })
}

pub(crate) fn player_graveyard(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<crate::PermanentType> {
    use ir::{Count, EventZone, Expr, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet};

    let [player, cards] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || [player, cards].iter().any(|target| {
            target.distribute.is_some()
                || !target.constraints.is_empty()
                || target.chooser.is_some()
        })
        || player.slot.0 != 0
        || !matches!(player.count, Count::Exactly(Expr::Constant(1)))
        || !matches!(player.kind, ir::TargetKind::Player)
        || !matches!(player.filter, ObjectFilter::Any)
        || !matches!(player.players, Some(PlayerSet::All))
        || cards.slot.0 != 1
        || cards.players.is_some()
        || !matches!(cards.count, Count::AnyNumber)
        || !matches!(&cards.kind, ir::TargetKind::Object(domain) if domain.kind==ObjectKind::Card && domain.zones==[EventZone::Graveyard])
    {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &cards.filter else {
        return None;
    };
    let ([kind, ObjectFilter::InZone(scope)] | [ObjectFilter::InZone(scope), kind]) =
        filters.as_slice()
    else {
        return None;
    };
    if !matches!(
        scope,
        ir::ZoneScope::Players {
            zone: EventZone::Graveyard,
            players: PlayerSet::One(PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }),
        }
    ) {
        return None;
    }
    let ir::Operation::Move {
        objects: ObjectSet::Targets(ir::TargetSlot(1)),
        destination:
            ir::MovementDestination::Library {
                position: ir::LibraryPosition::Top,
                order: ir::MovementOrder::DestinationDefault,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() || !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    let ObjectFilter::CardType(kind) = kind else {
        return None;
    };
    super::vocabulary::permanent_type(kind)
}
