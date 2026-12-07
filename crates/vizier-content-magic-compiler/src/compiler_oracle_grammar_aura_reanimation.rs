//! Match the graveyard Aura's exact reanimation receipt and delayed sacrifice.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn entry(ability: &ir::Ability) -> Option<bool> {
    use ir::{Ability, Condition, EventSpec, EventZone, ObjectFilter, ObjectRef, ZoneScope};
    let Ability::Triggered {
        event:
            EventSpec::ZoneChange {
                objects: ObjectFilter::SameObject(ObjectRef::Source),
                from: None,
                to: EventZone::Battlefield,
            },
        intervening_if:
            Some(Condition::ObjectMatches {
                object: ObjectRef::Source,
                filter: ObjectFilter::InZone(ZoneScope::Shared(EventZone::Battlefield)),
            }),
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    entry_body(body)
}

fn entry_body(body: &ir::Program) -> Option<bool> {
    use ir::{
        BattlefieldArrival, DelayedStart, EffectEvaluation, EffectSubjects, EntryController,
        EventSpec, Instruction, MovementDestination, ObjectEvent, ObjectFilter, ObjectRef,
        ObjectSet, Operation, PlayerRef,
    };
    let [
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
        Instruction::Effect {
            result: moved,
            operation:
                Operation::Move {
                    objects: ObjectSet::One(ObjectRef::AttachedToCurrentOrLastKnown(source)),
                    destination:
                        MovementDestination::Battlefield {
                            controller: EntryController::Player(PlayerRef::AbilityController),
                            arrival:
                                BattlefieldArrival {
                                    controller: None,
                                    counters,
                                    states,
                                    tapped,
                                },
                        },
                    qualifiers,
                },
        },
        Instruction::Effect {
            operation:
                Operation::Attach {
                    attachments: ObjectSet::One(ObjectRef::Source),
                    host,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateDelayedTrigger {
                    event,
                    start: DelayedStart::Immediately,
                    expires: None,
                    intervening_if: None,
                    body: sacrifice,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (matches!(source.as_ref(), ObjectRef::Source)
        && counters.is_empty()
        && states.is_empty()
        && qualifiers.is_empty()
        && swaps_host_to_linked_arrival(changes)
        && same_arrival(host, moved)
        && matches!(
            event.as_ref(),
            EventSpec::Object {
                event: ObjectEvent::LeavesBattlefield,
                objects: ObjectFilter::SameObject(ObjectRef::Source),
            }
        )
        && sacrifice_on_departure(sacrifice, moved))
    .then_some(*tapped)
}

fn swaps_host_to_linked_arrival(changes: &[ir::Change]) -> bool {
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

fn same_arrival(object: &ir::ObjectRef, moved: &ir::ResultId) -> bool {
    matches!(
        object,
        ir::ObjectRef::MoveArrivalAt { result, zone: ir::EventZone::Battlefield }
            if result.0 == moved.0
    )
}

fn sacrifice_on_departure(body: &ir::Program, moved: &ir::ResultId) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controller)),
                    objects: ir::ObjectSet::One(object),
                    choose: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    same_arrival(controller, moved) && same_arrival(object, moved)
}
