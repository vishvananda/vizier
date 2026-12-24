//! Link a host and its attached Auras across the exile zone change.
//! Each move binds new objects. The delayed action may only use those
//! arrivals, even if another incarnation has since returned (400.7).

use super::{
    bindings::Scope,
    context::{Host, Lowering},
};
use crate::{AbilityKind, EffectRecipient, compiler_linked_exile as linked};
use ir::{
    EventZone as Zone, Instruction, ObjectFilter as Filter, ObjectRef as Object, ObjectSet as Set,
    Operation, PlayerRef,
};
use oracle_ir_grammar::model::{ir, mtg_types::SubType};
use vizier_rules::LinkedExileProcedureKind as Procedure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    Attached(u32),
    Target,
}

fn subject(object: &Object) -> Option<Subject> {
    if let Object::Recorded { result, by: None } = object {
        (result.0 != u32::MAX).then_some(Subject::Attached(result.0))
    } else {
        matches!(
            object,
            Object::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
        .then_some(Subject::Target)
    }
}

#[derive(Clone, Copy)]
enum Member {
    Host(Subject),
    Auras(Subject),
}

fn filter_member(filter: &Filter) -> Option<Member> {
    if let Filter::SameObject(object) = filter {
        return Some(Member::Host(subject(object)?));
    }
    let Filter::AllOf(terms) = filter else {
        return None;
    };
    let ([Filter::Subtype(SubType::Aura), Filter::AttachedTo(host)]
    | [Filter::AttachedTo(host), Filter::Subtype(SubType::Aura)]) = terms.as_slice()
    else {
        return None;
    };
    let Filter::SameObject(object) = host.as_ref() else {
        return None;
    };
    Some(Member::Auras(subject(object)?))
}

fn battlefield(objects: &Set) -> Option<&Filter> {
    if let Set::Zone {
        scope: ir::ZoneScope::Shared(Zone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    {
        Some(filter)
    } else {
        None
    }
}

fn set_member(objects: &Set) -> Option<Member> {
    if let Set::One(object) = objects {
        Some(Member::Host(subject(object)?))
    } else {
        filter_member(battlefield(objects)?)
    }
}

/// Both equivalent set operations must bind the very same host.
fn exiled_subject(operation: &Operation) -> Option<Subject> {
    let Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() || !qualifiers.is_empty() {
        return None;
    }
    let members = if let Set::Union(sets) = objects {
        let [a, b] = sets.as_slice() else { return None };
        [set_member(a)?, set_member(b)?]
    } else {
        let Filter::AnyOf(terms) = battlefield(objects)? else {
            return None;
        };
        let [a, b] = terms.as_slice() else {
            return None;
        };
        [filter_member(a)?, filter_member(b)?]
    };
    match members {
        [Member::Host(a), Member::Auras(b)] | [Member::Auras(b), Member::Host(a)] if a == b => {
            Some(a)
        }
        _ => None,
    }
}

pub(super) enum Pending {
    Host(u32),
    Moved {
        host: Subject,
        exile: u32,
        noted_counters: bool,
    },
}

impl Pending {
    pub(super) fn start(
        lowering: &Lowering,
        scope: &Scope,
        instruction: &Instruction,
    ) -> Option<Self> {
        if scope.created_replacement_frame != Some(true) || scope.scheduled.is_some() {
            return None;
        }
        let Instruction::Effect { operation, result } = instruction else {
            return None;
        };
        if result.0 == u32::MAX {
            return None;
        }
        if let Operation::NoteObjects {
            objects: Set::One(Object::AttachedToCurrentOrLastKnown(origin)),
        } = operation
        {
            return (matches!(origin.as_ref(), Object::Source)
                && matches!(
                    lowering.host,
                    Some(Host::Typed(crate::PermanentType::Creature) | Host::CreatureSubtype(_))
                ))
            .then_some(Self::Host(result.0));
        }
        (scope.bindings.single_permanent_target()
            && exiled_subject(operation) == Some(Subject::Target))
        .then_some(Self::Moved {
            host: Subject::Target,
            exile: result.0,
            noted_counters: false,
        })
    }

    pub(super) fn consume(
        self,
        scope: &mut Scope,
        instruction: &Instruction,
        last: bool,
    ) -> Result<Option<Self>, ()> {
        let Instruction::Effect { operation, result } = instruction else {
            return Err(());
        };
        let Self::Moved {
            host,
            exile,
            noted_counters,
        } = self
        else {
            let Self::Host(note) = self else {
                return Err(());
            };
            let host = exiled_subject(operation).ok_or(())?;
            return (host == Subject::Attached(note) && result.0 != note && result.0 != u32::MAX)
                .then_some(Some(Self::Moved {
                    host,
                    exile: result.0,
                    noted_counters: false,
                }))
                .ok_or(());
        };
        if let Operation::Note(ir::NoteKind::CountersOn(object)) = operation {
            return (host == Subject::Target && subject(object) == Some(host) && !noted_counters)
                .then_some(Some(Self::Moved {
                    host,
                    exile,
                    noted_counters: true,
                }))
                .ok_or(());
        }
        let Operation::CreateDelayedTrigger {
            event,
            start: ir::DelayedStart::Immediately,
            expires: None,
            intervening_if: None,
            body,
        } = operation
        else {
            return Err(());
        };
        if !last || noted_counters != (host == Subject::Target) || !observes(event, host) {
            return Err(());
        }
        Return::new(host, exile).lower(body).ok_or(())?;
        emit(scope, host).then_some(None).ok_or(())
    }
}

fn observes(event: &ir::EventSpec, host: Subject) -> bool {
    match host {
        Subject::Attached(_) => matches!(
            event,
            ir::EventSpec::Turn {
                players: ir::PlayerSet::All,
                point: ir::TurnPoint::EndStepBegins
            }
        ),
        Subject::Target => {
            let ir::EventSpec::AnyOf(events) = event else {
                return false;
            };
            let source_event = |expected| {
                events.iter().any(|e|matches!(e,ir::EventSpec::Object{event,objects:Filter::SameObject(Object::Source)} if *event==expected))
            };
            events.len() == 2
                && source_event(ir::ObjectEvent::BecomesUntapped)
                && source_event(ir::ObjectEvent::LeavesBattlefield)
        }
    }
}

// A return describes the actual object that moved. An attempted departure
// and a later card in the same zone do not supply an arrival (400.7).
struct Return {
    host: Subject,
    exile: u32,
    paid: Option<(u32, u32)>,
    complete: bool,
}

impl Return {
    fn new(host: Subject, exile: u32) -> Self {
        Self {
            host,
            exile,
            paid: None,
            complete: false,
        }
    }

    fn is_host(&self, set: &Set) -> bool {
        matches!(set,Set::One(Object::MoveArrivalFrom{result,departure,zone:Zone::Exile})
            if result.0==self.exile && subject(departure)==Some(self.host))
    }

    fn is_remaining(&self, set: &Set) -> bool {
        matches!(set,Set::Difference{objects,excluding} if self.is_host(excluding) &&
            matches!(objects.as_ref(),Set::Transition{result,phase:ir::ObjectPhase::After} if result.0==self.exile))
    }

    fn available(&self, result: u32) -> bool {
        result != u32::MAX && self.exile != result && self.host != Subject::Attached(result)
    }

    /// A mandatory action supplies the receipt tested by "if you do".
    fn payment(&mut self, result: u32, cost: &ir::Cost) -> Option<()> {
        let [
            ir::CostPart::PlayerAction {
                player: PlayerRef::AbilityController,
                body,
            },
        ] = cost.parts.as_slice()
        else {
            return None;
        };
        let (returned, set, arrival) = owner_arrival(body)?;
        if self.paid.is_some()
            || !self.available(result)
            || !self.available(returned)
            || result == returned
            || !self.is_host(set)
        {
            return None;
        }
        let restore = self.host == Subject::Target;
        if arrival.tapped != restore
            || !match arrival.states.as_slice() {
                [] => !restore,
                [ir::BattlefieldState::NotedCounters] => restore,
                _ => false,
            }
        {
            return None;
        }
        self.paid = Some((result, returned));
        Some(())
    }

    fn attach(&mut self, paid: u32, body: &ir::Program) -> Option<()> {
        let (receipt, host) = self.paid.take()?;
        let (_, set, arrival) = owner_arrival(body)?;
        if receipt != paid
            || !self.is_remaining(set)
            || arrival.tapped
            || !matches!(arrival.states.as_slice(),[ir::BattlefieldState::AttachedTo(Object::MoveArrivalAt{result,zone:Zone::Battlefield})] if result.0==host)
        {
            return None;
        }
        self.complete = true;
        Some(())
    }

    fn lower(mut self, body: &ir::Program) -> Option<()> {
        for instruction in &body.instructions {
            if self.complete {
                return None;
            }
            if let Instruction::Effect {
                result,
                operation:
                    Operation::PayCost {
                        player: PlayerRef::AbilityController,
                        optional: false,
                        cost,
                    },
            } = instruction
            {
                self.payment(result.0, cost)?;
            } else if let Instruction::If {
                condition: ir::Condition::PaymentChosen(id),
                then,
                otherwise,
            } = instruction
                && otherwise.instructions.is_empty()
            {
                self.attach(id.0, then)?;
            } else {
                return None;
            }
        }
        self.complete.then_some(())
    }
}

fn owner_arrival(body: &ir::Program) -> Option<(u32, &Set, &ir::BattlefieldArrival)> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::Move {
                    objects:
                        Set::InZone {
                            objects,
                            zone: Zone::Exile,
                        },
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Owner,
                            arrival,
                        },
                    qualifiers,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (arrival.controller.is_none() && arrival.counters.is_empty() && qualifiers.is_empty())
        .then_some((result.0, objects, arrival))
}

fn emit(scope: &mut Scope, host: Subject) -> bool {
    match host {
        Subject::Attached(_) => {
            let Some(program) = linked::program(
                EffectRecipient::AttachedObject,
                Procedure::ReturnAtNextEndStep,
                AbilityKind::Activated,
            ) else {
                return false;
            };
            if !scope.emitter.install_unbound_sole_program(program) {
                return false;
            }
            scope.uses_attached_object = true;
            scope.scheduled = Some(Box::new(super::group::scheduled_part(
                crate::TriggerStep::End,
                linked::return_group_program(),
            )));
        }
        Subject::Target => {
            use vizier_rules::{ActionKind, Capability, Operation as Op};
            let Some(target) = scope.bindings.single_target() else {
                return false;
            };
            if !scope.emitter.validated_target_prefix(target.register) {
                return false;
            }
            let mode = scope.emitter.constant(i64::from(
                Procedure::RetainTargetAndAurasUntilSourceLeavesOrUntaps.tag(),
            ));
            scope.emitter.require(Capability::ZoneMoveProposal);
            scope
                .emitter
                .require(Capability::CoreAction(ActionKind::ManageLinkedExile));
            scope.emitter.push(Op::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs: vec![target.register, mode],
                continuation_slot: None,
                item_bound: 1,
            });
        }
    }
    true
}

pub(super) fn valid_activation(
    activation: &super::activation::NodeActivation,
    program: &vizier_rules::Program,
) -> bool {
    use vizier_rules::{ActionKind, Operation as Op};
    if !program.operations.iter().any(|op| {
        matches!(
            op,
            Op::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                ..
            }
        )
    }) {
        return true;
    }
    for (recipient, procedure, tap) in [
        (
            EffectRecipient::Target,
            Procedure::RetainTargetAndAurasUntilSourceLeavesOrUntaps,
            true,
        ),
        (
            EffectRecipient::AttachedObject,
            Procedure::ReturnAtNextEndStep,
            false,
        ),
    ] {
        if linked::program(recipient, procedure, AbilityKind::Activated).as_ref() == Some(program) {
            let mut expected = super::activation::empty();
            expected.mana_cost.clone_from(&activation.mana_cost);
            expected.taps_source = tap;
            return *activation == expected;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::CompilePath;
    use super::*;

    #[test]
    fn aura_group_requires_the_same_departure_payment_and_host_arrival() {
        let pending = || Return::new(Subject::Attached(3), 7);
        let host = |note, exile| {
            Set::One(Object::MoveArrivalFrom {
                result: ir::ResultId(exile),
                zone: Zone::Exile,
                departure: Box::new(Object::Recorded {
                    result: ir::ResultId(note),
                    by: None,
                }),
            })
        };
        assert!(pending().is_host(&host(3, 7)));
        assert!(!pending().is_host(&host(2, 7)));
        assert!(!pending().is_host(&host(3, 6)));
        let attach = |payment, arrival, group, excluded| {
            let mut action = pending();
            action.paid = Some((11, 10));
            let body = ir::Program {
                instructions: vec![Instruction::Effect {
                    result: ir::ResultId(u32::MAX),
                    operation: Operation::Move {
                        qualifiers: vec![],
                        objects: Set::InZone {
                            objects: Box::new(Set::Difference {
                                objects: Box::new(Set::Transition {
                                    result: ir::ResultId(group),
                                    phase: ir::ObjectPhase::After,
                                }),
                                excluding: Box::new(host(excluded, 7)),
                            }),
                            zone: Zone::Exile,
                        },
                        destination: ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Owner,
                            arrival: ir::BattlefieldArrival {
                                states: vec![ir::BattlefieldState::AttachedTo(
                                    Object::MoveArrivalAt {
                                        result: ir::ResultId(arrival),
                                        zone: Zone::Battlefield,
                                    },
                                )],
                                ..Default::default()
                            },
                        },
                    },
                }],
            };
            action.attach(payment, &body).is_some()
        };
        assert!(attach(11, 10, 7, 3));
        assert!(!attach(12, 10, 7, 3));
        assert!(!attach(11, 9, 7, 3));
        assert!(!attach(11, 10, 6, 3));
        assert!(!attach(11, 10, 7, 2));
    }

    #[test]
    fn aura_group_programs_bind_actual_arrivals() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        for (source, attached) in [
            (
                r#"{"oracle_id": "05f20087-416f-4928-a0ab-6d0d2ca2ad05", "name": "Tawnos's Coffin", "layout": "normal", "type_line": "Artifact", "mana_cost": "{4}", "keywords": [], "oracle_text": "You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent."}"#,
                false,
            ),
            (
                r#"{"oracle_id": "e5345c28-7046-4ff3-a5d6-eeb7a0fb230b", "name": "Flickerform", "layout": "normal", "type_line": "Enchantment — Aura", "mana_cost": "{1}{W}", "keywords": ["Enchant"], "oracle_text": "Enchant creature\n{2}{W}{W}: Exile enchanted creature and all Auras attached to it. At the beginning of the next end step, return that card to the battlefield under its owner's control. If you do, return the other cards exiled this way to the battlefield under their owners' control attached to that creature."}"#,
                true,
            ),
        ] {
            let source: crate::CardSource = serde_json::from_str(source).unwrap();
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{result:?}");
            let card = result.unwrap();
            let expected = if attached {
                linked::program(
                    EffectRecipient::AttachedObject,
                    Procedure::ReturnAtNextEndStep,
                    AbilityKind::Activated,
                )
            } else {
                linked::program(
                    EffectRecipient::Target,
                    Procedure::RetainTargetAndAurasUntilSourceLeavesOrUntaps,
                    AbilityKind::Activated,
                )
            }
            .unwrap();
            let primary = card
                .abilities
                .iter()
                .find(|a| a.program == expected)
                .unwrap();
            if attached {
                let child = card
                    .abilities
                    .iter()
                    .find(|a| a.program == linked::return_group_program())
                    .unwrap();
                assert_eq!(
                    primary.link.as_ref().unwrap().group,
                    child.link.as_ref().unwrap().group
                );
            } else {
                assert_eq!(primary.spec.targets.len(), 1);
            }
            let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &rules).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        }
    }
}
