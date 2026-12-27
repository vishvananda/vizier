//! Ripple (rule 702.60a): "When you cast this spell, you may reveal the top N
//! cards of your library. You may cast any of those cards with the same name
//! as this spell without paying their mana costs, then put all revealed cards
//! not cast this way on the bottom of your library in any order." The
//! keyword is the program of that sentence, so each instruction is lowered by
//! its own owner.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use crate::AbilityZone;

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use super::mechanic::Parameters;
use super::mechanic_cast;

fn you() -> ir::PlayerRef {
    ir::PlayerRef::AbilityController
}

fn step(result: u32, operation: ir::Operation) -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(result),
        operation,
    }
}

/// The revealed cards that are still in the library.
fn revealed() -> ir::ObjectSet {
    ir::ObjectSet::InZone {
        objects: Box::new(ir::ObjectSet::Observed(ir::ResultId(0))),
        zone: ir::EventZone::Library,
    }
}

/// The triggered ability of ripple `count`.
pub(super) fn ability(count: i64) -> ir::Ability {
    let top = ir::ObjectSet::Take {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(you()),
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }),
        count: ir::Expr::Constant(count),
        from: ir::SequenceEnd::Top,
    };
    let namesakes = ir::ObjectSet::Matching {
        objects: Box::new(revealed()),
        filter: ir::ObjectFilter::SharesNameWith(ir::ObjectRef::EventSubject),
    };
    ir::Ability::Triggered {
        event: ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: ir::PlayerSet::One(you()),
            spells: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        },
        intervening_if: None,
        limits: ir::TriggerLimits::default(),
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: ir::Program {
            instructions: vec![ir::Instruction::Optional {
                decider: you(),
                body: ir::Program {
                    instructions: vec![
                        step(0, ir::Operation::Reveal { objects: top }),
                        step(
                            1,
                            ir::Operation::PlayCards {
                                actor: ir::PlayerSet::One(you()),
                                action: ir::CardPlayAction::CastSpell,
                                cards: namesakes,
                                count: ir::Count::AnyNumber,
                                terms: Box::new(ir::PlayTerms {
                                    cost: ir::PlayCost::Free,
                                    ..ir::PlayTerms::default()
                                }),
                                group: None,
                            },
                        ),
                        step(
                            2,
                            ir::Operation::ReorderLibrary {
                                chooser: you(),
                                library_owner: you(),
                                objects: revealed(),
                                end: ir::SequenceEnd::Bottom,
                                order: ir::CardOrder::Chosen,
                            },
                        ),
                    ],
                },
            }],
        },
        resolution_exception: None,
    }
}

/// The ripple that a card prints.
pub(super) fn printed(
    lowering: &mut Lowering,
    node: &ir::Ability,
    parameters: Parameters<'_>,
) -> Lowered<NodeAbility> {
    let Parameters {
        cost: None,
        amount: Some(&ir::Expr::Constant(count @ 1..)),
        filter: None,
    } = parameters
    else {
        return Err(lowering.refuse("Ability", node, NodeCapability::Slot("keyword amount")));
    };
    // The ability is one of the spell, so it functions on the stack
    // (rule 113.6).
    let printed = lowering.zones.replace(vec![AbilityZone::Stack]);
    let trigger = frame::lower_ability(lowering, &ability(count));
    lowering.zones = printed;
    let mut trigger = trigger?;
    let NodeAbility::Triggered(triggered) = &mut trigger else {
        return Err(lowering.refuse("Ability", node, NodeCapability::Slot("keyword amount")));
    };
    triggered.zones = Some(vec![AbilityZone::Stack]);
    Ok(mechanic_cast::cast("Ripple", vec![trigger]))
}
