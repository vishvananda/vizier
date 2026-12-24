//! A move result binds a new object (400.7). A linked attachment
//! and its delayed sacrifice both refer to that one incarnation (603.7).
use super::{
    NodeBody,
    context::{Host, Lowering},
    group::{self, PartRole},
    trigger::{self, NodeTrigger},
};
use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::aura_reanimation;

pub(super) fn creature_card(hosts: &ir::EnchantHosts) -> bool {
    matches!(
        hosts,
        ir::EnchantHosts::GraveyardCards {
            filter: ir::ObjectFilter::CardType(CardType::Creature),
            owners: ir::PlayerSet::All,
        }
    )
}

/// A single object returned under the ability controller's control.
#[derive(Clone, Copy)]
pub(super) struct Arrival {
    result: u32,
    pub(super) tapped: bool,
}

impl Arrival {
    pub(super) fn bind(instruction: &ir::Instruction) -> Option<(Self, &ir::ObjectRef)> {
        let ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::One(object),
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller:
                                ir::EntryController::Player(ir::PlayerRef::AbilityController),
                            arrival:
                                ir::BattlefieldArrival {
                                    controller: None,
                                    counters,
                                    states,
                                    tapped,
                                },
                        },
                    qualifiers,
                },
        } = instruction
        else {
            return None;
        };
        (counters.is_empty() && states.is_empty() && qualifiers.is_empty()).then_some((
            Self {
                result: result.0,
                tapped: *tapped,
            },
            object,
        ))
    }

    pub(super) fn refers_to(self, object: &ir::ObjectRef) -> bool {
        matches!(object,
            ir::ObjectRef::MoveArrivalAt {result, zone: ir::EventZone::Battlefield}
            | ir::ObjectRef::Result {result, phase: ir::ObjectPhase::After, index: 0}
            if result.0 == self.result)
    }

    fn attach(self, operation: &ir::Operation) -> bool {
        matches!(operation, ir::Operation::Attach {
            attachments: ir::ObjectSet::One(ir::ObjectRef::Source), host,
        } if self.refers_to(host))
    }

    fn sacrifice(self, operation: &ir::Operation) -> bool {
        matches!(operation, ir::Operation::Sacrifice {
            players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controller)),
            objects: ir::ObjectSet::One(object),
            choose: None,
        } if self.refers_to(controller) && self.refers_to(object))
    }

    fn departure(self, operation: &ir::Operation) -> Option<group::NodePart> {
        let ir::Operation::CreateDelayedTrigger {
            event,
            start: ir::DelayedStart::Immediately,
            expires: None,
            intervening_if: None,
            body,
        } = operation
        else {
            return None;
        };
        if !matches!(
            event.as_ref(),
            ir::EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            }
        ) {
            return None;
        }
        let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
            return None;
        };
        if !self.sacrifice(operation) {
            return None;
        }
        let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
        spec.from_zone = Some(AbilityZone::Battlefield);
        spec.to_zone = Some(AbilityZone::Any);
        let linked = group::triggered(
            spec,
            vec![AbilityZone::Battlefield],
            aura_reanimation::sacrifice_program(),
        );
        Some(group::part(linked, PartRole::Scheduled))
    }
}

/// The live source guard is checked by the return action before it reads
/// the host. Only fold it on a single, unqualified source entry (603.4).
pub(super) fn attached_return(
    lowering: &Lowering,
    entry: Option<&NodeTrigger>,
    condition: Option<&ir::Condition>,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<NodeBody> {
    let entry = entry?;
    let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    spec.to_zone = Some(AbilityZone::Battlefield);
    if lowering.host != Some(Host::GraveyardCreature)
        || entry.spec != spec
        || !entry.alternatives.is_empty()
        || entry.captures.is_some()
        || !announcement.targets.is_empty()
        || announcement.modes.is_some()
        || !matches!(
            condition,
            Some(ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield)),
            })
        )
    {
        return None;
    }
    let mut instructions = body.instructions.iter();
    let ir::Instruction::Effect {
        operation: change, ..
    } = instructions.next()?
    else {
        return None;
    };
    if !changes_host(change) {
        return None;
    }
    let (arrival, original) = Arrival::bind(instructions.next()?)?;
    if !matches!(original, ir::ObjectRef::AttachedToCurrentOrLastKnown(source)
        if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        return None;
    }
    let ir::Instruction::Effect {
        operation: attach, ..
    } = instructions.next()?
    else {
        return None;
    };
    if !arrival.attach(attach) {
        return None;
    }
    let ir::Instruction::Effect {
        operation: delayed, ..
    } = instructions.next()?
    else {
        return None;
    };
    let scheduled = arrival.departure(delayed)?;
    if instructions.next().is_some() {
        return None;
    }
    let mut body = NodeBody::from_program(aura_reanimation::return_program(arrival.tapped));
    body.scheduled = Some(Box::new(scheduled));
    Some(body)
}

fn changes_host(operation: &ir::Operation) -> bool {
    matches!(operation, ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes, duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } if swaps_host_to_linked_arrival(changes))
}

pub(crate) fn swaps_host_to_linked_arrival(changes: &[ir::Change]) -> bool {
    use ir::{
        Ability, Change, EnchantHosts, EventZone, ObjectFilter, ObjectKind, ObjectRef, ObjectSet,
        Operand, PlayerSet, ZoneScope,
    };
    let [Change::LosesAbility(lost), Change::GrantAbility(granted)] = changes else {
        return false;
    };
    let Operand::Term {
        family,
        form,
        operands,
    } = lost.as_ref()
    else {
        return false;
    };
    let [
        Operand::Objects(ObjectSet::Zone {
            scope:
                ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: PlayerSet::All,
                },
            kind: ObjectKind::Card,
            filter: ObjectFilter::CardType(CardType::Creature),
        }),
    ] = operands.as_slice()
    else {
        return false;
    };
    let Ability::Enchant {
        hosts: EnchantHosts::Permanents(ObjectFilter::AllOf(filters)),
    } = granted.as_ref()
    else {
        return false;
    };
    family == "CheckHasable"
        && form == "Enchant"
        && filters.len() == 2
        && filters
            .iter()
            .any(|f| matches!(f, ObjectFilter::CardType(CardType::Creature)))
        && filters
            .iter()
            .any(|f| matches!(f, ObjectFilter::CreatedWith(ObjectRef::Source)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrival_references_require_the_correct_move_and_incarnation() {
        let bound = Arrival {
            result: 4,
            tapped: false,
        };
        let located = |id, zone| ir::ObjectRef::MoveArrivalAt {
            result: ir::ResultId(id),
            zone,
        };
        assert!(bound.refers_to(&located(4, ir::EventZone::Battlefield)));
        assert!(!bound.refers_to(&located(3, ir::EventZone::Battlefield)));
        assert!(!bound.refers_to(&located(4, ir::EventZone::Graveyard)));
        let indexed = |index, phase| ir::ObjectRef::Result {
            result: ir::ResultId(4),
            index,
            phase,
        };
        assert!(bound.refers_to(&indexed(0, ir::ObjectPhase::After)));
        assert!(!bound.refers_to(&indexed(0, ir::ObjectPhase::Before)));
        assert!(!bound.refers_to(&indexed(1, ir::ObjectPhase::After)));
    }

    #[test]
    fn reattached_creature_is_observed_at_the_start_of_upkeep() {
        let source = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl")
            .lines()
            .find(|row| row.contains("15d5b198-edbe-40f3-87e2-d72f7f0c58ab"))
            .unwrap();
        let source: crate::CardSource = serde_json::from_str(source).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            crate::oracle_node::CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        assert!(card.abilities.iter().any(|a| {
            a.spec
                .trigger
                .as_ref()
                .is_some_and(|t| t.resolution_payment.is_some())
        }));
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        assert!(aura_reanimation::linked_sacrifice(&catalog, catalog.abilities[1].id).is_some());
        let payment = catalog
            .abilities
            .iter()
            .flat_map(|a| &a.trigger)
            .find(|t| t.step == Some(crate::TriggerStep::Upkeep))
            .unwrap();
        assert_eq!(payment.subject, TriggerSubject::AttachedObject);
        assert_eq!(
            payment.captures,
            [crate::TriggerCapture::StepAttachedObject]
        );
    }
}
