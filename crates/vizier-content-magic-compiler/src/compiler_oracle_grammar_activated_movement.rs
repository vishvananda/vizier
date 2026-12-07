//! Activated movement of announced targets, the source, or an owned zone.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{
    Lowered, activation, first_target, mechanics, single_operation, single_target, spell_program,
    target_domain, unannounced,
};
use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectPrimitive, EffectRecipient, EffectSpec,
    NumberExpr, TargetSpecPredicate, ZoneMoveDestination, ZoneMovePlacement, ability_spec::one,
};
use ir::{
    EventZone, Instruction::Effect, MovementDestination, ObjectFilter as Filter, ObjectKind,
    ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
};

pub(in crate::compiler::oracle_grammar::lowering) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if let Some(lowered) = conditional_player_retarget(cost, limits, announcement, body) {
        return Some(lowered);
    }
    if let Some((AbilityAst::SpellEffects(spell), _, mechanic)) =
        spell_program::exile_and_gain_power(announcement, &body.instructions)
    {
        let (activation, additional) = activation::fixed_cost(cost, limits)?;
        return Some((
            AbilityAst::ActivatedEffects {
                activation,
                additional_costs: additional.into_iter().collect(),
                targets: spell.targets,
                mode_choice: spell.mode_choice,
                effects: spell.effects,
                duration: spell.duration,
            },
            "activated.exile_target_gain_life",
            mechanic,
        ));
    }
    let [
        Effect {
            result,
            operation:
                Operation::Move {
                    objects,
                    destination,
                    qualifiers,
                },
        },
        tail @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    let additional = additional.into_iter().collect();
    if unannounced(announcement) && shuffles_graveyard(objects, destination, tail) {
        return Some(crate::compiler_ordered_zones::shuffle_own_graveyard(
            activation, additional,
        ));
    }
    let target = single_target(announcement)?;
    let (predicate, effects, syntax, mechanic) = match (destination, tail) {
        (
            destination,
            [
                Effect {
                    operation: grant, ..
                },
                Effect {
                    operation: replace, ..
                },
            ],
        ) if first_target(objects)
            && activation::returned_to_battlefield(destination)
            && upkeep_target(target) =>
        {
            let cost = upkeep_on_arrival(result, grant, replace)?;
            let (predicate, effect, syntax, mechanic) =
                crate::compiler_zone_move::return_target_with_cumulative_upkeep(cost);
            (predicate, vec![effect], syntax, mechanic)
        }
        (
            MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
            [
                Effect {
                    operation:
                        Operation::GainLife {
                            players: One(AbilityController),
                            amount: ir::Expr::Constant(life),
                        },
                    ..
                },
            ],
        ) if arrival.states.is_empty()
            && arrival.counters.is_empty()
            && first_target(objects)
            && *life > 0
            && target_domain(target, &ObjectKind::Card, EventZone::Graveyard) =>
        {
            (
                TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    card_types: vec![super::type_filter(&target.filter)?],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                },
                vec![
                    move_target(exile()),
                    EffectSpec::Primitive(EffectPrimitive::LifeGain {
                        amount: NumberExpr::Constant(*life),
                        recipient: EffectRecipient::AbilityController,
                    }),
                ],
                "activated.exile_target_gain_life",
                "zone.exile_target_gain_life_fixed",
            )
        }
        (
            MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
            [],
        ) if arrival.states.is_empty()
            && arrival.counters.is_empty()
            && source_and_target(objects) =>
        {
            (
                spell_program::creature_filter(target)?,
                move_source_and_target(exile()),
                "activated.exile_source_and_attacking_creature",
                "zone.simultaneous_exile",
            )
        }
        (MovementDestination::OwnersHand(arrival), [])
            if arrival.states.is_empty()
                && arrival.counters.is_empty()
                && zone_source_and_target(objects)
                && target_domain(target, &ObjectKind::Permanent, EventZone::Battlefield) =>
        {
            (
                controlled_colored_creature(&target.filter)?,
                move_source_and_target(ZoneMoveDestination::OwnerHand),
                "activated.move_source",
                "zone.move",
            )
        }
        _ => return None,
    };
    Some(activated(
        activation,
        additional,
        predicate,
        effects,
        (syntax, mechanic),
    ))
}

fn conditional_player_retarget(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Condition, Expr, Instruction::If, PlayerSet, Recipients, TargetSlot};
    let target = single_target(announcement)?;
    if !target_domain(target, &ObjectKind::Spell, EventZone::Stack)
        || !matches!(target.filter, Filter::OnStack(ir::StackTrait::SingleTarget))
        || !super::super::base_activation_limits(limits, false)
        || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol]
            if matches!(symbols.as_slice(), [ir::ManaSymbol::X]))
    {
        return None;
    }
    let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: Expr::Multiply(factor, value),
        })),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    let is_spell_target = |object: &ObjectRef| {
        matches!(
            object,
            ObjectRef::Target {
                slot: TargetSlot(0),
                index: 0
            }
        )
    };
    if !matches!(factor.as_ref(), Expr::Constant(2))
        || !matches!(value.as_ref(), Expr::ObjectProperty {
            object, property: ir::Property::ManaValue, information: ir::Information::CurrentOrLastKnown,
        } if is_spell_target(object))
    {
        return None;
    }
    let [
        If {
            condition:
                Condition::ObjectMatches {
                    object,
                    filter: Filter::TargetsAny(recipients),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (otherwise.instructions.is_empty()
        && is_spell_target(object)
        && matches!(
            recipients.as_ref(),
            Recipients::Players(One(AbilityController))
        )
        && matches!(single_operation(then)?, Operation::Retarget {
            actor: One(AbilityController), object,
            targets: ir::NewTargets::ToPlayers(PlayerSet::All),
            suppress_triggers: None,
        } if is_spell_target(object)))
    .then(crate::compiler_copy::conditional_player_retarget)
}

fn upkeep_target(target: &ir::TargetSpec) -> bool {
    if !target_domain(target, &ObjectKind::Card, EventZone::Graveyard) {
        return false;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return false;
    };
    filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::InZone(ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: One(AbilityController),
                })
            )
        })
        && filters.iter().any(|filter| {
            matches!(filter, Filter::AnyOf(colors) if matches!(colors.as_slice(), [
                Filter::Color(ir::ManaColor::White), Filter::Color(ir::ManaColor::Black),
            ] | [
                Filter::Color(ir::ManaColor::Black), Filter::Color(ir::ManaColor::White),
            ]))
        })
}

fn upkeep_on_arrival(
    movement: &ir::ResultId,
    grant: &Operation,
    replace: &Operation,
) -> Option<crate::ManaCostExpr> {
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ObjectSet::One(grantee)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = grant
    else {
        return None;
    };
    let [ir::Change::GrantAbility(ability)] = changes.as_slice() else {
        return None;
    };
    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::CumulativeUpkeep,
        cost: Some(cost),
        amount: None,
        filter: None,
    } = ability.as_ref()
    else {
        return None;
    };
    let Operation::CreateReplacement {
        event:
            ir::ReplacementEvent::Object {
                event: ir::ReplacedObjectEvent::LeavesBattlefield,
                objects: Filter::SameObject(departing),
            },
        limit: ir::ReplacementLimit::UntilExpired,
        duration: ir::Duration::WhileOnBattlefield(lifetime),
        body,
    } = replace
    else {
        return None;
    };
    if ![grantee, departing, lifetime].into_iter().all(|object| {
        matches!(object, ObjectRef::Result {
            result, phase: ir::ObjectPhase::After, index: 0,
        } if result.0 == movement.0)
    }) || !matches!(
        single_operation(body)?,
        Operation::ModifyEvent {
            change: ir::EventChange::SetDestination(ir::Destination::Exile),
        }
    ) {
        return None;
    }
    mechanics::fixed_mana(cost)
}

fn activated(
    activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
    predicate: TargetSpecPredicate,
    effects: Vec<EffectSpec>,
    (syntax, mechanic): (&'static str, &'static str),
) -> Lowered {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![one(predicate)],
            effects,
            mode_choice: None,
            duration: None,
        },
        syntax,
        mechanic,
    )
}

fn shuffles_graveyard(
    objects: &ObjectSet,
    destination: &MovementDestination,
    tail: &[ir::Instruction],
) -> bool {
    let objects = match objects {
        ObjectSet::Union(sets) => match sets.as_slice() {
            [set] => set,
            _ => return false,
        },
        objects => objects,
    };
    matches!(
        objects,
        ObjectSet::Zone {
            kind: ObjectKind::Card,
            scope: ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: One(AbilityController)
            },
            filter: Filter::Any,
        }
    ) && matches!(destination, MovementDestination::Library {
        position: ir::LibraryPosition::Top, order: ir::MovementOrder::DestinationDefault, arrival,
    } if arrival.counters.is_empty() && arrival.states.is_empty())
        && matches!(
            tail,
            [Effect {
                operation: Operation::Shuffle {
                    players: One(AbilityController),
                    excluding: None,
                },
                ..
            }]
        )
}

fn is_target(object: &ObjectRef) -> bool {
    matches!(
        object,
        ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

fn source_and_target(objects: &ObjectSet) -> bool {
    matches!(objects, ObjectSet::Union(sets) if matches!(sets.as_slice(),
        [ObjectSet::One(ObjectRef::Source), ObjectSet::One(target)]
        | [ObjectSet::One(target), ObjectSet::One(ObjectRef::Source)] if is_target(target)))
}

fn zone_source_and_target(objects: &ObjectSet) -> bool {
    matches!(objects, ObjectSet::Zone {
        kind: ObjectKind::Permanent, scope: ZoneScope::Shared(EventZone::Battlefield),
        filter: Filter::AnyOf(filters),
    } if matches!(filters.as_slice(),
        [Filter::SameObject(ObjectRef::Source), Filter::SameObject(target)]
        | [Filter::SameObject(target), Filter::SameObject(ObjectRef::Source)] if is_target(target)))
}

fn controlled_colored_creature(filter: &Filter) -> Option<TargetSpecPredicate> {
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    if filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::ControlledBy(One(AbilityController))))
    {
        return None;
    }
    let colors = filters.iter().find_map(|filter| match filter {
        Filter::AnyOf(colors) => Some(colors),
        _ => None,
    })?;
    if !matches!(
        colors.as_slice(),
        [
            Filter::Color(ir::ManaColor::Blue),
            Filter::Color(ir::ManaColor::Green)
        ] | [
            Filter::Color(ir::ManaColor::Green),
            Filter::Color(ir::ManaColor::Blue)
        ]
    ) {
        return None;
    }
    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        crate::TargetSpecControllerRelation::SourceController,
    );
    let TargetSpecPredicate::PermanentCharacteristics {
        required_colors, ..
    } = &mut predicate
    else {
        return None;
    };
    required_colors.extend([crate::ManaColor::Blue, crate::ManaColor::Green]);
    Some(predicate)
}

fn exile() -> ZoneMoveDestination {
    ZoneMoveDestination::SharedRegion {
        region: vizier_rules::RegionKind::Exile,
        placement: ZoneMovePlacement::Top,
    }
}

fn move_target(destination: ZoneMoveDestination) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::MoveTarget(destination.into()))
}

fn move_source_and_target(destination: ZoneMoveDestination) -> Vec<EffectSpec> {
    vec![
        move_target(destination),
        EffectSpec::Primitive(EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            followup: None,
            destination,
        })),
    ]
}
