//! Damage observed on a change of zone, tap, mana activation or upkeep.

use oracle_ir_grammar::model::{
    ir::{
        self, EventSpec, EventZone, Expr, ObjectEvent, ObjectFilter, ObjectRef, Operation,
        PlayerRef, PlayerSet, Recipients,
    },
    mtg_types::{CardType, SubType, SuperType},
};

use crate::{
    AbilityZone, BasicLandType, EffectSpec, PermanentType, SourceTapCondition,
    TriggerControllerScope, TriggerEffect, TriggerPlayer, TriggerStep, TriggerSubject,
    ability_spec, compiler_triggers,
};

use super::{Lowered, aura::Host, damage, permanents};

pub(super) fn tapped_draw(
    event: &EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                point: ir::TurnPoint::DrawStepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            }
        )
        || !matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ObjectRef::Source,
                filter: ObjectFilter::Tapped,
            }
        )
    {
        return None;
    }
    let (Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)), amount) =
        damage::from_source(super::single_operation(body)?)?
    else {
        return None;
    };
    Some(compiler_triggers::tapped_draw_step_damage(positive(
        amount,
    )?))
}

pub(super) fn lower(
    event: &EventSpec,
    operation: &Operation,
    aura: Option<Host>,
) -> Option<Lowered> {
    if let Some(lowered) = source_tap_damage_to_controller_and_creatures(event, operation) {
        return Some(lowered);
    }
    if let Operation::GainLife {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount: Expr::Constant(amount),
    } = operation
        && let EventSpec::AnyOf(events) = event
        && *amount > 0
    {
        let (permanent_type, scope, subject) = tap_or_activation_event(events, aura)?;
        return Some(tap_or_activation_change(
            permanent_type,
            scope,
            subject,
            TriggerEffect::GainLife {
                player: TriggerPlayer::AbilityController,
                amount: *amount,
            },
        ));
    }
    if let Operation::DealDamage {
        source,
        recipients: Recipients::Players(PlayerSet::One(PlayerRef::OwnerOf(object))),
        amount: Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
        && additional_damage.is_empty()
        && *amount > 0
        && aura.is_some_and(Host::creature)
        && super::attached_effects::resolution_host(source)
        && super::attached_effects::resolution_host(object)
        && matches!(
            event,
            EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: PlayerSet::One(PlayerRef::AbilityController),
            }
        )
    {
        return Some(
            compiler_triggers::attached_upkeep_damage_owner::deal_damage_to_owner(*amount),
        );
    }

    if let Some((Recipients::Players(PlayerSet::All), amount)) = damage::from_source(operation)
        && matches!(
            super::attachment_damage::own_step(event),
            Some(ir::TurnPoint::DrawStepBegins)
        )
    {
        let trigger = ability_spec::step_trigger_spec(
            TriggerStep::Draw,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
        );
        return Some(
            crate::compiler_source_counters::step_each_player_counter_damage(
                trigger,
                super::attachment_damage::source_counter_count(amount)?,
            ),
        );
    }
    let (Recipients::Players(PlayerSet::One(player)), amount) = damage::from_source(operation)?
    else {
        return None;
    };
    match player {
        PlayerRef::ControllerOf(object) if matches!(object.as_ref(), ObjectRef::EventSubject) => {
            event_controller_damage(event, amount, aura)
        }
        PlayerRef::EventSubject => match event {
            EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players,
            } => upkeep_damage(players, amount, aura),
            EventSpec::Player {
                event: ir::PlayerEvent::TapsForMana,
                players: PlayerSet::All,
                objects: Some(ObjectFilter::CardType(CardType::Land)),
            } => Some((
                ability_spec::land_player_damage(positive(amount)?),
                "trigger.land_tapped_for_mana_damage",
                "trigger.mana_activation_player_damage",
            )),
            _ => None,
        },
        PlayerRef::AbilityController
            if matches!(
                event,
                EventSpec::Object {
                    event: ObjectEvent::BecomesTapped,
                    objects: ObjectFilter::SameObject(ObjectRef::Source),
                }
            ) =>
        {
            Some((
                ability_spec::source_tapped_controller_damage(positive(amount)?),
                "trigger.source_becomes_tapped_damage_controller",
                "trigger.source_tap_controller_damage",
            ))
        }
        _ => None,
    }
}

fn source_tap_damage_to_controller_and_creatures(
    event: &EventSpec,
    operation: &Operation,
) -> Option<Lowered> {
    use ir::{
        ObjectKind::Permanent, ObjectSet::Zone, PlayerRef::AbilityController, ZoneScope::Shared,
    };
    if !matches!(
        event,
        EventSpec::Object {
            event: ObjectEvent::BecomesTapped,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        }
    ) {
        return None;
    }
    let (Recipients::Union(recipients), amount) = damage::from_source(operation)? else {
        return None;
    };
    let ([
        Recipients::Players(PlayerSet::One(AbilityController)),
        Recipients::Objects(objects),
    ]
    | [
        Recipients::Objects(objects),
        Recipients::Players(PlayerSet::One(AbilityController)),
    ]) = recipients.as_slice()
    else {
        return None;
    };
    let Zone {
        scope: Shared(EventZone::Battlefield),
        kind: Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let ([
        ObjectFilter::CardType(CardType::Creature),
        ObjectFilter::ControlledBy(PlayerSet::One(AbilityController)),
    ]
    | [
        ObjectFilter::ControlledBy(PlayerSet::One(AbilityController)),
        ObjectFilter::CardType(CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    Some((
        ability_spec::source_tapped_controller_and_creatures_damage(positive(amount)?),
        "trigger.source_tap_controller_and_creature_damage",
        "trigger.source_tap_controller_and_creature_damage",
    ))
}

fn event_controller_damage(
    event: &EventSpec,
    amount: &Expr,
    aura: Option<Host>,
) -> Option<Lowered> {
    use compiler_triggers::land_damage::land_controller_damage;
    match event {
        EventSpec::ZoneChange {
            from: None,
            to: EventZone::Battlefield,
            objects: ObjectFilter::CardType(CardType::Land),
        } => Some(land_controller_damage(
            None,
            Some(AbilityZone::Battlefield),
            positive(amount)?,
        )),
        EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects,
        } if land_put_into_any_graveyard(objects) => Some(land_controller_damage(
            Some(AbilityZone::Battlefield),
            Some(AbilityZone::Graveyard),
            positive(amount)?,
        )),
        EventSpec::ZoneChange {
            from: Some(EventZone::Battlefield),
            to: EventZone::Graveyard,
            objects: ObjectFilter::SameObject(object),
        } if attached(object)
            && aura.is_some_and(Host::creature)
            && matches!(
                amount,
                Expr::ObjectProperty {
                    object: ObjectRef::EventSubject,
                    property: ir::Property::Toughness,
                    information: ir::Information::CurrentOrLastKnown,
                }
            ) =>
        {
            Some(compiler_triggers::attached_creature_death_toughness_damage())
        }
        EventSpec::Object {
            event: ObjectEvent::BecomesTapped,
            objects: ObjectFilter::SameObject(object),
        } if attached(object) => {
            let host = aura?;
            let amount = positive(amount)?;
            if host.creature() {
                Some(
                    compiler_triggers::attached_tap_damage::tapped_creature_controller_damage(
                        amount,
                    ),
                )
            } else if host.land() {
                Some((
                    ability_spec::attached_controller_damage(amount),
                    "trigger.attached_permanent_becomes_tapped_damage_controller",
                    "trigger.attached_permanent_tap_controller_damage",
                ))
            } else {
                None
            }
        }
        EventSpec::AnyOf(events) => tap_or_activation_damage(events, positive(amount)?, aura),
        _ => None,
    }
}

fn land_put_into_any_graveyard(objects: &ObjectFilter) -> bool {
    use ObjectFilter::{AllOf, CardType as Type, OwnedBy};
    match objects {
        Type(CardType::Land) => true,
        AllOf(filters) => matches!(
            filters.as_slice(),
            [Type(CardType::Land), OwnedBy(PlayerSet::All)]
                | [OwnedBy(PlayerSet::All), Type(CardType::Land)]
        ),
        _ => false,
    }
}

fn tap_or_activation_damage(
    events: &[EventSpec],
    amount: i64,
    aura: Option<Host>,
) -> Option<Lowered> {
    let (permanent_type, scope, subject) = tap_or_activation_event(events, aura)?;
    Some(tap_or_activation_change(
        permanent_type,
        scope,
        subject,
        TriggerEffect::DealDamage {
            player: TriggerPlayer::ActivePlayer,
            amount,
        },
    ))
}

fn tap_or_activation_event(
    events: &[EventSpec],
    aura: Option<Host>,
) -> Option<(PermanentType, TriggerControllerScope, TriggerSubject)> {
    use super::target_move::permanent_type as map_type;
    use ObjectFilter::{AbilityOf, Not, OnStack};

    use EventSpec::{Activated, Object};
    let ([
        Object {
            event: ObjectEvent::BecomesTapped,
            objects,
        },
        Activated {
            players,
            abilities: ObjectFilter::AllOf(filters),
        },
    ]
    | [
        Activated {
            players,
            abilities: ObjectFilter::AllOf(filters),
        },
        Object {
            event: ObjectEvent::BecomesTapped,
            objects,
        },
    ]) = events
    else {
        return None;
    };
    let ([AbilityOf(subject), Not(excluded)] | [Not(excluded), AbilityOf(subject)]) =
        filters.as_slice()
    else {
        return None;
    };
    if !matches!(excluded.as_ref(), OnStack(ir::StackTrait::TapSymbolInCost)) {
        return None;
    }
    let (permanent_type, scope, subject) = match (objects, subject.as_ref(), players, aura) {
        (ObjectFilter::CardType(tapped), ObjectFilter::CardType(activated), PlayerSet::All, _)
            if map_type(tapped) == map_type(activated) =>
        {
            (
                map_type(tapped)?,
                TriggerControllerScope::Any,
                TriggerSubject::Any,
            )
        }
        (
            ObjectFilter::SameObject(tap),
            ObjectFilter::SameObject(activate),
            PlayerSet::All,
            Some(Host::Artifact),
        ) if attached(tap) && attached(activate) => (
            PermanentType::Artifact,
            TriggerControllerScope::Any,
            TriggerSubject::AttachedObject,
        ),
        (
            ObjectFilter::AllOf(filters),
            ObjectFilter::CardType(activated),
            PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            _,
        ) if filters.len() == 2
            && filters.iter().any(
                |filter| matches!(filter, ObjectFilter::CardType(tapped) if map_type(tapped) == map_type(activated)),
            )
            && filters.iter().any(|filter| {
                matches!(
                    filter,
                    ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(
                        PlayerRef::AbilityController
                    ),)
                )
            }) =>
        {
            (
                map_type(activated)?,
                TriggerControllerScope::OpponentOfSourceController,
                TriggerSubject::Any,
            )
        }
        _ => return None,
    };
    Some((permanent_type, scope, subject))
}

fn tap_or_activation_change(
    permanent_type: PermanentType,
    scope: TriggerControllerScope,
    subject: TriggerSubject,
    effect: TriggerEffect,
) -> Lowered {
    (
        ability_spec::permanent_tap_or_nontap_activation_player_change(
            permanent_type,
            scope,
            subject,
            effect,
        ),
        "trigger.permanent_tap_or_nontap_activation_player_change",
        "trigger.permanent_tap_or_nontap_activation_player_change",
    )
}

fn upkeep_damage(players: &PlayerSet, amount: &Expr, aura: Option<Host>) -> Option<Lowered> {
    match players {
        PlayerSet::One(PlayerRef::ControllerOf(object)) if attached(object) => {
            let host = aura?;
            if let Some(amount) = positive(amount) {
                (host.creature()
                    || host.land()
                    || matches!(host, Host::Artifact | Host::Enchantment))
                .then(|| compiler_triggers::attached_controller_upkeep_damage(amount))
            } else {
                host.creature().then_some(())?;
                let Expr::CountCounters {
                    recipients,
                    kind: Some(kind),
                    information: ir::Information::CurrentOrLastKnown,
                } = amount
                else {
                    return None;
                };
                if !matches!(
                    recipients.as_ref(),
                    Recipients::Objects(ir::ObjectSet::One(ObjectRef::Source))
                ) {
                    return None;
                }
                Some(
                    compiler_triggers::aura_card_capabilities::upkeep_counter_damage(
                        permanents::counter(kind)?,
                    ),
                )
            }
        }
        PlayerSet::All => {
            let (effect, syntax, mechanic) = each_upkeep_amount(amount)?;
            Some((
                ability_spec::step_trigger_ast(
                    TriggerStep::Upkeep,
                    TriggerControllerScope::Any,
                    SourceTapCondition::Any,
                    EffectSpec::TriggerPlayerChange { effect },
                ),
                syntax,
                mechanic,
            ))
        }
        _ => None,
    }
}

fn each_upkeep_amount(amount: &Expr) -> Option<(TriggerEffect, &'static str, &'static str)> {
    use ObjectFilter::{CardType as Type, Not, Subtype, Supertype};
    let player = TriggerPlayer::ActivePlayer;
    let current = match amount {
        Expr::AsOf {
            moment: ir::Moment::TurnBegan,
            value,
        } => {
            let filters = counted_active_player_permanents(value)?;
            if filters.len() != 2
                || !filters.iter().any(|filter| matches!(filter, Type(CardType::Land)))
                || !filters.iter().any(|filter| matches!(filter, Not(inner) if matches!(inner.as_ref(), ObjectFilter::Tapped)))
            {
                return None;
            }
            return Some((
                TriggerEffect::DealDamageEqualToUntappedLandsAtTurnStart { player },
                "trigger.each_player_upkeep_turn_start_untapped_land_damage",
                "trigger.upkeep_active_player_locked_damage",
            ));
        }
        _ => counted_active_player_permanents(amount)?,
    };
    match current.as_slice() {
        [Type(CardType::Land), Supertype(SuperType::Snow)]
        | [Supertype(SuperType::Snow), Type(CardType::Land)] => Some((
            TriggerEffect::DealDamageEqualToControlledSnowLands { player },
            "trigger.each_player_upkeep_controlled_snow_land_damage",
            "trigger.upkeep_active_player_snow_land_damage",
        )),
        [Subtype(kind)] => Some((
            TriggerEffect::DealDamageEqualToControlledBasicLands {
                player,
                land_type: match kind {
                    SubType::Plains => BasicLandType::Plains,
                    SubType::Island => BasicLandType::Island,
                    SubType::Swamp => BasicLandType::Swamp,
                    SubType::Mountain => BasicLandType::Mountain,
                    SubType::Forest => BasicLandType::Forest,
                    _ => return None,
                },
            },
            "trigger.each_player_upkeep_controlled_basic_land_damage",
            "trigger.upkeep_active_player_dynamic_damage",
        )),
        _ => None,
    }
}

fn counted_active_player_permanents(amount: &Expr) -> Option<Vec<&ObjectFilter>> {
    let Expr::CountObjects(objects) = amount else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let mut remaining = Vec::new();
    let mut saw_controller = false;
    for filter in filters {
        if matches!(
            filter,
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::EventSubject))
        ) {
            if saw_controller {
                return None;
            }
            saw_controller = true;
        } else {
            remaining.push(filter);
        }
    }
    saw_controller.then_some(remaining)
}

fn positive(amount: &Expr) -> Option<i64> {
    let Expr::Constant(amount) = amount else {
        return None;
    };
    (*amount > 0).then_some(*amount)
}

fn attached(object: &ObjectRef) -> bool {
    matches!(object, ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
}
