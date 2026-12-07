//! Ordered lowering for static abilities, replacements, triggers and activated abilities.

use oracle_ir_grammar::model::ir::{self, Ability};

use crate::PermanentType;

#[path = "compiler_oracle_grammar_library_mill_walk.rs"]
mod library_mill_walk;

use super::activation_costs::{base_activation_limits, unrestricted_activation};
use super::trigger_dispatch::Face;
use super::{
    Lowered, Source, actions, activation, activation_costs, activation_life, activation_pump,
    animations, ante_activations, ante_cleanup, attached_effects, attached_grants, attachments,
    aura, bargain, casting, characteristic_activation, characteristics, chosen_characteristics,
    chosen_color, coin_flip, combat_owner, combat_rules, conditions, control, copy_exceptions,
    cost_effects, cost_increase, counter_doubling, counter_movement, counter_observers, counters,
    damage_history_rules, damage_observers, damage_parts, delayed_activations, discard,
    entry_cast_history, entry_exile, entry_values, expansion, face_down_cast, fixed_actions,
    graveyard_triggers, hand_shuffle_receipt, is_source_entry, land_types, library_inspection,
    licid, linked_exile, linked_exile_mana, mana, noted_mana, observed_pump, optional_triggers,
    parley, payment, payment_combat, permanents, physical_actions, player_access, player_rules,
    prevention, prowl, random_hand, resource_triggers, role_tokens, search, single_operation,
    spell_program, static_counts, static_rules, stored_number, target_move, tokens, transform,
    trigger_dispatch, unannounced, untap, zone_triggers,
};

pub(super) fn lower_static(
    ability: &Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    damage_source: Option<PermanentType>,
    source: Source<'_>,
    reminder: bool,
) -> Option<Lowered> {
    match ability {
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Players(ir::PlayerSet::All),
            changes,
        } => static_rules::all_players(changes)
            .or_else(|| cost_increase::activation(changes))
            .or_else(|| expansion::action_restrictions(changes)),
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected:
                ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            changes,
        } => permanents::controller_rules(changes).or_else(|| {
            let (amount, _) = super::zirda::controlled_nonmana_reduction(ability)?;
            Some((
                crate::ability_spec::static_effect_ast(
                    crate::EffectSpec::StaticActivatedAbilityCostModification {
                        selector: crate::ActivatedCostScope::ControllerNonmana,
                        modification: crate::StaticGenericCostModification::Reduce {
                            amount,
                            minimum_total_mana: 1,
                        },
                    },
                ),
                "static.controller_nonmana_activation_reduction",
                "cost.modify.controller_nonmana_activation",
            ))
        }),
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected:
                ir::EffectSubjects::Players(ir::PlayerSet::OpponentsOf(
                    ir::PlayerRef::AbilityController,
                )),
            changes,
        } => player_rules::opponents(changes),
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::Chosen)),
            changes,
        } => entry_values::opponent_hand_limit(changes, source.entry_choices),
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes,
        } => permanents::source_static(changes, damage_source)
            .or_else(|| {
                (damage_source == Some(PermanentType::Creature))
                    .then(|| {
                        attached_effects::source_scaled(changes)
                            .or_else(|| static_counts::source(changes))
                    })
                    .flatten()
            })
            .or_else(|| static_rules::source(changes))
            .or_else(|| {
                let [ir::Change::GrantAbility(ability)] = changes.as_slice() else {
                    return None;
                };
                static_rules::named_banding(ability, source.name)
            })
            .or_else(|| static_rules::source_colored_targeting(changes, source.clause))
            .or_else(|| combat_rules::source(changes)),
        Ability::Static {
            kind:
                ir::StaticKind::CharacteristicDefining {
                    keyword: None,
                    contributes_to_color_identity: true,
                },
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes,
        } => characteristics::lower(changes, source).or_else(|| {
            source.has_unique_entry_number.then_some(())?;
            stored_number::characteristics(changes)
        }),
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected:
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(holder))),
            changes,
        } if matches!(**holder, ir::ObjectRef::Source) => {
            let host = aura_host.or(equipment.then_some(aura::Host::Creature))?;
            let host = if matches!(host, aura::Host::CreatureOrVehicle)
                && matches!(changes.as_slice(), [ir::Change::Pump { .. }])
            {
                // The stat modifier matters once the Vehicle is a creature under CR 208.3a.
                aura::Host::Creature
            } else {
                host
            };
            let mut lowered = host
                .continuous(changes)
                .or_else(|| combat_rules::attached(host, changes))
                .or_else(|| animations::static_attached_land(host, changes, source.clause))
                .or_else(|| {
                    matches!(host, aura::Host::Land)
                        .then(|| land_types::attached(changes))
                        .flatten()
                })
                .or_else(|| chosen_color::attached_protection(aura_host?, changes, source))
                .or_else(|| {
                    matches!(aura_host, Some(aura::Host::Permanent))
                        .then(|| land_types::attached_colorless_land(changes))
                        .flatten()
                })
                .or_else(|| chosen_color::attached_land_color(host, changes, source))
                .or_else(|| attached_effects::scaled(host, changes))
                .or_else(|| permanents::attached_transformation(host, changes))
                .or_else(|| {
                    host.land()
                        .then(|| entry_values::attached_land(changes, source.entry_choices))
                        .flatten()
                })?;
            if equipment && lowered.2 == "continuous.attached_keywords" {
                lowered.2 = "continuous.attached_characteristics";
            }
            if equipment
                && matches!(
                    lowered.1,
                    "static.attached_blockable_only_by_walls"
                        | "static.attached_creature_characteristics"
                )
            {
                lowered.1 = "static.equipped_creature";
                lowered.2 = "continuous.attached_characteristics";
            }
            Some(lowered)
        }
        Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(objects @ ir::ObjectSet::Zone { .. }),
            changes,
        } => super::mechanics::battlefield_controller_creature_spells(ability)
            .or_else(|| attached_grants::graveyard_scavenge(objects, changes, reminder))
            .or_else(|| cost_increase::spell(objects, changes))
            .or_else(|| attached_grants::spell_rebound(objects, changes))
            .or_else(|| attached_grants::spell_conspire(objects, changes))
            .or_else(|| permanents::continuous(objects, changes, source.clause))
            .or_else(|| permanents::enchanted_players_creatures(aura_host?, objects, changes))
            .or_else(|| {
                static_counts::battlefield(
                    permanents::battlefield_selector(objects)?,
                    changes,
                    source.clause,
                )
            })
            .or_else(|| chosen_color::all_permanents_colorless(objects, changes))
            .or_else(|| land_types::battlefield(objects, changes))
            .or_else(|| combat_rules::battlefield(objects, changes, aura_host))
            .or_else(|| static_rules::battlefield(objects, changes))
            .or_else(|| entry_values::battlefield(objects, changes, source.entry_choices)),
        _ if equipment => attachments::lower(ability),
        _ => None,
    }
}

fn instant_or_sorcery_cards(objects: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::CardType::{Instant, Sorcery};

    let ObjectFilter::AllOf(filters) = objects else {
        return false;
    };
    filters.len() == 3
        && filters.iter().any(|filter| {
            matches!(filter, ObjectFilter::AnyOf(kinds) if matches!(
                kinds.as_slice(),
                [ObjectFilter::CardType(Instant), ObjectFilter::CardType(Sorcery)]
                    | [ObjectFilter::CardType(Sorcery), ObjectFilter::CardType(Instant)]
            ))
        })
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::OwnedBy(PlayerSet::All)))
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::IsCard))
}

pub(super) fn lower_replacement(
    ability: &Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    match ability {
        Ability::Replacement {
            active: ir::ReplacementActive::Everywhere,
            event:
                ir::ReplacementEvent::ZoneChange {
                    from: None,
                    to: ir::EventZone::Graveyard,
                    objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                },
            body,
        } if matches!(
            single_operation(body)?,
            ir::Operation::ModifyEvent {
                change: ir::EventChange::SetDestination(ir::Destination::Exile),
            }
        ) =>
        {
            Some(crate::compiler_graveyard_exile::source_graveyard_exile())
        }
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event:
                ir::ReplacementEvent::ZoneChange {
                    from: None,
                    to: ir::EventZone::Graveyard,
                    objects,
                },
            body,
        } if instant_or_sorcery_cards(objects)
            && matches!(
                single_operation(body),
                Some(ir::Operation::ModifyEvent {
                    change: ir::EventChange::SetDestination(ir::Destination::Exile),
                })
            ) =>
        {
            Some(crate::compiler_graveyard_exile::instant_or_sorcery_cards())
        }
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event: ir::ReplacementEvent::Damage(event),
            body,
        } => prevention::controlled_odd_source_double_damage(event, body)
            .or_else(|| prevention::static_prevention(event, body))
            .or_else(|| attached_effects::redirect_damage(aura_host?, event, body))
            .or_else(|| attached_effects::prevent_damage(aura_host?, &[event], body))
            .or_else(|| chosen_color::prevent_damage(aura_host?, event, body, source)),
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event: ir::ReplacementEvent::EachPoint(event),
            body,
        } => prevention::counter_backed_self(event, body),
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event: ir::ReplacementEvent::Either(events),
            body,
        } => {
            let [
                ir::ReplacementEvent::Damage(first),
                ir::ReplacementEvent::Damage(second),
            ] = events.as_slice()
            else {
                return None;
            };
            attached_effects::prevent_damage(aura_host?, &[first, second], body)
        }
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event:
                ir::ReplacementEvent::Object {
                    event: ir::ReplacedObjectEvent::Destroyed,
                    objects: ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(holder)),
                },
            body,
        } if matches!(holder.as_ref(), ir::ObjectRef::Source) && aura_host?.land() => {
            animations::replace_attached_destruction(body)
        }
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event:
                ir::ReplacementEvent::Object {
                    event: ir::ReplacedObjectEvent::UntapsInUntapStep,
                    objects,
                },
            body,
        } => counter_observers::wind_counter_untap(objects, body),
        Ability::Replacement {
            active: ir::ReplacementActive::Battlefield,
            event: ir::ReplacementEvent::Enter { objects },
            body,
        } => static_rules::enter_replacement(objects, body),
        Ability::Replacement {
            active: ir::ReplacementActive::SourceEntering,
            event:
                ir::ReplacementEvent::Enter {
                    objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                },
            body,
        } => static_rules::source_enters(body)
            .or_else(|| entry_exile::lower(body))
            .or_else(|| permanents::entry_counters(body, source.clause))
            .or_else(|| casting::kicked_entry_counters(body))
            .or_else(|| {
                source.has_unique_entry_number.then_some(())?;
                stored_number::entry(body)
            }),
        _ if equipment => attachments::lower(ability),
        _ => None,
    }
}

pub(super) fn lower_intervening_trigger(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
    face: Face,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let Face {
        equipment,
        damage_source,
        aura_host,
    } = face;
    if is_source_entry(event) && prowl::paid(condition) {
        return prowl::entry(announcement, body, reminder, source);
    }
    if let Some(lowered) = entry_cast_history::lower(
        event,
        condition,
        announcement,
        body,
        source.clause,
        equipment,
    )
    .or_else(|| optional_triggers::conditional(event, condition, announcement, body, source))
    .or_else(|| resource_triggers::conditional(event, condition, announcement, body, source))
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = search::upkeep_land_search(event, condition, body)
    {
        return Some(lowered);
    }
    if let Some(lowered) = observed_pump::conditional(event, condition, announcement, body, source)
        .or_else(|| trigger_dispatch::conditional(event, condition, announcement, body, source))
    {
        return Some(lowered);
    }
    if let Some(lowered) = graveyard_triggers::attached_historic_draw(
        event,
        condition,
        announcement,
        body,
    )
    .or_else(|| {
        graveyard_triggers::attached_horror_return(event, condition, announcement, body, aura_host)
    }) {
        return Some(lowered);
    }
    if let Some(lowered) = fixed_actions::survival(event, condition, announcement, body, source) {
        return Some(lowered);
    }
    if let Some(lowered) = fixed_actions::conditional_entry(
        event,
        condition,
        announcement,
        body,
        reminder,
        damage_source,
        source,
    ) {
        return Some(lowered);
    }
    if let Some(lowered) = player_access::later_land_damage(event, condition, announcement, body) {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = single_operation(body)
            .and_then(|operation| zone_triggers::end_step_sacrifice(event, condition, operation))
    {
        return Some(lowered);
    }
    if is_source_entry(event) && casting::is_kicked_source(condition) {
        return casting::kicked_entry(announcement, body);
    }
    if is_source_entry(event) && bargain::is_bargained_source(condition) {
        let ast = bargain::entry(announcement, body).or_else(|| {
            trigger_dispatch::lower(
                event,
                announcement,
                body,
                trigger_dispatch::Face {
                    equipment,
                    damage_source,
                    aura_host,
                },
                reminder,
                source,
            )
            .map(|(ast, _, _)| ast)
        })?;
        return crate::compiler_bargain::condition_entry(ast);
    }
    if let Some(lowered) = counters::distribute_for_deaths(event, condition, announcement, body)
        .or_else(|| {
            counters::tapped_source_step(event, condition, announcement, body, damage_source)
        })
        .or_else(|| damage_observers::tapped_draw(event, condition, announcement, body))
        .or_else(|| counter_observers::conditional(event, condition, announcement, body, source))
    {
        return Some(lowered);
    }
    if !matches!(
        conditions::lower(condition),
        Some(crate::EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn)
    ) {
        return None;
    }
    let (ast, syntax, _) = trigger_dispatch::lower(
        event,
        announcement,
        body,
        trigger_dispatch::Face {
            equipment,
            damage_source,
            aura_host,
        },
        reminder,
        source,
    )?;
    let word = match source.clause.and_then(|clause| clause.split_once(" — ")) {
        Some(("Revolt", _)) => Some("revolt"),
        Some(("Disappear", _)) => Some("disappear"),
        _ => None,
    };
    crate::compiler_revolt::departure_trigger(ast, syntax, word)
}

pub(super) fn lower_ordinary_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    face: Face,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let Face {
        damage_source,
        aura_host,
        ..
    } = face;
    if let Some((draw, 1)) = library_inspection::draw_then_topdeck_counts(announcement, body)
        && let Some((activation, additional)) = activation::fixed_cost(cost, limits)
    {
        return Some(
            crate::compiler_ordered_zones::card_flow::draw_then_topdeck_activation(
                activation,
                additional.into_iter().collect(),
                draw,
                1,
            ),
        );
    }
    if let Some(lowered) = library_inspection::activated(cost, limits, announcement, body)
        .or_else(|| spell_program::activated_hand_inspection(cost, limits, announcement, body))
        .or_else(|| linked_exile::attached_group(cost, limits, announcement, body, aura_host))
        .or_else(|| target_move::activated_sequence(cost, limits, announcement, body))
        .or_else(|| attachments::reattachment_activation(cost, limits, announcement, body))
        .or_else(|| discard::revealed_nonland_activation(cost, limits, announcement, body))
        .or_else(|| discard::discard_draw_activation(cost, limits, announcement, body))
        .or_else(|| chosen_characteristics::activated(cost, limits, announcement, body, aura_host))
        .or_else(|| transform::activated(cost, limits, announcement, body))
        .or_else(|| mana::counter_payment_convert(cost, limits, announcement, body))
        .or_else(|| search::bounded_activation(cost, limits, announcement, body))
        .or_else(|| search::targeted_activation(cost, limits, announcement, body))
        .or_else(|| search::shuffle_activation(cost, limits, announcement, body))
        .or_else(|| search::selected_activation(cost, limits, announcement, body))
        .or_else(|| library_mill_walk::activated(cost, limits, announcement, body))
        .or_else(|| expansion::sacrifice(cost, limits, announcement, body))
        .or_else(|| characteristic_activation::lower(cost, limits, announcement, body))
        .or_else(|| random_hand::lower(cost, limits, announcement, body))
        .or_else(|| parley::activated(cost, limits, announcement, body, source))
        .or_else(|| noted_mana::lower(cost, limits, announcement, body))
        .or_else(|| linked_exile_mana::lower(cost, limits, announcement, body))
        .or_else(|| counters::target_damage_with_counter_cost(cost, limits, announcement, body))
        .or_else(|| counters::tap_source_counter_damage(cost, limits, announcement, body))
        .or_else(|| payment::activated(cost, limits, announcement, body))
        .or_else(|| payment_combat::attacking_payment(cost, limits, announcement, body))
        .or_else(|| control::unless_opponent_pays(cost, limits, announcement, body))
        .or_else(|| control::activated_composition(cost, limits, announcement, body))
        .or_else(|| delayed_activations::lower(cost, limits, announcement, body))
        .or_else(|| activation::branches::lower(cost, limits, announcement, body))
        .or_else(|| copy_exceptions::activated(cost, limits, announcement, body, damage_source))
        .or_else(|| {
            copy_exceptions::activated_plain_source_copy(
                cost,
                limits,
                announcement,
                body,
                damage_source,
            )
        })
        .or_else(|| activation_pump::lower(cost, limits, announcement, body, aura_host, source))
        .or_else(|| cost_effects::activated(cost, limits, announcement, body, aura_host))
        .or_else(|| activation::loyalty(cost, limits, announcement, body, source))
        .or_else(|| coin_flip::activated(cost, limits, announcement, body))
        .or_else(|| ante_activations::target_ante_or_flip(cost, limits, announcement, body))
        .or_else(|| ante_activations::exile_ownership_payment(cost, limits, announcement, body))
        .or_else(|| ante_cleanup::lower(cost, limits, announcement, body))
        .or_else(|| face_down_cast::lower(cost, limits, announcement, body))
        .or_else(|| damage_history_rules::lower(cost, limits, announcement, body))
        .or_else(|| {
            ante_activations::target_life_or_random_ownership_exchange(
                cost,
                limits,
                announcement,
                body,
            )
        })
        .or_else(|| chosen_color::temporary_protection(cost, limits, announcement, body, source))
        .or_else(|| chosen_color::recolor_with_counter(cost, limits, announcement, body, source))
        .or_else(|| chosen_color::set_host_colors(cost, limits, announcement, body, aura_host))
        .or_else(|| hand_shuffle_receipt::activated(cost, limits, announcement, body))
        .or_else(|| activation::ordered_card_flow(cost, limits, announcement, body))
        .or_else(|| activation::coordinated_land_selection(cost, limits, announcement, body))
        .or_else(|| super::public_selection::activated(cost, limits, announcement, body))
        .or_else(|| activation_life::lower(cost, limits, announcement, body))
        .or_else(|| untap::activated(cost, limits, announcement, body))
        .or_else(|| actions::activated_program(cost, limits, announcement, body, source))
        .or_else(|| {
            prevention::activated(cost, limits, announcement, body, source.clause, aura_host)
        })
        .or_else(|| licid::activated(cost, limits, announcement, body))
        .or_else(|| super::ordered_objects::activated(cost, limits, announcement, body))
    {
        return Some(lowered);
    }
    let unqualified = unannounced(announcement) && unrestricted_activation(limits);
    let has_supported_condition = unannounced(announcement)
        && limits.condition.as_ref().is_some_and(|condition| {
            matches!(condition, ir::Condition::Window(_))
                || activation_costs::fixed_condition(condition).is_some()
                || activation::creature_power_condition(condition).is_some()
        });
    let has_graveyard_subtype_condition = unannounced(announcement)
        && limits
            .condition
            .as_ref()
            .and_then(activation_costs::graveyard_subtype)
            .is_some();
    let has_tracking_limit = unannounced(announcement)
        && matches!(limits,
            ir::ActivationLimits {
                activators: None, condition: None, keyword: None,
                modifiers, once: false, once_each_turn: true, sorcery: false,
            } | ir::ActivationLimits {
                activators: None, condition: None,
                keyword: None | Some(ir::ActivatedKeyword::Exhaust | ir::ActivatedKeyword::PowerUp),
                modifiers, once: true, once_each_turn: false, sorcery: false,
            } if modifiers.is_empty()
        );
    if unqualified
        && let Some(lowered) = mana::chosen_color(cost, limits, body, source.entry_choices)
    {
        return Some(lowered);
    }
    if (unqualified
        || has_supported_condition
        || has_graveyard_subtype_condition
        || has_tracking_limit)
        && let Some(lowered) = mana::activated(cost, limits, body, source.clause)
    {
        return Some(lowered);
    }
    if unqualified
        && matches!(cost.parts.as_slice(),
        [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol]
            if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)]))
        && let Some(lowered) = physical_actions::deterministic_flip(body)
    {
        return Some(lowered);
    }
    let operation = single_operation(body)?;
    if let Some(lowered) = counter_movement::activated(cost, limits, announcement, operation)
        .or_else(|| counter_doubling::activated(cost, limits, announcement, operation))
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = actions::activated_face_down_hand(cost, limits, operation)
    {
        return Some(lowered);
    }
    if let Some(lowered) =
        counters::activated_source_removal(cost, limits, announcement, operation, aura_host)
    {
        return Some(lowered);
    }
    if let Some(lowered) = activation::remove_counters_to_tap(cost, limits, announcement, operation)
    {
        return Some(lowered);
    }
    if let Some(lowered) = role_tokens::activated(cost, limits, announcement, operation) {
        return Some(lowered);
    }
    if let Some(lowered) = damage_parts::activated(cost, limits, announcement, operation) {
        return Some(lowered);
    }
    unannounced(announcement)
        .then(|| tokens::activated(cost, limits, operation, reminder, source.clause))
        .flatten()
        .or_else(|| {
            (unqualified
                || (unannounced(announcement)
                    && base_activation_limits(limits, true)
                    && limits.modifiers.is_empty()))
            .then(|| actions::activated(cost, limits, operation, source))
            .flatten()
        })
        .or_else(|| counters::activated(cost, limits, announcement, operation, aura_host, source))
        .or_else(|| counters::activated_set(cost, limits, announcement, operation))
        .or_else(|| activation::attached_phasing(cost, limits, announcement, operation, aura_host))
        .or_else(|| activation::ordinary(cost, limits, announcement, operation, aura_host))
        .or_else(|| combat_owner::activated(cost, limits, announcement, operation))
}
