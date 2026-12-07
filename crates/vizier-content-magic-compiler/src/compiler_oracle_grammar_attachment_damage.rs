//! Damage dealt by or to an Aura's attached object.

use oracle_ir_grammar::model::ir::{
    self, DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, EventSpec,
    EventZone, Expr, ObjectEvent, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operation,
    PlayerRef, PlayerSet, Recipients, TurnPoint,
};

use crate::{TargetSpecPredicate, compiler_triggers};

use super::{Lowered, aura::Host, damage, is_source_entry, permanents, single_announced_target};

pub(super) fn lower(
    host: Host,
    event: &EventSpec,
    announcement: &ir::Announcement,
    operation: &Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    let Operation::DealDamage {
        source,
        recipients,
        amount,
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if host.creature()
        && super::unannounced(announcement)
        && matches!(source, ObjectRef::Source)
        && matches!((event, recipients),
            (
                EventSpec::ZoneChange { objects, from: Some(EventZone::Battlefield), to: EventZone::Graveyard },
                Recipients::Players(PlayerSet::One(PlayerRef::ControllerOf(controller))),
            ) if attached_filter(objects) && matches!(controller.as_ref(), ObjectRef::EventSubject)
        )
        && let Expr::Constant(amount) = amount
        && *amount > 0
    {
        return Some(
            compiler_triggers::aura_card_capabilities::attached_death_damage_to_controller(*amount),
        );
    }
    if let Some(target) = single_announced_target(announcement) {
        if !host.creature() || damage::target(target, recipients)? != TargetSpecPredicate::Any {
            return None;
        }
        return match (event, source, amount) {
            (
                EventSpec::Object {
                    event: ObjectEvent::Attacks,
                    objects,
                },
                ObjectRef::EventSubject,
                Expr::Constant(amount),
            ) if *amount > 0 && attached_filter(objects) => {
                Some(compiler_triggers::attached_attack_damage::attack_damage(
                    *amount,
                    TargetSpecPredicate::Any,
                ))
            }
            (
                EventSpec::ZoneChange {
                    from: Some(EventZone::Battlefield),
                    to: EventZone::Graveyard,
                    objects,
                },
                ObjectRef::Source,
                amount,
            ) if attached_filter(objects) => Some(
                compiler_triggers::aura_card_capabilities::attached_death_counter_damage(
                    source_counter_count(amount)?,
                    TargetSpecPredicate::Any,
                ),
            ),
            _ => None,
        };
    }
    if !super::unannounced(announcement) {
        return None;
    }
    if host.creature()
        && let (EventSpec::Damage(event), Expr::EventAmount) = (event, amount)
    {
        return observed(event, source, recipients);
    }
    let (ObjectRef::Source, Expr::Constant(amount)) = (source, amount) else {
        return None;
    };
    if *amount <= 0 {
        return None;
    }
    match recipients {
        Recipients::Objects(ObjectSet::One(object))
            if host.creature() && super::attached_effects::resolution_host(object) =>
        {
            if is_source_entry(event) {
                let legacy =
                    clause.is_some_and(|clause| clause.contains(" enters the battlefield, "));
                Some(compiler_triggers::attached_fixed_damage::entry_damage(
                    *amount, legacy,
                ))
            } else if matches!(own_step(event), Some(TurnPoint::UpkeepBegins)) {
                Some(compiler_triggers::attached_fixed_damage::upkeep_damage(
                    *amount,
                ))
            } else {
                None
            }
        }
        Recipients::Players(PlayerSet::One(PlayerRef::ControllerOf(object)))
            if matches!(host, Host::Artifact)
                && super::attached_effects::resolution_host(object)
                && matches!(own_step(event), Some(TurnPoint::EndStepBegins)) =>
        {
            Some(compiler_triggers::attached_end_step_damage::artifact_damage(*amount))
        }
        _ => None,
    }
}

fn observed(event: &DamageEvent, source: &ObjectRef, recipients: &Recipients) -> Option<Lowered> {
    match (event, source, recipients) {
        (
            DamageEvent {
                source_kind: ObjectKind::Permanent,
                sources,
                recipients: DamageRecipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
                kind: DamageKind::Any,
                grouping: DamageGrouping::SourceRecipient,
                subject: DamageSubject::Source,
            },
            ObjectRef::Source,
            Recipients::Players(PlayerSet::One(PlayerRef::ControllerOf(object))),
        ) if attached_filter(sources) && matches!(object.as_ref(), ObjectRef::EventSubject) => {
            Some(compiler_triggers::attached_damage::backfire())
        }
        (
            DamageEvent {
                source_kind: ObjectKind::Any,
                sources: ObjectFilter::Any,
                recipients: DamageRecipients::Objects(damaged),
                kind: DamageKind::Any,
                grouping: DamageGrouping::Recipient,
                subject: DamageSubject::Recipient,
            },
            ObjectRef::Source | ObjectRef::EventSubject,
            Recipients::Players(PlayerSet::One(PlayerRef::ControllerOf(object))),
        ) if attached_filter(damaged) && matches!(object.as_ref(), ObjectRef::EventSubject) => {
            Some(
                compiler_triggers::attached_damage_received_life::received_damage_to_controller(
                    matches!(source, ObjectRef::EventSubject),
                ),
            )
        }
        (
            DamageEvent {
                source_kind: ObjectKind::Permanent,
                sources,
                recipients: DamageRecipients::Any,
                kind: DamageKind::Any,
                grouping: DamageGrouping::Source,
                subject: DamageSubject::Source,
            },
            ObjectRef::Source,
            Recipients::Objects(ObjectSet::One(ObjectRef::EventSubject)),
        ) if attached_filter(sources) => {
            Some(compiler_triggers::attached_damage_reflection::reflect())
        }
        _ => None,
    }
}

pub(super) fn source_counter_count(amount: &Expr) -> Option<crate::CounterKind> {
    let Expr::CountCounters {
        recipients,
        kind: Some(kind),
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return None;
    };
    matches!(
        recipients.as_ref(),
        Recipients::Objects(ObjectSet::One(ObjectRef::Source))
    )
    .then_some(())?;
    permanents::counter(kind)
}

pub(super) fn own_step(event: &EventSpec) -> Option<&TurnPoint> {
    let EventSpec::Turn {
        point,
        players: PlayerSet::One(PlayerRef::AbilityController),
    } = event
    else {
        return None;
    };
    Some(point)
}

pub(super) fn attached(object: &ObjectRef) -> bool {
    matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
}

fn attached_filter(filter: &ObjectFilter) -> bool {
    matches!(filter, ObjectFilter::SameObject(object) if attached(object))
}
