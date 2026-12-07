//! Bind a guarded selection and exile receipt to the printed physical Meld pair.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    ComponentKind, EffectSpec, MeldSpec, TriggerControllerScope, TriggerStep,
    compiler_meld_abilities, compiler_meld_attack, source::ComponentRelation,
};

use super::{Lowered, activation, unannounced};

use ir::ObjectFilter::{Attacking, ControlledBy, OwnedBy};
use ir::PlayerRef::AbilityController;
use ir::{
    Ability, BattlefieldState, Condition, Count, EventSpec, EventZone, Expr, Instruction,
    MovementDestination, NumberTest, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operation,
    PlayerSet, Program, ZoneScope,
};

#[derive(Clone, Copy)]
pub(in crate::compiler) struct Pair<'a> {
    partner: &'a str,
    result: &'a str,
}

impl<'a> Pair<'a> {
    pub(in crate::compiler) fn for_source(
        name: &str,
        components: &'a [ComponentRelation],
    ) -> Option<Self> {
        let mut parts = components
            .iter()
            .filter(|part| part.kind == ComponentKind::MeldPart);
        let first = parts.next()?;
        let second = parts.next()?;
        let partner = if first.name == name {
            &second.name
        } else if second.name == name {
            &first.name
        } else {
            return None;
        };
        let result = &components
            .iter()
            .find(|part| part.kind == ComponentKind::MeldResult)?
            .name;
        Some(Self { partner, result })
    }

    pub(in crate::compiler) fn lower(self, ability: &Ability) -> Option<Lowered> {
        match ability {
            Ability::WithPresentation { ability, .. } => self.lower(ability),
            Ability::Activated {
                origin: ir::ActivationOrigin::Ordinary,
                cost,
                limits,
                announcement,
                body,
            } if unannounced(announcement) => {
                let [branch] = body.instructions.as_slice() else {
                    return None;
                };
                let meld = self.branch(branch, false)?;
                let (activation, cost) = activation::fixed_cost(cost, limits)?;
                Some(compiler_meld_abilities::activated(
                    activation,
                    cost.into_iter().collect(),
                    EffectSpec::Meld(meld),
                ))
            }
            Ability::Triggered {
                event,
                intervening_if,
                limits:
                    ir::TriggerLimits {
                        per_turn: None,
                        total: None,
                    },
                announcement,
                body,
            } if unannounced(announcement) => {
                if let Some(condition) = intervening_if {
                    let (step, scope) = turn_step(event)?;
                    let meld = self.guarded_meld(condition, body, false)?;
                    return Some(compiler_meld_abilities::step_trigger(
                        step,
                        scope,
                        EffectSpec::Meld(meld),
                    ));
                }
                self.attacking(event, body)
            }
            _ => None,
        }
    }

    fn branch(self, instruction: &Instruction, attacking: bool) -> Option<MeldSpec> {
        let Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        else {
            return None;
        };
        if !otherwise.instructions.is_empty() {
            return None;
        }
        self.guarded_meld(condition, then, attacking)
    }

    fn guarded_meld(
        self,
        condition: &Condition,
        body: &Program,
        attacking: bool,
    ) -> Option<MeldSpec> {
        if !self.guard(condition, attacking) {
            return None;
        }
        let [
            Instruction::Effect {
                result: chosen,
                operation:
                    Operation::ChooseObjects {
                        player: AbilityController,
                        objects: candidates,
                        count: Count::AsManyAsCan(Expr::Constant(1)),
                        constraints,
                    },
            },
            Instruction::Effect {
                result: moved,
                operation:
                    Operation::Move {
                        objects: ObjectSet::Union(exiled),
                        destination:
                            MovementDestination::Exile {
                                visibility: ir::ExileVisibility::FaceUp,
                                arrival,
                            },
                        qualifiers,
                    },
            },
            Instruction::Effect {
                operation:
                    Operation::Meld {
                        into,
                        objects:
                            ObjectSet::Transition {
                                result,
                                phase: ir::ObjectPhase::After,
                            },
                        entry,
                    },
                ..
            },
        ] = body.instructions.as_slice()
        else {
            return None;
        };
        // The schema 229 productions put owner and controller eligibility on
        // the guard's named counterpart but can omit it from the choice. The
        // existing Meld action carries that verified eligibility into the choice.
        if !(self.partner_set(candidates, true, attacking)
            || self.partner_set(candidates, false, attacking))
            || !constraints.is_empty()
            || !qualifiers.is_empty()
            || !arrival.counters.is_empty()
            || !arrival.states.is_empty()
            || !matches!(exiled.as_slice(), [
                ObjectSet::One(ObjectRef::Source), ObjectSet::Selected(selection)
            ] if selection.0 == chosen.0)
            || result.0 != moved.0
            || moved.0 == chosen.0
            || into != self.result
            || entry.controller.is_some()
            || !entry.counters.is_empty()
            || entry.tapped != attacking
        {
            return None;
        }
        match (attacking, entry.states.as_slice()) {
            (false, [])
            | (
                true,
                [
                    BattlefieldState::Attacking {
                        player: None,
                        or_planeswalker: false,
                    },
                ],
            ) => {}
            _ => return None,
        }
        Some(MeldSpec {
            partner: self.partner.to_owned(),
            result: self.result.to_owned(),
            attacking,
        })
    }

    fn guard(self, condition: &Condition, attacking: bool) -> bool {
        let Condition::AllOf(terms) = condition else {
            return false;
        };
        terms.len() == if attacking { 4 } else { 2 }
            && terms.iter().any(|term| matches!(term,
                Condition::ObjectMatches { object: ObjectRef::Source, filter: ObjectFilter::AllOf(filters) }
                    if filters.len() == 2 && owned_and_controlled(filters)))
            && terms.iter().any(|term| count_at_least_one(term)
                .is_some_and(|objects| self.partner_set(objects, true, attacking)))
            && (!attacking || (
                terms.iter().any(|term| matches!(term,
                    Condition::ObjectMatches { object: ObjectRef::Source, filter: Attacking }))
                && terms.iter().any(|term| matches!(count_at_least_one(term),
                    Some(ObjectSet::Matching { objects, filter: Attacking })
                        if self.partner_set(objects, false, false)))
            ))
    }

    fn partner_set(self, set: &ObjectSet, qualified: bool, attacking: bool) -> bool {
        let Some(filters) = battlefield_filters(set) else {
            return false;
        };
        filters.len() == 2 + 2 * usize::from(qualified) + usize::from(attacking)
            && filters
                .iter()
                .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Creature)))
            && filters
                .iter()
                .any(|filter| matches!(filter, ObjectFilter::Name(name) if name == self.partner))
            && (!qualified || owned_and_controlled(filters))
            && (!attacking || filters.iter().any(|filter| matches!(filter, Attacking)))
    }

    fn attacking(self, event: &EventSpec, body: &Program) -> Option<Lowered> {
        if !matches!(
            event,
            EventSpec::Player {
                event: ir::PlayerEvent::Attacks,
                players: PlayerSet::One(AbilityController),
                objects: None,
            }
        ) {
            return None;
        }
        let [
            Instruction::Effect {
                result: count,
                operation:
                    Operation::BindValue {
                        value: Expr::CountObjects(objects),
                    },
            },
            Instruction::Effect {
                operation:
                    Operation::LoseLife {
                        amount: Expr::BoundValue(loss),
                        players: PlayerSet::OpponentsOf(AbilityController),
                    },
                ..
            },
            Instruction::Effect {
                operation:
                    Operation::GainLife {
                        amount: Expr::BoundValue(gain),
                        players: PlayerSet::One(AbilityController),
                    },
                ..
            },
            branch,
        ] = body.instructions.as_slice()
        else {
            return None;
        };
        let filters = battlefield_filters(objects)?;
        if !matches!(filters, [first, second]
            if (matches!(first, Attacking) && matches!(second, ObjectFilter::CardType(CardType::Creature)))
                || (matches!(second, Attacking) && matches!(first, ObjectFilter::CardType(CardType::Creature))))
            || count.0 != loss.0
            || count.0 != gain.0
        {
            return None;
        }
        Some(compiler_meld_attack::ability(self.branch(branch, true)?))
    }
}

fn turn_step(event: &EventSpec) -> Option<(TriggerStep, TriggerControllerScope)> {
    let EventSpec::Turn { point, players } = event else {
        return None;
    };
    let step = match point {
        ir::TurnPoint::CombatBegins => TriggerStep::BeginningOfCombat,
        ir::TurnPoint::EndStepBegins => TriggerStep::End,
        _ => return None,
    };
    let scope = match players {
        PlayerSet::One(AbilityController) => TriggerControllerScope::SourceController,
        PlayerSet::All => TriggerControllerScope::Any,
        _ => return None,
    };
    Some((step, scope))
}

fn count_at_least_one(term: &Condition) -> Option<&ObjectSet> {
    match term {
        Condition::Compare {
            left: Expr::CountObjects(objects),
            test:
                NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: Expr::Constant(1),
                },
        } => Some(objects),
        _ => None,
    }
}

fn battlefield_filters(set: &ObjectSet) -> Option<&[ObjectFilter]> {
    let ObjectSet::Zone {
        scope: ZoneScope::Shared(EventZone::Battlefield),
        kind: ObjectKind::Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = set
    else {
        return None;
    };
    Some(filters)
}

fn owned_and_controlled(filters: &[ObjectFilter]) -> bool {
    filters
        .iter()
        .any(|filter| matches!(filter, OwnedBy(PlayerSet::One(AbilityController))))
        && filters
            .iter()
            .any(|filter| matches!(filter, ControlledBy(PlayerSet::One(AbilityController))))
}
