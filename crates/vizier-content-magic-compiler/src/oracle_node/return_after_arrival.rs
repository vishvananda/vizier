//! Durations carried on face-up exile arrivals (CR 610.3). A return
//! observation sees the actual successor, after all entry replacements.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, LinkedExileSetFollowup as Followup};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::event_subject::ObservedPermanent;
use super::super::frame::{NodeAbility, NodeTriggered, payment_reflexive};
use super::super::{group, operation};
use super::{Ends, ends};

pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.extent != Extent::Whole
        || !matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        )
        || scope.scheduled.is_some()
        || scope.loop_player.is_some()
        || !scope.emitter.only_reads_or_chooses()
    {
        return None;
    }
    let (targets, followup) = match program.instructions.as_slice() {
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Move {
                        objects,
                        destination,
                        qualifiers,
                    },
                ..
            },
        ] if qualifiers.is_empty() => {
            let ir::ObjectSet::Targets(slot) = objects else {
                return None;
            };
            let targets = scope
                .bindings
                .group(slot.0)
                .filter(|group| group.permanent)?;
            let ir::ExileState::ExiledForWith {
                until,
                objects,
                body,
            } = duration(destination)?
            else {
                return None;
            };
            if ends(until) != Some(Ends::SourceLeaves) || !controlled_entry(objects) {
                return None;
            }
            if let Err(error) = observe(lowering, scope, body) {
                return Some(Err(error));
            }
            (targets, Followup::ObserveControlledEntry)
        }
        [move_cost, on_success] => {
            let (objects, receipt) = required_move(move_cost)?;
            let targets = super::group(scope, objects)?;
            if !returns_others(on_success, receipt) {
                return None;
            }
            (targets, Followup::ReturnPrevious)
        }
        _ => return None,
    };
    let mode = scope.emitter.constant(i64::from(followup.tag()));
    scope.emitter.require(Capability::ZoneMoveProposal);
    operation::apply(
        scope,
        ActionKind::ManageLinkedExileSet,
        vec![targets.objects, mode],
        targets.maximum,
    );
    Some(Ok(()))
}

fn duration(destination: &ir::MovementDestination) -> Option<&ir::ExileState> {
    let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    else {
        return None;
    };
    let [state] = arrival.states.as_slice() else {
        return None;
    };
    arrival.counters.is_empty().then_some(state)
}

fn controlled_entry(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            )),
        }
    )
}

/// Reuse the ordinary event-object binding of a created trigger. The
/// release queues one copy per qualifying entry (CR 603.7 and 603.12).
fn observe(lowering: &mut Lowering, scope: &mut Scope, body: &ir::Program) -> Lowered<()> {
    let untargeted = ir::Announcement {
        targets: Vec::new(),
        modes: None,
    };
    let (trigger, child) = lowering.field("body", |lowering| {
        payment_reflexive::child(lowering, &untargeted, body, true, false, false)
    })?;
    if child.observed_permanent != Some(ObservedPermanent::Inherited)
        || child.event_player.is_some()
        || child.payment.is_some()
        || child.cast_spell.is_some()
        || child.scheduled.is_some()
        || !child.continuous_grants.is_empty()
        || vizier_content_magic::granting_object::parameter(&child.program).is_some()
    {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("additional bindings on a controlled return trigger"),
        ));
    }
    scope.keyword_actions.extend(child.keyword_actions.clone());
    scope.scheduled = Some(Box::new(group::part(
        NodeAbility::Triggered(Box::new(NodeTriggered {
            condition: None,
            trigger,
            body: child,
            zones: None,
        })),
        group::PartRole::CreatedWatch(vizier_content_magic::REFLEXIVE_LINK_ROLE),
    )));
    Ok(())
}

/// A mandatory payment for the one announced object. With zero targets
/// there is no movement and therefore no successful receipt.
fn required_move(instruction: &ir::Instruction) -> Option<(&ir::ObjectSet, u32)> {
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::AbilityController,
                cost,
                optional: false,
            },
    } = instruction
    else {
        return None;
    };
    let [
        ir::CostPart::Move {
            selections,
            destination,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects: objects @ ir::ObjectSet::Targets(_),
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    let ir::ExileState::ExiledFor(until) = duration(destination)? else {
        return None;
    };
    (ends(until) == Some(Ends::SourceLeaves)).then_some((objects, result.0))
}

fn returns_others(instruction: &ir::Instruction, receipt: u32) -> bool {
    let ir::Instruction::If {
        condition: ir::Condition::PaymentChosen(payment),
        then,
        otherwise,
    } = instruction
    else {
        return false;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects:
                        ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
                            kind: ir::ObjectKind::Card,
                            filter: ir::ObjectFilter::AllOf(filters),
                        },
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Owner,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return false;
    };
    payment.0 == receipt
        && otherwise.instructions.is_empty()
        && qualifiers.is_empty()
        && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && filters.len() == 2
        && filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source)))
        && filters.iter().any(|filter| {
            matches!(filter, ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(
                    ir::ObjectRef::Query { objects, index: 0 })
                    if matches!(objects.as_ref(), ir::ObjectSet::CostObjects {
                        payment: ir::PaymentRef::Resolution(id),
                        component,
                        view: ir::CostObjectView::Performed,
                        phase: ir::ObjectPhase::After,
                    } if id.0 == receipt && component.as_slice() == [0])))
        })
}

#[cfg(test)]
mod tests {
    use super::{ir, returns_others};

    #[test]
    fn release_excludes_only_the_performed_exile_successor() {
        let clause = |phase: &str, receipt: u32, index: u32| -> ir::Instruction {
            let excluded = serde_json::json!({
                "kind": "Not",
                "args": {"kind": "SameObject", "args": {
                    "kind": "Query", "args": {"index": index, "objects": {
                        "kind": "CostObjects", "args": {
                            "component": [0], "payment": {"Resolution": receipt},
                            "phase": phase, "view": "Performed"
                        }
                    }}
                }}
            });
            serde_json::from_value(serde_json::json!({
                "kind": "If",
                "args": {
                    "condition": {"kind":"PaymentChosen", "args": 9},
                    "otherwise": {"instructions": []},
                    "then": {"instructions": [{
                        "kind": "Effect",
                        "args": {"result": 10, "operation": {
                            "kind": "Move",
                            "args": {
                                "destination": {"Battlefield": {
                                    "arrival": {"controller": null, "counters": [], "states": [], "tapped": false},
                                    "controller":"Owner"
                                }},
                                "qualifiers": [],
                                "objects": {"kind": "Zone", "args": {
                                    "kind": "Card",
                                    "scope":{"Shared":"Exile"},
                                    "filter":{"kind": "AllOf", "args":[
                                        {"kind": "ExiledWith", "args":{"kind":"Source"}},
                                        excluded
                                    ]}
                                }}
                            }
                        }}
                    }]}
                }
            })).unwrap()
        };
        assert!(returns_others(&clause("After", 9, 0), 9));
        assert!(!returns_others(&clause("Before", 9, 0), 9));
        assert!(!returns_others(&clause("After", 8, 0), 9));
        assert!(!returns_others(&clause("After", 9, 1), 9));
        assert!(!returns_others(&clause("After", 9, 0), 8));
    }
}
