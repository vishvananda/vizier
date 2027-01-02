use std::{collections::BTreeSet, num::NonZeroU32, sync::Arc};
use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, ActivationTracking,
    SourceTapCondition, TargetObjectDomain, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerCapture, TriggerControllerScope, TriggerSubject,
    activation_keyword,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use crate::CardPack;

use super::command::ManaActivationObservation;
use super::evaluator::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate_verified};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;
use super::trigger_rule::Rules;
use super::triggers::ObservedTrigger;
use super::{EngineFault, ManaAbilityActivation, TriggeredManaSelection};
use crate::state::{
    Color, CurrentCharacteristics, EffectKind, MagicEventKind, MagicState, ManaExpiry, ManaKind,
    ManaUnit, ObjectReference, ObjectRole, RuleQueryKind, RuleTag, TypedValue, ZoneKind,
};

#[cfg(test)]
#[path = "chosen_mana_tests.rs"]
mod chosen_mana_tests;

/// The captured land type of a change of every nonbasic land.
pub(super) const NONBASIC_LANDS: i64 = -1;

/// A captured permission effect that changes the mana produced by a matching
/// basic-land subtype. Its captures are land-type bit, output kind tag, and
/// either a positive added amount or -1 for replacement.
pub(super) const MANA_PRODUCTION_MODIFICATION: RuleTag = RuleTag(116_006);

/// The activating player chooses one color for the entire tap. The query
/// captures no color at resolution and retains no election across taps.
pub(super) const CHOOSE_LAND_TAP_COLOR: RuleTag = RuleTag(116_091);

pub(super) fn collect(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    activations: &[ManaActivationObservation],
    events: &[crate::state::CommittedEvent],
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let pack = queries.pack;
    if !crate::state::verifying_memos()
        && state.instances.len() == 1
        && state
            .battlefield_trigger_mask(state.active_game_id(), pack.catalog(), queries.rules)
            .is_some_and(|mask| {
                mask & (crate::state::battlefield_trigger_bits::SPELL_OR_ABILITY
                    | crate::state::battlefield_trigger_bits::PERMANENT_TAP
                    | crate::state::battlefield_trigger_bits::OTHER)
                    == 0
            })
        && super::graveyard_watchers::none_waits(state, pack)
        && super::created_watchers::watching(
            queries.query(state),
            vizier_content_magic::TriggerEventKind::AbilityActivated,
        )?
        .is_empty()
    {
        return Ok(());
    }
    for observation in activations {
        let query = queries
            .for_flow(state, observation.address)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let reference = activation_reference(query, events, observation.activation.source)
            .ok_or(EngineFault::Characteristics)?;
        let shape = activation_shape(query, observation.activation, &reference);
        // The grant of the ability can end with the event that it paid for, as
        // a grant that lasts until the card is cast from exile does. Any other
        // ability that the source does not have is a fault.
        let activated = if matches!(shape, Err(EngineFault::ManaAbilityShape))
            && super::duration_occurrence::ended_a_grant_to(events, observation.activation.source)
        {
            ActivatedShape {
                ability: None,
                characteristics: activation_characteristics(query, &reference)?,
                taps_source: tap_event(events, observation.activation.source).is_some(),
                is_mana_ability: true,
                tracking: ActivationTracking::None,
            }
        } else {
            shape?
        };
        let Some(caused_by) = activation_event(
            events,
            query.address().game,
            observation.activation.source,
            observation.player,
            activated.taps_source,
        ) else {
            continue;
        };
        collect_observation(
            query,
            &ActivationObservation {
                ability: activated.ability,
                object: observation.activation.source,
                stack_object: None,
                controller: observation.player,
                taps_source: activated.taps_source,
                is_mana_ability: activated.is_mana_ability,
                // A mana ability is no loyalty ability (rule 605.1a).
                is_loyalty_ability: false,
                tracking: activated.tracking,
                keywords: 0,
                characteristics: activated.characteristics,
                origin: activation_origin(query, &reference),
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
                ability: Some(stack.definition),
                object: activated_object,
                stack_object: Some(object.id),
                controller: stack.controller,
                taps_source: activation.taps_source,
                is_mana_ability: activation.is_mana_ability,
                is_loyalty_ability: activation.loyalty_cost.is_some(),
                tracking: activation.tracking,
                keywords: keywords(pack, definition),
                characteristics: activation_characteristics(query, &reference)?,
                origin: activation_origin(query, &reference),
                caused_by: event.sequence,
            },
            output,
        )?;
    }
    Ok(())
}

/// The [`activation_keyword`] mask of an activated ability.
fn keywords(pack: &CardPack, ability: &AbilityDefinition) -> u8 {
    let mechanic =
        |name| pack.catalog().registries.mechanics.id_for(name) == Some(ability.mechanic);
    let boast = ability
        .activation
        .as_deref()
        .is_some_and(vizier_content_magic::is_boast_activation);
    [
        (boast, activation_keyword::BOAST),
        (
            super::ninjutsu::is_ability(ability),
            activation_keyword::NINJUTSU,
        ),
        (mechanic("keyword.outlast"), activation_keyword::OUTLAST),
        (mechanic("card_flow.embalm"), activation_keyword::EMBALM),
        (
            mechanic("card_flow.eternalize"),
            activation_keyword::ETERNALIZE,
        ),
    ]
    .into_iter()
    .filter_map(|(is, bit)| is.then_some(bit))
    .fold(0, |mask, bit| mask | bit)
}

/// The source may have moved to pay its own cost. Its new incarnation
/// never determines the origin of the activation (rules 400.7 and 602.2).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActivationOrigin {
    Permanent,
    Card(crate::state::ObjectLocation),
    Other,
}

impl ActivationOrigin {
    fn matches_zone(
        self,
        query: RulesQuery<'_>,
        trigger: &vizier_content_magic::TriggerDefinition,
        controller: PlayerId,
    ) -> Result<bool, EngineFault> {
        use vizier_content_magic::AbilityZone;
        match trigger.from_zone {
            None => Ok(true),
            // "An ability of a creature" counts the abilities of permanents (109.2).
            Some(AbilityZone::Battlefield) => Ok(self == Self::Permanent),
            Some(AbilityZone::Graveyard) if trigger.observes_graveyard_activation() => {
                Ok(matches!(self, Self::Card(location)
                    if location == query.location(ZoneKind::Graveyard, Some(controller))))
            }
            Some(
                AbilityZone::Any
                | AbilityZone::Library
                | AbilityZone::Hand
                | AbilityZone::Graveyard
                | AbilityZone::Stack
                | AbilityZone::Exile
                | AbilityZone::Command
                | AbilityZone::Ante
                | AbilityZone::Sideboard,
            ) => Err(EngineFault::TriggerConditionProgramUnhandled),
        }
    }
}

struct ActivationObservation {
    /// The activated ability. None is one whose grant ended with the event
    /// that it paid for.
    ability: Option<AbilityDefId>,
    object: ObjectId,
    stack_object: Option<ObjectId>,
    controller: PlayerId,
    taps_source: bool,
    is_mana_ability: bool,
    /// The cost changes loyalty, so it is a loyalty ability (rule 606.1).
    is_loyalty_ability: bool,
    /// How the activations of the ability are counted, which names an
    /// exhaust or a power-up ability (rules 702.177 and 702.193).
    tracking: ActivationTracking,
    /// The [`activation_keyword`] mask of the ability.
    keywords: u8,
    characteristics: Arc<CurrentCharacteristics>,
    origin: ActivationOrigin,
    caused_by: EventSeq,
}

/// The permanent as it is, or as it last existed when the same cost removed
/// it (rule 608.2h).
fn tapped_reference(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<ObjectReference, EngineFault> {
    Ok(if query.object(object).is_some() {
        ObjectReference::Live(object)
    } else {
        ObjectReference::LastKnown(
            query
                .latest_last_known(object)
                .ok_or(EngineFault::Characteristics)?,
        )
    })
}

fn activation_origin(query: RulesQuery<'_>, reference: &ObjectReference) -> ActivationOrigin {
    let Some(object) = query.reference_object(reference) else {
        return ActivationOrigin::Other;
    };
    match object.role {
        ObjectRole::Permanent(_) => ActivationOrigin::Permanent,
        ObjectRole::ZoneCard => ActivationOrigin::Card(object.location),
        ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => ActivationOrigin::Other,
    }
}

fn collect_observation(
    query: RulesQuery<'_>,
    observation: &ActivationObservation,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let matches = matching_activations(query, observation, &[])?;
    let tapped = tapped_reference(query, observation.object)?;
    let first = output.len();
    output.extend(
        matches
            .into_iter()
            .filter(|matched| !is_triggered_mana_ability(&matched.ability))
            .flat_map(|matched| {
                let captured = activation_values(
                    &matched.ability,
                    matched.captured_player,
                    observation,
                    &tapped,
                );
                let trigger = ObservedTrigger {
                    address: query.address(),
                    ability: matched.ability,
                    source: ObjectReference::Live(matched.source),
                    controller: matched.controller,
                    caused_by: observation.caused_by,
                    captured,
                };
                std::iter::repeat_n(trigger, matched.instances)
            }),
    );
    // "When you do" of a mana ability triggers as that ability is activated,
    // and waits until a player would get priority (rules 603.3 and 603.12).
    if observation.is_mana_ability
        && let Some(reflexive) = observation
            .ability
            .and_then(|id| super::reflexive_creation::companion(query.pack.catalog(), id))
    {
        let ability = query.pack.catalog().ability(reflexive);
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.ok_or(EngineFault::AbilityDefinition)?.clone(),
            source: tapped.clone(),
            controller: observation.controller,
            caused_by: observation.caused_by,
            captured: Vec::new(),
        });
    }
    for waiting in super::graveyard_watchers::watching(
        query,
        vizier_content_magic::TriggerEventKind::AbilityActivated,
    )? {
        let trigger = waiting
            .ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if matches_activation(
            query,
            waiting.ability,
            trigger,
            &waiting.source,
            waiting.controller,
            observation,
        )? {
            output.push(ObservedTrigger {
                address: query.address(),
                captured: activation_values(
                    waiting.ability,
                    observation.controller,
                    observation,
                    &tapped,
                ),
                ability: waiting.ability.clone(),
                source: waiting.source,
                controller: waiting.controller,
                caused_by: observation.caused_by,
            });
        }
    }
    // The created abilities of an activation (rule 603.7). A command activates
    // one ability at most that uses the stack, so a watcher of the next one
    // fires once here, and the boundary then removes it.
    for created in super::created_watchers::watching(
        query,
        vizier_content_magic::TriggerEventKind::AbilityActivated,
    )? {
        let trigger = created
            .ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        if !matches_activation(
            query,
            created.ability,
            trigger,
            created.source,
            created.controller,
            observation,
        )? {
            continue;
        }
        output.push(ObservedTrigger {
            address: query.address(),
            ability: created.ability.clone(),
            source: created.source.clone(),
            controller: created.controller,
            caused_by: observation.caused_by,
            captured: activation_values(
                created.ability,
                observation.controller,
                observation,
                &tapped,
            ),
        });
        let last = output.len() - 1;
        super::created_watchers::give_kept(&created.state.captured, &mut output[last..]);
    }
    super::trigger_rule::apply_uncaused(query, output, first)
}

/// What the observer keeps of an activation: the player, then the ability on
/// the stack or the permanent, for an ability that reads it.
fn activation_values(
    ability: &AbilityDefinition,
    player: PlayerId,
    observation: &ActivationObservation,
    tapped: &ObjectReference,
) -> Vec<TypedValue> {
    let keeps = |capture: TriggerCapture| {
        ability
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.captures.contains(&capture))
    };
    let mut values = vec![TypedValue::Player(player)];
    if keeps(TriggerCapture::ActivatedStackAbility) {
        values.push(TypedValue::Object(ObjectReference::Live(
            observation
                .stack_object
                .expect("a nonmana activation creates a stack object"),
        )));
    } else if keeps(TriggerCapture::ActivatedObject) {
        values.push(TypedValue::Object(tapped.clone()));
    }
    values
}

pub(super) fn additional_mana_units_for(
    query: RulesQuery<'_>,
    player: PlayerId,
    activation: ManaAbilityActivation,
    produced: &[ManaUnit],
    produced_by: EventSeq,
    accepted_optional: Option<&[TriggeredManaSelection]>,
) -> Result<Vec<ManaUnit>, EngineFault> {
    if query.object(activation.source).is_none() {
        return Err(EngineFault::Characteristics);
    }
    if !crate::state::verifying_memos()
        && query.battlefield_trigger_mask().is_some_and(|mask| {
            mask & (crate::state::battlefield_trigger_bits::SPELL_OR_ABILITY
                | crate::state::battlefield_trigger_bits::PERMANENT_TAP
                | crate::state::battlefield_trigger_bits::OTHER)
                == 0
        })
    {
        return Ok(Vec::new());
    }
    let Some(first) = produced.first() else {
        return Ok(Vec::new());
    };
    let matches = triggered_mana_matches(query, activation, player, produced_by, produced)?;
    rewards(
        query,
        &ObjectReference::Live(activation.source),
        player,
        first.kind,
        produced_by,
        matches,
        accepted_optional,
    )
}

fn rewards(
    query: RulesQuery<'_>,
    producer: &ObjectReference,
    player: PlayerId,
    produced_kind: ManaKind,
    produced_by: EventSeq,
    matches: Vec<MatchingAbility>,
    accepted_optional: Option<&[TriggeredManaSelection]>,
) -> Result<Vec<ManaUnit>, EngineFault> {
    let mut units = Vec::new();
    let rules = if matches.is_empty() {
        Rules::default()
    } else {
        Rules::current(query)?
    };
    for matched in matches {
        if !is_triggered_mana_ability(&matched.ability)
            || (observes_color(&matched) && matched.captured_player != player)
        {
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
        let Some(unit) = triggered_mana_unit(
            query,
            producer,
            selection
                .and_then(|answer| answer.produced_kind)
                .unwrap_or(produced_kind),
            produced_by,
            &matched,
            selection.map(|answer| answer.amount),
        )?
        else {
            continue;
        };
        // A triggered mana ability resolves at once (rule 605.4a), once for
        // each time it triggers. Its instances take one answer.
        let source = ObjectReference::Live(matched.source);
        let instances = rules.instances(query, &source, &matched.ability, &[]);
        units.extend(std::iter::repeat_n(unit, instances * matched.instances));
    }
    Ok(units)
}

/// A permission can split the activation's player from the controller
/// of the tapped permanent. Only the latter receives this mandatory bonus.
pub(super) fn credit_land_controller(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    activator: PlayerId,
    controller: PlayerId,
    produced: &[ManaUnit],
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(first) = produced.first() else {
        return Ok(());
    };
    let mut matches =
        triggered_mana_matches(query, activation, activator, first.produced_by, produced)?;
    matches.retain(observes_color);
    let units = rewards(
        query,
        &ObjectReference::Live(activation.source),
        controller,
        first.kind,
        first.produced_by,
        matches,
        None,
    )?;
    if units.is_empty() {
        return Ok(());
    }
    let before = mutations
        .iter()
        .rev()
        .find_map(|mutation| {
            if let MagicEventKind::ManaChanged { player, after, .. } = mutation
                && *player == controller
            {
                Some(after)
            } else {
                None
            }
        })
        .or_else(|| query.player(controller).map(|state| &state.mana))
        .ok_or(EngineFault::TriggerPlayer)?
        .clone();
    let mut after = before.clone();
    after.extend(units);
    mutations.push(MagicEventKind::ManaChanged {
        game: query.address().game,
        player: controller,
        before,
        after,
    });
    Ok(())
}

/// A land's ability can add mana on resolution without a mana activation.
/// Such an addition never satisfies a tap-for-mana subscription.
pub(super) fn resolution_rewards(
    query: RulesQuery<'_>,
    player: PlayerId,
    added: &ManaUnit,
) -> Result<Vec<ManaUnit>, EngineFault> {
    if !query.pack.has_mana_activation_triggers()
        || activation_origin(query, &added.source) != ActivationOrigin::Permanent
        || !has_activation_trigger_sources(query)
    {
        return Ok(Vec::new());
    }
    let characteristics = activation_characteristics(query, &added.source)?;
    let matches = matching_sources(query, |_, trigger, source, controller| {
        Ok(
            (trigger.activation_kind_filter == TriggerActivationKindFilter::ManaOfChosenColor
                && trigger.activation_cost_filter == TriggerActivationCostFilter::Any
                && controller == player
                && matches!(&trigger.object_filter, Some(TargetPredicate::PermanentTypes(types))
                if types.iter().any(|kind| characteristics.type_line.card_types.contains(kind)))
                && color_added(query, source, &added.source, std::slice::from_ref(added)))
            .then_some(player),
        )
    })?;
    rewards(
        query,
        &added.source,
        player,
        added.kind,
        added.produced_by,
        matches,
        None,
    )
}

pub(super) fn optional_selections(
    query: RulesQuery<'_>,
    player: PlayerId,
    activation: ManaAbilityActivation,
    produced_kind: ManaKind,
    produced_by: EventSeq,
) -> Result<Vec<TriggeredManaSelection>, EngineFault> {
    if query.object(activation.source).is_none() {
        return Err(EngineFault::Characteristics);
    }
    if !crate::state::verifying_memos()
        && query.battlefield_trigger_mask().is_some_and(|mask| {
            mask & (crate::state::battlefield_trigger_bits::SPELL_OR_ABILITY
                | crate::state::battlefield_trigger_bits::PERMANENT_TAP
                | crate::state::battlefield_trigger_bits::OTHER)
                == 0
        })
    {
        return Ok(Vec::new());
    }
    let mut offers = Vec::new();
    for matched in triggered_mana_matches(query, activation, player, produced_by, &[])? {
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
        let Some(unit) = triggered_mana_unit(
            query,
            &ObjectReference::Live(activation.source),
            produced_kind,
            produced_by,
            &matched,
            None,
        )?
        else {
            continue;
        };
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
    player: PlayerId,
    activation: ManaAbilityActivation,
    produced: &[ManaUnit],
    produced_by: EventSeq,
) -> Result<Vec<ManaTriggerQuestion>, EngineFault> {
    let Some(first) = produced.first() else {
        return Ok(Vec::new());
    };
    let mut kinds = Vec::new();
    for unit in produced {
        if !kinds.contains(&unit.kind) {
            kinds.push(unit.kind);
        }
    }
    let mut identities = BTreeSet::new();
    let mut result = Vec::new();
    for matched in triggered_mana_matches(query, activation, player, produced_by, &[])? {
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
        // "One mana of any color" names its color as it resolves (rules 605.4a
        // and 608.2d), whatever the permanent produced.
        let any_color = matches!(parameters, [player, color]
            if player.value_type == vizier_rules::ValueType::Player && color.value_type == vizier_rules::ValueType::Color);
        let choose_produced_kind = any_color || reads_kind && kinds.len() > 1;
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
        let offered = if any_color {
            &[
                ManaKind::White,
                ManaKind::Blue,
                ManaKind::Black,
                ManaKind::Red,
                ManaKind::Green,
            ]
        } else if choose_produced_kind {
            kinds.as_slice()
        } else {
            std::slice::from_ref(&first.kind)
        };
        for &kind in offered {
            let Some(unit) = triggered_mana_unit(
                query,
                &ObjectReference::Live(activation.source),
                kind,
                produced_by,
                &matched,
                None,
            )?
            else {
                continue;
            };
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
        // A count of zero adds nothing, so there is nothing to answer.
        if options.iter().all(|(selection, _)| selection.is_none()) {
            continue;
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
    produced: &[ManaUnit],
) -> Result<Vec<MatchingAbility>, EngineFault> {
    if query.object(activation.source).is_none() {
        return Err(EngineFault::Characteristics);
    }
    if !has_activation_trigger_sources(query) {
        return Ok(Vec::new());
    }
    let ActivatedShape {
        ability,
        characteristics,
        taps_source,
        is_mana_ability,
        tracking,
    } = activation_shape(query, activation, &ObjectReference::Live(activation.source))?;
    // An addition need not involve the tap symbol (rule 106.12).
    if !is_mana_ability || (!taps_source && produced.is_empty()) {
        return Ok(Vec::new());
    }
    matching_activations(
        query,
        &ActivationObservation {
            ability,
            object: activation.source,
            stack_object: None,
            controller: player,
            taps_source,
            is_mana_ability,
            // A mana ability is no loyalty ability (rule 605.1a).
            is_loyalty_ability: false,
            tracking,
            keywords: 0,
            characteristics,
            origin: activation_origin(query, &ObjectReference::Live(activation.source)),
            caused_by,
        },
        produced,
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
    let ActivatedShape {
        ability: _,
        characteristics,
        taps_source,
        is_mana_ability: _,
        tracking: _,
    } = activation_shape(query, activation, &ObjectReference::Live(activation.source))?;
    let Some(land) = query.pack.land_type() else {
        return Ok(units);
    };
    if !taps_source || !characteristics.type_line.card_types.contains(&land) {
        return Ok(units);
    }
    let controller = query
        .mana_source_player(activation.source)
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
    if land_type == NONBASIC_LANDS {
        return query
            .pack
            .catalog()
            .registries
            .supertypes
            .id_for("Basic")
            .is_none_or(|basic| !characteristics.type_line.supertypes.contains(&basic));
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
    player: PlayerId,
    activation: ManaAbilityActivation,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let ActivatedShape {
        ability,
        characteristics,
        taps_source,
        is_mana_ability,
        tracking,
    } = activation_shape(query, activation, &ObjectReference::Live(activation.source))?;
    collect_observation(
        query,
        &ActivationObservation {
            ability,
            object: activation.source,
            stack_object: None,
            controller: player,
            taps_source,
            is_mana_ability,
            // A mana ability is no loyalty ability (rule 605.1a).
            is_loyalty_ability: false,
            tracking,
            keywords: 0,
            characteristics,
            origin: activation_origin(query, &ObjectReference::Live(activation.source)),
            caused_by: query.next_event(),
        },
        output,
    )
}

pub(super) fn has_activation_trigger_sources(query: RulesQuery<'_>) -> bool {
    !activation_trigger_sources(query).is_empty()
}

/// The permanents with an ability that triggers on an activation, in
/// battlefield order. Each activation reads only these, so that a board of
/// many mana sources costs linear work.
fn activation_trigger_sources(query: RulesQuery<'_>) -> std::sync::Arc<[vizier_core::ObjectId]> {
    query.memoized_activation_trigger_sources(|| scan_activation_trigger_sources(query))
}

fn scan_activation_trigger_sources(query: RulesQuery<'_>) -> Vec<vizier_core::ObjectId> {
    query
        .battlefield_ability_sources(query.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        // The face-up schemes and planes, and the emblems (rule 114.4).
        .chain(super::triggers::step_sources::command_zone(query))
        .filter(|source| {
            if super::emblem_watchers::is_emblem(query, *source) {
                return emblem_observes_activation(query, *source);
            }
            query.object(*source).is_some_and(|object| {
                is_live_source(&object.role)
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
        .collect()
}

/// Whether an emblem has an ability that observes an activation. A fault of
/// its definition is reported where the abilities are read.
fn emblem_observes_activation(query: RulesQuery<'_>, emblem: vizier_core::ObjectId) -> bool {
    super::emblem_watchers::watching(
        query,
        vizier_content_magic::TriggerEventKind::AbilityActivated,
    )
    .map_or(true, |watchers| {
        watchers.iter().any(|watcher| watcher.object == emblem)
    })
}

/// The controller of a source and the abilities that it has now. An emblem has
/// those of its definition (rule 114.3).
fn source_abilities(
    query: RulesQuery<'_>,
    source: ObjectId,
) -> Result<Option<(PlayerId, Vec<vizier_content_magic::AbilityDefId>)>, EngineFault> {
    if super::emblem_watchers::is_emblem(query, source) {
        let (controller, definition) = super::triggers::step_sources::command_source(query, source)
            .ok_or(EngineFault::AbilityDefinition)?;
        let face = query
            .pack
            .default_face(definition)
            .ok_or(EngineFault::AbilityDefinition)?;
        return Ok(Some((controller, face.abilities.clone())));
    }
    let Some(object) = query.object(source) else {
        return Ok(None);
    };
    if !is_live_source(&object.role) {
        return Ok(None);
    }
    let current = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    let controller = current.controller.ok_or(EngineFault::TriggerPlayer)?;
    Ok(Some((controller, current.abilities.to_vec())))
}

/// A permanent that is phased in, or a face-up scheme or plane.
fn is_live_source(role: &ObjectRole) -> bool {
    match role {
        ObjectRole::Permanent(permanent) => !permanent.phased_out,
        ObjectRole::ZoneCard => true,
        ObjectRole::Spell(_)
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => false,
    }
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

/// What the observers ask of an activated ability and its source.
struct ActivatedShape {
    ability: Option<AbilityDefId>,
    characteristics: Arc<CurrentCharacteristics>,
    taps_source: bool,
    is_mana_ability: bool,
    tracking: ActivationTracking,
}

fn activation_shape(
    query: RulesQuery<'_>,
    activation: ManaAbilityActivation,
    reference: &ObjectReference,
) -> Result<ActivatedShape, EngineFault> {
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
    let Some((id, cost)) = definitions
        .find(|(ordinal, ability)| {
            *ordinal == activation.ability_ordinal && ability.kind == AbilityKind::Activated
        })
        .and_then(|(_, ability)| Some((ability.id, ability.activation.as_ref()?)))
    else {
        return Err(EngineFault::ManaAbilityShape);
    };
    Ok(ActivatedShape {
        ability: Some(id),
        characteristics: current.clone(),
        taps_source: cost.taps_source,
        is_mana_ability: cost.is_mana_ability,
        tracking: cost.tracking,
    })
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
    /// The instances of the ability that the source has (rule 113.2c).
    instances: usize,
}

fn observes_color(matched: &MatchingAbility) -> bool {
    matched.ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.activation_kind_filter == TriggerActivationKindFilter::ManaOfChosenColor
    })
}

/// Whether the production has the kind of mana that the trigger names. An
/// empty production belongs to an observation that does not know its mana.
fn names_kind(
    query: RulesQuery<'_>,
    trigger: &vizier_content_magic::TriggerDefinition,
    observer: ObjectId,
    observation: &ActivationObservation,
    produced: &[ManaUnit],
) -> bool {
    let origin = ObjectReference::Live(observation.object);
    match trigger.activation_kind_filter {
        TriggerActivationKindFilter::ManaOfChosenColor => {
            color_added(query, observer, &origin, produced)
        }
        TriggerActivationKindFilter::ManaOfKind(kind) => {
            let kind = super::mana_permission::mana_kind(kind);
            produced
                .iter()
                .any(|unit| unit.kind == kind && unit.source == origin && unit.amount.get() > 0)
        }
        TriggerActivationKindFilter::Any
        | TriggerActivationKindFilter::Mana
        | TriggerActivationKindFilter::NonMana
        | TriggerActivationKindFilter::Loyalty
        | TriggerActivationKindFilter::Exhaust
        | TriggerActivationKindFilter::PowerUp
        | TriggerActivationKindFilter::Keyword(_) => produced.is_empty() || observation.taps_source,
    }
}

/// Observe the final output of this ability, before rewards. Other sources
/// can add mana beside it. No choice is represented by the colorless tag,
/// which must never match an actual colorless production (rule 105.4).
fn color_added(
    query: RulesQuery<'_>,
    observer: ObjectId,
    origin: &ObjectReference,
    produced: &[ManaUnit],
) -> bool {
    if produced.is_empty() {
        return false;
    }
    let chosen = super::chosen_color_mana::current(query, &ObjectReference::Live(observer));
    produced.iter().any(|unit| {
        &unit.source == origin
            && unit.amount.get() > 0
            && unit.kind != ManaKind::Colorless
            && chosen == Some(mana_kind_tag(unit.kind))
    })
}

fn matching_activations(
    query: RulesQuery<'_>,
    observation: &ActivationObservation,
    produced: &[ManaUnit],
) -> Result<Vec<MatchingAbility>, EngineFault> {
    matching_sources(query, |ability, trigger, source, controller| {
        if !names_kind(query, trigger, source, observation, produced) {
            return Ok(None);
        }
        let watcher = ObjectReference::Live(source);
        if !matches_activation(query, ability, trigger, &watcher, controller, observation)? {
            return Ok(None);
        }
        let captured_player = match trigger.controller_scope {
            TriggerControllerScope::Any
                if trigger.activation_kind_filter
                    == TriggerActivationKindFilter::ManaOfChosenColor =>
            {
                observation
                    .characteristics
                    .controller
                    .ok_or(EngineFault::TriggerPlayer)?
            }
            TriggerControllerScope::Any => observation.controller,
            // An opponent's activation stores that opponent for a
            // program that names the player of the event, which an
            // immediate mana ability then gives its mana.
            TriggerControllerScope::OpponentOfSourceController
                if super::trigger_event_values::names_event_player(
                    query.pack.catalog(),
                    ability,
                ) =>
            {
                observation.controller
            }
            TriggerControllerScope::SourceController
            | TriggerControllerScope::OpponentOfSourceController => controller,
            TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
                return Err(EngineFault::TriggerConditionProgramUnhandled);
            }
        };
        Ok(Some(captured_player))
    })
}

fn matching_sources(
    query: RulesQuery<'_>,
    mut recipient: impl FnMut(
        &AbilityDefinition,
        &vizier_content_magic::TriggerDefinition,
        ObjectId,
        PlayerId,
    ) -> Result<Option<PlayerId>, EngineFault>,
) -> Result<Vec<MatchingAbility>, EngineFault> {
    let mut matches = Vec::new();
    for source in activation_trigger_sources(query).iter() {
        let Some((controller, abilities_now)) = source_abilities(query, *source)? else {
            continue;
        };
        let emblem = super::emblem_watchers::is_emblem(query, *source);
        let abilities = abilities_now
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
            .filter(|ability| {
                ability.kind == AbilityKind::Triggered
                    // A permanent has no ability that waits in a graveyard.
                    && ability.active_zones.zones != [AbilityZone::Graveyard]
                    && ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.observes(vizier_content_magic::TriggerEventKind::AbilityActivated)
                    })
                    && ability.programs.resolution.is_some()
            });
        let mut counted = BTreeSet::new();
        for ability in abilities {
            if !counted.insert(ability.id) {
                continue;
            }
            let trigger = ability
                .trigger
                .as_ref()
                .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
            let Some(captured_player) = recipient(ability, trigger, *source, controller)? else {
                continue;
            };
            if trigger.condition_program.is_some()
                && !condition_holds(
                    query,
                    (&ObjectReference::Live(*source), controller),
                    ability,
                    captured_player,
                )?
            {
                continue;
            }
            matches.push(MatchingAbility {
                ability: ability.clone(),
                source: *source,
                controller,
                // Nothing gives an emblem a second instance.
                instances: if emblem {
                    1
                } else {
                    query
                        .ability_instance_count(*source, ability.id, &abilities_now)
                        .map_err(|_| EngineFault::Characteristics)?
                },
                captured_player,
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
            .map(|known| known.characteristics.to_arc())
            .ok_or(EngineFault::Characteristics),
    }
}

fn matches_activation(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    trigger: &vizier_content_magic::TriggerDefinition,
    source: &ObjectReference,
    source_controller: PlayerId,
    observation: &ActivationObservation,
) -> Result<bool, EngineFault> {
    let filter = trigger.object_filter.as_ref().map(|predicate| {
        // The test of a stack object reads the text of its source itself.
        if matches!(predicate, TargetPredicate::StackObject(_)) {
            std::borrow::Cow::Borrowed(predicate)
        } else {
            super::text_words::ability_predicate(query, source, ability.id, predicate)
        }
    });
    let filter_matches = match filter.as_deref() {
        None => true,
        // A mana ability has no object on the stack (rule 605.3b).
        Some(predicate @ TargetPredicate::StackObject(_)) => {
            observation.stack_object.is_some_and(|object| {
                crate::game::query::target_matches_with_context(
                    query,
                    predicate,
                    source_controller,
                    source,
                    None,
                    &crate::state::TargetRef::Object(object),
                    crate::game::query::TargetingContext::default(),
                )
            })
        }
        Some(TargetPredicate::ObjectMatching {
            domain: TargetObjectDomain::Permanent,
            predicate,
            inputs,
        }) => {
            let observed = tapped_reference(query, observation.object)?;
            let substitutions = super::text_words::ability_substitutions(query, source, ability.id);
            crate::game::query::bound_predicate_holds(
                query,
                source_controller,
                Some(source),
                &observed,
                (predicate, inputs),
                &substitutions,
            )
        }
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
    let supported = trigger.condition_program.is_none_or(|id| {
        query.pack.catalog().program(id).is_some_and(|program| {
            matches!(
                program.kind,
                vizier_rules::ProgramKind::TriggerEventCondition
                    | vizier_rules::ProgramKind::TriggerCondition
            )
        })
    }) && trigger.step.is_none()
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
        TriggerActivationKindFilter::Mana
        | TriggerActivationKindFilter::ManaOfChosenColor
        | TriggerActivationKindFilter::ManaOfKind(_) => observation.is_mana_ability,
        TriggerActivationKindFilter::NonMana => !observation.is_mana_ability,
        TriggerActivationKindFilter::Loyalty => observation.is_loyalty_ability,
        TriggerActivationKindFilter::Exhaust => observation.tracking == ActivationTracking::Exhaust,
        TriggerActivationKindFilter::PowerUp => observation.tracking == ActivationTracking::PowerUp,
        TriggerActivationKindFilter::Keyword(mask) => observation.keywords & mask != 0,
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
        TriggerSubject::Source => *source == ObjectReference::Live(observation.object),
        TriggerSubject::AttachedObject => matches!(source, ObjectReference::Live(source)
            if query.attached_object(*source) == Some(observation.object)),
        _ => unreachable!("validated activation-trigger subject"),
    };
    let zone_matches = observation
        .origin
        .matches_zone(query, trigger, source_controller)?;
    Ok(filter_matches
        && zone_matches
        && activation_matches
        && controller_matches
        && subject_matches)
}

/// Whether the condition of an activation trigger holds as the activation is
/// observed. A trigger that uses the stack tests an intervening "if" with the
/// other observed triggers and again as it resolves (rule 603.4). A triggered
/// mana ability does not use the stack (rule 605.4a), so this is its one test.
fn condition_holds(
    query: RulesQuery<'_>,
    (source, controller): (&ObjectReference, PlayerId),
    ability: &AbilityDefinition,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    let captured = [TypedValue::Player(player)];
    let event_holds =
        super::trigger_condition::event::holds_at(query, (source, controller), ability, &captured)?;
    if !event_holds || !is_triggered_mana_ability(ability) {
        return Ok(event_holds);
    }
    super::trigger_condition::boundary_holds_with_captures(
        query, source, controller, ability, &captured,
    )
}

fn is_triggered_mana_ability(ability: &AbilityDefinition) -> bool {
    ability.traits.contains(&AbilityTrait::ManaAbility)
}

fn triggered_mana_unit(
    query: RulesQuery<'_>,
    producer: &ObjectReference,
    produced_kind: ManaKind,
    produced_by: EventSeq,
    matched: &MatchingAbility,
    chosen_amount: Option<NonZeroU32>,
) -> Result<Option<ManaUnit>, EngineFault> {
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
        // A color program takes the answer. Without one, a planner takes the
        // produced color, or the first color for colorless mana.
        [player, color]
            if player.value_type == vizier_rules::ValueType::Player
                && color.value_type == vizier_rules::ValueType::Color =>
        {
            vec![
                RuntimeValue::Player(matched.captured_player),
                RuntimeValue::Color(match produced_kind {
                    ManaKind::White | ManaKind::Colorless => Color::White,
                    ManaKind::Blue => Color::Blue,
                    ManaKind::Black => Color::Black,
                    ManaKind::Red => Color::Red,
                    ManaKind::Green => Color::Green,
                }),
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
                        .information_reference(producer)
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
                        .information_reference(producer)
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
    // A computed count of zero adds no mana.
    if effects.is_empty() {
        return Ok(None);
    }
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
    let (restrictions, riders) = super::mana_unit_restrictions::for_units(
        query,
        &ObjectReference::Live(matched.source),
        &matched.ability.resolution_mana_spend_restrictions,
    )
    .ok_or(EngineFault::ManaAbilityEffect)?;
    Ok(Some(ManaUnit {
        kind: *kind,
        amount: i64::from(*amount).into(),
        source: ObjectReference::Live(matched.source),
        produced_by,
        restrictions,
        riders,
        snow: query.source_is_snow(&ObjectReference::Live(matched.source))?,
        cast_only: None,
        expires: ManaExpiry::Step,
    }))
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
