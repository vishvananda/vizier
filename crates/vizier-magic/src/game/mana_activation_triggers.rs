use std::{collections::BTreeSet, num::NonZeroU32, sync::Arc};
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, SourceTapCondition, TargetPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerCapture,
    TriggerControllerScope, TriggerSubject,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::command::ManaActivationObservation;
use super::evaluator::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate_verified};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::triggers::ObservedTrigger;
use super::{EngineFault, ManaAbilityActivation, TriggeredManaSelection};
use crate::state::{
    CurrentCharacteristics, EffectKind, MagicEventKind, MagicState, ManaExpiry, ManaKind, ManaUnit,
    ObjectReference, ObjectRole, RuleQueryKind, RuleTag, TypedValue, ZoneKind,
};

/// A captured permission effect that changes the mana produced by a matching
/// basic-land subtype. Its captures are land-type bit, output kind tag, and
/// either a positive added amount or -1 for replacement.
pub(super) const MANA_PRODUCTION_MODIFICATION: RuleTag = RuleTag(116_006);

pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    activations: &[ManaActivationObservation],
    events: &[crate::state::CommittedEvent],
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let pack = queries.pack;
    for observation in activations {
        let query = queries
            .for_flow(state, observation.address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let reference = activation_reference(query, events, observation.activation.source)
            .ok_or(EngineFault::Characteristics)?;
        let (activated, taps_source, is_mana_ability) =
            activation_shape(query, observation.activation, &reference)?;
        let Some(caused_by) = activation_event(
            events,
            query.address().game,
            observation.activation.source,
            observation.player,
            taps_source,
        ) else {
            continue;
        };
        collect_observation(
            query,
            &ActivationObservation {
                object: observation.activation.source,
                stack_object: None,
                controller: observation.player,
                taps_source,
                is_mana_ability,
                characteristics: activated,
                caused_by,
            },
            output,
        )?;
    }
    for event in events {
        let MagicEventKind::ObjectCreated { object, .. } = &event.kind else {
            continue;
        };
        let ObjectRole::StackAbility(stack) = &object.role else {
            continue;
        };
        if stack.is_copy || stack.kind != crate::state::StackAbilityKind::Activated {
            continue;
        }
        let address = state
            .active_or_enclosing_flow(object.game)
            .ok_or(EngineFault::ZoneTriggerRegion)?
            .address();
        let query = queries
            .for_flow(state, address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let definition = pack
            .catalog()
            .ability(stack.definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        let activation = definition
            .activation
            .as_ref()
            .ok_or(EngineFault::AbilityDefinition)?;
        let reference = match &stack.source {
            ObjectReference::Live(source) => {
                activation_reference(query, events, *source).ok_or(EngineFault::Characteristics)?
            }
            ObjectReference::LastKnown(_) => stack.source.clone(),
        };
        let activated_object = query
            .reference_object(&reference)
            .ok_or(EngineFault::Characteristics)?
            .id;
        collect_observation(
            query,
            &ActivationObservation {
                object: activated_object,
                stack_object: Some(object.id),
                controller: stack.controller,
                taps_source: activation.taps_source,
                is_mana_ability: activation.is_mana_ability,
                characteristics: activation_characteristics(query, &reference)?,
                caused_by: event.sequence,
            },
            output,
        )?;
    }
    Ok(())
}

struct ActivationObservation {
    object: ObjectId,
    stack_object: Option<ObjectId>,
    controller: PlayerId,
    taps_source: bool,
    is_mana_ability: bool,
    characteristics: Arc<CurrentCharacteristics>,
    caused_by: EventSeq,
}

fn collect_observation(
    query: RulesQuery<'_>,
    observation: &ActivationObservation,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let matches = matching_sources(query, observation)?;
    output.extend(
        matches
            .into_iter()
            .filter(|matched| !is_triggered_mana_ability(&matched.ability))
            .map(|matched| {
                let copy_stack = matched.ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger
                        .captures
                        .contains(&TriggerCapture::ActivatedStackAbility)
                });
                let captured = if copy_stack
                    || matched.ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.captures.contains(&TriggerCapture::ActivatedObject)
                    }) {
                    vec![
                        TypedValue::Player(matched.captured_player),
                        TypedValue::Object(ObjectReference::Live(if copy_stack {
                            observation
                                .stack_object
                                .expect("a nonmana activation creates a stack object")
                        } else {
                            observation.object
                        })),
                    ]
                } else {
                    vec![TypedValue::Player(matched.captured_player)]
                };
                ObservedTrigger {
                    address: query.address(),
                    ability: matched.ability,
                    source: ObjectReference::Live(matched.source),
                    controller: matched.controller,
                    caused_by: observation.caused_by,
                    captured,
                }
            }),
    );
    Ok(())
}

pub(super) fn additional_mana_units(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    produced_kind: ManaKind,
    produced_by: EventSeq,
    accepted_optional: Option<&[TriggeredManaSelection]>,
) -> Result<Vec<ManaUnit>, EngineFault> {
    if query.object(activation.source).is_none() {
        return Err(EngineFault::Characteristics);
    }
    let player = query
        .controller(activation.source)
        .ok_or(EngineFault::ManaAbilityPlayer)?;
    let mut units = Vec::new();
    for matched in triggered_mana_matches(query, activation, player, produced_by)? {
        if !is_triggered_mana_ability(&matched.ability) {
            continue;
        }
        let selection = accepted_optional.and_then(|accepted| {
            accepted.iter().find(|selection| {
                selection.source == matched.source && selection.ability == matched.ability.id
            })
        });
        if accepted_optional.is_some()
            && selection.is_none()
            && matched
                .ability
                .traits
                .contains(&AbilityTrait::OptionalResolution)
        {
            continue;
        }
        units.push(triggered_mana_unit(
            query,
            activation,
            selection
                .and_then(|answer| answer.produced_kind)
                .unwrap_or(produced_kind),
            produced_by,
            &matched,
            selection.map(|answer| answer.amount),
        )?);
    }
    Ok(units)
}

pub(super) fn optional_selections(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    produced_kind: ManaKind,
    produced_by: EventSeq,
) -> Result<Vec<TriggeredManaSelection>, EngineFault> {
    if query.object(activation.source).is_none() {
        return Err(EngineFault::Characteristics);
    }
    let player = query
        .controller(activation.source)
        .ok_or(EngineFault::ManaAbilityPlayer)?;
    let mut offers = Vec::new();
    for matched in triggered_mana_matches(query, activation, player, produced_by)? {
        if !is_triggered_mana_ability(&matched.ability)
            || !matched
                .ability
                .traits
                .contains(&AbilityTrait::OptionalResolution)
        {
            continue;
        }
        if matched.captured_player != player {
            return Err(EngineFault::ManaAbilityPlayer);
        }
        let unit = triggered_mana_unit(
            query,
            activation,
            produced_kind,
            produced_by,
            &matched,
            None,
        )?;
        let maximum = u32::try_from(unit.amount.get())
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(EngineFault::ManaAbilityEffect)?;
        if let Some(bonus) = snow_mana_bonus(query, &matched.ability)
            && maximum.get() == bonus.extra
        {
            let amount = NonZeroU32::new(bonus.normal).ok_or(EngineFault::ManaAbilityEffect)?;
            offers.push(TriggeredManaSelection {
                source: matched.source,
                ability: matched.ability.id,
                amount,
                produced_kind: None,
            });
        }
        offers.push(TriggeredManaSelection {
            source: matched.source,
            ability: matched.ability.id,
            amount: maximum,
            produced_kind: None,
        });
    }
    Ok(offers)
}

fn snow_mana_bonus(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
) -> Option<vizier_content_magic::SnowManaBonus> {
    let program = query.pack.catalog().program(ability.programs.resolution?)?;
    vizier_content_magic::SnowManaBonus::decode(program)
}

pub(super) struct ManaTriggerQuestion {
    pub choose_produced_kind: bool,
    pub options: Vec<(Option<TriggeredManaSelection>, String)>,
}

impl ManaTriggerQuestion {
    pub(super) fn mode_ids(&self) -> Vec<crate::state::ModeId> {
        self.options
            .iter()
            .zip(1..)
            .map(|(_, index)| crate::state::ModeId(index))
            .collect()
    }
}

pub(super) fn choices(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    produced: &[ManaUnit],
    produced_by: EventSeq,
) -> Result<Vec<ManaTriggerQuestion>, EngineFault> {
    let Some(first) = produced.first() else {
        return Ok(Vec::new());
    };
    let player = query
        .controller(activation.source)
        .ok_or(EngineFault::ManaAbilityPlayer)?;
    let mut kinds = Vec::new();
    for unit in produced {
        if !kinds.contains(&unit.kind) {
            kinds.push(unit.kind);
        }
    }
    let mut identities = BTreeSet::new();
    let mut result = Vec::new();
    for matched in triggered_mana_matches(query, activation, player, produced_by)? {
        if !is_triggered_mana_ability(&matched.ability) {
            continue;
        }
        let optional = matched
            .ability
            .traits
            .contains(&AbilityTrait::OptionalResolution);
        let parameters = matched
            .ability
            .programs
            .resolution
            .and_then(|id| query.pack.catalog().program(id))
            .map(|program| program.parameters.as_slice())
            .ok_or(EngineFault::ManaAbilityProgram)?;
        let reads_kind = matches!(parameters, [player, kind]
            if player.value_type == vizier_rules::ValueType::Player && kind.value_type == vizier_rules::ValueType::Int);
        let choose_produced_kind = reads_kind && kinds.len() > 1;
        if !optional && !choose_produced_kind {
            continue;
        }
        if !identities.insert((matched.source, matched.ability.id)) {
            return Err(EngineFault::ManaAbilityShape);
        }
        let mut options = Vec::new();
        if optional {
            options.push((None, "Add no mana".to_owned()));
        }
        let offered = if choose_produced_kind {
            kinds.as_slice()
        } else {
            std::slice::from_ref(&first.kind)
        };
        for &kind in offered {
            let unit = triggered_mana_unit(query, activation, kind, produced_by, &matched, None)?;
            let amount = u32::try_from(unit.amount.get())
                .ok()
                .and_then(NonZeroU32::new)
                .ok_or(EngineFault::ManaAbilityEffect)?;
            let symbol = match unit.kind {
                ManaKind::White => "{W}",
                ManaKind::Blue => "{U}",
                ManaKind::Black => "{B}",
                ManaKind::Red => "{R}",
                ManaKind::Green => "{G}",
                ManaKind::Colorless => "{C}",
            };
            let label = if choose_produced_kind {
                symbol.to_owned()
            } else {
                match unit.amount.get() {
                    1 => format!("Add one {symbol}"),
                    2 => format!("Add {symbol}{symbol}"),
                    amount => format!("Add {amount} {symbol}"),
                }
            };
            options.push((
                Some(TriggeredManaSelection {
                    source: matched.source,
                    ability: matched.ability.id,
                    amount,
                    produced_kind: choose_produced_kind.then_some(kind),
                }),
                label,
            ));
        }
        result.push(ManaTriggerQuestion {
            choose_produced_kind,
            options,
        });
    }
    Ok(result)
}

fn triggered_mana_matches(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    player: PlayerId,
    caused_by: EventSeq,
) -> Result<Vec<MatchingAbility>, EngineFault> {
    if query.object(activation.source).is_none() {
        return Err(EngineFault::Characteristics);
    }
    if !has_activation_trigger_sources(query) {
        return Ok(Vec::new());
    }
    let (characteristics, taps_source, is_mana_ability) =
        activation_shape(query, activation, &ObjectReference::Live(activation.source))?;
    let is_land = query
        .pack
        .land_type()
        .is_some_and(|land| characteristics.type_line.card_types.contains(&land));
    if !(taps_source && is_mana_ability && is_land) {
        return Ok(Vec::new());
    }
    matching_sources(
        query,
        &ActivationObservation {
            object: activation.source,
            stack_object: None,
            controller: player,
            taps_source,
            is_mana_ability,
            characteristics,
            caused_by,
        },
    )
}

pub(super) fn apply_mana_production_modifications(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    mut units: Vec<ManaUnit>,
) -> Result<Vec<ManaUnit>, EngineFault> {
    let Some(produced_by) = units.first().map(|unit| unit.produced_by) else {
        return Ok(units);
    };
    let (characteristics, taps_source, _) =
        activation_shape(query, activation, &ObjectReference::Live(activation.source))?;
    let Some(land) = query.pack.land_type() else {
        return Ok(units);
    };
    if !taps_source || !characteristics.type_line.card_types.contains(&land) {
        return Ok(units);
    }
    let controller = query
        .controller(activation.source)
        .ok_or(EngineFault::ManaAbilityPlayer)?;
    for (_, effect) in query.effects() {
        let Some((kind, amount)) =
            land_mana_production_modifier(query, &characteristics, controller, effect)
        else {
            continue;
        };
        if amount == -1 {
            for unit in &mut units {
                unit.kind = kind;
            }
        } else if let Ok(amount) = u32::try_from(amount) {
            let crate::state::RulesSource::Object(source) = &effect.source else {
                return Err(EngineFault::ManaAbilityEffect);
            };
            units.push(ManaUnit {
                kind,
                amount: i64::from(amount).into(),
                source: source.clone(),
                produced_by,
                restrictions: Vec::new(),
                cast_only: None,
                riders: Vec::new(),
                snow: query.source_is_snow(source)?,
                expires: ManaExpiry::Step,
            });
        }
    }
    Ok(units)
}

pub(super) fn land_mana_production_modifier(
    query: RulesQuery<'_>,
    characteristics: &CurrentCharacteristics,
    controller: PlayerId,
    effect: &crate::state::EffectState,
) -> Option<(ManaKind, i64)> {
    let EffectKind::Query(rule) = &effect.kind else {
        return None;
    };
    if rule.kind != RuleQueryKind::Permission
        || rule.query != MANA_PRODUCTION_MODIFICATION
        || !query.duration_active(&effect.duration)
    {
        return None;
    }
    let [
        TypedValue::Integer(land_type),
        TypedValue::Integer(output),
        TypedValue::Integer(amount),
    ] = effect.captured.as_slice()
    else {
        return None;
    };
    if !mana_production_effect_matches(
        query,
        characteristics,
        controller,
        effect.controller,
        land_type.get(),
    ) {
        return None;
    }
    Some((mana_kind_from_modification_tag(output.get())?, amount.get()))
}

fn mana_production_effect_matches(
    query: RulesQuery<'_>,
    characteristics: &CurrentCharacteristics,
    land_controller: PlayerId,
    effect_controller: Option<PlayerId>,
    land_type: i64,
) -> bool {
    if land_type == 0 {
        return effect_controller == Some(land_controller);
    }
    vizier_content_magic::BasicLandType::ALL
        .into_iter()
        .find(|candidate| i64::from(candidate.runtime_bit()) == land_type)
        .and_then(|land_type| {
            query
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for(land_type.oracle_name())
        })
        .is_some_and(|subtype| characteristics.type_line.subtypes.contains(&subtype))
}

fn mana_kind_from_modification_tag(tag: i64) -> Option<ManaKind> {
    match tag {
        0 => Some(ManaKind::White),
        1 => Some(ManaKind::Blue),
        2 => Some(ManaKind::Black),
        3 => Some(ManaKind::Red),
        4 => Some(ManaKind::Green),
        5 => Some(ManaKind::Colorless),
        _ => None,
    }
}

/// Match the same non-mana triggers used at commit time without emitting an
/// event. Automatic-payment estimates use this read-only rules query.
pub(super) fn prospective_triggers(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let (characteristics, taps_source, is_mana_ability) =
        activation_shape(query, activation, &ObjectReference::Live(activation.source))?;
    collect_observation(
        query,
        &ActivationObservation {
            object: activation.source,
            stack_object: None,
            controller: query
                .controller(activation.source)
                .ok_or(EngineFault::ManaAbilityPlayer)?,
            taps_source,
            is_mana_ability,
            characteristics,
            caused_by: query.next_event(),
        },
        output,
    )
}

pub(super) fn has_activation_trigger_sources(query: RulesQuery<'_>) -> bool {
    query.memoized_activation_trigger_sources(|| scan_activation_trigger_sources(query))
}

fn scan_activation_trigger_sources(query: RulesQuery<'_>) -> bool {
    query
        .objects_in(query.location(ZoneKind::Battlefield, None))
        .iter()
        .any(|source| {
            query.object(*source).is_some_and(|object| {
                matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                    && query
                        .current_characteristics_shared(*source)
                        .is_ok_and(|current| {
                            current
                                .abilities
                                .iter()
                                .filter_map(|id| query.pack.catalog().ability(*id))
                                .any(|ability| {
                                    ability.kind == AbilityKind::Triggered
                                        && ability.trigger.as_ref().is_some_and(|trigger| {
                                            trigger.observes(
                                                vizier_content_magic::TriggerEventKind::AbilityActivated,
                                            )
                                        })
                                })
                        })
            })
        })
}

fn tap_event(
    events: &[crate::state::CommittedEvent],
    source: vizier_core::ObjectId,
) -> Option<EventSeq> {
    events.iter().find_map(|event| match &event.kind {
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            ..
        } if *object == source && !before.tapped && after.tapped => Some(event.sequence),
        _ => None,
    })
}

fn activation_event(
    events: &[crate::state::CommittedEvent],
    game: crate::state::GameInstanceId,
    source: ObjectId,
    player: PlayerId,
    taps_source: bool,
) -> Option<EventSeq> {
    if taps_source {
        return tap_event(events, source);
    }
    events.iter().find_map(|event| match &event.kind {
        MagicEventKind::ManaChanged {
            game: changed_game,
            player: changed_player,
            ..
        } if *changed_game == game && *changed_player == player => Some(event.sequence),
        _ => None,
    })
}

fn activation_shape(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    reference: &ObjectReference,
) -> Result<(Arc<CurrentCharacteristics>, bool, bool), EngineFault> {
    let current = activation_characteristics(query, reference)?;
    let source = query
        .reference_object(reference)
        .ok_or(EngineFault::Characteristics)?;
    let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
        query.pack.catalog(),
        &source.representation,
    )
    .ok_or(EngineFault::Characteristics)?;
    let mut definitions = super::effective_ability_identity::with_effective_ordinals(
        query.pack.catalog(),
        &current.abilities,
        &intrinsic,
    )
    .ok_or(EngineFault::AbilityDefinition)?;
    let Some(cost) = definitions
        .find(|(ordinal, ability)| {
            *ordinal == activation.ability_ordinal && ability.kind == AbilityKind::Activated
        })
        .map(|(_, ability)| ability)
        .and_then(|ability| ability.activation.as_ref())
    else {
        return Err(EngineFault::ManaAbilityShape);
    };
    Ok((current.clone(), cost.taps_source, cost.is_mana_ability))
}

fn activation_reference(
    query: RulesQuery<'_>,
    events: &[crate::state::CommittedEvent],
    source: ObjectId,
) -> Option<ObjectReference> {
    if query.object(source).is_some() {
        return Some(ObjectReference::Live(source));
    }
    events.iter().find_map(|event| {
        let MagicEventKind::ZoneChanged(batch) = &event.kind else {
            return None;
        };
        if batch.game != query.address().game {
            return None;
        }
        let transition = batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == source)?;
        query.last_known(transition.last_known.id)?;
        Some(ObjectReference::LastKnown(transition.last_known.id))
    })
}

struct MatchingAbility {
    ability: AbilityDefinition,
    source: ObjectId,
    controller: PlayerId,
    captured_player: PlayerId,
}

fn matching_sources(
    query: RulesQuery<'_>,
    observation: &ActivationObservation,
) -> Result<Vec<MatchingAbility>, EngineFault> {
    let mut matches = Vec::new();
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.objects_in(battlefield) {
        let Some(object) = query.object(*source) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = query
            .current_characteristics_shared(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
        let abilities = current
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
            .filter(|ability| {
                ability.kind == AbilityKind::Triggered
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observes(vizier_content_magic::TriggerEventKind::AbilityActivated)
                    })
                    && ability.programs.resolution.is_some()
            });
        for ability in abilities {
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            if !matches_activation(query, ability, trigger, *source, controller, observation)? {
                continue;
            }
            matches.push(MatchingAbility {
                ability: ability.clone(),
                source: *source,
                controller,
                captured_player: match trigger.controller_scope {
                    TriggerControllerScope::Any => observation.controller,
                    TriggerControllerScope::SourceController
                    | TriggerControllerScope::OpponentOfSourceController => controller,
                    TriggerControllerScope::AttachedController
                    | TriggerControllerScope::ChosenPlayer => {
                        return Err(EngineFault::TriggerConditionProgramUnhandled);
                    }
                },
            });
        }
    }
    Ok(matches)
}

fn activation_characteristics(
    query: RulesQuery<'_>,
    reference: &ObjectReference,
) -> Result<Arc<CurrentCharacteristics>, EngineFault> {
    match reference {
        ObjectReference::Live(object) => query
            .current_characteristics_shared(*object)
            .map_err(|_| EngineFault::Characteristics),
        ObjectReference::LastKnown(known) => query
            .last_known(*known)
            .map(|known| Arc::new(known.characteristics.clone()))
            .ok_or(EngineFault::Characteristics),
    }
}

fn matches_activation(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    trigger: &vizier_content_magic::TriggerDefinition,
    source: ObjectId,
    source_controller: PlayerId,
    observation: &ActivationObservation,
) -> Result<bool, EngineFault> {
    let filter = trigger.object_filter.as_ref().map(|predicate| {
        super::text_words::ability_predicate(
            query,
            &ObjectReference::Live(source),
            ability.id,
            predicate,
        )
    });
    let filter_matches = match filter.as_deref() {
        None => true,
        Some(TargetPredicate::PermanentTypes(types)) if !types.is_empty() => {
            types.iter().any(|card_type| {
                observation
                    .characteristics
                    .type_line
                    .card_types
                    .contains(card_type)
            })
        }
        Some(TargetPredicate::PermanentSubtypes(subtypes)) if !subtypes.is_empty() => {
            subtypes.iter().any(|subtype| {
                observation
                    .characteristics
                    .type_line
                    .subtypes
                    .contains(subtype)
            })
        }
        _ => return Err(EngineFault::TriggerConditionProgramUnhandled),
    };
    let supported = trigger.condition_program.is_none()
        && trigger.step.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.source_tap_condition == SourceTapCondition::Any
        && !trigger.exclude_source
        && matches!(
            trigger.subject,
            TriggerSubject::Any | TriggerSubject::Source | TriggerSubject::AttachedObject
        );
    if !supported {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    let activation_matches = match trigger.activation_cost_filter {
        TriggerActivationCostFilter::Any => true,
        TriggerActivationCostFilter::DoesNotTapSource => !observation.taps_source,
        TriggerActivationCostFilter::TapsSource => observation.taps_source,
    } && match trigger.activation_kind_filter {
        TriggerActivationKindFilter::Any => true,
        TriggerActivationKindFilter::Mana => observation.is_mana_ability,
        TriggerActivationKindFilter::NonMana => !observation.is_mana_ability,
    };
    let controller_matches = match trigger.controller_scope {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => source_controller == observation.controller,
        TriggerControllerScope::OpponentOfSourceController => {
            query.players_are_opponents(source_controller, observation.controller)
        }
        TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
            return Err(EngineFault::TriggerConditionProgramUnhandled);
        }
    };
    let subject_matches = match trigger.subject {
        TriggerSubject::Any => true,
        TriggerSubject::Source => source == observation.object,
        TriggerSubject::AttachedObject => query.attached_object(source) == Some(observation.object),
        _ => unreachable!("validated activation-trigger subject"),
    };
    Ok(filter_matches && activation_matches && controller_matches && subject_matches)
}

fn is_triggered_mana_ability(ability: &AbilityDefinition) -> bool {
    ability.traits.contains(&AbilityTrait::ManaAbility)
}

fn triggered_mana_unit(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    produced_kind: ManaKind,
    produced_by: EventSeq,
    matched: &MatchingAbility,
    chosen_amount: Option<NonZeroU32>,
) -> Result<ManaUnit, EngineFault> {
    let program = matched
        .ability
        .programs
        .resolution
        .ok_or(EngineFault::ManaAbilityProgram)?;
    let (program, verification) = query
        .pack
        .verified_program(program)
        .ok_or(EngineFault::ManaAbilityProgram)?;
    let inputs = match program.parameters.as_slice() {
        [player] if player.value_type == vizier_rules::ValueType::Player => {
            vec![RuntimeValue::Player(matched.captured_player)]
        }
        [player, kind]
            if player.value_type == vizier_rules::ValueType::Player
                && kind.value_type == vizier_rules::ValueType::Int =>
        {
            vec![
                RuntimeValue::Player(matched.captured_player),
                RuntimeValue::Int(mana_kind_tag(produced_kind)),
            ]
        }
        [player, object]
            if player.value_type == vizier_rules::ValueType::Player
                && object.value_type == vizier_rules::ValueType::Object =>
        {
            vec![
                RuntimeValue::Player(matched.captured_player),
                RuntimeValue::Object(
                    query
                        .information_reference(&ObjectReference::Live(activation.source))
                        .ok_or(EngineFault::Characteristics)?,
                ),
            ]
        }
        [player, object, amount]
            if player.value_type == vizier_rules::ValueType::Player
                && object.value_type == vizier_rules::ValueType::Object
                && amount.value_type == vizier_rules::ValueType::Int
                && vizier_content_magic::SnowManaBonus::decode(program).is_some() =>
        {
            vec![
                RuntimeValue::Player(matched.captured_player),
                RuntimeValue::Object(
                    query
                        .information_reference(&ObjectReference::Live(activation.source))
                        .ok_or(EngineFault::Characteristics)?,
                ),
                RuntimeValue::Int(chosen_amount.map_or(0, |amount| i64::from(amount.get()))),
            ]
        }
        // Object-first programs read the matching trigger source; player-first
        // programs read the land whose mana ability was activated.
        [source, player]
            if source.value_type == vizier_rules::ValueType::Object
                && player.value_type == vizier_rules::ValueType::Player =>
        {
            vec![
                RuntimeValue::Object(
                    query
                        .information_reference(&ObjectReference::Live(matched.source))
                        .ok_or(EngineFault::Characteristics)?,
                ),
                RuntimeValue::Player(matched.captured_player),
            ]
        }
        _ => return Err(EngineFault::ManaAbilityProgram),
    };
    let effects = evaluate_verified(&query, query.pack.ruleset(), program, verification, inputs)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let [
        ProgramEffect::CoreAction(
            CoreActionEffect::AddResource {
                player: recipient,
                kind,
                amount,
                ..
            }
            | CoreActionEffect::LandQualifiedResource {
                player: recipient,
                kind,
                amount,
                ..
            },
        ),
    ] = effects.as_slice()
    else {
        return Err(EngineFault::ManaAbilityEffect);
    };
    if *recipient != matched.captured_player {
        return Err(EngineFault::ManaAbilityPlayer);
    }
    if chosen_amount.is_some_and(|chosen| chosen.get() != *amount) {
        return Err(EngineFault::ManaAbilityEffect);
    }
    let restrictions = matched
        .ability
        .resolution_mana_spend_restrictions
        .iter()
        .map(|restriction| crate::state::ManaRestrictionId::from_definition(*restriction))
        .collect::<Option<Vec<_>>>()
        .ok_or(EngineFault::ManaAbilityEffect)?;
    Ok(ManaUnit {
        kind: *kind,
        amount: i64::from(*amount).into(),
        source: ObjectReference::Live(matched.source),
        produced_by,
        restrictions,
        riders: Vec::new(),
        snow: query.source_is_snow(&ObjectReference::Live(matched.source))?,
        cast_only: None,
        expires: ManaExpiry::Step,
    })
}

const fn mana_kind_tag(value: ManaKind) -> i64 {
    match value {
        ManaKind::White => 0,
        ManaKind::Blue => 1,
        ManaKind::Black => 2,
        ManaKind::Red => 3,
        ManaKind::Green => 4,
        ManaKind::Colorless => 5,
    }
}
