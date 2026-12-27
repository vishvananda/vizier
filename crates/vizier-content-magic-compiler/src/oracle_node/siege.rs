//! The intrinsic ability of a Siege (rule 310.12b): "When the last defense
//! counter is removed from this permanent, exile it, then you may cast it
//! transformed without paying its mana cost."
//!
//! The grammar reads only reminder text for it, so the ability is built from
//! its parts and each part is lowered by its own owner.

use super::{LinkInputs, Lowering, NodeAbility, NodeRefusal, lower_with};
use oracle_ir::counter::{CounterKind, CounterName};
use oracle_ir::ir;

fn program() -> ir::Ability {
    ir::Ability::Triggered {
        event: ir::EventSpec::Counters {
            change: ir::CounterChange::LastRemoved,
            kind: Some(CounterKind::Named(CounterName::DefenseCounter)),
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            by: None,
        },
        intervening_if: None,
        limits: ir::TriggerLimits::default(),
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: ir::Program {
            instructions: vec![
                ir::Instruction::Effect {
                    result: ir::ResultId(0),
                    operation: ir::Operation::Move {
                        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                        destination: ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival: ir::ExileArrival::default(),
                        },
                        qualifiers: Vec::new(),
                    },
                },
                ir::Instruction::Effect {
                    result: ir::ResultId(1),
                    operation: ir::Operation::PlayCards {
                        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        action: ir::CardPlayAction::CastSpell,
                        cards: ir::ObjectSet::Transition {
                            result: ir::ResultId(0),
                            phase: ir::ObjectPhase::After,
                        },
                        count: ir::Count::UpTo(ir::Expr::Constant(1)),
                        terms: Box::new(ir::PlayTerms {
                            cost: ir::PlayCost::Free,
                            ..ir::PlayTerms::default()
                        }),
                        group: None,
                    },
                },
            ],
        },
        resolution_exception: None,
    }
}

/// The defeat ability of a Siege with this ordinal.
pub(crate) fn defeat(ordinal: usize) -> Result<NodeAbility, Vec<NodeRefusal>> {
    let mut lowering = Lowering::default();
    lowering.casts_transformed = true;
    lower_with(
        lowering,
        ordinal,
        &program(),
        &mut LinkInputs::default(),
        None,
    )
}
