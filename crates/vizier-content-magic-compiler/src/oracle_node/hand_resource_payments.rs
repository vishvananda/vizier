//! Player decisions paid with hand or battlefield objects (rules 118.12a,
//! 608.2c). A selection is live only until its corresponding sacrifice.
use super::super::{object_payments, vocabulary::permanent_type};
use super::Visit;
use crate::compiler_resource_payment::{self, Payment};
use crate::{EffectRecipient, PermanentType};
use ir::{
    CostPart, Count, Expr::Constant, Instruction, ObjectFilter as Filter, ObjectSet, Operation,
    PlayerRef::AbilityController, PlayerSet::One, SelectionConstraint,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, ResourcePaymentKind as Kind};

fn permanent_classes(filters: &[Filter]) -> bool {
    let classes = [
        PermanentType::Creature,
        PermanentType::Artifact,
        PermanentType::Land,
    ];
    filters.len() == classes.len()
        && classes.into_iter().all(|class| {
            filters.iter().any(|filter| {
                matches!(filter, Filter::CardType(card) if permanent_type(card) == Some(class))
            })
        })
}

fn resource(cost: &ir::Cost) -> Option<Kind> {
    match cost.parts.as_slice() {
        [
            CostPart::Discard {
                count: Constant(1),
                filter: Filter::Any,
                random: false,
            },
        ] => Some(Kind::DiscardCard),
        [
            CostPart::Sacrifice {
                objects,
                choose: Some(Count::Exactly(Constant(1))),
            },
        ] => {
            let Filter::AnyOf(filters) = objects.battlefield_filter()? else {
                return None;
            };
            permanent_classes(filters).then_some(Kind::SacrificeArtifactCreatureOrLand)
        }
        _ => None,
    }
}

fn optional(visit: Visit, instructions: &[Instruction]) -> Option<Payment> {
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player,
                    cost,
                    optional: true,
                },
            result,
        },
        branch,
    ] = instructions
    else {
        return None;
    };
    if !visit.binds(player) || result.0 == u32::MAX {
        return None;
    }
    let declined = object_payments::declined(result.0, branch)?;
    let [
        Instruction::Effect {
            operation:
                Operation::LoseLife {
                    players,
                    amount: Constant(loss),
                },
            ..
        },
    ] = declined.instructions.as_slice()
    else {
        return None;
    };
    if !visit.recipient(players) {
        return None;
    }
    Some(Payment {
        resource: resource(cost)?,
        recipient: EffectRecipient::AllPlayers,
        life_loss: *loss,
        optional: true,
    })
}

/// Each phase has its own continuation slot and payer. Leave independent
/// discard instructions with their ordinary hand owner.
pub(super) fn program(steps: &[Instruction]) -> Option<Program> {
    let mut phases = Vec::new();
    let mut selected = None;
    for step in steps {
        let (visit, instructions) = Visit::body(step)?;
        if matches!(visit, Visit::All(_)) {
            if selected.is_some() {
                return None;
            }
            phases.push(optional(visit, instructions)?);
            continue;
        }
        let [Instruction::Effect { result, operation }] = instructions else {
            return None;
        };
        let resource = match (selected.take(), operation) {
            (
                None,
                Operation::Discard {
                    players: One(AbilityController),
                    amount: Constant(1),
                    random: false,
                },
            ) => Kind::DiscardCard,
            (
                None,
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects,
                    count: Count::AsManyAsCan(Constant(3)),
                    constraints,
                },
            ) if result.0 != u32::MAX
                && matches!(
                    objects.battlefield_filter(),
                    Some(Filter::ControlledBy(One(AbilityController)))
                )
                && matches!(constraints.as_slice(), [SelectionConstraint::OneForEach(filters)] if permanent_classes(filters)) =>
            {
                selected = Some(result.0);
                continue;
            }
            (
                Some(id),
                Operation::Sacrifice {
                    players: One(AbilityController),
                    objects: ObjectSet::Selected(choice),
                    choose: None,
                },
            ) if id == choice.0 => Kind::SacrificeArtifactCreatureAndLand,
            _ => return None,
        };
        phases.push(Payment {
            resource,
            recipient: EffectRecipient::AbilityController,
            life_loss: 0,
            optional: false,
        });
    }
    if selected.is_some()
        || phases
            .iter()
            .all(|p| !p.optional && p.resource == Kind::DiscardCard)
    {
        return None;
    }
    compiler_resource_payment::program(&phases)
}
