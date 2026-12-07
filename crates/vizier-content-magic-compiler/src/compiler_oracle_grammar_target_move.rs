//! Targeted destruction and movement between public zones and hands.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};

use crate::ability_spec::{
    activated_effects, destroy_target_predicate, move_target_predicate, one, spell_effects,
};
use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, DestroyTargetSelector, EffectPrimitive,
    EffectSpec, MoveTargetSelector, PermanentType, TargetSpecControllerRelation,
    TargetSpecOwnerRelation, TargetSpecPredicate, ZoneMoveDestination,
};

use super::{Lowered, single_announced_target, spell_program, target_domain, unannounced};

#[path = "compiler_oracle_grammar_bounded_owner_hand.rs"]
mod bounded_owner_hand;
pub(super) use bounded_owner_hand::spell as return_bounded_targets;

#[path = "compiler_oracle_grammar_activated_movement.rs"]
mod activated_movement;
pub(super) use activated_movement::lower as activated_sequence;

#[path = "compiler_oracle_grammar_owner_library.rs"]
mod owner_library;

#[path = "compiler_oracle_grammar_owner_hand_target.rs"]
mod owner_hand_target;
pub(super) use owner_library::trigger as library_move_trigger;

#[path = "compiler_oracle_grammar_graveyard_move_target.rs"]
mod graveyard_move_target;
pub(super) use graveyard_move_target::trigger as graveyard_return_trigger;

pub(in crate::compiler::oracle_grammar) fn first_target(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        })
    )
}

pub(super) fn activated_destruction(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    regeneration: bool,
    aura_host: Option<super::aura::Host>,
) -> Option<Lowered> {
    if regeneration
        && additional.is_none()
        && unannounced(announcement)
        && aura_host.is_some()
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
    {
        return Some((
            activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::Source,
                    regeneration_allowed: true,
                }],
                None,
            ),
            "activated.destroy_source_aura",
            "zone.destroy_source",
        ));
    }
    if regeneration
        && additional.is_none()
        && unannounced(announcement)
        && aura_host.is_some_and(super::aura::Host::land)
        && matches!(objects, ir::ObjectSet::One(object) if super::attached_effects::resolution_host(object))
    {
        return Some((
            activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::AttachedObject,
                    regeneration_allowed: true,
                }],
                None,
            ),
            "activated.destroy_attached_land",
            "permanent.destroy_attached",
        ));
    }
    if first_target(objects) {
        let predicate = destruction_target(announcement)?;
        let (syntax, mechanic) = crate::compiler_destruction::activated_contract(regeneration);
        return Some((
            AbilityAst::ActivatedEffects {
                activation,
                additional_costs: additional.into_iter().collect(),
                targets: vec![one(predicate)],
                mode_choice: None,
                effects: vec![EffectSpec::DestroyObject {
                    recipient: crate::EffectRecipient::Target,
                    regeneration_allowed: regeneration,
                }],
                duration: None,
            },
            syntax,
            mechanic,
        ));
    }
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects
    else {
        return None;
    };
    if !unannounced(announcement) || additional.is_some() {
        return None;
    }
    let (syntax, mechanic) = if regeneration {
        ("activated.destroy_all_permanent_types", "zone.destroy_all")
    } else {
        (
            "activated.destroy_all_without_regeneration",
            "zone.destroy_all_without_regeneration",
        )
    };
    Some((
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::DestroyAll {
                selector: crate::PermanentSelector::CardTypes(permanent_type_alternatives(filter)?),
                regeneration_allowed: regeneration,
            }],
            None,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn activated(
    activation: ActivationSpec,
    additional: Option<AdditionalCostSpec>,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{EventZone, MovementDestination, ObjectFilter, ObjectSet, PlayerRef, PlayerSet};

    if let Some((AbilityAst::SpellEffects(spell), _, mechanic)) =
        return_up_to_two_graveyard_creatures(announcement, operation)
            .or_else(|| return_bounded_targets(announcement, operation))
    {
        return Some((
            AbilityAst::ActivatedEffects {
                activation,
                additional_costs: additional.into_iter().collect(),
                targets: spell.targets,
                mode_choice: None,
                effects: spell.effects,
                duration: spell.duration,
            },
            "activated.move_target",
            mechanic,
        ));
    }
    let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    if unannounced(announcement)
        && matches!(objects, ObjectSet::One(ir::ObjectRef::Source))
        && let MovementDestination::OwnersHand(arrival) = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && !activation.source_disposition.leaves_battlefield()
    {
        return Some(
            crate::compiler_activated::source_return::return_to_owner_hand(
                activation,
                additional.into_iter().collect(),
            ),
        );
    }
    let target = single_announced_target(announcement)?;
    if let (
        ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players:
                        PlayerSet::One(PlayerRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        }),
                },
            kind: ir::ObjectKind::Card,
            filter: ObjectFilter::Any,
        },
        MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        },
    ) = (objects, destination)
    {
        return (matches!(target.kind, ir::TargetKind::Player)
            && matches!(target.filter, ObjectFilter::Any)
            && matches!(target.players, Some(PlayerSet::All))
            && arrival.counters.is_empty()
            && arrival.states.is_empty())
        .then(|| {
            crate::compiler_zone_move::exile_target_player_graveyard(
                activation,
                additional.into_iter().collect(),
            )
        });
    }
    if target.players.is_some() || !first_target(objects) {
        return None;
    }
    let battlefield = target_domain(target, &ir::ObjectKind::Permanent, EventZone::Battlefield);
    let (AbilityAst::SpellEffects(spell), _, mechanic) =
        movement(target, battlefield, destination)?
    else {
        return None;
    };
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: spell.targets,
            mode_choice: None,
            effects: spell.effects,
            duration: spell.duration,
        },
        "activated.move_target",
        mechanic,
    ))
}

pub(super) fn return_two_creatures(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = return_hand_group(announcement, operation)?;
    (matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(2)))
        && super::creature_permanent(target))
    .then(crate::compiler_zone_move::return_two_creatures)
}

pub(super) fn exile_artifact_group(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = super::lone_target_slot(announcement)?;
    let ir::Count::Exactly(ir::Expr::Constant(count)) = target.count else {
        return None;
    };
    let ir::Operation::Move {
        objects: ir::ObjectSet::Targets(ir::TargetSlot(0)),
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
    if target.players.is_some()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || !matches!(
            target.filter,
            ir::ObjectFilter::CardType(CardType::Artifact)
        )
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || count <= 1
    {
        return None;
    }
    Some(crate::compiler_target_exile::exile_artifact_group(
        spell_program::bounded_count(count)?,
    ))
}

pub(super) fn order_target_graveyard_cards(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Count, EventZone, Expr, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet};

    let [player, cards] = announcement.targets.as_slice() else {
        return None;
    };
    if announcement.modes.is_some()
        || [player, cards].iter().any(|target| {
            target.distribute.is_some()
                || !target.constraints.is_empty()
                || target.chooser.is_some()
        })
        || player.slot.0 != 0
        || !matches!(player.count, Count::Exactly(Expr::Constant(1)))
        || !spell_program::plain_player(player)
        || cards.slot.0 != 1
        || cards.players.is_some()
        || !matches!(cards.count, Count::AnyNumber)
        || !target_domain(cards, &ObjectKind::Card, EventZone::Graveyard)
    {
        return None;
    }
    let ObjectFilter::AllOf(filters) = &cards.filter else {
        return None;
    };
    let ([kind, ObjectFilter::InZone(scope)] | [ObjectFilter::InZone(scope), kind]) =
        filters.as_slice()
    else {
        return None;
    };
    if !matches!(
        scope,
        ir::ZoneScope::Players {
            zone: EventZone::Graveyard,
            players: PlayerSet::One(PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }),
        }
    ) {
        return None;
    }
    let ir::Operation::Move {
        objects: ObjectSet::Targets(ir::TargetSlot(1)),
        destination:
            ir::MovementDestination::Library {
                position: ir::LibraryPosition::Top,
                order: ir::MovementOrder::DestinationDefault,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() || !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    Some(crate::compiler_ordered_zones::order_target_graveyard_cards(
        type_filter(kind)?,
    ))
}

pub(super) fn return_up_to_two_graveyard_creatures(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = return_hand_group(announcement, operation)?;
    (matches!(target.count, ir::Count::UpTo(ir::Expr::Constant(2)))
        && controller_graveyard_type(target) == Some(PermanentType::Creature))
    .then(crate::compiler_zone_move::return_up_to_two_creature_cards)
}

pub(in crate::compiler::oracle_grammar) fn battlefield_owner_hand(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    let target = super::single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(
        operation,
        ir::Operation::Move {
            destination: ir::MovementDestination::OwnersHand(_),
            ..
        }
    ) {
        return None;
    }
    spell(target, operation)
}

pub(super) fn entry_target_return(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    if !super::is_source_entry(event) {
        return None;
    }
    let (lowered, syntax) = if let Some(bounded) =
        return_up_to_two_graveyard_creatures(announcement, operation)
    {
        (bounded, "trigger.source_enters_bounded_graveyard_return")
    } else if let Some(bounded) = return_bounded_targets(announcement, operation) {
        (bounded, "trigger.source_enters_bounded_target_return")
    } else {
        let target = super::single_target(announcement)?;
        let ir::Operation::Move {
            objects,
            destination: destination @ ir::MovementDestination::OwnersHand(_),
            qualifiers,
        } = operation
        else {
            return None;
        };
        if !first_target(objects) || !qualifiers.is_empty() {
            return None;
        }
        let battlefield = target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        );
        if !battlefield && !target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
            return None;
        }
        if !battlefield
            && controller_graveyard_filter(target)
                .and_then(super::graveyard_triggers::spell_types)
                .is_some()
        {
            return None;
        }
        (
            movement(target, battlefield, destination)?,
            "trigger.source_enters_target_return",
        )
    };
    crate::compiler_zone_move::entry_return_trigger(lowered, syntax)
}

fn return_hand_group<'a>(
    announcement: &'a ir::Announcement,
    operation: &ir::Operation,
) -> Option<&'a ir::TargetSpec> {
    let target = super::lone_target_slot(announcement)?;
    let ir::Operation::Move {
        objects: ir::ObjectSet::Targets(ir::TargetSlot(0)),
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    if target.players.is_some()
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(target)
}

pub(super) fn spell(target: &ir::TargetSpec, operation: &ir::Operation) -> Option<Lowered> {
    let battlefield = target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    );
    match operation {
        ir::Operation::Destroy {
            objects,
            regeneration,
        } if battlefield && first_target(objects) => crate::compiler_destruction::spell_target(
            destruction_filter(&target.filter)
                .or_else(|| spell_program::creature_filter(target))?,
            *regeneration,
        ),
        ir::Operation::Move {
            objects,
            destination,
            qualifiers,
        } if first_target(objects) && qualifiers.is_empty() => {
            movement(target, battlefield, destination)
        }
        _ => None,
    }
}

pub(super) fn move_owned_permanents_to_hand(
    target: &ir::TargetSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    if !spell_program::plain_player(target) {
        return None;
    }
    let ir::Operation::Move {
        objects:
            ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ObjectFilter::AllOf(filters),
            },
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !arrival.states.is_empty() || !arrival.counters.is_empty() || !qualifiers.is_empty() {
        return None;
    }
    let kind = match filters.as_slice() {
        [kind, ObjectFilter::OwnedBy(owner)] | [ObjectFilter::OwnedBy(owner), kind]
            if matches!(
                owner,
                PlayerSet::One(PlayerRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0
                })
            ) =>
        {
            kind
        }
        _ => return None,
    };
    Some(crate::compiler_zone_move::move_owned_permanents_to_hand(
        type_filter(kind)?,
    ))
}

pub(super) fn movement(
    target: &ir::TargetSpec,
    battlefield: bool,
    destination: &ir::MovementDestination,
) -> Option<Lowered> {
    let (predicate, destination, syntax, mechanic) = match destination {
        ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            let predicate = if battlefield {
                battlefield_move_target(target)
                    .or_else(|| owner_hand_target::battlefield_target(&target.filter))?
            } else if target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack)
                && matches!(target.filter, ir::ObjectFilter::Any)
            {
                TargetSpecPredicate::Spell
            } else {
                graveyard_move_target::target(target)?
            };
            (
                predicate,
                ZoneMoveDestination::OwnerHand,
                "spell.move_target_owner_hand",
                "zone.move",
            )
        }
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            let (predicate, syntax, mechanic) = if battlefield {
                (
                    TargetSpecPredicate::PermanentTypes(permanent_type_alternatives(
                        &target.filter,
                    )?),
                    "spell.exile_target_permanent_type",
                    "zone.exile_target_permanent_type",
                )
            } else {
                (
                    card_in_any_graveyard(target)?,
                    "spell.exile_target_graveyard_card",
                    "zone.exile_target_graveyard_card",
                )
            };
            (
                predicate,
                ZoneMoveDestination::SharedRegion {
                    region: vizier_rules::RegionKind::Exile,
                    placement: crate::ZoneMovePlacement::Top,
                },
                syntax,
                mechanic,
            )
        }
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Top,
            order: ir::MovementOrder::DestinationDefault,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => (
            owner_library::target_predicate(target, battlefield)?,
            ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Library,
                placement: crate::ZoneMovePlacement::Top,
            },
            "spell.move_target_owner_library_top",
            "zone.move_target_owner_library_top",
        ),
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Bottom,
            order: ir::MovementOrder::DestinationDefault,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => (
            owner_library::bottom_target_predicate(target, battlefield)?,
            ZoneMoveDestination::OwnerRegion {
                region: vizier_rules::RegionKind::Library,
                placement: crate::ZoneMovePlacement::Bottom,
            },
            "spell.move_target_owner_library_bottom",
            "zone.move_target_owner_library_bottom",
        ),
        ir::MovementDestination::Battlefield { .. } => (
            reanimate_creature(target, destination)?,
            ZoneMoveDestination::SourceControllerBattlefield,
            "spell.move_target_source_controller_battlefield",
            "zone.move",
        ),
        _ => return None,
    };
    Some((
        spell_effects(
            vec![one(predicate)],
            vec![EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                destination.into(),
            ))],
            None,
        ),
        syntax,
        mechanic,
    ))
}

fn card_in_any_graveyard(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    (target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard)
        && matches!(target.filter, ir::ObjectFilter::Any))
    .then_some(TargetSpecPredicate::ZoneCards {
        zone: crate::AbilityZone::Graveyard,
        card_types: Vec::new(),
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
    })
}

fn reanimate_creature(
    target: &ir::TargetSpec,
    destination: &ir::MovementDestination,
) -> Option<TargetSpecPredicate> {
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::AbilityController),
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
    if !counters.is_empty() || !states.is_empty() {
        return None;
    }
    if target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard)
        && matches!(
            target.filter,
            ir::ObjectFilter::CardType(CardType::Creature)
        )
    {
        return Some(TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types: vec![PermanentType::Creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
        });
    }
    (controller_graveyard_type(target)? == PermanentType::Creature)
        .then(|| controller_graveyard(target))
        .flatten()
}

fn battlefield_move_target(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    let filter = &target.filter;
    Some(match filter {
        ir::ObjectFilter::Any => TargetSpecPredicate::Permanent,
        ir::ObjectFilter::CardType(_) | ir::ObjectFilter::AnyOf(_) => move_target_predicate(
            &MoveTargetSelector::BattlefieldPermanentTypes(permanent_type_alternatives(filter)?),
        ),
        filter if super::activation::controlled_creatures(filter) => {
            crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                crate::TargetSpecControllerRelation::SourceController,
            )
        }
        ir::ObjectFilter::Not(excluded)
            if matches!(
                excluded.as_ref(),
                ir::ObjectFilter::CardType(CardType::Land)
            ) =>
        {
            crate::compiler_zone_move::nonland_permanent_predicate()
        }
        ObjectFilter::AllOf(filters)
            if matches!(
                filters.as_slice(),
                [ObjectFilter::Not(excluded), ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))]
                    | [ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)), ObjectFilter::Not(excluded)]
                    if matches!(excluded.as_ref(), ObjectFilter::CardType(CardType::Land))
            ) =>
        {
            let mut predicate = crate::compiler_zone_move::nonland_permanent_predicate();
            let TargetSpecPredicate::PermanentCharacteristics { controller, .. } = &mut predicate
            else {
                return None;
            };
            *controller = TargetSpecControllerRelation::SourceController;
            predicate
        }
        ObjectFilter::Not(excluded)
            if matches!(
                excluded.as_ref(),
                ObjectFilter::State(ir::ObjectState::Enchanted)
            ) =>
        {
            TargetSpecPredicate::PermanentNotEnchanted
        }
        ObjectFilter::AllOf(filters)
            if matches!(filters.as_slice(),
                [ObjectFilter::CardType(CardType::Land), ObjectFilter::Not(excluded),
                 ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))]
                if matches!(excluded.as_ref(), ObjectFilter::Supertype(SuperType::Snow))) =>
        {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::SourceController,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                excluded_supertypes,
                ..
            } = &mut predicate
            else {
                return None;
            };
            *required_types = vec![PermanentType::Land];
            excluded_supertypes.push("Snow".to_owned());
            predicate
        }
        ObjectFilter::AllOf(filters)
            if matches!(
                filters.as_slice(),
                [
                    ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                    ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
                ] | [
                    ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController)),
                    ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
                ]
            ) =>
        {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::SourceController,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                owner,
                ..
            } = &mut predicate
            else {
                return None;
            };
            required_types.clear();
            *owner = TargetSpecOwnerRelation::SourceController;
            predicate
        }
        _ => spell_program::creature_filter(target)?,
    })
}

pub(super) fn controller_graveyard(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    if matches!(
        controller_graveyard_filter(target),
        Some(ir::ObjectFilter::AnyOf(types)) if super::conditions::is_permanent_card_union(types)
    ) {
        return Some(crate::compiler_zone_move::permanent_card_in_controller_graveyard());
    }
    let card_types = if target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard)
        && matches!(
            target.filter,
            ir::ObjectFilter::InZone(ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            })
        ) {
        Vec::new()
    } else {
        permanent_type_alternatives(controller_graveyard_filter(target)?)?
    };
    Some(move_target_predicate(
        &MoveTargetSelector::SourceControllerGraveyardCards { card_types },
    ))
}

fn controller_graveyard_type(target: &ir::TargetSpec) -> Option<PermanentType> {
    type_filter(controller_graveyard_filter(target)?)
}

pub(super) fn controller_graveyard_filter(target: &ir::TargetSpec) -> Option<&ir::ObjectFilter> {
    use ir::ObjectFilter::InZone;
    if !target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
        return None;
    }
    let ir::ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([filter, InZone(scope)] | [InZone(scope), filter]) = filters.as_slice() else {
        return None;
    };
    if !matches!(
        scope,
        ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    ) {
        return None;
    }
    Some(filter)
}

pub(super) fn destruction_target(announcement: &ir::Announcement) -> Option<TargetSpecPredicate> {
    let target = super::single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    destruction_filter(&target.filter)
}

pub(super) fn destruction_filter(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::{
        ObjectFilter::{AllOf, Any, AnyOf},
        PlayerRef, PlayerSet,
    };
    match filter {
        Any => Some(TargetSpecPredicate::Permanent),
        ir::ObjectFilter::CardType(kind) => {
            Some(TargetSpecPredicate::PermanentTypes(vec![permanent_type(
                kind,
            )?]))
        }
        ir::ObjectFilter::Color(color) => {
            Some(TargetSpecPredicate::PermanentColor(super::color(color)?))
        }
        ir::ObjectFilter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController)) => {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                owner,
                ..
            } = &mut predicate
            else {
                return None;
            };
            required_types.clear();
            *owner = TargetSpecOwnerRelation::SourceController;
            Some(predicate)
        }
        ir::ObjectFilter::Subtype(subtype) => Some(TargetSpecPredicate::PermanentSubtype(
            permanent_subtype(subtype)?,
        )),
        AnyOf(types) => {
            let Some(types) = types.iter().map(type_filter).collect::<Option<Vec<_>>>() else {
                let [_, _, ..] = types.as_slice() else {
                    return None;
                };
                return Some(TargetSpecPredicate::PermanentSubtypes(
                    types
                        .iter()
                        .map(|filter| match filter {
                            ir::ObjectFilter::Subtype(kind) => permanent_subtype(kind),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?,
                ));
            };
            match types.as_slice() {
                [PermanentType::Creature, PermanentType::Planeswalker]
                | [PermanentType::Planeswalker, PermanentType::Creature] => {
                    Some(TargetSpecPredicate::CreatureOrPlaneswalker)
                }
                [_, _, ..] => Some(TargetSpecPredicate::PermanentTypes(types)),
                [] | [_] => None,
            }
        }
        AllOf(filters) => {
            constrained_creature(filters).or_else(|| attached_destruction_target(filters))
        }
        ir::ObjectFilter::Not(excluded) => Some(destroy_target_predicate(
            &DestroyTargetSelector::PermanentCharacteristics {
                required_types: Vec::new(),
                excluded_types: vec![type_filter(excluded)?],
                excluded_colors: Vec::new(),
            },
        )),
        _ => None,
    }
}

pub(super) fn permanent_type_alternatives(filter: &ir::ObjectFilter) -> Option<Vec<PermanentType>> {
    match filter {
        ir::ObjectFilter::AnyOf(filters) if filters.len() > 1 => {
            filters.iter().map(type_filter).collect()
        }
        filter => Some(vec![type_filter(filter)?]),
    }
}

pub(super) fn permanent_subtype(subtype: &SubType) -> Option<String> {
    permanent_subtype_label(subtype).map(str::to_owned)
}

pub(super) fn permanent_subtype_label(subtype: &SubType) -> Option<&'static str> {
    Some(match subtype {
        SubType::Vehicle => "Vehicle",
        SubType::Equipment => "Equipment",
        SubType::Aura => "Aura",
        SubType::Cartouche => "Cartouche",
        SubType::Saga => "Saga",
        SubType::Shrine => "Shrine",
        SubType::Tyvar => "Tyvar",
        SubType::Food => "Food",
        SubType::Treasure => "Treasure",
        SubType::Spacecraft => "Spacecraft",
        subtype => super::tokens::creature_subtype(subtype)
            .or_else(|| super::mechanics::land_label(subtype))?,
    })
}

fn attached_destruction_target(filters: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet};
    let ([Filter::Subtype(subtype), Filter::AttachedTo(attached)]
    | [Filter::AttachedTo(attached), Filter::Subtype(subtype)]) = filters
    else {
        return None;
    };
    let Filter::InSet(objects) = attached.as_ref() else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    let required_subtypes = vec![permanent_subtype(subtype)?];
    if let Filter::AllOf(filters) = filter {
        let ([
            Filter::CardType(kind),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        ]
        | [
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            Filter::CardType(kind),
        ]) = filters.as_slice()
        else {
            return None;
        };
        return Some(TargetSpecPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types: vec![permanent_type(kind)?],
            controller: TargetSpecControllerRelation::SourceController,
        });
    }
    Some(TargetSpecPredicate::PermanentAttachedToTypes {
        required_subtypes,
        attached_to_types: vec![type_filter(filter)?],
    })
}

fn constrained_creature(filters: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{
        Attacking, Blocking, CardType as Type, Color, HasKeyword, Not, Subtype, Tapped,
    };
    if matches!(
        filters,
        [
            Type(CardType::Land),
            ir::ObjectFilter::Supertype(SuperType::Snow)
        ] | [
            ir::ObjectFilter::Supertype(SuperType::Snow),
            Type(CardType::Land)
        ]
    ) {
        return Some(TargetSpecPredicate::SnowLand);
    }
    if let [Type(CardType::Creature), Not(excluded), Attacking] = filters
        && let HasKeyword(keyword) = excluded.as_ref()
    {
        let mut predicate = crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            TargetSpecControllerRelation::Any,
        );
        let TargetSpecPredicate::PermanentCharacteristics {
            excluded_keywords,
            attacking,
            ..
        } = &mut predicate
        else {
            return None;
        };
        excluded_keywords.push(super::super::keywords::granted_flag(keyword)?);
        *attacking = Some(true);
        return Some(predicate);
    }
    if let [Type(CardType::Creature), Not(excluded)] = filters
        && let Subtype(subtype) = excluded.as_ref()
    {
        let mut predicate = crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            TargetSpecControllerRelation::Any,
        );
        let TargetSpecPredicate::PermanentCharacteristics {
            excluded_subtypes, ..
        } = &mut predicate
        else {
            return None;
        };
        excluded_subtypes.push(super::tokens::creature_subtype(subtype)?.to_owned());
        return Some(predicate);
    }
    if let [Type(CardType::Land), Not(excluded)] = filters
        && matches!(
            excluded.as_ref(),
            ir::ObjectFilter::Supertype(SuperType::Basic)
        )
    {
        let mut predicate = crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            crate::TargetSpecControllerRelation::Any,
        );
        let TargetSpecPredicate::PermanentCharacteristics {
            required_types,
            excluded_supertypes,
            ..
        } = &mut predicate
        else {
            return None;
        };
        *required_types = vec![PermanentType::Land];
        excluded_supertypes.push("Basic".to_owned());
        return Some(predicate);
    }
    match filters {
        [Type(CardType::Creature), Blocking] => return Some(TargetSpecPredicate::BlockingCreature),
        [Type(CardType::Creature), ir::ObjectFilter::Attacking] => {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                crate::TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics { attacking, .. } = &mut predicate
            else {
                return None;
            };
            *attacking = Some(true);
            return Some(predicate);
        }
        [Type(CardType::Creature), Tapped] => return Some(TargetSpecPredicate::TappedCreature),
        [Type(CardType::Creature), HasKeyword(keyword)] => {
            return Some(crate::compiler_clause_parts::creature_with_keyword(
                super::super::keywords::granted_flag(keyword)?,
            ));
        }
        [Type(CardType::Creature), Color(color)] | [Color(color), Type(CardType::Creature)] => {
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                crate::TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics {
                required_colors, ..
            } = &mut predicate
            else {
                return None;
            };
            required_colors.push(super::color(color)?);
            return Some(predicate);
        }
        [
            Type(CardType::Creature),
            ir::ObjectFilter::Property {
                property: ir::Property::Power,
                test: ir::NumberTest::Compare { comparison, value },
            },
        ] => {
            let comparison = match comparison {
                ir::Comparison::GreaterOrEqual => crate::TargetSpecComparison::GreaterThanOrEqual,
                ir::Comparison::LessOrEqual => crate::TargetSpecComparison::LessThanOrEqual,
                _ => return None,
            };
            let operand = match value {
                ir::Expr::Constant(value) if *value >= 0 => crate::NumberExpr::Constant(*value),
                ir::Expr::AnnouncedX => crate::NumberExpr::Variable(crate::NumberVariable::ChosenX),
                _ => return None,
            };
            return Some(TargetSpecPredicate::ObjectNumericComparison(
                crate::TargetSpecNumericComparison {
                    role: crate::TargetSpecObjectRole::Permanent,
                    required_types: vec![PermanentType::Creature],
                    value: crate::TargetSpecNumericValue::Power,
                    comparison,
                    operand,
                },
            ));
        }
        _ => {}
    }
    let [Type(CardType::Creature), exclusions @ ..] = filters else {
        return None;
    };
    if exclusions.is_empty() {
        return None;
    }
    let mut excluded_types = Vec::new();
    let mut excluded_colors = Vec::new();
    for exclusion in exclusions {
        let Not(excluded) = exclusion else {
            return None;
        };
        match excluded.as_ref() {
            Type(kind) => excluded_types.push(permanent_type(kind)?),
            Color(color) => excluded_colors.push(super::color(color)?),
            _ => return None,
        }
    }
    Some(destroy_target_predicate(
        &DestroyTargetSelector::PermanentCharacteristics {
            required_types: vec![PermanentType::Creature],
            excluded_types,
            excluded_colors,
        },
    ))
}

pub(super) fn type_filter(filter: &ir::ObjectFilter) -> Option<PermanentType> {
    let ir::ObjectFilter::CardType(kind) = filter else {
        return None;
    };
    permanent_type(kind)
}

pub(in crate::compiler::oracle_grammar) fn zone_card_type_name(kind: &CardType) -> Option<String> {
    match kind {
        CardType::Instant => Some("Instant"),
        CardType::Sorcery => Some("Sorcery"),
        CardType::Battle => Some("Battle"),
        kind => permanent_type(kind).map(PermanentType::oracle_name),
    }
    .map(str::to_owned)
}

pub(super) fn permanent_type(kind: &CardType) -> Option<PermanentType> {
    match kind {
        CardType::Artifact => Some(PermanentType::Artifact),
        CardType::Creature => Some(PermanentType::Creature),
        CardType::Enchantment => Some(PermanentType::Enchantment),
        CardType::Land => Some(PermanentType::Land),
        CardType::Planeswalker => Some(PermanentType::Planeswalker),
        CardType::Battle
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Instant
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Scheme
        | CardType::Sorcery
        | CardType::Vanguard
        | CardType::Rank => None,
    }
}
