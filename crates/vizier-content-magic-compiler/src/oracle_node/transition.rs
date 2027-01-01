//! Scoped receipts of committed zone moves and their new incarnations.
use oracle_ir_grammar::model::ir;

use super::bindings::{Extent, Scope};
use super::context::{Lowered, Lowering};
use super::{movement, objects};
use vizier_rules::{Operation, ValueType};

/// The engine commits the move before later instructions. Only bind the
/// initial face-up exile or a mode's own source exile in a straight-line body.
pub(super) fn can_bind(
    scope: &Scope,
    source: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> bool {
    let group = matches!(source, ir::ObjectSet::Targets(slot)
        if scope.bindings.group(slot.0).is_some_and(|group| group.permanent)
        && scope.result.is_some_and(|id| id != u32::MAX) && !scope.final_step);
    // A battlefield population uses the same committed receipt as a
    // target group. The source query still owns membership and bounds.
    let population = scope.before_delay
        && scope.result.is_some_and(|id| id != u32::MAX)
        && matches!(
            source,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        );
    (group || population || matches!(source, ir::ObjectSet::One(..)))
        && scope.extent == Extent::Step
        && (scope.emitter.body_is_empty()
            || scope.triggered_mode
                && !scope.final_step
                && scope.emitter.at_root()
                && matches!(source, ir::ObjectSet::One(ir::ObjectRef::Source)))
        && scope.result.is_some()
        && matches!(destination, ir::MovementDestination::Exile { visibility: ir::ExileVisibility::FaceUp, arrival } if arrival.counters.is_empty() && arrival.states.is_empty())
}

pub(super) fn exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    use super::context::NodeCapability;
    let result = scope.result.expect("result checked");
    let moved = objects::live_mode_source(lowering, scope, source)
        .unwrap_or_else(|| objects::lower_objects(lowering, scope, source))?;
    let target = match moved {
        objects::Objects::One(target) => target,
        objects::Objects::Set(set, _) => {
            // Target groups already contain only legal targets (608.2b).
            // One receipt covers the entire group, including an empty
            // announcement. A split permanent can yield several arrivals.
            let region = movement::resolve_region(scope, vizier_rules::RegionKind::Exile, None);
            let controller = scope.controller();
            let (operations, arrivals) = scope
                .emitter
                .move_arrivals(set, region, controller, None)
                .ok_or_else(|| {
                    lowering.refuse(
                        "ObjectSet",
                        source,
                        NodeCapability::Engine(
                            "move arrivals of a set that one move cannot report",
                        ),
                    )
                })?;
            for op in operations {
                scope.emitter.push(op);
            }
            scope
                .transitions_after
                .insert(result, (arrivals, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
            return Ok(());
        }
    };
    movement::lower_move(lowering, scope, target, destination, false)?;
    if scope.emitter.remember_move(result) {
        scope.transition_producers.insert(result);
    } else {
        scope.transition_producers.remove(&result);
        scope.transitions_after.remove(&result);
    }
    Ok(())
}

/// A later instruction reads the complete set of new objects (400.7).
/// Commit a single group move so replacements and split arrivals are
/// visible to that instruction. Never use the departed cards as recipients.
pub(super) fn battlefield(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let result = scope.result?;
    if scope.extent != Extent::Step || scope.final_step || result == u32::MAX {
        return None;
    }
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    if arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || arrival.tapped
    {
        return None;
    }
    let owner = match controller {
        ir::EntryController::Owner => true,
        ir::EntryController::Player(ir::PlayerRef::AbilityController) => false,
        ir::EntryController::Player(_) => return None,
    };
    if !owner && let ir::ObjectSet::One(ir::ObjectRef::Target { .. }) = source {
        return Some((|| {
            let target = objects::lower_single_object(lowering, scope, source)?;
            movement::lower_move(lowering, scope, target, destination, false)?;
            if scope.emitter.remember_move(result) {
                scope
                    .battlefield_transition_producers
                    .insert(result, target);
            }
            Ok(())
        })());
    }
    if objects::exile_arrivals(source).is_none()
        && !super::move_results::milled_matching(scope, source)
        && !matches!(
            source,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                },
                kind: ir::ObjectKind::Card,
                ..
            }
        )
    {
        return None;
    }
    Some(lowering.field("objects", |lowering| {
        bind_entry(lowering, scope, source, result, owner)
    }))
}

fn bind_entry(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    result: u32,
    owner: bool,
) -> Lowered<()> {
    use super::context::NodeCapability;
    use vizier_rules::{Operation, RegionKind, ValueType};

    if scope.transition_producers.contains(&result) || scope.transitions_after.contains_key(&result)
    {
        return Err(lowering.refuse(
            "ObjectSet",
            source,
            NodeCapability::Binding("duplicate arrival result"),
        ));
    }
    let set = if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players { players, .. },
        filter,
        ..
    } = source
    {
        objects::graveyard_cards(lowering, scope, players, filter)?
    } else {
        let objects::Objects::Set(set, _) = objects::lower_objects(lowering, scope, source)? else {
            return Err(lowering.refuse(
                "ObjectSet",
                source,
                NodeCapability::Binding("entry group"),
            ));
        };
        set
    };
    let region = movement::resolve_region(scope, RegionKind::Battlefield, None);
    let controller = scope.controller();
    let owner_control = owner.then(|| {
        let out = scope.emitter.register(ValueType::Bool);
        scope
            .emitter
            .push(Operation::ConstBool { out, value: true });
        out
    });
    let (operations, arrivals) = scope
        .emitter
        .move_arrivals(set, region, controller, owner_control)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                source,
                NodeCapability::Binding("entry receipt"),
            )
        })?;
    for operation in operations {
        scope.emitter.push(operation);
    }
    scope
        .transitions_after
        .insert(result, (arrivals, vizier_rules::MAXIMUM_BOUNDED_ITEMS));
    Ok(())
}

/// CR 400.7 and 712.14. Bind the final transformed return to the
/// unconsumed receipt for the source's own face-up exile. The engine
/// follows only the committed successor, including replacement effects.
pub(super) fn return_transformed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    source: &ir::ObjectSet,
    under_owner: bool,
) -> Lowered<()> {
    use super::context::NodeCapability;
    use vizier_rules::{ActionKind, LinkedExileProcedureKind};
    if scope.final_step
        && scope.extent == Extent::Step
        && matches!(
            scope.resolution,
            super::bindings::Resolution::Activated | super::bindings::Resolution::Triggered
        )
        && let Some(result) = objects::exile_arrivals(source)
        && scope.transition_producers.contains(&result)
        && let Some(target) = scope.source()
        && scope.emitter.take_last_move(result, target)
    {
        scope.transition_producers.remove(&result);
        scope.keyword_actions.insert("Transform");
        let procedure = if under_owner {
            LinkedExileProcedureKind::ExileAndReturnTransformedUnderOwner
        } else {
            LinkedExileProcedureKind::ExileAndReturnTransformed
        };
        let kind = scope.emitter.constant(i64::from(procedure.tag()));
        super::operation::apply(scope, ActionKind::ManageLinkedExile, vec![target, kind], 1);
        return Ok(());
    }
    let resolves = matches!(
        scope.resolution,
        super::bindings::Resolution::Activated | super::bindings::Resolution::Triggered
    );
    // "Exile it, then return it transformed" under a condition: the two
    // moves are one procedure in the same block.
    if resolves
        && let Some(result) = objects::exile_arrivals(source)
        && let Some(target) = scope.source()
        && scope.emitter.take_source_exile(result, target)
    {
        scope.keyword_actions.insert("Transform");
        let procedure = if under_owner {
            LinkedExileProcedureKind::ExileAndReturnTransformedUnderOwner
        } else {
            LinkedExileProcedureKind::ExileAndReturnTransformed
        };
        let kind = scope.emitter.constant(i64::from(procedure.tag()));
        super::operation::apply(scope, ActionKind::ManageLinkedExile, vec![target, kind], 1);
        return Ok(());
    }
    // "Return this card from your graveyard transformed": only its owner
    // can use the ability, so its controller is the owner (rule 108.3).
    if resolves
        && matches!(source, ir::ObjectSet::One(ir::ObjectRef::Source))
        && lowering.zones.as_deref() == Some(&[crate::AbilityZone::Graveyard])
        && let Some(target) = scope.source()
    {
        let controller = scope.controller();
        scope.emitter.mark_departure(target);
        graveyard_return(scope, target, controller);
        return Ok(());
    }
    // "Return it transformed": the card that the event put into a graveyard.
    // A card that moved again is another object and stays (rule 400.7).
    if resolves && let ir::ObjectSet::One(object @ ir::ObjectRef::EventDestination) = source {
        let card = objects::lower_object(lowering, scope, object)?;
        let controller = if under_owner {
            let owner = ir::PlayerRef::OwnerOf(Box::new(object.clone()));
            super::players::lower_single_player(lowering, scope, &ir::PlayerSet::One(owner))?
        } else {
            scope.controller()
        };
        graveyard_return(scope, card, controller);
        return Ok(());
    }
    Err(lowering.refuse(
        "ObjectSet",
        source,
        NodeCapability::Engine("transformed return apart from the exile of its source"),
    ))
}

/// Return `card` from the graveyard with its back face up under `controller`
/// (rule 712.14a). A card without a back face stays where it is.
fn graveyard_return(
    scope: &mut Scope,
    card: vizier_rules::Register,
    controller: vizier_rules::Register,
) {
    use vizier_rules::ActionKind;
    let tapped = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: tapped,
        value: false,
    });
    scope.keyword_actions.insert("Transform");
    super::operation::apply(
        scope,
        ActionKind::ReturnCardTransformed,
        vec![card, controller, tapped],
        1,
    );
}
