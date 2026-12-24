//! The top card stays in the library throughout the placement offer.
//! Declining it may open a second decision about that same card.
use super::{Lowered, Lowering, NodeCapability, Resolution, Scope, ir, objects};
use ir::{Instruction, Operation, PlayerRef};
use vizier_content_magic::inspected_top_placement::{self, Fallback};

fn offered(body: &ir::Program) -> Option<(crate::PermanentType, bool)> {
    let [
        Instruction::Effect {
            operation:
                Operation::MoveTopCard {
                    actor: ir::PlayerSet::One(PlayerRef::AbilityController),
                    cards: ir::ObjectFilter::CardType(card_type),
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Owner,
                            arrival,
                        },
                    reveal: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if arrival.controller.is_some() || !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    Some((
        super::super::vocabulary::permanent_type(card_type)?,
        arrival.tapped,
    ))
}

fn offer_only(steps: &[Instruction]) -> Option<&ir::Program> {
    let [
        Instruction::Optional {
            decider: PlayerRef::AbilityController,
            body,
        },
    ] = steps
    else {
        return None;
    };
    Some(body)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
    steps: &[Instruction],
) -> Option<Lowered<()>> {
    let kind = match scope.resolution {
        Resolution::Triggered => vizier_rules::ProgramKind::TriggerResolution,
        Resolution::Activated => vizier_rules::ProgramKind::Resolution,
        Resolution::Spell | Resolution::Other => return None,
    };
    let (body, fallback): (&ir::Program, Fallback) = if let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
            result,
        },
        test,
    ] = steps
    {
        let [
            ir::CostPart::PlayerAction {
                player: PlayerRef::AbilityController,
                body,
            },
        ] = cost.parts.as_slice()
        else {
            return None;
        };
        let declined = super::super::object_payments::declined(result.0, test)?;
        let second = offer_only(&declined.instructions)?;
        let [
            Instruction::Effect {
                operation:
                    Operation::Move {
                        objects,
                        destination:
                            ir::MovementDestination::Library {
                                position: ir::LibraryPosition::Bottom,
                                order: ir::MovementOrder::DestinationDefault,
                                arrival,
                            },
                        qualifiers,
                    },
                ..
            },
        ] = second.instructions.as_slice()
        else {
            return None;
        };
        if !arrival.states.is_empty() || !arrival.counters.is_empty() || !qualifiers.is_empty() {
            return None;
        }
        match objects::library_prefix(lowering, objects) {
            Ok((PlayerRef::AbilityController, 1)) => (),
            Ok(_) => return None,
            Err(error) => return Some(Err(error)),
        }
        (body, Fallback::MayBottom)
    } else {
        (offer_only(steps)?, Fallback::Keep)
    };
    let (card_type, tapped) = offered(body)?;
    scope.controller();
    let code = inspected_top_placement::program(card_type, tapped, fallback, kind);
    Some(if scope.emitter.emit_sole_program(code) {
        Ok(())
    } else {
        Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("inspected top placement"),
        ))
    })
}

/// The plotted card must be the new incarnation of the selected card
/// in exile. Only the rest of the original observation goes to hand.
pub(super) fn plots_selected(
    observed: &ir::ResultId,
    selected: &ir::ResultId,
    exile: &Instruction,
    permission: &Instruction,
    remaining: &Instruction,
) -> Option<bool> {
    use super::Destination;
    use ir::{ObjectRef, ObjectSet};
    let (ObjectSet::Selected(choice), Destination::Exile, moved) = super::movement(exile)? else {
        return None;
    };
    if choice.0 != selected.0 || moved.0 == choice.0 || moved.0 == observed.0 || moved.0 == u32::MAX
    {
        return None;
    }
    let Instruction::Effect {
        operation:
            Operation::EffectOn {
                subject:
                    ir::EffectSubject::Objects(ObjectSet::One(ObjectRef::Result {
                        result,
                        phase: ir::ObjectPhase::After,
                        index: 0,
                    })),
                effects,
                until: None,
            },
        ..
    } = permission
    else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = effects.as_slice()
    else {
        return None;
    };
    let (
        ObjectSet::InZone {
            zone: ir::EventZone::Library,
            objects,
        },
        Destination::OwnersHand,
        _,
    ) = super::movement(remaining)?
    else {
        return None;
    };
    Some(
        result.0 == moved.0
            && family == "ExiledCardEffect"
            && form == "IsPlotted"
            && operands.is_empty()
            && super::live_remainder(objects, observed, moved),
    )
}
