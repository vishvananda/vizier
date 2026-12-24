//! Bind decisions made during resolution to actual library observations,
//! draws and zone changes (rules 400.7, 608.2c, 608.2g). Each typed action
//! owns its continuation, so publish it only when all receipts are consumed.
use super::objects;
use ir::{
    CardPlayAction, Count, EventZone, Expr::Constant, Instruction, MovementDestination,
    ObjectFilter, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
};
use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{Program, ProgramKind, RevealedDrawDisposition};

enum Receipt {
    Drawn(u32),
    RevealedDraw(u32),
    Exiled(u32),
    Observed(u32),
    Selected { result: u32, counters: u16 },
    Entered { result: u32, counters: u16 },
    Protected { counters: u16 },
}

fn top(objects: &ObjectSet) -> Option<u16> {
    let (AbilityController, count) = objects::prefix(objects).ok()? else {
        return None;
    };
    Some(count)
}

fn bounded(count: i64) -> Option<u16> {
    u16::try_from(count)
        .ok()
        .filter(|n| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(n))
}

fn entry(destination: &MovementDestination) -> Option<u16> {
    let MovementDestination::Battlefield {
        controller: ir::EntryController::Player(AbilityController),
        arrival:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = destination
    else {
        return None;
    };
    let [(CounterKind::PowerToughness(1, 1), Constant(n))] = counters.as_slice() else {
        return None;
    };
    states.is_empty().then_some(())?;
    bounded(*n)
}

impl Receipt {
    fn start(operation: &Operation, result: u32) -> Option<(Self, u16)> {
        if let Operation::Draw {
            players: One(AbilityController),
            amount: Constant(n),
        } = operation
        {
            return Some((Self::Drawn(result), bounded(*n)?));
        }
        if let Operation::Reveal { objects } = operation {
            return Some((Self::Observed(result), top(objects)?));
        }
        let Operation::Move {
            objects,
            destination:
                MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
            qualifiers,
        } = operation
        else {
            return None;
        };
        if !qualifiers.is_empty() || !arrival.counters.is_empty() || !arrival.states.is_empty() {
            return None;
        }
        Some((Self::Exiled(result), top(objects)?))
    }

    fn bind(self, operation: &Operation, result: u32) -> Option<Self> {
        match (self, operation) {
            (Self::Drawn(draw), Operation::Reveal { objects })
                if objects::arrivals(objects, &EventZone::Hand) == Some(draw) =>
            {
                Some(Self::RevealedDraw(draw))
            }
            (
                Self::Observed(observation),
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::Matching {
                            objects,
                            filter: ObjectFilter::CardType(CardType::Creature),
                        },
                    count: Count::AsManyAsCan(Constant(1)),
                    constraints,
                },
            ) => {
                let ObjectSet::InZone {
                    objects,
                    zone: EventZone::Library,
                } = objects.as_ref()
                else {
                    return None;
                };
                if !matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == observation) {
                    return None;
                }
                let [ir::SelectionConstraint::CanMoveTo { destination }] = constraints.as_slice()
                else {
                    return None;
                };
                Some(Self::Selected {
                    result,
                    counters: entry(destination)?,
                })
            }
            (
                Self::Selected {
                    result: choice,
                    counters,
                },
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination,
                    qualifiers,
                },
            ) if choice == selected.0
                && qualifiers.is_empty()
                && entry(destination) == Some(counters) =>
            {
                Some(Self::Entered { result, counters })
            }
            (
                Self::Entered {
                    result: moved,
                    counters,
                },
                Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(arrivals),
                    changes,
                    duration: ir::Duration::UntilNextTurn(AbilityController),
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ) if matches!(
                changes.as_slice(),
                [ir::Change::GrantKeyword(ir::Keyword::Hexproof)]
            ) && objects::arrivals(arrivals, &EventZone::Battlefield) == Some(moved) =>
            {
                Some(Self::Protected { counters })
            }
            _ => None,
        }
    }

    fn consume(self, operation: &Operation, amount: u16) -> Option<Program> {
        if let Self::Protected { counters } = self {
            if !matches!(
                operation,
                Operation::Shuffle {
                    players: One(AbilityController),
                    excluding: None
                }
            ) {
                return None;
            }
            return crate::compiler_revealed_creature::program(
                ProgramKind::Resolution,
                amount,
                counters,
            );
        }
        let Operation::PlayCards {
            actor: One(AbilityController),
            action,
            cards,
            count,
            group: None,
            terms,
        } = operation
        else {
            return None;
        };
        let ir::PlayTerms {
            limit: None,
            during: None,
            cost,
            spend_as: None,
            into_exile: false,
            condition: None,
            effects,
            flash: false,
            may_look: false,
            then: None,
            face_down: None,
            cast_filter: None,
        } = terms.as_ref()
        else {
            return None;
        };
        if !effects.is_empty() {
            return None;
        }
        match (self, action, count, cost) {
            (
                Self::Exiled(moved),
                CardPlayAction::Either,
                Count::AnyNumber,
                ir::PlayCost::Normal,
            ) if objects::exile_arrivals(cards) == Some(moved) => {
                Some(crate::compiler_dungeon::exile_play::lower(amount, None))
            }
            (
                Self::RevealedDraw(draw),
                CardPlayAction::CastSpell,
                Count::UpTo(Constant(1)),
                ir::PlayCost::Free,
            ) if objects::arrivals(cards, &EventZone::Hand) == Some(draw) => {
                crate::compiler_draw_reveal_cast::program(
                    amount,
                    RevealedDrawDisposition::MayCastWithoutManaCost,
                )
            }
            _ => None,
        }
    }
}

pub(super) fn program(instructions: &[Instruction]) -> Option<Program> {
    let (first, rest) = instructions.split_first()?;
    let (last, steps) = rest.split_last()?;
    let Instruction::Effect { operation, result } = first else {
        return None;
    };
    let (mut receipt, amount) = Receipt::start(operation, result.0)?;
    let mut bound = std::collections::BTreeSet::from([result.0]);
    for step in steps {
        let Instruction::Effect { operation, result } = step else {
            return None;
        };
        if !bound.insert(result.0) {
            return None;
        }
        receipt = receipt.bind(operation, result.0)?;
    }
    let Instruction::Effect { operation, .. } = last else {
        return None;
    };
    receipt.consume(operation, amount)
}
