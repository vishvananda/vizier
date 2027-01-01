//! The recipient reference graph codec. Graph handles travel in the identity
//! fields of shared production messages, so every shared family reuses its
//! production encoder and decoder. Decoding maps identities back to handles,
//! rejecting any that no graph could have produced, and requires the graph
//! schema this codec was written for.
#![forbid(clippy::wildcard_enum_match_arm)]
use prost::Message;
use std::collections::BTreeSet;
use vizier_core::{Hash256, PlayerId};
use vizier_magic::state::{
    CombatMapError, CombatMapper, CombatState, LockedCost, ManaUnit, ModeId, ObjectReference,
    PaymentRecord, PermanentState, PlayerParticipation, TargetSpecId, TeamId, VariableId,
};
use vizier_magic::{
    AnalysisHandle, CardPack, SemanticAbilityHandle, SemanticAbilitySnapshot,
    SemanticActivatedAnnouncement, SemanticAnnouncementChoices, SemanticBandHandle,
    SemanticCardRepresentation, SemanticCombatHandle, SemanticCombatState, SemanticContainerHandle,
    SemanticDesignation, SemanticDivision, SemanticEvent, SemanticHistory, SemanticIncarnation,
    SemanticLocation, SemanticLocations, SemanticManaUnit, SemanticObjectReference,
    SemanticObjectReferences, SemanticObjectState, SemanticOpaqueFaceDown, SemanticPaidCost,
    SemanticParticipation, SemanticPastIncarnationHandle, SemanticPermanentState,
    SemanticPlayerState, SemanticPriorityState, SemanticReferenceGraph, SemanticReferenceTarget,
    SemanticRegionHandle, SemanticRelation, SemanticRowRepresentation, SemanticScenarioCard,
    SemanticSnapshotHandle, SemanticTimestamp, SemanticTriggerCapture,
    SemanticTriggeredAnnouncement, SemanticTurn, SemanticTurnUsage, SemanticZoneState,
};
use vizier_protocol::vizier::mtg::v2 as mtg;
use vizier_protocol::vizier::recipient::v1 as proto;

use super::recipient_graph_ids::{self as ids, Wired, invalid};
use super::{
    WireError, WireErrorKind, decode_card_like, decode_characteristics, decode_combat, decode_cost,
    decode_counters, decode_designation, decode_duration, decode_endpoint, decode_mana,
    decode_mana_kind, decode_mask_payment, decode_object_group_choice_kind, decode_opening_hand,
    decode_participation, decode_payment, decode_permanent, decode_reference, decode_relation_kind,
    decode_relation_snapshot, decode_source, decode_text_word_domain, decode_turn, decode_turn_id,
    encode_card_like, encode_characteristics, encode_combat, encode_cost, encode_counters,
    encode_designation, encode_duration, encode_endpoint, encode_mana, encode_mana_kind,
    encode_mask_payment, encode_object_group_choice_kind, encode_opening_hand,
    encode_participation, encode_payment, encode_permanent, encode_reference, encode_relation_kind,
    encode_relation_snapshot, encode_source, encode_text_word_domain, encode_turn, encode_turn_id,
    required,
};

#[path = "recipient_graph_attraction.rs"]
mod attraction;
#[path = "recipient_graph_batch_optional_payments.rs"]
mod batch_optional_payments;
#[path = "recipient_graph_caller_frames.rs"]
mod caller_frames;
#[path = "recipient_graph_commander.rs"]
mod commander;
#[path = "recipient_graph_library_permissions.rs"]
mod library_permissions;
#[path = "recipient_graph_named_conjure.rs"]
mod named_conjure;

#[path = "recipient_graph_death_replacement.rs"]
mod death_replacement;
#[path = "recipient_graph_decision_control.rs"]
mod decision_control;
#[path = "recipient_graph_destruction_protection.rs"]
mod destruction_protection;
#[path = "recipient_graph_life_gain.rs"]
mod life_gain;
use object_choice::dungeon;
#[path = "recipient_graph_effect_copy_entry.rs"]
mod effect_copy_entry;
#[path = "recipient_graph_entry_selection.rs"]
mod entry_selection;
#[path = "recipient_graph_object_choice.rs"]
mod object_choice;
use object_choice::{encode_pending_object_choice, semantic_pending_object_choice};
#[path = "recipient_graph_clash.rs"]
mod clash;
#[path = "recipient_graph_object_group.rs"]
mod object_group;
#[path = "recipient_graph_library_piles.rs"]
mod public_library_piles;
#[path = "recipient_graph_voting.rs"]
mod voting;
#[path = "recipient_graph_voting_payoff.rs"]
mod voting_payoff;
use object_group::{encode_pending_object_group, semantic_pending_object_group};
#[path = "recipient_graph_proliferate.rs"]
mod proliferate;
#[path = "recipient_graph_text_word.rs"]
mod text_word;
use text_word::{encode_pending_text_word, semantic_pending_text_word};
#[path = "recipient_graph_tap_state.rs"]
mod tap_state;
use tap_state::{encode_pending_tap_state, semantic_pending_tap_state};
#[path = "recipient_graph_mana_choice.rs"]
mod mana_choice;
use mana_choice::{
    encode_pending_mana_choice, encode_selected_sources,
    semantic_pending_mana_choice as decode_mana_choice, semantic_selected_sources,
};
#[path = "recipient_graph_combat_payment.rs"]
mod combat_declaration;
#[path = "recipient_graph_payment.rs"]
mod payment;
use payment::{encode_pending_payment, semantic_pending_payment};
#[path = "recipient_graph_announcements.rs"]
pub(crate) mod announcements;
#[path = "recipient_graph_pending_announcements.rs"]
mod pending_announcements;
use pending_announcements::{
    encode_pending_modes, encode_pending_targets, encode_pending_variables, semantic_pending_modes,
    semantic_pending_targets, semantic_pending_variables,
};
#[path = "recipient_graph_pending_subject.rs"]
mod pending_subject;
use announcements::{references, semantic_references};
use pending_subject::{
    encode_cast_face, encode_pending_subject, semantic_cast_subject, semantic_pending_subject,
};
#[path = "recipient_graph_component_choice.rs"]
mod component_choice;
#[path = "recipient_graph_entry_values.rs"]
mod entry_values;
#[path = "recipient_graph_regions.rs"]
mod regions;
#[path = "recipient_graph_stack.rs"]
mod stack_codec;
use regions::{region, semantic_region};
#[path = "recipient_graph_trigger_order.rs"]
mod trigger_order;
use trigger_order::{encode_pending_trigger_order, semantic_pending_trigger_order};
#[path = "recipient_graph_cleanup_discard.rs"]
mod cleanup_discard;
#[path = "recipient_graph_coin_flip.rs"]
mod coin_flip;
#[path = "recipient_graph_damage_order.rs"]
mod damage_order;
#[path = "recipient_graph_discard_placement.rs"]
mod discard_placement;
#[path = "recipient_graph_draw_replacement.rs"]
mod draw_replacement;
#[path = "recipient_graph_effect.rs"]
mod effect_codec;
#[path = "recipient_graph_foretell.rs"]
mod foretell;
#[path = "recipient_graph_legend_rule.rs"]
mod legend_rule;
#[path = "recipient_graph_opening_bottom.rs"]
mod opening_bottom;
#[path = "recipient_graph_resolving.rs"]
mod resolving;
#[path = "recipient_graph_topology.rs"]
mod topology;
#[path = "recipient_graph_turn.rs"]
mod turn_codec;
#[path = "recipient_graph_optional_untap.rs"]
mod turn_untap;
#[path = "recipient_graph_value_choice.rs"]
mod value_choice;
#[path = "recipient_graph_visible_private.rs"]
mod visible_private;

use effect_codec::{effect, semantic_effect};
use turn_codec::{semantic_turn, turn};

/// Version of the graph message's layout and of where handles travel in it.
/// The graph schema versions the meanings separately.
pub const RECIPIENT_GRAPH_CODEC_VERSION: u32 = 89;
/// An encoded graph above this size rejects before decoding.
pub const MAXIMUM_RECIPIENT_GRAPH_BYTES: usize = 16 * 1024 * 1024;

fn decode_optional<T, U>(value: Option<T>, decode: impl FnOnce(T) -> Wired<U>) -> Wired<Option<U>> {
    value.map(decode).transpose()
}

/// Encodes a reference graph.
/// # Errors
/// Rejects handles too large for the shared identity fields and noncanonical
/// private-hand rows.
pub fn encode_reference_graph(value: &SemanticReferenceGraph) -> Result<Vec<u8>, WireError> {
    validate_graph_for_encoding(value)?;
    Ok(proto::ReferenceGraph {
        attraction_lights: attraction::encode(&value.attraction_lights),
        commanders: commander::encode(&value.commanders)?,
        commander_history_incomplete: value.commander_history_incomplete,
        named_conjured_cards: named_conjure::encode(&value.named_conjured_cards),
        draw_cast_source: value
            .draw_cast_source
            .as_ref()
            .map(dungeon::encode_draw_cast)
            .transpose()?,
        codec_version: RECIPIENT_GRAPH_CODEC_VERSION,
        graph_schema: SemanticReferenceGraph::SCHEMA_VERSION,
        cardpack_hash: value.cardpack_hash.0.to_vec(),
        viewer: value.viewer.0,
        topology: Some(topology::encode(value)?),
        scenario_cards: encode_scenario_cards(&value.scenario_cards),
        stack: stack_codec::encode(&value.stack)?,
        resolving: resolving::encode_object(value.resolving.as_ref())?,
        resolving_ability: resolving::encode_ability(value.resolving.as_ref())?,
        resolving_since: value.resolving_since.map(|time| time.0),
        resolving_draw_floor: value.resolving_draw_floor,
        resolving_illegal_slots: value.resolving_illegal_slots.clone(),
        battlefield: value
            .battlefield
            .iter()
            .map(|row| object_row(row, |handle| handle.0))
            .collect::<Wired<_>>()?,
        recipient_hand: visible_private::encode_recipient_hand(&value.recipient_hand)?,
        recipient_outside_game: visible_private::encode_outside_inventory(
            &value.recipient_outside_game,
        ),
        pending_component_choice: value
            .pending_component_choice
            .as_ref()
            .map(component_choice::encode),
        visible_other_hands: visible_private::encode_hands(&value.visible_other_hands)?,
        revealed_draw: visible_private::encode_revealed(value.revealed_draw.as_ref())?,
        prior_revealed_draws: visible_private::encode_library_cards(&value.prior_revealed_draws)?,
        visible_library: visible_private::encode_library_cards(&value.visible_library)?,
        library_top_look: value.library_top_look.iter().map(|owner| owner.0).collect(),
        library_cast_sources: library_permissions::encode_sources(&value.library_cast_sources),
        combat: value.combat.as_ref().map(combat).transpose()?,
        turn: Some(encode_turn(&turn(&value.turn)?)),
        day_night: Some(super::day_night::encode(value.day_night)),
        priority: Some(priority(&value.priority)),
        pending: value.pending,
        decision_control: value.decision_control.map(decision_control::encode),
        pending_modes: value
            .pending_modes
            .as_ref()
            .map(encode_pending_modes)
            .transpose()?,
        pending_entry_values: value
            .pending_entry_values
            .as_ref()
            .map(entry_values::encode),
        pending_payment: value
            .pending_payment
            .as_ref()
            .map(encode_pending_payment)
            .transpose()?,
        pending_variables: value
            .pending_variables
            .as_ref()
            .map(encode_pending_variables)
            .transpose()?,
        pending_targets: value
            .pending_targets
            .as_ref()
            .map(encode_pending_targets)
            .transpose()?,
        resolution_progress: value
            .resolution_progress
            .as_ref()
            .map(value_choice::encode_progress)
            .transpose()?,
        effect_copy_entry: value
            .effect_copy_entry
            .as_deref()
            .map(effect_copy_entry::encode),
        entry_selection: entry_selection::encode(value.entry_selection.as_deref()),
        caller_frames: value
            .caller_frames
            .iter()
            .map(caller_frames::encode)
            .collect::<Result<_, _>>()?,
        pending_object_choice: value
            .pending_object_choice
            .as_ref()
            .map(encode_pending_object_choice)
            .transpose()?,
        voting_payoff: voting_payoff::encode_progress(value)?,
        pending_voting: value
            .pending_voting
            .as_ref()
            .map(voting::encode)
            .transpose()?,
        bidding: value.bidding.as_deref().map(super::bidding::encode),
        bounded_draw_progress: value
            .bounded_draw_progress
            .as_ref()
            .map(super::bounded_draws::encode),
        pending_public_library_piles: value
            .pending_public_library_piles
            .as_ref()
            .map(public_library_piles::encode)
            .transpose()?,
        pending_clash: value
            .pending_clash
            .as_ref()
            .map(clash::encode)
            .transpose()?,
        pending_object_group: value
            .pending_object_group
            .as_ref()
            .map(encode_pending_object_group)
            .transpose()?,
        pending_venture: value
            .pending_venture
            .as_ref()
            .map(dungeon::encode_pending)
            .transpose()?,
        pending_proliferate: value
            .pending_proliferate
            .as_ref()
            .map(proliferate::encode)
            .transpose()?,
        pending_text_word: value
            .pending_text_word
            .as_ref()
            .map(encode_pending_text_word)
            .transpose()?,
        pending_tap_state: value
            .pending_tap_state
            .as_ref()
            .map(encode_pending_tap_state)
            .transpose()?,
        pending_mana_ability_choice: value
            .pending_mana_ability_choice
            .as_ref()
            .map(encode_pending_mana_choice)
            .transpose()?,
        pending_trigger_order: value
            .pending_trigger_order
            .as_ref()
            .map(encode_pending_trigger_order)
            .transpose()?,
        pending_optional_untap: value
            .pending_optional_untap
            .as_ref()
            .map(turn_untap::encode_pending_optional_untap)
            .transpose()?,
        pending_constrained_untap: value
            .pending_constrained_untap
            .as_ref()
            .map(turn_untap::encode_pending_constrained_untap),
        pending_turn_replacement: value
            .pending_turn_replacement
            .as_ref()
            .map(turn_untap::encode_pending_turn_replacement),
        pending_opening_bottom: value
            .pending_opening_bottom
            .as_ref()
            .map(opening_bottom::encode),
        pending_coin_flip: value.pending_coin_flip.as_ref().map(coin_flip::encode),
        pending_damage_order: value
            .pending_damage_order
            .as_ref()
            .map(damage_order::encode)
            .transpose()?,
        pending_batch_optional_payment_answers: batch_optional_payments::encode(
            &value.pending_batch_optional_payment_answers,
        ),
        pending_death_replacement: value
            .pending_death_replacement
            .as_ref()
            .map(death_replacement::encode)
            .transpose()?,
        pending_destruction_protection: value
            .pending_destruction_protection
            .as_ref()
            .map(destruction_protection::encode)
            .transpose()?,
        pending_life_gain_replacement: value
            .pending_life_gain_replacement
            .as_ref()
            .map(life_gain::encode)
            .transpose()?,
        pending_draw_replacement: value
            .pending_draw_replacement
            .as_ref()
            .map(draw_replacement::encode)
            .transpose()?,
        pending_legend_rule: value
            .pending_legend_rule
            .as_ref()
            .map(legend_rule::encode)
            .transpose()?,
        pending_cleanup_discard: value
            .pending_cleanup_discard
            .as_ref()
            .map(cleanup_discard::encode)
            .transpose()?,
        pending_value_choice: value
            .pending_value_choice
            .as_ref()
            .map(value_choice::encode)
            .transpose()?,
        pending_discard_placement: value
            .pending_discard_placement
            .as_ref()
            .map(discard_placement::encode)
            .transpose()?,
        players: value.players.iter().map(player).collect::<Wired<_>>()?,
        zones: encode_zones(&value.zones)?,
        relations: value.relations.iter().map(relation).collect::<Wired<_>>()?,
        effects: value.effects.iter().map(effect).collect::<Wired<_>>()?,
        rules_history: encode_rules_history(value)?,
        snapshots: value
            .snapshots
            .iter()
            .map(|row| object_row(row, |handle| handle.0))
            .collect::<Wired<_>>()?,
        ability_snapshots: encode_ability_snapshots(&value.ability_snapshots)?,
        event_order: value.event_order.iter().map(|event| event.0).collect(),
        history: Some(proto::History {
            current_turn: value.history.current_turn.0,
            turn_started_at: value.history.turn_started_at.0,
            timestamps: value.history.timestamps.iter().map(|time| time.0).collect(),
            turns: value.history.turns.iter().map(|turn| turn.0).collect(),
        }),
        regions: value.locations.regions.iter().map(region).collect(),
    }
    .encode_to_vec())
}

fn encode_rules_history(value: &SemanticReferenceGraph) -> Wired<Vec<mtg::HistoryFact>> {
    value
        .rules_history
        .iter()
        .map(|fact| {
            fact.try_map(
                ids::reference,
                |turn| Ok(ids::turn(*turn)),
                |()| Ok(ids::flow()),
            )
            .map(|fact| super::encode_history_fact(&fact))
        })
        .collect()
}

fn encode_ability_snapshots(
    rows: &[SemanticAbilitySnapshot],
) -> Wired<Vec<proto::AbilitySnapshot>> {
    rows.iter()
        .map(|row| {
            Ok(proto::AbilitySnapshot {
                handle: row.handle.0,
                references: Some(references(&row.references)?),
            })
        })
        .collect()
}

fn decode_ability_snapshots(
    rows: Vec<proto::AbilitySnapshot>,
) -> Wired<Vec<SemanticAbilitySnapshot>> {
    rows.into_iter()
        .map(|row| {
            Ok(SemanticAbilitySnapshot {
                handle: SemanticAbilityHandle(nonzero(row.handle, "graph.ability")?),
                references: semantic_references(required(row.references, "graph.ability")?)?,
            })
        })
        .collect()
}

fn encode_scenario_cards(cards: &[SemanticScenarioCard]) -> Vec<proto::ScenarioCard> {
    cards
        .iter()
        .map(|card| proto::ScenarioCard {
            slot: card.slot,
            owner: card.owner.0,
            definition: card.definition.index(),
            handle: card.handle.map(|handle| handle.0),
        })
        .collect()
}

/// Decodes a reference graph for an importer pinned to `pack`.
/// # Errors
/// Rejects oversized or malformed bytes, another graph schema or pack,
/// missing fields and identities no graph could have produced.
pub fn decode_reference_graph(
    bytes: &[u8],
    pack: &CardPack,
) -> Result<SemanticReferenceGraph, WireError> {
    let message = checked_graph_message(bytes)?;
    let cardpack_hash = checked_graph_pack(message.cardpack_hash, pack)?;
    let scenario_cards = decode_scenario_cards(&message.scenario_cards, &message.players, pack)?;
    let history = required(message.history, "graph.history")?;
    let group = decode_optional(message.pending_object_group, |value| {
        semantic_pending_object_group(value, pack)
    })?;
    let mana = decode_optional(message.pending_mana_ability_choice, decode_mana_choice)?;
    let word = decode_optional(message.pending_text_word, semantic_pending_text_word)?;
    let tap = decode_optional(message.pending_tap_state, semantic_pending_tap_state)?;
    let trigger_order = decode_optional(
        message.pending_trigger_order,
        semantic_pending_trigger_order,
    )?;
    let optional_untap = decode_optional(
        message.pending_optional_untap,
        turn_untap::semantic_pending_optional_untap,
    )?;
    let constrained_untap = decode_optional(
        message.pending_constrained_untap,
        turn_untap::semantic_pending_constrained_untap,
    )?;
    let turn_replacement = decode_optional(
        message.pending_turn_replacement,
        turn_untap::semantic_pending_turn_replacement,
    )?;
    let pending_opening_bottom =
        decode_optional(message.pending_opening_bottom, opening_bottom::decode)?;
    let pending_coin_flip = decode_optional(message.pending_coin_flip, coin_flip::decode)?;
    let pending_damage_order = decode_optional(message.pending_damage_order, damage_order::decode)?;
    let pending_death_replacement =
        decode_optional(message.pending_death_replacement, death_replacement::decode)?;
    let pending_destruction_protection = decode_optional(
        message.pending_destruction_protection,
        destruction_protection::decode,
    )?;
    let pending_life_gain_replacement =
        decode_optional(message.pending_life_gain_replacement, life_gain::decode)?;
    let pending_draw_replacement =
        decode_optional(message.pending_draw_replacement, draw_replacement::decode)?;
    let revealed_draw = visible_private::decode_revealed(message.revealed_draw, pack)?;
    let prior_revealed_draws =
        visible_private::decode_prior_revealed(message.prior_revealed_draws, pack)?;
    let visible_library = visible_private::decode_visible_library(message.visible_library, pack)?;
    let pending_legend_rule = decode_optional(message.pending_legend_rule, legend_rule::decode)?;
    let pending_cleanup_discard =
        decode_optional(message.pending_cleanup_discard, cleanup_discard::decode)?;
    let pending_value_choice = decode_optional(message.pending_value_choice, value_choice::decode)?;
    let pending_discard_placement =
        decode_optional(message.pending_discard_placement, discard_placement::decode)?;
    let graph = SemanticReferenceGraph {
        pending_batch_optional_payment_answers: batch_optional_payments::decode(
            message.pending_batch_optional_payment_answers,
        )?,
        attraction_lights: attraction::decode(message.attraction_lights)?,
        commanders: commander::decode(message.commanders)?,
        commander_history_incomplete: message.commander_history_incomplete,
        named_conjured_cards: named_conjure::decode(message.named_conjured_cards)?,
        draw_cast_source: message
            .draw_cast_source
            .map(dungeon::decode_draw_cast)
            .transpose()?,
        cardpack_hash,
        viewer: PlayerId(message.viewer),
        topology: topology::decode(required(message.topology, "graph.topology")?)?,
        scenario_cards,
        stack: stack_codec::decode(message.stack)?,
        resolving: resolving::decode(message.resolving, message.resolving_ability)?,
        resolving_since: message.resolving_since.map(vizier_magic::SemanticTimestamp),
        resolving_draw_floor: message.resolving_draw_floor,
        resolving_illegal_slots: message.resolving_illegal_slots,
        battlefield: message
            .battlefield
            .into_iter()
            .map(|row| semantic_row(row, AnalysisHandle))
            .collect::<Wired<_>>()?,
        recipient_hand: visible_private::decode_recipient_hand(message.recipient_hand, pack)?,
        recipient_outside_game: visible_private::decode_outside_inventory(
            message.recipient_outside_game,
            pack,
            message.viewer,
            &message.players,
        )?,
        pending_component_choice: message
            .pending_component_choice
            .map(|choice| component_choice::decode(choice, pack))
            .transpose()?,
        visible_other_hands: visible_private::decode_hands(message.visible_other_hands, pack)?,
        combat: message.combat.map(semantic_combat).transpose()?,
        turn: semantic_turn(&decode_turn(required(message.turn, "graph.turn")?)?)?,
        day_night: super::day_night::decode(required(message.day_night, "graph.day_night")?)?,
        priority: semantic_priority(required(message.priority, "graph.priority")?)?,
        pending: message.pending,
        decision_control: message.decision_control.map(decision_control::decode),
        pending_modes: message
            .pending_modes
            .map(semantic_pending_modes)
            .transpose()?,
        pending_entry_values: message
            .pending_entry_values
            .map(entry_values::decode)
            .transpose()?,
        pending_payment: message
            .pending_payment
            .map(semantic_pending_payment)
            .transpose()?,
        pending_variables: message
            .pending_variables
            .map(semantic_pending_variables)
            .transpose()?,
        pending_targets: message
            .pending_targets
            .map(semantic_pending_targets)
            .transpose()?,
        resolution_progress: message
            .resolution_progress
            .map(value_choice::decode_progress)
            .transpose()?,
        effect_copy_entry: effect_copy_entry::decode_optional(message.effect_copy_entry)?,
        entry_selection: entry_selection::decode(message.entry_selection)?,
        caller_frames: caller_frames::decode(message.caller_frames)?,
        pending_object_choice: message
            .pending_object_choice
            .map(|choice| semantic_pending_object_choice(choice, pack))
            .transpose()?,
        pending_clash: message.pending_clash.map(clash::decode).transpose()?,
        bidding: message.bidding.map(super::bidding::decode).transpose()?,
        bounded_draw_progress: message
            .bounded_draw_progress
            .map(super::bounded_draws::decode)
            .transpose()?,
        pending_public_library_piles: message
            .pending_public_library_piles
            .map(public_library_piles::decode)
            .transpose()?,
        voting_payoff: message
            .voting_payoff
            .map(voting_payoff::decode)
            .transpose()?,
        pending_voting: message.pending_voting.map(voting::decode).transpose()?,
        pending_object_group: group,
        pending_venture: message
            .pending_venture
            .map(dungeon::decode_pending)
            .transpose()?,
        pending_proliferate: message
            .pending_proliferate
            .map(proliferate::decode)
            .transpose()?,
        pending_text_word: word,
        pending_tap_state: tap,
        pending_mana_ability_choice: mana,
        pending_trigger_order: trigger_order,
        pending_optional_untap: optional_untap,
        pending_constrained_untap: constrained_untap,
        pending_turn_replacement: turn_replacement,
        pending_opening_bottom,
        pending_coin_flip,
        pending_damage_order,
        pending_draw_replacement,
        pending_life_gain_replacement,
        pending_death_replacement,
        pending_destruction_protection,
        revealed_draw,
        prior_revealed_draws,
        visible_library,
        library_top_look: message.library_top_look.into_iter().map(PlayerId).collect(),
        library_cast_sources: library_permissions::decode_sources(message.library_cast_sources)?,
        pending_cleanup_discard,
        pending_legend_rule,
        pending_value_choice,
        pending_discard_placement,
        players: message
            .players
            .into_iter()
            .map(|row| semantic_player(row, pack))
            .collect::<Wired<_>>()?,
        zones: decode_zones(message.zones, pack)?,
        relations: message
            .relations
            .into_iter()
            .map(semantic_relation)
            .collect::<Wired<_>>()?,
        effects: message
            .effects
            .into_iter()
            .map(semantic_effect)
            .collect::<Wired<_>>()?,
        rules_history: decode_recipient_history(message.rules_history)?,
        snapshots: message
            .snapshots
            .into_iter()
            .map(|row| semantic_row(row, SemanticSnapshotHandle))
            .collect::<Wired<_>>()?,
        ability_snapshots: decode_ability_snapshots(message.ability_snapshots)?,
        event_order: message
            .event_order
            .into_iter()
            .map(|event| ids::semantic_event(vizier_core::EventSeq(event)))
            .collect(),
        history: semantic_history(history),
        locations: SemanticLocations {
            regions: message
                .regions
                .into_iter()
                .map(semantic_region)
                .collect::<Wired<_>>()?,
        },
    };
    validate_decoded_graph(&graph, pack)?;
    Ok(graph)
}

fn decode_recipient_history(
    rows: Vec<mtg::HistoryFact>,
) -> Wired<Vec<vizier_magic::SemanticHistoryFact>> {
    rows.into_iter()
        .map(|fact| {
            super::decode_history_fact(fact)?.try_map(
                ids::semantic_reference,
                |turn| Ok(ids::semantic_turn(*turn)),
                |flow| {
                    if *flow == ids::flow() {
                        Ok(())
                    } else {
                        Err(invalid("graph.rules_history.flow"))
                    }
                },
            )
        })
        .collect()
}

fn semantic_history(history: proto::History) -> SemanticHistory {
    SemanticHistory {
        current_turn: SemanticTurn(history.current_turn),
        turn_started_at: SemanticTimestamp(history.turn_started_at),
        timestamps: history
            .timestamps
            .into_iter()
            .map(SemanticTimestamp)
            .collect(),
        turns: history.turns.into_iter().map(SemanticTurn).collect(),
    }
}

fn validate_decoded_graph(graph: &SemanticReferenceGraph, pack: &CardPack) -> Wired<()> {
    graph
        .validate_topology()
        .map_err(topology::validation_error)?;
    graph
        .validate_ordered_triggers(pack)
        .map_err(topology::validation_error)?;
    graph
        .validate_effect_copy_entry()
        .map_err(topology::validation_error)?;
    graph
        .validate_entry_selection()
        .map_err(topology::validation_error)?;
    graph
        .validate_retained_source_candidates()
        .map_err(topology::validation_error)?;
    if graph
        .rules_history
        .iter()
        .any(|fact| !fact.kind.valid_cast_names(pack.catalog()))
    {
        return Err(invalid("graph.rules_history.cast_names"));
    }
    foretell::validate(graph)?;
    graph
        .validate_named_conjure(pack)
        .map_err(topology::validation_error)?;
    legend_rule::validate_bindings(graph)?;
    library_permissions::validate(graph, pack)
}

fn encode_zones(zones: &[SemanticZoneState]) -> Wired<Vec<proto::PublicZone>> {
    zones
        .iter()
        .map(|zone| {
            Ok(proto::PublicZone {
                location: Some(location(&zone.location)),
                emblems: zone
                    .emblems
                    .iter()
                    .map(|emblem| proto::OpeningEmblem {
                        owner: emblem.owner.0,
                        definition_rule: 0,
                        handle: emblem.handle.0,
                        definition: Some(super::encode_card_id(emblem.definition)),
                        created_at: emblem.created_at.0,
                    })
                    .collect(),
                cards: zone
                    .cards
                    .iter()
                    .map(|row| object_row(row, |handle| handle.0))
                    .collect::<Wired<_>>()?,
            })
        })
        .collect()
}

fn decode_zones(zones: Vec<proto::PublicZone>, pack: &CardPack) -> Wired<Vec<SemanticZoneState>> {
    zones
        .into_iter()
        .map(|zone| {
            if zone.emblems.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES {
                return Err(invalid("graph.zone.emblems"));
            }
            Ok(SemanticZoneState {
                location: semantic_location(required(zone.location, "graph.zone")?)?,
                emblems: zone
                    .emblems
                    .into_iter()
                    .map(|emblem| {
                        if emblem.owner == 0 {
                            return Err(invalid("graph.zone.emblem.owner"));
                        }
                        if emblem.definition_rule != 0 {
                            return Err(invalid("graph.zone.emblem.definition_rule"));
                        }
                        let definition = super::decode_card_id(
                            emblem.definition,
                            "graph.zone.emblem.definition",
                        )?;
                        if vizier_magic::state::emblem::ability_face(pack.catalog(), definition)
                            .is_none()
                        {
                            return Err(invalid("graph.zone.emblem.template"));
                        }
                        if emblem.handle == 0 {
                            return Err(invalid("graph.zone.emblem.handle"));
                        }
                        Ok(vizier_magic::SemanticOpeningEmblem {
                            owner: PlayerId(emblem.owner),
                            definition,
                            handle: AnalysisHandle(emblem.handle),
                            created_at: SemanticTimestamp(nonzero(
                                emblem.created_at,
                                "graph.zone.emblem.created_at",
                            )?),
                        })
                    })
                    .collect::<Wired<_>>()?,
                cards: zone
                    .cards
                    .into_iter()
                    .map(|row| semantic_row(row, AnalysisHandle))
                    .collect::<Wired<_>>()?,
            })
        })
        .collect()
}

fn decode_scenario_cards(
    cards: &[proto::ScenarioCard],
    players: &[proto::Player],
    pack: &CardPack,
) -> Wired<Vec<SemanticScenarioCard>> {
    if cards.len() > 16 {
        return Err(WireError::new(
            WireErrorKind::CollectionTooLarge,
            "graph.scenario_cards",
        ));
    }
    let mut handles = BTreeSet::new();
    cards
        .iter()
        .enumerate()
        .map(|(index, card)| {
            if u32::try_from(index).ok() != Some(card.slot)
                || !players.iter().any(|player| player.id == card.owner)
                || card.handle.is_some_and(|handle| !handles.insert(handle))
            {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "graph.scenario_cards",
                ));
            }
            let definition = vizier_content_magic::CardDefId::from_index(card.definition);
            if pack.catalog().card(definition).is_none() {
                return Err(WireError::new(
                    WireErrorKind::InvalidContentReference,
                    "graph.scenario_cards.definition",
                ));
            }
            Ok(SemanticScenarioCard {
                slot: card.slot,
                owner: PlayerId(card.owner),
                definition,
                handle: card
                    .handle
                    .map(|handle| {
                        nonzero(handle, "graph.scenario_cards.handle").map(AnalysisHandle)
                    })
                    .transpose()?,
            })
        })
        .collect()
}

fn checked_graph_message(bytes: &[u8]) -> Wired<proto::ReferenceGraph> {
    if bytes.len() > MAXIMUM_RECIPIENT_GRAPH_BYTES {
        return Err(WireError::new(WireErrorKind::MessageTooLarge, "graph"));
    }
    let message = proto::ReferenceGraph::decode(bytes)
        .map_err(|_| WireError::new(WireErrorKind::MalformedProtobuf, "graph"))?;
    if message.codec_version != RECIPIENT_GRAPH_CODEC_VERSION {
        return Err(WireError::new(
            WireErrorKind::UnsupportedVersion,
            "graph.codec_version",
        ));
    }
    if message.graph_schema != SemanticReferenceGraph::SCHEMA_VERSION {
        return Err(WireError::new(
            WireErrorKind::UnsupportedVersion,
            "graph.schema",
        ));
    }
    topology::check_size(&message)?;
    Ok(message)
}

fn checked_graph_pack(bytes: Vec<u8>, pack: &CardPack) -> Wired<Hash256> {
    let cardpack_hash = hash(bytes, "graph.cardpack_hash")?;
    if cardpack_hash != pack.canonical_hash() {
        return Err(WireError::new(
            WireErrorKind::HashMismatch,
            "graph.cardpack_hash",
        ));
    }
    Ok(cardpack_hash)
}

fn nonzero(value: u64, field: &'static str) -> Wired<u64> {
    (value != 0).then_some(value).ok_or_else(|| invalid(field))
}

fn hash(bytes: Vec<u8>, field: &'static str) -> Wired<Hash256> {
    bytes
        .try_into()
        .map(Hash256)
        .map_err(|_| WireError::new(WireErrorKind::InvalidHash, field))
}

fn location(value: &SemanticLocation) -> proto::Location {
    proto::Location {
        region: value.region.0,
        container: value.container.map(|container| container.0),
    }
}

fn semantic_location(value: proto::Location) -> Wired<SemanticLocation> {
    Ok(SemanticLocation {
        region: SemanticRegionHandle(nonzero(value.region, "graph.location")?),
        container: value
            .container
            .map(|container| nonzero(container, "graph.location").map(SemanticContainerHandle))
            .transpose()?,
    })
}

fn object_row<H: Copy>(
    row: &SemanticObjectState<H>,
    handle: impl Fn(H) -> u64,
) -> Wired<proto::ObjectRow> {
    if !row.harness_is_valid() {
        return Err(invalid("graph.row.designations.harness"));
    }
    if !row.last_player_record_is_valid() {
        return Err(invalid("graph.row.last_player"));
    }
    if !row.color_pair_is_valid() {
        return Err(invalid("graph.row.color_pair"));
    }
    if !row.foretell_timing_is_valid() {
        return Err(invalid("graph.row.foretold_at"));
    }
    if !vizier_magic::state::keyword_counter_stamps::matches_bag(
        &row.keyword_counter_stamps,
        &row.counters,
    ) || row
        .keyword_counter_stamps
        .as_ref()
        .is_some_and(|stamps| stamps.values().any(|time| time.0 == 0))
    {
        return Err(invalid("graph.row.keyword_counter_stamps"));
    }
    let (representation, opaque_face_down) = match &row.representation {
        SemanticRowRepresentation::Known(value) => {
            (Some(encode_card_like(&representation(value)?)), None)
        }
        SemanticRowRepresentation::OpaqueFaceDown(value) => {
            if !value.supported_public_profile() {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "graph.row.opaque_face_down",
                ));
            }
            (
                None,
                Some(proto::OpaqueFaceDown {
                    rule: value.rule.0,
                    cast_method: value.cast_method.map(|method| method.0),
                    mask_payment: value.mask_payment.as_deref().map(encode_mask_payment),
                }),
            )
        }
    };
    Ok(proto::ObjectRow {
        handle: handle(row.handle),
        incarnation: Some(match row.incarnation {
            SemanticIncarnation::Present(present) => {
                proto::object_row::Incarnation::Present(present.0)
            }
            SemanticIncarnation::Departed(departed) => {
                proto::object_row::Incarnation::Departed(departed.0)
            }
        }),
        location: Some(location(&row.location)),
        characteristics: Some(encode_characteristics(&row.characteristics)),
        counters: encode_counters(&row.counters),
        keyword_counter_stamps: super::encode_keyword_counter_stamps(
            row.keyword_counter_stamps.as_deref(),
            |time| time.0,
        ),
        designations: row
            .designations
            .iter()
            .map(|value| designation(value).map(|value| encode_designation(&value)))
            .collect::<Wired<_>>()?,
        permanent: row
            .permanent
            .as_ref()
            .map(|value| permanent(value).map(|value| encode_permanent(&value)))
            .transpose()?,
        relations: row
            .relations
            .iter()
            .map(|value| ids::snapshot(value).map(|value| encode_relation_snapshot(&value)))
            .collect::<Wired<_>>()?,
        representation,
        owner: row.owner.0,
        references: Some(references(&row.references)?),
        opaque_face_down,
        foretold_at: row.foretold_at.map(|time| time.0),
    })
}

fn semantic_row<H>(
    row: proto::ObjectRow,
    handle: impl Fn(u64) -> H,
) -> Wired<SemanticObjectState<H>> {
    let counters = decode_counters(row.counters)?;
    let keyword_counter_stamps =
        super::decode_keyword_counter_stamps(row.keyword_counter_stamps, &counters, |time| {
            nonzero(time, "graph.row.keyword_counter_stamps").map(SemanticTimestamp)
        })?;
    let row = SemanticObjectState {
        handle: handle(nonzero(row.handle, "graph.row")?),
        incarnation: match required(row.incarnation, "graph.row.incarnation")? {
            proto::object_row::Incarnation::Present(present) => {
                SemanticIncarnation::Present(AnalysisHandle(nonzero(present, "graph.row")?))
            }
            proto::object_row::Incarnation::Departed(departed) => SemanticIncarnation::Departed(
                SemanticPastIncarnationHandle(nonzero(departed, "graph.row")?),
            ),
        },
        location: semantic_location(required(row.location, "graph.row.location")?)?,
        characteristics: decode_characteristics(required(
            row.characteristics,
            "graph.row.characteristics",
        )?)?,
        counters,
        keyword_counter_stamps,
        designations: row
            .designations
            .into_iter()
            .map(|value| semantic_designation(&decode_designation(value)?))
            .collect::<Wired<_>>()?,
        permanent: row
            .permanent
            .map(|value| semantic_permanent(&decode_permanent(value)?))
            .transpose()?,
        relations: row
            .relations
            .into_iter()
            .map(|value| ids::semantic_snapshot(&decode_relation_snapshot(value)?))
            .collect::<Wired<_>>()?,
        representation: match (row.representation, row.opaque_face_down) {
            (Some(value), None) => SemanticRowRepresentation::Known(semantic_representation(
                &decode_card_like(value)?,
            )?),
            (None, Some(value)) => {
                let opaque = SemanticOpaqueFaceDown {
                    rule: vizier_magic::state::RuleTag(value.rule),
                    cast_method: value.cast_method.map(vizier_magic::state::RuleTag),
                    mask_payment: value.mask_payment.map(decode_mask_payment).transpose()?,
                };
                if !opaque.supported_public_profile() {
                    return Err(WireError::new(
                        WireErrorKind::InvalidDomain,
                        "graph.row.opaque_face_down",
                    ));
                }
                SemanticRowRepresentation::OpaqueFaceDown(opaque)
            }
            (Some(_), Some(_)) | (None, None) => {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "graph.row.representation",
                ));
            }
        },
        owner: PlayerId(row.owner),
        references: semantic_references(required(row.references, "graph.row.references")?)?,
        foretold_at: row
            .foretold_at
            .map(|time| nonzero(time, "graph.row.foretold_at").map(SemanticTimestamp))
            .transpose()?,
    };
    if !row.harness_is_valid() {
        return Err(invalid("graph.row.designations.harness"));
    }
    if !row.last_player_record_is_valid() {
        return Err(invalid("graph.row.last_player"));
    }
    if !row.color_pair_is_valid() {
        return Err(invalid("graph.row.color_pair"));
    }
    if !row.foretell_timing_is_valid() {
        return Err(invalid("graph.row.foretold_at"));
    }
    Ok(row)
}

/// The perpetual record of a concealed card row. A row states no other kind
/// of designation.
fn encode_record(rows: &[SemanticDesignation]) -> Wired<Vec<mtg::Designation>> {
    rows.iter()
        .map(|row| {
            if !vizier_magic::perpetual_row_admitted(row) {
                return Err(invalid("graph.perpetual"));
            }
            Ok(encode_designation(&designation(row)?))
        })
        .collect()
}

fn decode_record(
    rows: Vec<mtg::Designation>,
    field: &'static str,
) -> Wired<Vec<SemanticDesignation>> {
    rows.into_iter()
        .map(|row| {
            let row = semantic_designation(&decode_designation(row)?)?;
            if !vizier_magic::perpetual_row_admitted(&row) {
                return Err(invalid(field));
            }
            Ok(row)
        })
        .collect()
}

fn designation(value: &SemanticDesignation) -> Wired<vizier_magic::state::DesignationState> {
    value.try_map_references(
        |occurrence| Ok(ids::designation(*occurrence)),
        ids::value,
        ids::source,
        |time| Ok(ids::timestamp(*time)),
        ids::duration,
    )
}

fn semantic_designation(
    value: &vizier_magic::state::DesignationState,
) -> Wired<SemanticDesignation> {
    value.try_map_references(
        |occurrence| Ok(ids::semantic_designation(*occurrence)),
        ids::semantic_value,
        ids::semantic_source,
        |time| Ok(ids::semantic_timestamp(*time)),
        ids::semantic_duration,
    )
}
fn permanent(value: &SemanticPermanentState) -> Wired<PermanentState> {
    value.try_map_references(
        ids::reference,
        |time| Ok(ids::timestamp(*time)),
        |event| Ok(ids::event(*event)),
        |turn| Ok(ids::turn(*turn)),
    )
}
fn semantic_permanent(value: &PermanentState) -> Wired<SemanticPermanentState> {
    value.try_map_references(
        ids::semantic_reference,
        |time| Ok(ids::semantic_timestamp(*time)),
        |event| Ok(ids::semantic_event(*event)),
        |turn| Ok(ids::semantic_turn(*turn)),
    )
}
fn representation(
    value: &SemanticCardRepresentation,
) -> Wired<vizier_magic::state::CardLikeRepresentation> {
    value.try_map_references(
        ids::reference,
        |component| ids::component(*component),
        |time| Ok(ids::timestamp(*time)),
        |event| Ok(ids::event(*event)),
    )
}
fn semantic_representation(
    value: &vizier_magic::state::CardLikeRepresentation,
) -> Wired<SemanticCardRepresentation> {
    value.try_map_references(
        ids::semantic_reference,
        |component| ids::semantic_component(*component),
        |time| Ok(ids::semantic_timestamp(*time)),
        |event| Ok(ids::semantic_event(*event)),
    )
}
/// One selected or targeted reference in the graph's own encoding.
fn encode_semantic_target(target: &SemanticReferenceTarget) -> Wired<proto::Target> {
    use proto::target::Kind;
    Ok(proto::Target {
        kind: Some(match target {
            SemanticReferenceTarget::Object(reference) => {
                Kind::Object(encode_reference(&ids::reference(reference)?))
            }
            SemanticReferenceTarget::Player(player) => Kind::Player(player.0),
            SemanticReferenceTarget::Team(team) => Kind::Team(team.0),
            SemanticReferenceTarget::DepartedAbility => Kind::DepartedAbility(mtg::Empty {}),
        }),
    })
}
fn decode_semantic_target(
    target: proto::Target,
    reference: &impl Fn(mtg::ObjectReference) -> Wired<SemanticObjectReference>,
) -> Wired<SemanticReferenceTarget> {
    use proto::target::Kind;
    Ok(match required(target.kind, "graph.target")? {
        Kind::Object(value) => SemanticReferenceTarget::Object(reference(value)?),
        Kind::Player(player) => SemanticReferenceTarget::Player(PlayerId(player)),
        Kind::Team(team) => SemanticReferenceTarget::Team(TeamId(team)),
        Kind::DepartedAbility(mtg::Empty {}) => SemanticReferenceTarget::DepartedAbility,
    })
}
fn priority(value: &SemanticPriorityState) -> proto::Priority {
    use proto::priority::Kind;
    proto::Priority {
        kind: Some(match value {
            SemanticPriorityState::Unavailable => Kind::Unavailable(mtg::Empty {}),
            SemanticPriorityState::TriggerPlacement { holder } => Kind::TriggerPlacement(holder.0),
            SemanticPriorityState::Window {
                holder,
                started_with,
                passed,
            } => Kind::Window(proto::Window {
                holder: holder.0,
                started_with: started_with.0,
                passed: passed.iter().map(|player| player.0).collect(),
            }),
        }),
    }
}
fn semantic_priority(value: proto::Priority) -> Wired<SemanticPriorityState> {
    use proto::priority::Kind;
    Ok(match required(value.kind, "graph.priority")? {
        Kind::Unavailable(_) => SemanticPriorityState::Unavailable,
        Kind::TriggerPlacement(holder) => SemanticPriorityState::TriggerPlacement {
            holder: PlayerId(holder),
        },
        Kind::Window(window) => SemanticPriorityState::Window {
            holder: PlayerId(window.holder),
            started_with: PlayerId(window.started_with),
            passed: window.passed.into_iter().map(PlayerId).collect(),
        },
    })
}
include!("recipient_graph_players.rs");
fn relation(value: &SemanticRelation) -> Wired<proto::Relation> {
    Ok(proto::Relation {
        kind: encode_relation_kind(value.kind),
        from: Some(encode_endpoint(ids::endpoint(&value.from)?)),
        to: Some(encode_endpoint(ids::endpoint(&value.to)?)),
        source: Some(encode_source(&ids::source(&value.source)?)),
        created_at: value.created_at.0,
        duration: Some(encode_duration(&ids::duration(&value.duration)?)),
    })
}
fn semantic_relation(value: proto::Relation) -> Wired<SemanticRelation> {
    Ok(SemanticRelation {
        kind: decode_relation_kind(value.kind)?,
        from: ids::semantic_endpoint(&decode_endpoint(required(value.from, "graph.relation")?)?)?,
        to: ids::semantic_endpoint(&decode_endpoint(required(value.to, "graph.relation")?)?)?,
        source: ids::semantic_source(&decode_source(required(value.source, "graph.relation")?)?)?,
        created_at: SemanticTimestamp(value.created_at),
        duration: ids::semantic_duration(&decode_duration(required(
            value.duration,
            "graph.relation",
        )?)?)?,
    })
}
struct Local;
impl
    CombatMapper<
        SemanticCombatHandle,
        AnalysisHandle,
        SemanticObjectReference,
        SemanticEvent,
        SemanticBandHandle,
    > for Local
{
    type Combat = vizier_magic::state::CombatId;
    type Object = vizier_core::ObjectId;
    type Reference = ObjectReference;
    type Event = vizier_core::EventSeq;
    type Band = vizier_magic::state::BandId;
    type Error = WireError;
    fn combat(&mut self, value: &SemanticCombatHandle) -> Wired<Self::Combat> {
        Ok(ids::combat(*value))
    }
    fn object(&mut self, value: &AnalysisHandle) -> Wired<Self::Object> {
        ids::object(*value)
    }
    fn reference(&mut self, value: &SemanticObjectReference) -> Wired<ObjectReference> {
        ids::reference(value)
    }
    fn event(&mut self, value: &SemanticEvent) -> Wired<Self::Event> {
        Ok(ids::event(*value))
    }
    fn band(&mut self, value: &SemanticBandHandle) -> Wired<Self::Band> {
        Ok(ids::band(*value))
    }
}
struct Semantic;
impl
    CombatMapper<
        vizier_magic::state::CombatId,
        vizier_core::ObjectId,
        ObjectReference,
        vizier_core::EventSeq,
        vizier_magic::state::BandId,
    > for Semantic
{
    type Combat = SemanticCombatHandle;
    type Object = AnalysisHandle;
    type Reference = SemanticObjectReference;
    type Event = SemanticEvent;
    type Band = SemanticBandHandle;
    type Error = WireError;
    fn combat(&mut self, value: &vizier_magic::state::CombatId) -> Wired<Self::Combat> {
        Ok(ids::semantic_combat(*value))
    }
    fn object(&mut self, value: &vizier_core::ObjectId) -> Wired<Self::Object> {
        ids::handle(*value)
    }
    fn reference(&mut self, value: &ObjectReference) -> Wired<SemanticObjectReference> {
        ids::semantic_reference(value)
    }
    fn event(&mut self, value: &vizier_core::EventSeq) -> Wired<Self::Event> {
        Ok(ids::semantic_event(*value))
    }
    fn band(&mut self, value: &vizier_magic::state::BandId) -> Wired<Self::Band> {
        Ok(ids::semantic_band(*value))
    }
}
fn combat_error(error: CombatMapError<WireError>) -> WireError {
    match error {
        CombatMapError::Binding(error) => error,
        CombatMapError::CollapsedBlockerHistory => invalid("graph.combat"),
    }
}
fn combat(value: &SemanticCombatState) -> Wired<mtg::CombatState> {
    let local: CombatState = value.try_map_references(&mut Local).map_err(combat_error)?;
    Ok(encode_combat(&local))
}
fn semantic_combat(value: mtg::CombatState) -> Wired<SemanticCombatState> {
    decode_combat(value)?
        .try_map_references(&mut Semantic)
        .map_err(combat_error)
}
#[cfg(test)]
#[path = "recipient_graph_casualty_tests.rs"]
mod casualty_tests;
#[cfg(test)]
#[path = "recipient_graph_tests.rs"]
mod tests;
