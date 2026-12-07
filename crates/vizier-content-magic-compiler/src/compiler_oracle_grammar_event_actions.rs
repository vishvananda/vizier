//! Tap, destroy and sacrifice effects tied to observed battlefield events.

use oracle_ir_grammar::model::{
    ir::{
        self, DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, EventSpec,
        EventZone, Expr, ObjectEvent, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet,
    },
    mtg_types::CardType,
};

use crate::{PermanentSetColor, PermanentType, compiler_triggers};

use super::{
    Lowered, attachment_damage::attached, aura::Host, color, is_source_entry, mechanics,
    zone_triggers::is_source_death,
};

#[path = "compiler_oracle_grammar_combat_counter_untap.rs"]
mod combat_counter_untap;
pub(super) use combat_counter_untap::lower as combat_counter_untap;

pub(super) fn lower(
    event: &EventSpec,
    operation: &Operation,
    host: Option<Host>,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    match operation {
        Operation::SetTapped { objects, tapped } => set_tapped(event, objects, *tapped),
        Operation::Destroy {
            objects,
            regeneration,
        } if *regeneration
            && matches!(objects, ObjectSet::One(ObjectRef::Source))
            && matches!(
                event,
                EventSpec::Player {
                    event: ir::PlayerEvent::Draws,
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    objects: None,
                }
            ) =>
        {
            Some(compiler_triggers::draw::destroy_source_on_draw())
        }
        Operation::Destroy {
            objects,
            regeneration,
        } => destroy(event, objects, *regeneration, host, source_type),
        Operation::Sacrifice {
            players: PlayerSet::One(player),
            objects,
            choose,
        } => sacrifice(event, player, objects, choose.as_ref(), host, source_type),
        _ => None,
    }
}

fn set_tapped(event: &EventSpec, objects: &ObjectSet, tapped: bool) -> Option<Lowered> {
    if !tapped {
        let EventSpec::Player {
            event: ir::PlayerEvent::EntersUnderControl,
            players: PlayerSet::All,
            objects: Some(ObjectFilter::AllOf(filters)),
        } = event
        else {
            return None;
        };
        return (matches!(objects, ObjectSet::One(ObjectRef::EventSubject))
            && matches!(
                filters.as_slice(),
                [
                    ObjectFilter::Tapped,
                    ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                ] | [
                    ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                    ObjectFilter::Tapped
                ]
            ))
        .then(compiler_triggers::entry_tapped::trigger);
    }
    if !is_source_entry(event) {
        return None;
    }
    let (kind, subtypes, color) = match objects.battlefield_filter()? {
        ObjectFilter::Subtype(kind) => (
            PermanentType::Land,
            vec![mechanics::land_label(kind)?.to_owned()],
            None,
        ),
        ObjectFilter::AllOf(filters) => {
            let ([
                ObjectFilter::Color(kind),
                ObjectFilter::CardType(CardType::Creature),
            ]
            | [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::Color(kind),
            ]) = filters.as_slice()
            else {
                return None;
            };
            let kind = color(kind)?;
            if kind == crate::ManaColor::Colorless {
                return None;
            }
            (
                PermanentType::Creature,
                Vec::new(),
                Some(PermanentSetColor::Constant(kind)),
            )
        }
        _ => return None,
    };
    let selector = compiler_triggers::ice::entry_tap_selector(vec![kind], subtypes, color);
    Some(compiler_triggers::source_entry_tap_object_set(selector))
}

fn sacrifice(
    event: &EventSpec,
    player: &PlayerRef,
    objects: &ObjectSet,
    choose: Option<&ir::Count>,
    host: Option<Host>,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    use compiler_triggers::ice::{ZoneSacrifice, zone_sacrifice};
    if choose.is_none()
        && host.is_some_and(Host::creature)
        && matches!(player, PlayerRef::AbilityController)
        && matches!(objects, ObjectSet::One(ObjectRef::Source))
        && damaged_attachment(event)
    {
        return Some(compiler_triggers::attached_damage_sacrifice::trigger());
    }
    if !matches!(choose, Some(ir::Count::AsManyAsCan(Expr::Constant(1)))) {
        return None;
    }
    match (event, player, objects.battlefield_filter()?) {
        (event, PlayerRef::AbilityController, ObjectFilter::CardType(kind))
            if is_source_entry(event) =>
        {
            match (kind, source_type?) {
                (CardType::Creature, PermanentType::Creature) => {
                    Some(zone_sacrifice(ZoneSacrifice::SourceCreatureEntry))
                }
                (CardType::Land, PermanentType::Land) => {
                    Some(compiler_triggers::enter_sacrifice::source_enters_sacrifices_land())
                }
                _ => None,
            }
        }
        (
            EventSpec::ZoneChange {
                from: Some(EventZone::Battlefield),
                to: EventZone::Graveyard,
                objects: ObjectFilter::CardType(CardType::Creature),
            },
            PlayerRef::ControllerOf(object),
            ObjectFilter::CardType(CardType::Land),
        ) if matches!(object.as_ref(), ObjectRef::EventSubject) => {
            Some(zone_sacrifice(ZoneSacrifice::CreatureDeath))
        }
        (
            EventSpec::Damage(DamageEvent {
                source_kind: ObjectKind::Permanent,
                sources: ObjectFilter::SameObject(source),
                recipients: DamageRecipients::Players(PlayerSet::All),
                kind: DamageKind::Combat,
                grouping: DamageGrouping::SourceRecipient,
                subject: DamageSubject::Source,
            }),
            PlayerRef::EventSubject,
            ObjectFilter::CardType(CardType::Land),
        ) if host.is_some_and(Host::creature) && attached(source) => {
            Some(compiler_triggers::attached_combat_sacrifice::land_sacrifice())
        }
        _ => None,
    }
}

fn destroy(
    event: &EventSpec,
    objects: &ObjectSet,
    regeneration: bool,
    host: Option<Host>,
    source_type: Option<PermanentType>,
) -> Option<Lowered> {
    if regeneration
        && host.is_some_and(Host::creature)
        && let Some(lowered) = destroy_after_attached_event(event, objects)
    {
        return Some(lowered);
    }
    if source_type != Some(PermanentType::Creature) || !combat_opponents(objects) {
        return None;
    }
    match (event, regeneration) {
        (event, false) if is_source_death(event) => Some((
            compiler_triggers::combat_relation::source_dies_destroy_related(),
            "trigger.source_dies_destroy_combat_opponents",
            "zone.destroy_related_objects",
        )),
        (
            EventSpec::Turn {
                point: ir::TurnPoint::CombatEnds,
                players: PlayerSet::All,
            },
            true,
        ) => Some(crate::compiler_ice_combat::end_of_combat_destroy_related()),
        _ => None,
    }
}

fn destroy_after_attached_event(event: &EventSpec, objects: &ObjectSet) -> Option<Lowered> {
    match (objects, event) {
        (ObjectSet::One(ObjectRef::EventSubject), event) if damaged_attachment(event) => {
            Some(compiler_triggers::attached_damage_destroy::trigger())
        }
        (ObjectSet::One(ObjectRef::EventSubject), EventSpec::AnyOf(events)) => {
            let tapped = |event: &EventSpec| {
                matches!(
                    event,
                    EventSpec::Object {
                        event: ObjectEvent::BecomesTapped,
                        objects: ObjectFilter::SameObject(object),
                    } if attached(object)
                )
            };
            matches!(
                events.as_slice(),
                [a, b] if (tapped(a) && damaged_attachment(b)) || (tapped(b) && damaged_attachment(a))
            )
            .then(compiler_triggers::attached_event_destroy::trigger)
        }
        (
            ObjectSet::One(ObjectRef::Damage(DamageSubject::Recipient)),
            EventSpec::Damage(DamageEvent {
                source_kind: ObjectKind::Permanent,
                sources: ObjectFilter::SameObject(source),
                recipients: DamageRecipients::Objects(ObjectFilter::CardType(CardType::Creature)),
                kind: DamageKind::Any,
                grouping: DamageGrouping::SourceRecipient,
                subject: DamageSubject::Source,
            }),
        ) if attached(source) => {
            Some(compiler_triggers::attached_damage_actions::recipient_destroy())
        }
        _ => None,
    }
}

fn damaged_attachment(event: &EventSpec) -> bool {
    matches!(
        event,
        EventSpec::Damage(DamageEvent {
            source_kind: ObjectKind::Any,
            sources: ObjectFilter::Any,
            recipients: DamageRecipients::Objects(ObjectFilter::SameObject(object)),
            kind: DamageKind::Any,
            grouping: DamageGrouping::Recipient,
            subject: DamageSubject::Recipient,
        }) if attached(object)
    )
}

fn combat_opponents(objects: &ObjectSet) -> bool {
    use ObjectFilter::{BlockedByObject, BlockingObject};

    let Some(ObjectFilter::AllOf(filters)) = objects.battlefield_filter() else {
        return false;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::AnyOf(roles),
    ]
    | [
        ObjectFilter::AnyOf(roles),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return false;
    };
    matches!(
        roles.as_slice(),
        [
            BlockedByObject(ObjectRef::Source),
            BlockingObject(ObjectRef::Source)
        ] | [
            BlockingObject(ObjectRef::Source),
            BlockedByObject(ObjectRef::Source)
        ]
    )
}
