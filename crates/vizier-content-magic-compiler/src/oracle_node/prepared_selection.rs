//! Bind a prepared selection for the operation that consumes it.
use super::{Lowered, Lowering, NodeCapability, Scope, inspect, ir, lower_operation, vocabulary};
use crate::oracle_node::bindings::Prepared;

/// "Choose these objects, then act on them" (rule 608.2d): the choice is the
/// same as an instruction of its own would make, and the operation reads the
/// chosen set.
fn chosen_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    step: &ir::SelectionStep,
    count: &ir::Count,
    player: &ir::PlayerRef,
    action: &ir::Operation,
) -> Lowered<()> {
    let choice = super::super::choose::Choice {
        player,
        objects: &step.objects,
        count,
        constraints: &step.constraints,
    };
    let (set, maximum, _) = super::super::choose::pick(lowering, scope, operation, &choice)?;
    scope.prepared_set = Some(Prepared {
        binding: step.binding.0,
        set,
        maximum,
        permanents: matches!(
            step.objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        ),
        read: false,
    });
    let result = lowering.field("action", |lowering| {
        lower_operation(lowering, scope, action)
    });
    let read = scope
        .prepared_set
        .take()
        .is_some_and(|prepared| prepared.read);
    result?;
    if !read {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("prepared selection consumer"),
        ));
    }
    Ok(())
}

/// "Attach them to a creature you choose": the step names the hosts, and only
/// a host that can take each attachment is offered. `None` for another action.
fn attachment_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    steps: &[ir::SelectionStep],
    action: &ir::Operation,
) -> Option<Lowered<()>> {
    let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Players(chooser),
            constraints,
            count: ir::Count::Exactly(ir::Expr::Constant(1)),
            objects,
        },
    ] = steps
    else {
        return None;
    };
    let ir::Operation::AttachEach {
        actor,
        attachments,
        count: None,
        hosts: ir::Recipients::Objects(ir::ObjectSet::Prepared(prepared)),
        each_host: false,
    } = action
    else {
        return None;
    };
    let same = serde_json::to_value(chooser).ok() == serde_json::to_value(actor).ok();
    (constraints.is_empty() && prepared.0 == binding.0 && same).then(|| {
        lowering.field("action", |lowering| {
            super::attach_host::attach(lowering, scope, actor, attachments, objects, action)
        })
    })
}

/// A player may move exactly one card of their choice. Their zero-or-one
/// selection is both the decision and its object (CR 608.2d). An empty
/// domain leaves no question. No other action can observe an empty move.
pub(in crate::oracle_node) fn optional_move(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation: operation @ ir::Operation::WithSelections { steps, action },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [step] = steps.as_slice() else {
        return None;
    };
    if result.0 != u32::MAX
        || scope.prepared_set.is_some()
        || !scope.selections.is_empty()
        || !matches!(decider, ir::PlayerRef::AbilityController)
        || !matches!(
            step.chooser,
            ir::SelectionChooser::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        || !matches!(step.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !step.constraints.is_empty()
        || !matches!(&step.objects, ir::ObjectSet::Difference { objects, .. }
        if matches!(objects.as_ref(), ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players { zone: ir::EventZone::Graveyard, .. },
            ..
        }))
        || !matches!(action.as_ref(), ir::Operation::Move {
            objects: ir::ObjectSet::Prepared(id),
            destination: ir::MovementDestination::OwnersHand(_),
            qualifiers,
        } if id.0 == step.binding.0 && qualifiers.is_empty())
    {
        return None;
    }
    Some(chosen_set(
        lowering,
        scope,
        operation,
        step,
        &ir::Count::UpTo(ir::Expr::Constant(1)),
        decider,
        action,
    ))
}

pub(super) fn inspect_selection(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    steps: &[ir::SelectionStep],
    action: &ir::Operation,
) -> Lowered<()> {
    if let [
        ir::SelectionStep {
            binding,
            chooser:
                ir::SelectionChooser::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            constraints,
            count: ir::Count::Exactly(ir::Expr::Constant(1)),
            objects:
                ir::ObjectSet::Zone {
                    scope:
                        ir::ZoneScope::Players {
                            zone: ir::EventZone::Hand,
                            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        },
                    kind: ir::ObjectKind::Card,
                    filter: ir::ObjectFilter::Any,
                },
        },
    ] = steps
        && constraints.is_empty()
        && binding.0 != u32::MAX
        && scope.triggered_mode
        && scope.face_down_hand.is_none()
        && scope.object_choice.is_none()
        && scope.emitter.body_is_empty()
    {
        scope.face_down_hand = Some(binding.0);
        let result = lower_operation(lowering, scope, action);
        if scope.face_down_hand.take().is_some() {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("hand selection consumer"),
            ));
        }
        return result;
    }
    if let [
        ir::SelectionStep {
            binding,
            chooser:
                ir::SelectionChooser::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            constraints,
            count: ir::Count::AnyNumber,
            objects: ir::ObjectSet::Targets(slot),
        },
    ] = steps
        && constraints.is_empty()
        && scope.final_step
        && scope.prepared_target_subset.is_none()
        && scope.bindings.group(slot.0).is_some()
    {
        scope.prepared_target_subset = Some((binding.0, slot.0));
        let result = lower_operation(lowering, scope, action);
        if scope.prepared_target_subset.take().is_some() {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("target subset consumer"),
            ));
        }
        return result;
    }
    if steps
        .iter()
        .any(|step| super::super::outside::reads_outside(&step.objects))
    {
        return super::super::outside::selection(lowering, scope, operation, steps, action);
    }
    if scope.library_decision.is_some() {
        return super::super::library_decisions::select(lowering, scope, operation, steps, action);
    }
    // The staged trigger resolver can ask an opponent chosen by the
    // controller to select a permanent that controller must sacrifice.
    // Bind the selection and its prepared-set consumer together; the
    // payment owner verifies the surrounding continuation before admission.
    if let [
        ir::SelectionStep {
            binding,
            chooser:
                ir::SelectionChooser::Players(ir::PlayerSet::OpponentsOf(
                    ir::PlayerRef::AbilityController,
                )),
            constraints,
            count: ir::Count::Exactly(ir::Expr::Constant(1)),
            objects: ir::ObjectSet::Matching { objects, filter },
        },
    ] = steps
        && constraints.is_empty()
        && matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::CardType(card_type),
        } = objects.as_ref()
        && let Some(kind) = vocabulary::permanent_type(card_type)
        && matches!(action, ir::Operation::Sacrifice { players: ir::PlayerSet::One(ir::PlayerRef::AbilityController), objects: ir::ObjectSet::Prepared(prepared), choose: None } if prepared.0 == binding.0)
        && scope.resolution == super::super::bindings::Resolution::Triggered
        && !scope.bindings.announces()
        && scope.controller_sacrifice.is_none()
    {
        scope.controller_sacrifice = Some(Box::new(crate::ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: crate::TargetSpecPredicate::PermanentTypes(vec![kind]),
            controller: crate::TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::OpponentChosenByAbilityController,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Always,
        }));
        scope.opponent_sacrifice_pending = true;
        return Ok(());
    }
    // One random hand card is a private observation, with no
    // controller decision or object identity exported to later steps.
    if let [
        ir::SelectionStep {
            binding,
            chooser: ir::SelectionChooser::Chance,
            objects,
            count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
            constraints,
        },
    ] = steps
        && constraints.is_empty()
        && let ir::Operation::LookAt {
            player,
            objects: ir::ObjectSet::Prepared(selected),
        } = action
        && selected.0 == binding.0
    {
        return inspect(lowering, scope, player, objects, true);
    }
    if !steps.is_empty()
        && steps
            .iter()
            .all(|step| matches!(step.chooser, ir::SelectionChooser::Chance))
    {
        return super::super::chance::lower(lowering, scope, steps, action);
    }
    if let Some(result) = attachment_host(lowering, scope, steps, action) {
        return result;
    }
    if let [step] = steps
        && let ir::SelectionChooser::Players(ir::PlayerSet::One(player)) = &step.chooser
        // A program holds one chosen set. "You may put that card onto the
        // battlefield instead" chooses again among the cards of the search.
        && (scope.selections.is_empty()
            || super::super::card_sets::among_found(scope, &step.objects))
        && scope.prepared_set.is_none()
    {
        return chosen_set(
            lowering,
            scope,
            operation,
            step,
            &step.count,
            player,
            action,
        );
    }
    Err(lowering.refuse("Operation", operation, gap(steps)))
}

/// The missing part of a selection that no shape above takes. The general
/// choice takes one step of one player, with any count and constraint.
fn gap(steps: &[ir::SelectionStep]) -> NodeCapability {
    for step in steps {
        match &step.chooser {
            ir::SelectionChooser::Chance => {
                return NodeCapability::Engine("random and chosen selections together");
            }
            ir::SelectionChooser::Players(ir::PlayerSet::One(_)) => {}
            ir::SelectionChooser::Players(_) => {
                return NodeCapability::Engine("selection by each player of a set");
            }
        }
    }
    NodeCapability::Engine("several chosen sets for one operation")
}
