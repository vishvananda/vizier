use super::client_projection_actions::{decode_action, encode_action};
use super::trigger_order::{
    decode_decision as decode_trigger_order, encode_decision as encode_trigger_order,
};
use crate::VisibleTriggerOrderDecision;
use std::collections::BTreeSet;

use crate::wire::target_relation_rule;
use vizier_core::{DecisionId, EventSeq, StateRevision};
use vizier_magic::{TargetGroupRelation, VisibleTarget};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::client_projection_mode::{decode_mode_decision, encode_mode_decision};
use super::client_projection_object_choice::{
    decode_object_choice_decision, encode_object_choice_decision,
};
use super::client_projection_text_word::{decode_text_word_decision, encode_text_word_decision};
use super::client_replacement_projection::{
    decode_component_decision, decode_discard_placement_decision, decode_object_group_decision,
    decode_replacement_decision, encode_component_decision, encode_discard_placement_decision,
    encode_object_group_decision, encode_replacement_decision,
};
use super::client_rules_text_projection::{decode_permanent_detail, encode_permanent_detail};
pub(super) use super::client_rules_text_projection::{
    decode_rules_text_block, encode_rules_text_block,
};
use super::{
    WireError, decode_basic_land_type, decode_card_id, decode_damage_interception_kind,
    decode_mana_kind, decode_mana_pick, decode_player, encode_basic_land_type, encode_card_id,
    encode_damage_interception_kind, encode_mana_kind, encode_pick_combination, encode_pick_kind,
    encode_player, encode_rule_tag, required,
};
use crate::state::{CombatStage, EndReason, PhaseKind, RuleTag, StepKind, ZoneKind};
use crate::{
    ActionOffer, MagicView, PriorityGrantCause, TargetGroupRequest, VisibleAttacker,
    VisibleBasicLandTypeDecision, VisibleBlocker, VisibleCard, VisibleCombat,
    VisibleComponentDecision, VisibleDamageInterceptionOption, VisibleDamageOrderDecision,
    VisibleDiscardPlacementDecision, VisibleMagicPlayer, VisibleManaAbilityDecision,
    VisibleManaPaymentDecision, VisibleManaRequirement, VisibleManaRequirementKind,
    VisibleManaSourceOffer, VisibleModeDecision, VisibleObjectChoiceDecision,
    VisibleObjectGroupDecision, VisiblePermanent, VisiblePermanentDetail, VisiblePriorityContext,
    VisibleProliferateDecision, VisibleReplacementDecision, VisibleSacrificeOffer,
    VisibleStackObject, VisibleTapStateDecision, VisibleTargetDecision, VisibleTerminal,
    VisibleTextWordDecision, VisibleTurn, VisibleVariableDecision, VisibleZone,
};

pub(super) struct DecodedClientState {
    pub turn: VisibleTurn,
    pub priority: VisiblePriorityContext,
    pub zones: Vec<VisibleZone>,
    pub permanent_details: Vec<VisiblePermanentDetail>,
    pub combat: Option<VisibleCombat>,
    pub actions: Vec<ActionOffer>,
    pub variable: Option<VisibleVariableDecision>,
    pub mode: Option<VisibleModeDecision>,
    pub decision: Option<VisibleTargetDecision>,
    pub decision_source: Option<crate::VisibleDecisionSource>,
    pub object_choice: Option<VisibleObjectChoiceDecision>,
    pub value_choice: Option<crate::VisibleValueDecision>,
    pub tap_state: Option<VisibleTapStateDecision>,
    pub basic_land_type: Option<VisibleBasicLandTypeDecision>,
    pub text_word: Option<VisibleTextWordDecision>,
    pub mana_ability: Option<VisibleManaAbilityDecision>,
    pub damage_order: Option<VisibleDamageOrderDecision>,
    pub replacement: Option<VisibleReplacementDecision>,
    pub object_group: Option<VisibleObjectGroupDecision>,
    pub venture: Option<crate::VisibleVentureDecision>,
    pub proliferate: Option<VisibleProliferateDecision>,
    pub component: Option<VisibleComponentDecision>,
    pub trigger_order: Option<VisibleTriggerOrderDecision>,
    pub discard_placement: Option<VisibleDiscardPlacementDecision>,
    pub payment: Option<VisibleManaPaymentDecision>,
    pub terminal: Option<VisibleTerminal>,
    pub projected_event: EventSeq,
    pub players: Vec<VisibleMagicPlayer>,
    pub battlefield: Vec<VisiblePermanent>,
    pub stack: Vec<VisibleStackObject>,
    pub history: Vec<crate::VisibleHistoryFact>,
}

#[derive(Default)]
struct DecodedOpenDecision {
    variable: Option<VisibleVariableDecision>,
    mode: Option<VisibleModeDecision>,
    target: Option<VisibleTargetDecision>,
    object_choice: Option<VisibleObjectChoiceDecision>,
    value_choice: Option<crate::VisibleValueDecision>,
    tap_state: Option<VisibleTapStateDecision>,
    basic_land_type: Option<VisibleBasicLandTypeDecision>,
    text_word: Option<VisibleTextWordDecision>,
    mana_ability: Option<VisibleManaAbilityDecision>,
    damage_order: Option<VisibleDamageOrderDecision>,
    replacement: Option<VisibleReplacementDecision>,
    object_group: Option<VisibleObjectGroupDecision>,
    venture: Option<crate::VisibleVentureDecision>,
    proliferate: Option<VisibleProliferateDecision>,
    component: Option<VisibleComponentDecision>,
    trigger_order: Option<VisibleTriggerOrderDecision>,
    discard_placement: Option<VisibleDiscardPlacementDecision>,
    payment: Option<VisibleManaPaymentDecision>,
}

pub(super) fn encode_client_state(value: &MagicView) -> wire::MagicClientState {
    wire::MagicClientState {
        decision_source: value
            .decision_source
            .as_ref()
            .map(super::action_preview::encode_source),
        turn: Some(encode_turn(&value.turn)),
        history: value
            .history
            .iter()
            .map(super::client_history::encode_visible_history_fact)
            .collect(),
        priority: Some(encode_priority(value.priority)),
        zones: value.zones.iter().map(encode_zone).collect(),
        permanent_details: value
            .permanent_details
            .iter()
            .map(encode_permanent_detail)
            .collect(),
        combat: value.combat.as_ref().map(encode_combat),
        actions: value.actions.iter().map(encode_action).collect(),
        decision: value
            .venture
            .as_ref()
            .map(super::client_venture::encode)
            .or_else(|| {
                value
                    .mode
                    .as_ref()
                    .map(encode_mode_decision)
                    .or_else(|| {
                        value
                            .value_choice
                            .as_ref()
                            .map(super::decision_value::encode_visible)
                    })
                    .or_else(|| value.variable.as_ref().map(encode_variable_decision))
                    .or_else(|| value.decision.as_ref().map(encode_typed_decision))
                    .or_else(|| {
                        value
                            .object_choice
                            .as_ref()
                            .map(encode_object_choice_decision)
                    })
                    .or_else(|| value.tap_state.as_ref().map(encode_tap_state_decision))
                    .or_else(|| {
                        value
                            .basic_land_type
                            .as_ref()
                            .map(encode_basic_land_type_decision)
                    })
                    .or_else(|| value.text_word.as_ref().map(encode_text_word_decision))
                    .or_else(|| {
                        value
                            .mana_ability
                            .as_ref()
                            .map(encode_mana_ability_decision)
                    })
                    .or_else(|| {
                        value
                            .damage_order
                            .as_ref()
                            .map(encode_damage_order_decision)
                    })
                    .or_else(|| value.replacement.as_ref().map(encode_replacement_decision))
                    .or_else(|| {
                        value
                            .object_group
                            .as_ref()
                            .map(encode_object_group_decision)
                    })
                    .or_else(|| value.component.as_ref().map(encode_component_decision))
                    .or_else(|| {
                        value
                            .proliferate
                            .as_ref()
                            .map(super::client_proliferate::encode)
                    })
                    .or_else(|| value.trigger_order.as_ref().map(encode_trigger_order))
                    .or_else(|| {
                        value
                            .discard_placement
                            .as_ref()
                            .map(encode_discard_placement_decision)
                    })
                    .or_else(|| value.payment.as_ref().map(encode_payment_decision))
            }),
        terminal: value.terminal.as_ref().map(encode_terminal),
        projected_event: Some(core::EventSeq {
            value: value.projected_event.0,
        }),
        players: value
            .players
            .iter()
            .map(super::projection::encode_visible_player)
            .collect(),
        battlefield: value
            .battlefield
            .iter()
            .map(super::projection::encode_visible_permanent)
            .collect(),
        stack: value
            .stack
            .iter()
            .map(super::projection::encode_visible_stack)
            .collect(),
    }
}

pub(super) fn decode_client_state(
    value: wire::MagicClientState,
) -> Result<DecodedClientState, WireError> {
    let decision = decode_open_decision(value.decision)?;
    Ok(DecodedClientState {
        decision_source: value
            .decision_source
            .map(super::action_preview::decode_source),
        turn: decode_turn(required(value.turn, "client.turn")?)?,
        history: value
            .history
            .into_iter()
            .map(super::client_history::decode_visible_history_fact)
            .collect::<Result<_, _>>()?,
        priority: decode_priority(required(value.priority, "client.priority")?)?,
        zones: value
            .zones
            .iter()
            .map(decode_zone)
            .collect::<Result<_, _>>()?,
        permanent_details: value
            .permanent_details
            .into_iter()
            .map(decode_permanent_detail)
            .collect::<Result<_, _>>()?,
        combat: value.combat.map(decode_combat).transpose()?,
        actions: value
            .actions
            .into_iter()
            .map(decode_action)
            .collect::<Result<_, _>>()?,
        variable: decision.variable,
        mode: decision.mode,
        decision: decision.target,
        object_choice: decision.object_choice,
        value_choice: decision.value_choice,
        tap_state: decision.tap_state,
        basic_land_type: decision.basic_land_type,
        text_word: decision.text_word,
        mana_ability: decision.mana_ability,
        damage_order: decision.damage_order,
        replacement: decision.replacement,
        object_group: decision.object_group,
        venture: decision.venture,
        proliferate: decision.proliferate,
        component: decision.component,
        trigger_order: decision.trigger_order,
        discard_placement: decision.discard_placement,
        payment: decision.payment,
        terminal: value.terminal.map(decode_terminal).transpose()?,
        projected_event: EventSeq(required(value.projected_event, "client.projected_event")?.value),
        players: value
            .players
            .into_iter()
            .map(super::projection::decode_visible_player)
            .collect::<Result<_, _>>()?,
        battlefield: value
            .battlefield
            .into_iter()
            .map(super::projection::decode_visible_permanent)
            .collect::<Result<_, _>>()?,
        stack: value
            .stack
            .into_iter()
            .map(super::projection::decode_visible_stack)
            .collect::<Result<_, _>>()?,
    })
}

fn encode_variable_decision(value: &VisibleVariableDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::Variables(
            wire::VariableSelectionRequest {
                variables: value
                    .variables
                    .iter()
                    .map(super::variable_domain::encode_variable_range)
                    .collect(),
            },
        )),
    }
}

fn encode_turn(value: &VisibleTurn) -> wire::VisibleTurn {
    wire::VisibleTurn {
        turn_id: Some(wire::TurnId { value: value.id }),
        ordinal: value.ordinal,
        active_player: value.active_player.map(encode_player),
        phase: encode_phase(value.phase) as i32,
        step: value.step.map(|step| encode_step(step) as i32),
        step_ordinal: value.step_ordinal,
        cleanup_iteration: value.cleanup_iteration,
        upcoming_players: value
            .upcoming_players
            .iter()
            .copied()
            .map(encode_player)
            .collect(),
    }
}

fn decode_turn(value: wire::VisibleTurn) -> Result<VisibleTurn, WireError> {
    Ok(VisibleTurn {
        id: required(value.turn_id, "client.turn.turn_id")?.value,
        ordinal: value.ordinal,
        active_player: value.active_player.map(decode_player),
        phase: decode_phase(value.phase)?,
        step: value.step.map(decode_step).transpose()?,
        step_ordinal: value.step_ordinal,
        cleanup_iteration: value.cleanup_iteration,
        upcoming_players: value
            .upcoming_players
            .into_iter()
            .map(decode_player)
            .collect(),
    })
}

fn encode_priority(value: VisiblePriorityContext) -> wire::VisiblePriorityContext {
    wire::VisiblePriorityContext {
        grant_id: Some(wire::PriorityGrantId {
            value: value.grant_id,
        }),
        holder: value.holder.map(encode_player),
        cause: encode_priority_cause(value.cause) as i32,
        stack_size: value.stack_size,
        has_useful_actions: value.has_useful_actions,
    }
}

fn decode_priority(
    value: wire::VisiblePriorityContext,
) -> Result<VisiblePriorityContext, WireError> {
    Ok(VisiblePriorityContext {
        grant_id: required(value.grant_id, "client.priority.grant_id")?.value,
        holder: value.holder.map(decode_player),
        cause: decode_priority_cause(value.cause)?,
        stack_size: value.stack_size,
        has_useful_actions: value.has_useful_actions,
    })
}

fn encode_zone(value: &VisibleZone) -> wire::VisibleZone {
    wire::VisibleZone {
        kind: encode_zone_kind(value.kind) as i32,
        owner: value.owner.map(encode_player),
        count: value.count,
        cards: value.cards.iter().map(encode_card).collect(),
    }
}

fn decode_zone(value: &wire::VisibleZone) -> Result<VisibleZone, WireError> {
    Ok(VisibleZone {
        kind: decode_zone_kind(value.kind)?,
        owner: value.owner.map(decode_player),
        count: value.count,
        cards: value
            .cards
            .iter()
            .map(decode_card)
            .collect::<Result<_, _>>()?,
    })
}

fn encode_card(value: &VisibleCard) -> wire::VisibleCard {
    wire::VisibleCard {
        lineage: value.lineage,
        handle: Some(core::ViewHandle {
            value: value.handle,
        }),
        definition: Some(encode_card_id(value.definition)),
        printing_id: None,
        finish_id: None,
        owner: Some(encode_player(value.owner)),
    }
}

fn decode_card(value: &wire::VisibleCard) -> Result<VisibleCard, WireError> {
    Ok(VisibleCard {
        lineage: value.lineage,
        handle: required(value.handle, "zone.card.handle")?.value,
        definition: decode_card_id(value.definition, "zone.card.definition")?,
        owner: decode_player(required(value.owner, "zone.card.owner")?),
    })
}

fn encode_combat(value: &VisibleCombat) -> wire::VisibleCombat {
    wire::VisibleCombat {
        combat_id: Some(wire::CombatId { value: value.id }),
        stage: encode_combat_stage(value.stage) as i32,
        defenders: value.defenders.iter().copied().map(encode_player).collect(),
        attackers: value
            .attackers
            .iter()
            .map(|attacker| wire::VisibleAttacker {
                attack_defender: attacker
                    .attack_defender
                    .map(super::attack_defenders::encode_visible),
                attacker: Some(core::ViewHandle {
                    value: attacker.attacker,
                }),
                defender: Some(encode_player(attacker.defender)),
                band: attacker.band.map(|value| wire::BandId { value }),
            })
            .collect(),
        blockers: value
            .blockers
            .iter()
            .map(|blocker| wire::VisibleBlocker {
                blocker: Some(core::ViewHandle {
                    value: blocker.blocker,
                }),
                attackers: blocker
                    .attackers
                    .iter()
                    .map(|handle| core::ViewHandle { value: *handle })
                    .collect(),
            })
            .collect(),
    }
}

fn decode_combat(value: wire::VisibleCombat) -> Result<VisibleCombat, WireError> {
    Ok(VisibleCombat {
        id: required(value.combat_id, "client.combat.combat_id")?.value,
        stage: decode_combat_stage(value.stage)?,
        defenders: value.defenders.into_iter().map(decode_player).collect(),
        attackers: value
            .attackers
            .into_iter()
            .map(|attacker| {
                Ok(VisibleAttacker {
                    attack_defender: attacker
                        .attack_defender
                        .map(super::attack_defenders::decode_visible)
                        .transpose()?,
                    attacker: required(attacker.attacker, "combat.attacker")?.value,
                    defender: decode_player(required(attacker.defender, "combat.defender")?),
                    band: attacker.band.map(|band| band.value),
                })
            })
            .collect::<Result<_, WireError>>()?,
        blockers: value
            .blockers
            .into_iter()
            .map(|blocker| {
                Ok(VisibleBlocker {
                    blocker: required(blocker.blocker, "combat.blocker")?.value,
                    attackers: blocker
                        .attackers
                        .into_iter()
                        .map(|handle| handle.value)
                        .collect(),
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}

pub(super) fn encode_typed_decision(value: &VisibleTargetDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::Targets(
            wire::TargetSelectionRequest {
                groups: value.groups.iter().map(encode_target_group).collect(),
            },
        )),
    }
}

fn encode_payment_decision(value: &VisibleManaPaymentDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::ManaPayment(
            wire::ManaPaymentRequest {
                assist_players: value
                    .assist_players
                    .iter()
                    .copied()
                    .map(encode_player)
                    .collect(),
                assist_maximum: value.assist_maximum,
                teamwork_available: value.teamwork_available.tag(),
                kicker_available: value.kicker_available,
                second_kicker_available: value.second_kicker_available,
                replicate_available: value
                    .replicate_available
                    .iter()
                    .map(|id| id.index())
                    .collect(),
                bargain_available: u32::from(value.bargain_available.is_available()),
                buyback_available: value.buyback_available.is_available(),
                phyrexian_life_available: u32::from(value.phyrexian_life_available.is_available()),
                alternative_life_cost: value.alternative_life_cost,
                allow_standalone_mana_activation: value.allow_standalone_mana_activation,
                remaining: value
                    .remaining
                    .iter()
                    .map(|requirement| wire::ManaRequirementView {
                        kind: encode_mana_requirement_kind(requirement.kind),
                        amount: requirement.amount,
                    })
                    .collect(),
                sources: value.sources.iter().map(encode_mana_source_offer).collect(),
                auto_pay_available: value.auto_pay_available,
                sacrifices: value
                    .sacrifices
                    .iter()
                    .map(|offer| wire::SacrificeOffer {
                        offer_id: Some(wire::ManaSourceOfferId { value: offer.id }),
                        object: Some(core::ViewHandle {
                            value: offer.object,
                        }),
                        label: offer.label.clone(),
                        counter: offer
                            .counter
                            .map(|kind| wire::CounterKindId { value: kind.0 }),
                    })
                    .collect(),
                suggested_sources: value
                    .suggested_sources
                    .iter()
                    .map(|handle| core::ViewHandle { value: *handle })
                    .collect(),
                floating: value
                    .floating
                    .iter()
                    .map(|offer| wire::FloatingManaOffer {
                        offer_id: Some(wire::ManaSourceOfferId { value: offer.id }),
                        unit: offer.unit,
                        mana_kind: encode_mana_kind(offer.kind),
                        snow: offer.snow,
                        restriction: offer.restriction.clone(),
                        source: offer.source.map(|value| core::ViewHandle { value }),
                    })
                    .collect(),
            },
        )),
    }
}

fn encode_mana_ability_decision(value: &VisibleManaAbilityDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: false,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::ManaAbility(
            wire::ManaAbilitySelectionRequest {
                sources: value.sources.iter().map(encode_mana_source_offer).collect(),
            },
        )),
    }
}

fn encode_mana_source_offer(value: &VisibleManaSourceOffer) -> wire::ManaSourceOffer {
    wire::ManaSourceOffer {
        offer_id: Some(wire::ManaSourceOfferId { value: value.id }),
        source: value.source.map(|value| core::ViewHandle { value }),
        effect_handle: value.effect_handle.map(|value| value.0),
        ability: value.ability.clone(),
        output: value.output.clone(),
        restriction: value.restriction.clone(),
        ability_ordinal: value.ability_ordinal,
        mana_kind: encode_pick_kind(value.mana_kind),
        mana_combination: encode_pick_combination(value.mana_kind),
        counter_payment_limit: value.counter_payment_limit,
        counter_payment_base: value.counter_payment_base,
        sacrifice: value.sacrifice.map(|value| core::ViewHandle { value }),
        cost: value.cost.clone(),
        triggered_mana_options: value
            .triggered_mana_options
            .iter()
            .map(super::projection::mana_bonus::encode_option)
            .collect(),
    }
}

fn decode_mana_source_offer(
    source: wire::ManaSourceOffer,
) -> Result<VisibleManaSourceOffer, WireError> {
    Ok(VisibleManaSourceOffer {
        id: required(source.offer_id, "payment.offer_id")?.value,
        source: source.source.map(|value| value.value),
        effect_handle: source.effect_handle.map(vizier_magic::SemanticEffectHandle),
        special_source: None,
        ability_ordinal: source.ability_ordinal,
        mana_kind: decode_mana_pick(source.mana_kind, source.mana_combination)?,
        counter_payment_limit: source.counter_payment_limit,
        sacrifice: source.sacrifice.map(|value| value.value),
        counter_payment_base: source.counter_payment_base,
        ability: source.ability,
        output: source.output,
        restriction: source.restriction,
        cost: source.cost,
        triggered_mana_options: super::projection::mana_bonus::decode_options(
            source.triggered_mana_options,
        )?,
    })
}

fn encode_tap_state_decision(value: &VisibleTapStateDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::TapState(
            wire::TapStateSelectionRequest {
                target: Some(core::ViewHandle {
                    value: value.target,
                }),
                options: vec![
                    wire::TapState::Tapped as i32,
                    wire::TapState::Untapped as i32,
                ],
            },
        )),
    }
}

fn encode_basic_land_type_decision(value: &VisibleBasicLandTypeDecision) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::BasicLandType(
            wire::BasicLandTypeSelectionRequest {
                options: value
                    .options
                    .iter()
                    .copied()
                    .map(encode_basic_land_type)
                    .collect(),
            },
        )),
    }
}

pub(super) fn encode_damage_order_decision(
    value: &VisibleDamageOrderDecision,
) -> wire::TypedDecision {
    wire::TypedDecision {
        decision_revision: value.revision.0,
        subject: Some(encode_player(value.subject)),
        authority: Some(encode_player(value.authority)),
        cancelable: value.cancelable,
        prompt: value.prompt.clone(),
        decision: Some(core::DecisionId { value: value.id.0 }),
        request: Some(wire::typed_decision::Request::DamageInterception(
            wire::DamageInterceptionSelectionRequest {
                given: value
                    .given
                    .iter()
                    .copied()
                    .map(encode_damage_share)
                    .collect(),
                options: value
                    .options
                    .iter()
                    .map(|option| wire::DamageInterceptionOption {
                        option_id: option.id,
                        kind: encode_damage_interception_kind(option.kind),
                        source: option.source.map(|value| core::ViewHandle { value }),
                        basis: option
                            .basis
                            .map(super::domain_codec::encode_damage_interception_basis),
                        source_definition: option.source_definition.map(encode_card_id),
                        prevention_capacity: option.prevention_capacity,
                        share: option.share.map(encode_damage_share),
                    })
                    .collect(),
            },
        )),
    }
}

fn decode_open_decision(
    value: Option<wire::TypedDecision>,
) -> Result<DecodedOpenDecision, WireError> {
    let Some(value) = value else {
        return Ok(DecodedOpenDecision::default());
    };
    match value.request.as_ref() {
        Some(wire::typed_decision::Request::ValueChoice(_)) => {
            super::decision_value::decode_visible(value).map(|value_choice| DecodedOpenDecision {
                value_choice: Some(value_choice),
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::Targets(_)) => {
            decode_typed_decision(value).map(|target| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: Some(target),
                object_choice: None,
                tap_state: None,
                basic_land_type: None,
                mana_ability: None,
                damage_order: None,
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::ManaPayment(_)) => {
            decode_payment_decision(value).map(|payment| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: None,
                object_choice: None,
                tap_state: None,
                basic_land_type: None,
                mana_ability: None,
                damage_order: None,
                payment: Some(payment),
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::Variables(_)) => {
            decode_variable_decision(value).map(|variable| DecodedOpenDecision {
                variable: Some(variable),
                mode: None,
                target: None,
                object_choice: None,
                tap_state: None,
                basic_land_type: None,
                mana_ability: None,
                damage_order: None,
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::ObjectChoice(_)) => {
            decode_object_choice_decision(value).map(|object_choice| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: None,
                object_choice: Some(object_choice),
                tap_state: None,
                basic_land_type: None,
                mana_ability: None,
                damage_order: None,
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::Modes(_)) => {
            decode_mode_decision(value).map(|mode| DecodedOpenDecision {
                variable: None,
                mode: Some(mode),
                target: None,
                object_choice: None,
                tap_state: None,
                basic_land_type: None,
                mana_ability: None,
                damage_order: None,
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::TapState(_)) => {
            decode_tap_state_decision(value).map(|tap_state| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: None,
                object_choice: None,
                tap_state: Some(tap_state),
                basic_land_type: None,
                mana_ability: None,
                damage_order: None,
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::BasicLandType(_)) => {
            decode_basic_land_type_decision(value).map(|basic_land_type| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: None,
                object_choice: None,
                tap_state: None,
                basic_land_type: Some(basic_land_type),
                mana_ability: None,
                damage_order: None,
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::TextWordSubstitution(_)) => {
            decode_text_word_decision(value).map(|text_word| DecodedOpenDecision {
                text_word: Some(text_word),
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::DamageInterception(_)) => {
            decode_damage_order_decision(value).map(|damage_order| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: None,
                object_choice: None,
                tap_state: None,
                basic_land_type: None,
                mana_ability: None,
                damage_order: Some(damage_order),
                payment: None,
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::ManaAbility(_)) => decode_mana_ability_decision(value)
            .map(|mana_ability| DecodedOpenDecision {
                variable: None,
                mode: None,
                target: None,
                object_choice: None,
                tap_state: None,
                basic_land_type: None,
                mana_ability: Some(mana_ability),
                damage_order: None,
                payment: None,
                ..Default::default()
            }),
        Some(wire::typed_decision::Request::Replacement(_)) => decode_replacement_decision(value)
            .map(|replacement| DecodedOpenDecision {
                replacement: Some(replacement),
                ..Default::default()
            }),
        Some(wire::typed_decision::Request::ObjectGroup(_)) => decode_object_group_decision(value)
            .map(|object_group| DecodedOpenDecision {
                object_group: Some(object_group),
                ..Default::default()
            }),
        Some(wire::typed_decision::Request::Venture(_)) => super::client_venture::decode(value)
            .map(|venture| DecodedOpenDecision {
                venture: Some(venture),
                ..Default::default()
            }),
        Some(wire::typed_decision::Request::Proliferate(_)) => {
            super::client_proliferate::decode(value).map(|proliferate| DecodedOpenDecision {
                proliferate: Some(proliferate),
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::TriggerOrder(_)) => {
            decode_trigger_order(value).map(|trigger_order| DecodedOpenDecision {
                trigger_order: Some(trigger_order),
                ..DecodedOpenDecision::default()
            })
        }
        Some(wire::typed_decision::Request::Component(_)) => {
            decode_component_decision(value).map(|component| DecodedOpenDecision {
                component: Some(component),
                ..Default::default()
            })
        }
        Some(wire::typed_decision::Request::DiscardPlacement(_)) => {
            decode_discard_placement_decision(value).map(|discard_placement| DecodedOpenDecision {
                discard_placement: Some(discard_placement),
                ..Default::default()
            })
        }
        None => Err(WireError::new(
            super::WireErrorKind::MissingField,
            "typed_decision.request",
        )),
    }
}

pub(super) fn decode_damage_order_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleDamageOrderDecision, WireError> {
    let wire::typed_decision::Request::DamageInterception(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    if value.cancelable || choice.options.len() < 2 {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "damage_interception",
        ));
    }
    let mut ids = BTreeSet::new();
    let options = choice
        .options
        .into_iter()
        .map(|option| {
            if option.option_id == 0 {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDecision,
                    "damage_interception.option_id",
                ));
            }
            if !ids.insert(option.option_id) {
                return Err(WireError::new(
                    super::WireErrorKind::DuplicateKey,
                    "damage_interception.option_id",
                ));
            }
            let kind = decode_damage_interception_kind(option.kind, "damage_interception.kind")?;
            if option.prevention_capacity.is_some_and(|amount| {
                kind != crate::DamageInterceptionKind::Prevention
                    || !(1..i64::MAX).contains(&amount)
            }) {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDecision,
                    "damage_interception.prevention_capacity",
                ));
            }
            Ok(VisibleDamageInterceptionOption {
                id: option.option_id,
                kind,
                source: option.source.map(|source| source.value),
                source_definition: option
                    .source_definition
                    .map(|source| {
                        decode_card_id(Some(source), "damage_interception.source_definition")
                    })
                    .transpose()?,
                prevention_capacity: option.prevention_capacity,
                share: option.share.map(decode_damage_share).transpose()?,
                basis: option
                    .basis
                    .map(|basis| {
                        super::domain_codec::decode_damage_interception_basis(
                            basis,
                            "damage_interception.basis",
                        )
                    })
                    .transpose()?,
            })
        })
        .collect::<Result<Vec<_>, WireError>>()?;
    let given = choice
        .given
        .into_iter()
        .map(decode_damage_share)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(VisibleDamageOrderDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: false,
        prompt: value.prompt,
        options,
        given,
    })
}

fn encode_damage_share(share: crate::VisibleDamageShare) -> wire::DamageShare {
    use wire::damage_share::Recipient;
    wire::DamageShare {
        recipient: match share.recipient {
            VisibleTarget::Player(player) => Some(Recipient::Player(encode_player(player))),
            VisibleTarget::Handle(value) => Some(Recipient::Object(core::ViewHandle { value })),
            VisibleTarget::Team(_) => None,
        },
        dealer: share.dealer.map(|value| core::ViewHandle { value }),
        amount: share.amount,
    }
}

fn decode_damage_share(share: wire::DamageShare) -> Result<crate::VisibleDamageShare, WireError> {
    use wire::damage_share::Recipient;
    let invalid = || {
        WireError::new(
            super::WireErrorKind::InvalidDecision,
            "damage_interception.share",
        )
    };
    if share.amount < 0 {
        return Err(invalid());
    }
    Ok(crate::VisibleDamageShare {
        dealer: share.dealer.map(|dealer| dealer.value),
        recipient: match share.recipient.ok_or_else(invalid)? {
            Recipient::Player(player) => VisibleTarget::Player(decode_player(player)),
            Recipient::Object(object) => VisibleTarget::Handle(object.value),
        },
        amount: share.amount,
    })
}

fn decode_basic_land_type_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleBasicLandTypeDecision, WireError> {
    let wire::typed_decision::Request::BasicLandType(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    let options = choice
        .options
        .into_iter()
        .map(|option| decode_basic_land_type(option, "basic_land_type.options"))
        .collect::<Result<Vec<_>, _>>()?;
    if value.cancelable
        || !(4..=5).contains(&options.len())
        || options.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "basic_land_type",
        ));
    }
    Ok(VisibleBasicLandTypeDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: false,
        prompt: value.prompt,
        options,
    })
}

fn decode_tap_state_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleTapStateDecision, WireError> {
    let wire::typed_decision::Request::TapState(choice) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    if choice.options
        != [
            wire::TapState::Tapped as i32,
            wire::TapState::Untapped as i32,
        ]
    {
        return Err(WireError::new(
            super::WireErrorKind::OutOfRange,
            "tap_state",
        ));
    }
    Ok(VisibleTapStateDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        target: required(choice.target, "tap_state.target")?.value,
    })
}

fn decode_variable_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleVariableDecision, WireError> {
    let wire::typed_decision::Request::Variables(variables) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    Ok(VisibleVariableDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        variables: variables
            .variables
            .into_iter()
            .map(super::variable_domain::decode_variable_range)
            .collect::<Result<_, WireError>>()?,
    })
}

fn decode_payment_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleManaPaymentDecision, WireError> {
    let wire::typed_decision::Request::ManaPayment(payment) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    Ok(VisibleManaPaymentDecision {
        assist_players: payment
            .assist_players
            .into_iter()
            .map(decode_player)
            .collect(),
        assist_maximum: payment.assist_maximum,
        alternative_life_cost: payment.alternative_life_cost,
        allow_standalone_mana_activation: payment.allow_standalone_mana_activation,
        phyrexian_life_available: match payment.phyrexian_life_available {
            0 => false.into(),
            1 => true.into(),
            _ => {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDomain,
                    "payment.phyrexian_life_available",
                ));
            }
        },
        teamwork_available: match payment.teamwork_available {
            0 => false.into(),
            1 => true.into(),
            2 => vizier_magic::TeamworkAvailability::BeforeTargets,
            _ => {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDomain,
                    "payment.teamwork_available",
                ));
            }
        },
        kicker_available: payment.kicker_available,
        second_kicker_available: payment.second_kicker_available,
        replicate_available: payment
            .replicate_available
            .into_iter()
            .map(vizier_content_magic::AbilityDefId::from_index)
            .collect(),
        bargain_available: match payment.bargain_available {
            0 => false.into(),
            1 => true.into(),
            _ => {
                return Err(WireError::new(
                    super::WireErrorKind::InvalidDomain,
                    "payment.bargain_available",
                ));
            }
        },
        buyback_available: payment.buyback_available.into(),
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        remaining: payment
            .remaining
            .into_iter()
            .map(|requirement| {
                Ok(VisibleManaRequirement {
                    kind: decode_mana_requirement_kind(requirement.kind)?,
                    amount: requirement.amount,
                })
            })
            .collect::<Result<_, WireError>>()?,
        sources: payment
            .sources
            .into_iter()
            .map(decode_mana_source_offer)
            .collect::<Result<_, WireError>>()?,
        sacrifices: payment
            .sacrifices
            .into_iter()
            .map(|offer| {
                Ok(VisibleSacrificeOffer {
                    id: required(offer.offer_id, "payment.sacrifice.offer_id")?.value,
                    object: required(offer.object, "payment.sacrifice.object")?.value,
                    label: offer.label,
                    counter: offer
                        .counter
                        .map(|kind| crate::state::CounterKindId(kind.value)),
                })
            })
            .collect::<Result<_, WireError>>()?,
        auto_pay_available: payment.auto_pay_available,
        suggested_sources: payment
            .suggested_sources
            .into_iter()
            .map(|handle| handle.value)
            .collect(),
        floating: payment
            .floating
            .into_iter()
            .map(|offer| {
                Ok(crate::VisibleFloatingManaOffer {
                    id: required(offer.offer_id, "payment.floating.offer_id")?.value,
                    unit: offer.unit,
                    kind: decode_mana_kind(offer.mana_kind)?,
                    snow: offer.snow,
                    restriction: offer.restriction,
                    source: offer.source.map(|value| value.value),
                })
            })
            .collect::<Result<_, WireError>>()?,
    })
}

fn decode_mana_ability_decision(
    mut value: wire::TypedDecision,
) -> Result<VisibleManaAbilityDecision, WireError> {
    let wire::typed_decision::Request::ManaAbility(request) =
        required(value.request.take(), "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    Ok(VisibleManaAbilityDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        prompt: value.prompt,
        sources: request
            .sources
            .into_iter()
            .map(decode_mana_source_offer)
            .collect::<Result<_, WireError>>()?,
    })
}

pub(super) fn decode_typed_decision(
    value: wire::TypedDecision,
) -> Result<VisibleTargetDecision, WireError> {
    let wire::typed_decision::Request::Targets(targets) =
        required(value.request, "typed_decision.request")?
    else {
        return Err(WireError::new(
            super::WireErrorKind::UnsupportedDecision,
            "typed_decision.request",
        ));
    };
    let groups = targets
        .groups
        .into_iter()
        .map(decode_target_group)
        .collect::<Result<Vec<_>, _>>()?;
    let options = groups
        .iter()
        .flat_map(|group| group.candidates.iter().copied())
        .collect();
    Ok(VisibleTargetDecision {
        id: DecisionId(required(value.decision, "typed_decision.decision")?.value),
        options,
        revision: StateRevision(value.decision_revision),
        subject: decode_player(required(value.subject, "typed_decision.subject")?),
        authority: decode_player(required(value.authority, "typed_decision.authority")?),
        cancelable: value.cancelable,
        prompt: value.prompt,
        groups,
    })
}

pub(super) fn encode_target_group(value: &TargetGroupRequest) -> wire::TargetGroupRequest {
    wire::TargetGroupRequest {
        group_id: Some(wire::TargetGroupId { value: value.id }),
        occurrence_id: Some(wire::TargetOccurrenceId {
            value: value.occurrence_id,
        }),
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        allow_repeated: value.allow_repeated,
        candidates: value
            .candidates
            .iter()
            .copied()
            .map(super::projection::encode_visible_target)
            .collect(),
        candidate_partitions: value
            .candidate_partitions
            .iter()
            .map(|partition| wire::ViewerTargetPartition {
                candidates: partition
                    .iter()
                    .copied()
                    .map(super::projection::encode_visible_target)
                    .collect(),
            })
            .collect(),
        relations: value.relations.iter().map(encode_viewer_relation).collect(),
        prompt: value.prompt.clone(),
        division_total: value.division_total,
        division_at_most: value.division_at_most,
    }
}

fn encode_viewer_relation(
    value: &TargetGroupRelation<VisibleTarget>,
) -> wire::ViewerTargetRelation {
    let Ok((rule, limit, other_group, members)) =
        target_relation_rule::split(value, |target, values| {
            Ok::<_, std::convert::Infallible>(wire::ViewerTargetRelationMember {
                target: Some(super::projection::encode_visible_target(*target)),
                values,
            })
        });
    wire::ViewerTargetRelation {
        rule,
        limit,
        other_group,
        members,
    }
}

fn decode_viewer_relation(
    value: wire::ViewerTargetRelation,
) -> Result<TargetGroupRelation<VisibleTarget>, WireError> {
    target_relation_rule::join(
        (value.rule, value.limit, value.other_group),
        value.members,
        |member| {
            let target = target_relation_rule::present(member.target)?;
            let target = super::projection::decode_visible_target(target)?;
            Ok((target, member.values))
        },
    )
}

pub(super) fn decode_target_group(
    value: wire::TargetGroupRequest,
) -> Result<TargetGroupRequest, WireError> {
    Ok(TargetGroupRequest {
        id: required(value.group_id, "target_group.id")?.value,
        occurrence_id: required(value.occurrence_id, "target_group.occurrence")?.value,
        minimum: value.minimum,
        maximum: value.maximum,
        ordered: value.ordered,
        allow_repeated: value.allow_repeated,
        candidates: value
            .candidates
            .into_iter()
            .map(super::projection::decode_visible_target)
            .collect::<Result<_, _>>()?,
        candidate_partitions: value
            .candidate_partitions
            .into_iter()
            .map(|partition| {
                partition
                    .candidates
                    .into_iter()
                    .map(super::projection::decode_visible_target)
                    .collect()
            })
            .collect::<Result<_, _>>()?,
        relations: value
            .relations
            .into_iter()
            .map(decode_viewer_relation)
            .collect::<Result<_, _>>()?,
        prompt: value.prompt,
        division_total: value.division_total,
        division_at_most: value.division_at_most,
    })
}

fn encode_terminal(value: &VisibleTerminal) -> wire::VisibleTerminal {
    let (reason, rule_tag) = match value.reason {
        EndReason::LifeTotal => (wire::MagicEndReason::LifeTotal, None),
        EndReason::EmptyLibrary => (wire::MagicEndReason::EmptyLibrary, None),
        EndReason::Concession => (wire::MagicEndReason::Concession, None),
        EndReason::Rule(rule) => (wire::MagicEndReason::Rule, Some(encode_rule_tag(rule))),
    };
    wire::VisibleTerminal {
        winners: value.winners.iter().copied().map(encode_player).collect(),
        reason: reason as i32,
        rule_tag,
    }
}

fn decode_terminal(value: wire::VisibleTerminal) -> Result<VisibleTerminal, WireError> {
    let reason = match decode_wire_enum::<wire::MagicEndReason>(value.reason, "terminal.reason")? {
        wire::MagicEndReason::LifeTotal => EndReason::LifeTotal,
        wire::MagicEndReason::EmptyLibrary => EndReason::EmptyLibrary,
        wire::MagicEndReason::Concession => EndReason::Concession,
        wire::MagicEndReason::Rule => EndReason::Rule(RuleTag(
            required(value.rule_tag, "terminal.rule_tag")?.value,
        )),
        wire::MagicEndReason::Unspecified => unreachable!("validated enum"),
    };
    Ok(VisibleTerminal {
        winners: value.winners.into_iter().map(decode_player).collect(),
        reason,
    })
}

fn encode_phase(value: PhaseKind) -> wire::MagicPhase {
    match value {
        PhaseKind::Beginning => wire::MagicPhase::Beginning,
        PhaseKind::PrecombatMain => wire::MagicPhase::PrecombatMain,
        PhaseKind::Combat => wire::MagicPhase::Combat,
        PhaseKind::PostcombatMain => wire::MagicPhase::PostcombatMain,
        PhaseKind::Ending => wire::MagicPhase::Ending,
    }
}

fn decode_phase(value: i32) -> Result<PhaseKind, WireError> {
    match decode_wire_enum::<wire::MagicPhase>(value, "turn.phase")? {
        wire::MagicPhase::Beginning => Ok(PhaseKind::Beginning),
        wire::MagicPhase::PrecombatMain => Ok(PhaseKind::PrecombatMain),
        wire::MagicPhase::Combat => Ok(PhaseKind::Combat),
        wire::MagicPhase::PostcombatMain => Ok(PhaseKind::PostcombatMain),
        wire::MagicPhase::Ending => Ok(PhaseKind::Ending),
        wire::MagicPhase::Unspecified => unreachable!("validated enum"),
    }
}

fn encode_step(value: StepKind) -> wire::MagicStep {
    match value {
        StepKind::Untap => wire::MagicStep::Untap,
        StepKind::Upkeep => wire::MagicStep::Upkeep,
        StepKind::Draw => wire::MagicStep::Draw,
        StepKind::BeginningOfCombat => wire::MagicStep::BeginningOfCombat,
        StepKind::DeclareAttackers => wire::MagicStep::DeclareAttackers,
        StepKind::DeclareBlockers => wire::MagicStep::DeclareBlockers,
        StepKind::FirstStrikeCombatDamage => wire::MagicStep::FirstStrikeDamage,
        StepKind::CombatDamage => wire::MagicStep::CombatDamage,
        StepKind::EndOfCombat => wire::MagicStep::EndOfCombat,
        StepKind::End => wire::MagicStep::End,
        StepKind::Cleanup => wire::MagicStep::Cleanup,
    }
}

fn decode_step(value: i32) -> Result<StepKind, WireError> {
    match decode_wire_enum::<wire::MagicStep>(value, "turn.step")? {
        wire::MagicStep::Untap => Ok(StepKind::Untap),
        wire::MagicStep::Upkeep => Ok(StepKind::Upkeep),
        wire::MagicStep::Draw => Ok(StepKind::Draw),
        wire::MagicStep::BeginningOfCombat => Ok(StepKind::BeginningOfCombat),
        wire::MagicStep::DeclareAttackers => Ok(StepKind::DeclareAttackers),
        wire::MagicStep::DeclareBlockers => Ok(StepKind::DeclareBlockers),
        wire::MagicStep::FirstStrikeDamage => Ok(StepKind::FirstStrikeCombatDamage),
        wire::MagicStep::CombatDamage => Ok(StepKind::CombatDamage),
        wire::MagicStep::EndOfCombat => Ok(StepKind::EndOfCombat),
        wire::MagicStep::End => Ok(StepKind::End),
        wire::MagicStep::Cleanup => Ok(StepKind::Cleanup),
        wire::MagicStep::Unspecified => unreachable!("validated enum"),
    }
}

fn encode_zone_kind(value: ZoneKind) -> wire::VisibleZoneKind {
    match value {
        ZoneKind::Library => wire::VisibleZoneKind::Library,
        ZoneKind::Hand => wire::VisibleZoneKind::Hand,
        ZoneKind::Graveyard => wire::VisibleZoneKind::Graveyard,
        ZoneKind::Battlefield => wire::VisibleZoneKind::Battlefield,
        ZoneKind::Stack => wire::VisibleZoneKind::Stack,
        ZoneKind::Exile => wire::VisibleZoneKind::Exile,
        ZoneKind::Command => wire::VisibleZoneKind::Command,
        ZoneKind::Ante => wire::VisibleZoneKind::Ante,
    }
}

fn decode_zone_kind(value: i32) -> Result<ZoneKind, WireError> {
    match decode_wire_enum::<wire::VisibleZoneKind>(value, "zone.kind")? {
        wire::VisibleZoneKind::Library => Ok(ZoneKind::Library),
        wire::VisibleZoneKind::Hand => Ok(ZoneKind::Hand),
        wire::VisibleZoneKind::Graveyard => Ok(ZoneKind::Graveyard),
        wire::VisibleZoneKind::Battlefield => Ok(ZoneKind::Battlefield),
        wire::VisibleZoneKind::Stack => Ok(ZoneKind::Stack),
        wire::VisibleZoneKind::Exile => Ok(ZoneKind::Exile),
        wire::VisibleZoneKind::Command => Ok(ZoneKind::Command),
        wire::VisibleZoneKind::Ante => Ok(ZoneKind::Ante),
        wire::VisibleZoneKind::Unspecified => unreachable!("validated enum"),
    }
}

fn encode_priority_cause(value: PriorityGrantCause) -> wire::PriorityGrantCause {
    match value {
        PriorityGrantCause::TurnBoundary => wire::PriorityGrantCause::TurnBoundary,
        PriorityGrantCause::ActionCommitted => wire::PriorityGrantCause::ActionCommitted,
        PriorityGrantCause::StackChanged => wire::PriorityGrantCause::StackChanged,
        PriorityGrantCause::ObjectResolved => wire::PriorityGrantCause::ObjectResolved,
        PriorityGrantCause::DecisionCompleted => wire::PriorityGrantCause::DecisionCompleted,
    }
}

fn decode_priority_cause(value: i32) -> Result<PriorityGrantCause, WireError> {
    match decode_wire_enum::<wire::PriorityGrantCause>(value, "priority.cause")? {
        wire::PriorityGrantCause::TurnBoundary => Ok(PriorityGrantCause::TurnBoundary),
        wire::PriorityGrantCause::ActionCommitted => Ok(PriorityGrantCause::ActionCommitted),
        wire::PriorityGrantCause::StackChanged => Ok(PriorityGrantCause::StackChanged),
        wire::PriorityGrantCause::ObjectResolved => Ok(PriorityGrantCause::ObjectResolved),
        wire::PriorityGrantCause::DecisionCompleted => Ok(PriorityGrantCause::DecisionCompleted),
        wire::PriorityGrantCause::Unspecified => unreachable!("validated enum"),
    }
}

fn encode_combat_stage(value: CombatStage) -> wire::VisibleCombatStage {
    match value {
        CombatStage::Beginning => wire::VisibleCombatStage::Beginning,
        CombatStage::AttackersDeclared => wire::VisibleCombatStage::AttackersDeclared,
        CombatStage::BlockersDeclared => wire::VisibleCombatStage::BlockersDeclared,
        CombatStage::Damage => wire::VisibleCombatStage::Damage,
        CombatStage::Complete => wire::VisibleCombatStage::Complete,
    }
}

fn decode_combat_stage(value: i32) -> Result<CombatStage, WireError> {
    match decode_wire_enum::<wire::VisibleCombatStage>(value, "combat.stage")? {
        wire::VisibleCombatStage::Beginning => Ok(CombatStage::Beginning),
        wire::VisibleCombatStage::AttackersDeclared => Ok(CombatStage::AttackersDeclared),
        wire::VisibleCombatStage::BlockersDeclared => Ok(CombatStage::BlockersDeclared),
        wire::VisibleCombatStage::Damage => Ok(CombatStage::Damage),
        wire::VisibleCombatStage::Complete => Ok(CombatStage::Complete),
        wire::VisibleCombatStage::Unspecified => unreachable!("validated enum"),
    }
}

pub(super) fn decode_wire_enum<E>(value: i32, field: &'static str) -> Result<E, WireError>
where
    E: TryFrom<i32> + PartialEq + Default,
{
    let decoded =
        E::try_from(value).map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, field))?;
    if decoded == E::default() {
        Err(WireError::new(super::WireErrorKind::UnknownEnum, field))
    } else {
        Ok(decoded)
    }
}

const fn encode_mana_requirement_kind(value: VisibleManaRequirementKind) -> i32 {
    super::mana_requirement_kind::encode_visible_kind(value)
}

fn decode_mana_requirement_kind(value: i32) -> Result<VisibleManaRequirementKind, WireError> {
    if let Some(kind) = super::mana_requirement_kind::decode_hybrid_kind(value) {
        return Ok(kind);
    }
    match decode_wire_enum::<wire::ManaRequirementKind>(value, "mana_requirement.kind")? {
        wire::ManaRequirementKind::Generic => Ok(VisibleManaRequirementKind::Generic),
        wire::ManaRequirementKind::White => Ok(VisibleManaRequirementKind::White),
        wire::ManaRequirementKind::Blue => Ok(VisibleManaRequirementKind::Blue),
        wire::ManaRequirementKind::Black => Ok(VisibleManaRequirementKind::Black),
        wire::ManaRequirementKind::Red => Ok(VisibleManaRequirementKind::Red),
        wire::ManaRequirementKind::Green => Ok(VisibleManaRequirementKind::Green),
        wire::ManaRequirementKind::Colorless => Ok(VisibleManaRequirementKind::Colorless),
        wire::ManaRequirementKind::Snow => Ok(VisibleManaRequirementKind::Snow),
        wire::ManaRequirementKind::HybridWhiteBlue => {
            Ok(VisibleManaRequirementKind::HybridWhiteBlue)
        }
        wire::ManaRequirementKind::HybridWhiteBlack => {
            Ok(VisibleManaRequirementKind::HybridWhiteBlack)
        }
        wire::ManaRequirementKind::HybridWhiteRed => Ok(VisibleManaRequirementKind::HybridWhiteRed),
        wire::ManaRequirementKind::HybridWhiteGreen => {
            Ok(VisibleManaRequirementKind::HybridWhiteGreen)
        }
        wire::ManaRequirementKind::HybridBlueBlack => {
            Ok(VisibleManaRequirementKind::HybridBlueBlack)
        }
        wire::ManaRequirementKind::HybridBlueRed => Ok(VisibleManaRequirementKind::HybridBlueRed),
        wire::ManaRequirementKind::HybridBlueGreen => {
            Ok(VisibleManaRequirementKind::HybridBlueGreen)
        }
        wire::ManaRequirementKind::HybridBlackRed => Ok(VisibleManaRequirementKind::HybridBlackRed),
        wire::ManaRequirementKind::HybridBlackGreen => {
            Ok(VisibleManaRequirementKind::HybridBlackGreen)
        }
        wire::ManaRequirementKind::HybridRedGreen => Ok(VisibleManaRequirementKind::HybridRedGreen),
        wire::ManaRequirementKind::Unspecified => unreachable!("validated enum"),
    }
}
