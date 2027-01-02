//! Node lowering of the Oracle AST.
//!
//! Each Oracle AST type has one owner here. An owner matches its enum
//! exhaustively: it lowers a variant, or it records a typed refusal and
//! returns, and its caller continues with sibling nodes. One run therefore
//! names every refusing node. See `design/oracle-lowering-reset.md`.
#![forbid(clippy::wildcard_enum_match_arm)]

#[cfg(test)]
mod ability_kinds_tests;
pub(crate) mod acquired;
pub(crate) mod activation;
mod activation_cost;
#[cfg(test)]
mod activation_modifier_tests;
mod activation_scope;
mod activation_stated_x;
#[cfg(test)]
mod acts34_receipt_tests;
#[cfg(test)]
mod acts34_tests;
mod aggregate;
mod alternate_top;
pub(crate) mod alternative;
#[cfg(test)]
mod amounts3_tests;
pub(crate) mod arrival;
#[cfg(test)]
mod arrival_tests;
#[cfg(test)]
mod arrivals_tests;
mod assimilate;
mod attached_damage;
#[cfg(test)]
mod attached_vehicle_tests;
pub(crate) mod attachment;
mod attack_cap;
pub(crate) mod attraction;
mod aura_combat;
mod backup;
mod bargain;
#[cfg(test)]
mod batch_events_tests;
#[cfg(test)]
mod battlefield_move_tests;
mod bindings;
mod body;
mod branch_guard;
mod candidate_about;
mod card_choice;
#[cfg(test)]
mod card_layers_tests;
mod card_payment;
mod card_sets;
mod case;
mod cast_branch;
#[cfg(test)]
mod cast_branches_tests;
#[cfg(test)]
mod cast_costs_tests;
mod cast_facts;
#[cfg(test)]
mod cast_facts_tests;
mod cast_forms;
mod cast_grant;
#[cfg(test)]
mod cast_trigger_tests;
pub(crate) mod casting;
#[cfg(test)]
mod casting40_tests;
#[cfg(test)]
mod casting_cost_tests;
mod casting_grant;
#[cfg(test)]
mod casts_tests;
mod chance;
#[cfg(test)]
mod changes_tests;
mod characteristic_changes;
#[cfg(test)]
mod choices2_tests;
#[cfg(test)]
mod choices42_tests;
#[cfg(test)]
mod choices4_tests;
pub(crate) mod choose;
mod choose_domain;
#[cfg(test)]
mod choose_objects_tests;
pub(crate) mod chosen;
pub(crate) mod chosen_color;
mod chosen_filter;
mod chosen_pair;
mod chosen_recipient;
#[cfg(test)]
mod chosen_self_tests;
#[cfg(test)]
mod chosen_tests;
mod class;
mod coin;
mod coin_receipt;
#[cfg(test)]
mod color_change_tests;
mod color_modes;
#[cfg(test)]
mod combat3_tests;
mod combat_cost;
mod combat_objects;
pub(crate) mod combat_selection;
pub(crate) mod command_card;
mod companion;
pub(crate) mod compiled;
mod condition;
mod condition_frame;
#[cfg(test)]
mod condition_frame_tests;
mod condition_leaf;
#[cfg(test)]
mod condition_reads_tests;
#[cfg(test)]
mod conditional_casting_tests;
pub(crate) mod conditional_stats;
mod consultation;
mod context;
pub(crate) mod continuous;
mod controller_offers;
mod coordinated_taps;
#[cfg(test)]
mod copies3_tests;
#[cfg(test)]
mod copies_tests;
#[cfg(test)]
mod copy_host_tests;
mod copy_tokens;
pub(crate) mod cost;
mod cost_alternatives;
#[cfg(test)]
mod cost_branches_tests;
mod cost_chosen_together;
mod cost_gaps;
mod cost_mana_value;
mod cost_options;
mod cost_parts_library;
pub(crate) mod cost_x;
mod counted_cost;
#[cfg(test)]
mod counter_objects_tests;
mod counters_put;
mod craft;
pub(crate) mod craft_vocabulary;
#[cfg(test)]
mod created_tests;
#[cfg(test)]
mod created_triggers_tests;
mod crew_price;
pub(crate) mod damage_payment;
#[cfg(test)]
mod damage_replacement_tests;
mod damage_results;
mod damage_taken_facts;
#[cfg(test)]
mod death_destination_tests;
#[cfg(test)]
mod decisions_tests;
mod deck_rule;
mod defined_characteristics;
pub(crate) mod delayed;
pub(crate) mod delayed_activation;
mod delayed_captures;
#[cfg(test)]
mod delayed_created_tests;
#[cfg(test)]
mod delayed_held_tests;
mod delayed_presence;
#[cfg(test)]
mod delayed_trigger_tests;
mod discard_share;
#[cfg(test)]
mod distinct_values_tests;
mod distribution;
mod domain_landwalk;
pub(crate) mod duration;
mod earlier_measure;
mod earthbend;
mod emit;
mod energy_payment;
#[cfg(test)]
mod entries53_tests;
#[cfg(test)]
mod entries54_tests;
#[cfg(test)]
mod entries55_tests;
#[cfg(test)]
mod entries57_tests;
#[cfg(test)]
mod entries58_tests;
#[cfg(test)]
mod entries60_tests;
#[cfg(test)]
mod entries61_tests;
#[cfg(test)]
mod event_bodies_tests;
#[cfg(test)]
mod event_programs_tests;
mod event_successor;
pub(crate) mod face_gates;
#[cfg(test)]
mod face_gates_tests;
#[cfg(test)]
mod forms52_tests;
#[cfg(test)]
mod gram56_tests;
#[cfg(test)]
mod gram57_tests;
#[cfg(test)]
mod gram58_tests;
#[cfg(test)]
mod gram59_tests;
#[cfg(test)]
mod gram60_tests;
#[cfg(test)]
mod gram61_tests;
#[cfg(test)]
mod gram62_tests;
#[cfg(test)]
mod gram63_tests;
mod granted_static;
mod hand_size_rule;
#[cfg(test)]
mod hand_symbols_tests;
mod heist;
mod joint_step;
mod keyword_gains;
pub(crate) mod land_mana;
#[cfg(test)]
mod layers53_tests;
#[cfg(test)]
mod layers54_tests;
#[cfg(test)]
mod layers55_tests;
#[cfg(test)]
mod layers56_tests;
#[cfg(test)]
mod layers57_tests;
#[cfg(test)]
mod layers58_tests;
#[cfg(test)]
mod layers59_tests;
#[cfg(test)]
mod layers60_tests;
#[cfg(test)]
mod layers62_tests;
#[cfg(test)]
mod layers63_tests;
#[cfg(test)]
mod life_price_tests;
mod linked_exile;
mod milled_measure;
mod name_choice;
mod named_top;
mod next_spell;
#[cfg(test)]
mod next_spell_tests;
#[cfg(test)]
mod number_readers_tests;
#[cfg(test)]
mod number_values_tests;
#[cfg(test)]
mod object_property_tests;
#[cfg(test)]
mod offered_mana_tests;
mod optional_cost;
pub(crate) mod ordered_return;
mod paid_amount;
mod paid_x;
mod participation;
#[cfg(test)]
mod pay_ignore_tests;
#[cfg(test)]
mod pay_offers_tests;
mod permanent_round;
mod permission_types;
mod permitted_after;
mod piles;
mod play_cards;
#[cfg(test)]
mod play_cards_tests;
mod play_condition;
mod play_grant;
mod play_grant_cost;
mod play_grant_use;
mod play_offered_exile;
mod play_rider;
mod play_terms;
mod player_rule;
mod procedure_gaps;
mod protection_choice;
mod reinforce_x;
#[cfg(test)]
mod returned_object_tests;
mod revealed_mana;
#[cfg(test)]
mod total_power_sacrifice_tests;
pub(crate) use earthbend::earthbend_target;
#[cfg(test)]
mod counted_cascade_tests;
#[cfg(test)]
mod dynamic_compare_tests;
pub(crate) mod emblem;
#[cfg(test)]
mod emblem_tests;
mod entwine;
#[cfg(test)]
mod entwine_tests;
mod event_activated;
mod event_attack;
pub(crate) mod event_becomes_target;
mod event_cause;
mod event_combat_cost;
mod event_condition;
#[cfg(test)]
mod event_condition_tests;
mod event_defender;
mod event_members;
#[cfg(test)]
mod event_objects_tests;
#[cfg(test)]
mod event_operands_tests;
pub(crate) mod event_pair;
mod event_player;
#[cfg(test)]
mod event_readers_tests;
#[cfg(test)]
mod event_records_tests;
mod event_stack_object;
mod event_subject;
#[cfg(test)]
mod event_subject_tests;
#[cfg(test)]
mod event_triggers_tests;
mod event_unblocked;
#[cfg(test)]
mod event_unblocked_tests;
#[cfg(test)]
mod event_values_tests;
#[cfg(test)]
mod events_tests;
mod excess_history;
mod exchange_payment;
#[cfg(test)]
mod exile_links_tests;
mod exile_record;
mod exiled_card;
mod exiled_permission;
mod filter;
#[cfg(test)]
mod filter_facts_tests;
mod filter_number;
#[cfg(test)]
mod filter_readers_tests;
mod filter_state;
mod filtered_history;
#[cfg(test)]
mod filters34_tests;
mod fixed_group;
mod flow;
mod forage;
#[cfg(test)]
mod object_filters_tests;
mod optional_exile;
mod performed;
mod recover_life;
mod resolves_instead;
mod shuffle_left_out;
pub(crate) use flow::inspection::compose as compose_inspection;
mod ability_source;
mod amass_result;
#[cfg(test)]
mod ante_exchange_tests;
mod any_zone;
pub(crate) mod aura_return;
mod beam_me_up;
#[cfg(test)]
mod blight_choice_tests;
#[cfg(test)]
mod choices51_tests;
mod chosen_matching;
pub(crate) mod clash;
mod cloak;
#[cfg(test)]
mod conditional_mana_tests;
mod copy_each;
#[cfg(test)]
mod costs_tests;
#[cfg(test)]
mod counter_adjustment_tests;
#[cfg(test)]
mod counter_kinds_tests;
mod die_roll;
mod difference;
#[cfg(test)]
mod difference_tests;
#[cfg(test)]
mod digital_tests;
mod door_choice;
#[cfg(test)]
mod door_choice_tests;
mod each_player_choice;
mod each_player_tested;
#[cfg(test)]
mod each_player_tests;
mod either_paid;
mod empower;
#[cfg(test)]
mod empower_tests;
#[cfg(test)]
mod end_combat_tests;
#[cfg(test)]
mod entry_changes_tests;
pub(crate) mod entry_counts;
mod epic;
#[cfg(test)]
mod events34_tests;
#[cfg(test)]
mod events39_tests;
#[cfg(test)]
mod face_down_look_tests;
#[cfg(test)]
mod flicker_tests;
#[cfg(test)]
mod flow53_tests;
#[cfg(test)]
mod flow54_tests;
#[cfg(test)]
mod flow55_tests;
#[cfg(test)]
mod flow56_tests;
#[cfg(test)]
mod flow57_tests;
#[cfg(test)]
mod flow59_tests;
#[cfg(test)]
mod flow61_tests;
#[cfg(test)]
mod flow62_tests;
#[cfg(test)]
mod flow63_tests;
#[cfg(test)]
mod flow64_tests;
#[cfg(test)]
mod flow65_tests;
#[cfg(test)]
mod flow66_tests;
#[cfg(test)]
mod flow69_tests;
#[cfg(test)]
mod flow70_tests;
#[cfg(test)]
mod flow72_tests;
mod frame;
mod friend_or_foe;
mod game_action;
#[cfg(test)]
mod game_actions_tests;
#[cfg(test)]
mod game_loss_tests;
mod gift;
mod guess;
mod held_as_cast;
#[cfg(test)]
mod phase_in_tests;
pub(crate) use held_as_cast::{MECHANIC as HELD_AS_CAST_MECHANIC, spell_body};
#[cfg(test)]
mod finished_vote_tests;
#[cfg(test)]
mod granted_trigger_tests;
mod graveyard_neighbor;
#[cfg(test)]
mod graveyard_take_tests;
mod group;
mod group_trigger;
#[cfg(test)]
mod group_trigger_tests;
mod guarded;
mod hand_choice;
pub(crate) mod hands;
mod held_dealer;
mod held_object_test;
mod held_target;
#[cfg(test)]
mod held_target_tests;
#[cfg(test)]
mod history3_tests;
mod individual_payment;
mod inspection;
pub(crate) mod inspection_filter;
mod join_forces;
#[cfg(test)]
mod joint_reveal_tests;
mod kept_number;
#[cfg(test)]
mod kept_values_tests;
mod keyword;
mod keyword_action;
#[cfg(test)]
mod keyword_actions_tests;
mod keyword_gaps;
mod kicker;
#[cfg(test)]
mod kicker_branch_tests;
#[cfg(test)]
mod kicker_tests;
mod land_animation;
#[cfg(test)]
mod later_reads_tests;
#[cfg(test)]
mod layers_tests;
mod leveler;
#[cfg(test)]
mod library3_tests;
#[cfg(test)]
mod library4_tests;
mod library_access;
#[cfg(test)]
mod library_choices_tests;
mod library_counts;
mod library_decisions;
#[cfg(test)]
mod library_looks_tests;
#[cfg(test)]
mod library_order_tests;
#[cfg(test)]
mod library_position_tests;
#[cfg(test)]
mod library_steps_tests;
mod library_top;
#[cfg(test)]
mod library_top_tests;
mod library_tops;
#[cfg(test)]
mod library_tops_tests;
mod library_transfer;
mod life_payment;
pub(crate) mod limits;
mod listed_choice;
#[cfg(test)]
mod loop_decisions_tests;
#[cfg(test)]
mod loop_draws_tests;
mod loop_flips;
#[cfg(test)]
mod loop_flips_tests;
mod loop_gather;
mod loop_offers;
#[cfg(test)]
mod loop_own_cards_tests;
mod loop_search;
mod loop_takers;
mod loop_unless;
mod loop_walks;
#[cfg(test)]
mod loops48_tests;
#[cfg(test)]
mod loops_tests;
pub(crate) mod mana;
#[cfg(test)]
mod mana3_tests;
#[cfg(test)]
mod mana_counter_tests;
#[cfg(test)]
mod mana_kind_tests;
#[cfg(test)]
mod mana_limits_tests;
#[cfg(test)]
mod mana_payment_tests;
#[cfg(test)]
mod mana_restriction_tests;
#[cfg(test)]
mod mana_spending_tests;
mod manifest;
#[cfg(test)]
mod matching_transition_tests;
mod mechanic;
mod mechanic_cast;
mod mechanic_ripple;
mod mechanic_scavenge;
mod mechanic_trigger;
#[cfg(test)]
mod mechanics45_tests;
#[cfg(test)]
mod mechanics47_tests;
mod meld;
mod mill_walk;
mod monstrosity_x;
#[cfg(test)]
mod move_counters_tests;
mod move_results;
#[cfg(test)]
mod move_results_tests;
mod moved_shuffle;
mod movement;
#[cfg(test)]
mod mutate_trigger_tests;
mod noted;
#[cfg(test)]
mod noted_mana_tests;
mod object_condition;
#[cfg(test)]
mod object_condition_tests;
mod object_domain;
mod object_history;
#[cfg(test)]
mod object_history_tests;
mod object_loop;
#[cfg(test)]
mod object_moments_tests;
#[cfg(test)]
mod object_operations_tests;
pub(crate) mod object_payments;
mod object_refs;
#[cfg(test)]
mod object_refs_tests;
#[cfg(test)]
mod object_rules_tests;
mod object_test;
mod object_visits;
mod objects;
#[cfg(test)]
mod offered_action_tests;
mod offered_copies;
mod offered_x;
mod offering;
#[cfg(test)]
mod offers_tests;
mod open_search;
mod opening_hand;
mod operation;
#[cfg(test)]
mod operations_tests;
mod ordered_visits;
mod other_members;
mod outside;
#[cfg(test)]
mod outside_tests;
#[cfg(test)]
mod overload_tests;
mod own_ability_mana;
mod paid;
pub(crate) mod pairing;
mod paradigm;
pub(crate) mod parity;
pub(crate) mod partner;
#[cfg(test)]
mod partner_tests;
#[cfg(test)]
mod payment_actions_tests;
mod payment_input;
#[cfg(test)]
mod payments_tests;
mod perpetual;
mod phase_in;
mod planar_deck;
#[cfg(test)]
mod planes34_tests;
mod player_action;
#[cfg(test)]
mod player_acts_tests;
mod player_batch_exile;
#[cfg(test)]
mod player_batches_tests;
mod player_count;
#[cfg(test)]
mod player_domains_tests;
#[cfg(test)]
mod player_event_tests;
#[cfg(test)]
mod player_events2_tests;
#[cfg(test)]
mod player_events_tests;
mod player_extreme;
mod player_facts;
mod player_link;
mod player_loop;
#[cfg(test)]
mod player_loop_tests;
#[cfg(test)]
mod player_loops2_tests;
#[cfg(test)]
mod player_loops_tests;
mod player_rule_lines;
#[cfg(test)]
mod player_rules_tests;
#[cfg(test)]
mod player_sets_tests;
mod player_types;
#[cfg(test)]
mod player_types_tests;
mod players;
#[cfg(test)]
mod players2_tests;
pub(crate) mod power_damage;
#[cfg(test)]
mod predicates51_tests;
pub(crate) mod public_choice;
pub(crate) mod rampage;
#[cfg(test)]
mod rampage_tests;
#[cfg(test)]
mod reads2_tests;
#[cfg(test)]
mod reads_tests;
mod reattach;
mod receipt;
mod receipt_value;
#[cfg(test)]
mod receipts48_tests;
mod recorded_moves;
#[cfg(test)]
mod recorded_selection_tests;
#[cfg(test)]
mod records39_tests;
#[cfg(test)]
mod records_tests;
mod references;
mod reflexive;
#[cfg(test)]
mod reflexive_tests;
mod repeat_process;
mod repeat_pump;
mod replacement;
#[cfg(test)]
mod replacement_bodies_tests;
#[cfg(test)]
mod resolution_card_payment_tests;
mod resolution_choice;
#[cfg(test)]
mod resolution_sacrifice_tests;
#[cfg(test)]
mod rest_acts_tests;
#[cfg(test)]
mod rest_reads_tests;
mod result_objects;
#[cfg(test)]
mod result_objects_tests;
mod retarget;
mod return_after;
mod reveal_until;
mod reversible_aura;
mod ring;
mod ring_bearer;
pub(crate) mod ring_emblem;
#[cfg(test)]
mod ring_tests;
pub(crate) mod role;
mod rule_change;
mod rule_number;
#[cfg(test)]
mod sacrifice_count_tests;
mod sacrifice_described;
pub(crate) mod sacrifice_pair;
mod saga;
#[cfg(test)]
mod scenario_faults3_tests;
mod scoped;
mod search;
mod search_quality;
#[cfg(test)]
mod second_effect_tests;
mod secret_choice;
mod secret_number;
pub(crate) mod selected_move;
#[cfg(test)]
mod selections_tests;
mod sequence;
#[cfg(test)]
mod sequence_sacrifice_tests;
#[cfg(test)]
mod sequences_tests;
#[cfg(test)]
mod sets57_tests;
#[cfg(test)]
mod sets58_tests;
#[cfg(test)]
mod sets59_tests;
#[cfg(test)]
mod sets60_tests;
#[cfg(test)]
mod sets61_tests;
#[cfg(test)]
mod sets62_tests;
#[cfg(test)]
mod sets63_tests;
#[cfg(test)]
mod sets64_tests;
#[cfg(test)]
mod sets65_tests;
#[cfg(test)]
mod sets66_tests;
#[cfg(test)]
mod sets67_tests;
#[cfg(test)]
mod shared_filters_tests;
pub(crate) mod shared_objects;
pub(crate) mod siege;
mod specialize;
#[cfg(test)]
mod spell_cost_tests;
mod spell_rule_effect;
mod spell_self;
pub(crate) mod spell_tail;
mod spell_terms;
mod spell_trigger_grant;
pub(crate) mod spell_union;
pub(crate) mod spent_mana;
#[cfg(test)]
mod splice_tests;
#[cfg(test)]
mod stack_copies_tests;
mod stack_sweep;
pub(crate) mod stack_target;
mod staged_actions;
mod staged_choice;
#[cfg(test)]
mod state_atoms_tests;
mod static_ability;
mod static_mirror;
mod static_spell_grant;
#[cfg(test)]
mod statics_tests;
pub(crate) mod station;
mod subtype_change;
#[cfg(test)]
mod subtype_change_tests;
#[cfg(test)]
mod tail_acts_tests;
mod take;
mod target_bound;
mod target_chooser;
mod target_count_announced;
mod target_count_gap;
mod target_division;
mod target_groups;
mod target_offers;
mod target_pair;
mod target_player;
mod target_relations;
mod targeted_players;
pub(crate) mod targets;
#[cfg(test)]
mod targets3_tests;
#[cfg(test)]
mod temporary_grants_tests;
mod temporary_requirement;
#[cfg(test)]
mod tests_tests;
mod together;
#[cfg(test)]
mod token_copy_tests;
mod token_receipt;
mod tokens;
#[cfg(test)]
mod tokens_tests;
mod transition;
mod trigger;
mod trigger_rule;
#[cfg(test)]
mod trigger_rule_tests;
pub(crate) mod turn_history;
#[cfg(test)]
mod turn_history_tests;
mod turned_face_up;
mod union_sets;
mod untap_share;
pub(crate) mod values;
mod visit_unpaid;
pub(crate) mod vocabulary;
pub(crate) mod voting;
mod voting_choices;
#[cfg(test)]
mod whole_visits_tests;

use oracle_ir_grammar::model::ir;

pub use activation::NodeActivation;
use context::Lowering;
pub use context::{NodeCapability, NodePath, NodeRefusal, PathStep};
pub use frame::{
    CastingForm, NodeAbility, NodeActivated, NodeBody, NodeMode, NodeModes, NodeTriggered,
};
pub use group::{GroupKind, NodeGroup, NodePart, PartRole};
pub use keyword::NodeKeyword;
pub use mechanic_cast::NodeDeclaration;
pub use replacement::NodeReplacement;
pub use static_ability::NodeStatic;
pub use trigger::NodeTrigger;

/// The spell program of an ability that the IR states. A test of another crate
/// uses it for instructions that the grammar reads from no card text.
#[doc(hidden)]
#[must_use]
pub fn spell_program_from_ir(ability: serde_json::Value) -> Option<vizier_rules::Program> {
    let ability: ir::Ability = serde_json::from_value(ability).ok()?;
    let node = frame::lower_ability(&mut Lowering::default(), &ability).ok()?;
    let NodeAbility::Spell(body) = node else {
        return None;
    };
    Some(body.program)
}

/// The card-level branch taken by the compiler, independent of whether
/// any programs were emitted or the catalog eventually admitted them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "path", content = "reason", rename_all = "snake_case")]
pub enum CompilePath {
    /// Source validation or reading failed before selecting a compiler.
    Unselected,
    Node,
    Dungeon,
}

/// The first reason the node card compiler refused the complete card.
/// The ability audit gives the individual refusals for `Ability`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceRefusal {
    Layout,
    EmptyFace,
    ReminderText,
    Ability,
    Enchant,
    Declaration,
    /// A cost that the payer chooses between stands beside a kicker.
    KickerAlternative,
    /// The face prints two kicker costs, and a face holds one (rule 702.33b).
    SecondKickerCost,
    /// A keyword gives one paragraph of the spell two forms. No owner joins
    /// another spell paragraph into both forms.
    SpellBesideCostBranch,
    /// An alternative or optional cost stands beside X. The engine
    /// announces X from the mana cost of the face (rule 107.3).
    VariableBesideCostBranch,
    /// The engine links the returned cards to the one target that an entry
    /// trigger or a paid activation exiles (rule 607.2a).
    LinkedExile,
    DisplayEngine,
    Attribution,
    GrantedText,
    KeywordContinuation,
    KeywordPrefix,
    SharedCastingLine,
    MissingLine,
    PrintedLine,
    UnconsumedText,
}

/// The node lowering result of one printed ability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbilityAudit {
    /// The source face index.
    pub face: usize,
    /// The ability index on that face.
    pub ordinal: usize,
    /// Every refusing node. Empty when node lowering admits the ability.
    pub refusals: Vec<NodeRefusal>,
    /// The lowered ability when node lowering admits it.
    pub lowered: Option<NodeAbility>,
}

impl AbilityAudit {
    #[must_use]
    pub fn admitted(&self) -> bool {
        self.refusals.is_empty()
    }
}

/// A card whose faces the node audit cannot read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeAuditError(pub String);

impl std::fmt::Display for NodeAuditError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for NodeAuditError {}

/// The runtime keyword of an Oracle keyword, or `None` when a marker alone
/// does not give the keyword.
pub(crate) fn granted_keyword(keyword: &ir::Keyword) -> Option<crate::GrantedKeyword> {
    keyword::marker(&mut Lowering::default(), keyword).ok()
}

/// Lower one printed ability of a card, or name every node that refuses
/// it. `card` holds the card's abilities, which name the type an Aura
/// enchants.
///
/// # Errors
/// Returns every refusing node beneath the ability.
pub fn lower(
    ordinal: usize,
    ability: &ir::Ability,
    card: &[ir::Ability],
) -> Result<NodeAbility, Vec<NodeRefusal>> {
    let mut lowering = Lowering::default();
    lowering.host = static_ability::enchant_host(card);
    lowering.enchanted_controller = static_ability::enchanted_controller(card);
    lowering.repeated_casualty = mechanic_trigger::repeats_casualty(card);
    lowering.spliced = mechanic_cast::splices(card);
    lowering.optional_object_cost = mechanic_trigger::takes_optional_object(card);
    lowering.emerge = mechanic_cast::emerge_declaration(card);
    lowering.kicker_costs = kicker::printed_costs(card);
    lowering.alternative_cost = kicker::printed_alternative(card);
    lowering.casting_input = payment_input::PaidObject::casting(ordinal, card);
    lowering.entry_value = replacement::entry_value(card);
    lowering.saga = saga::scope(ability, card);
    lower_with(lowering, ordinal, ability, &mut LinkInputs::default(), None)
}

/// Lower one printed ability of a card with the card's characteristics: an
/// Equipment's static abilities name the creature it is attached to (rule
/// 301.5), and a creature's name the creature itself.
///
/// # Errors
/// Returns every refusing node beneath the ability.
pub fn lower_in(
    ordinal: usize,
    ability: &ir::Ability,
    card: &ir::Card,
) -> Result<NodeAbility, Vec<NodeRefusal>> {
    lower_printed(
        ordinal,
        ability,
        card,
        None,
        None,
        &mut LinkInputs::default(),
    )
}

pub(crate) use tokens::token_links::TokenLinks;

/// Cold inputs accumulated across successfully lowered abilities of one face.
#[derive(Clone, Default)]
pub(crate) struct LinkInputs {
    pub(crate) remembered_player: player_link::Face,
    freerunning_x_costs: usize,
    casting_costs: Vec<(u32, Vec<crate::AdditionalCostSpec>)>,
    pub(crate) forest_definitions: Vec<(usize, conditional_stats::ForestDefinition)>,
    meld: Option<(String, String)>,
    pub(crate) crafted_materials: bool,
    pub(crate) number_entries: usize,
    pub(crate) number_reader: bool,
    pub(crate) global_colors: Vec<(usize, chosen_color::Fact)>,
    pub(crate) exile: linked_exile::Face,
    pub card_names: std::collections::BTreeSet<String>,
    pub token_links: TokenLinks,
    /// The counter tags that abilities of the face mark lands with, and
    /// those whose marked lands a cleanup of the face reads.
    marked_lands: Vec<i64>,
    land_cleanups: Vec<i64>,
}

impl LinkInputs {
    /// Facts that the face's declarations state, before any ability lowers.
    pub(crate) fn read_face(&mut self, abilities: &[ir::Ability]) {
        self.exile
            .note_unrecorded_writer(abilities.iter().any(exile_record::unrecorded_writer));
    }

    pub(crate) fn number_binding_complete(&self) -> bool {
        !self.number_reader || self.number_entries == 1
    }

    /// Only the marking action records a marked land. A cleanup with no such
    /// action for its counter would find no land.
    pub(crate) fn land_marks_complete(&self) -> bool {
        self.land_cleanups
            .iter()
            .all(|counter| self.marked_lands.contains(counter))
    }

    fn record_land_marks(&mut self, ability: &NodeAbility) {
        use vizier_rules::{ActionKind, Operation};
        let program = if let NodeAbility::Activated(activated) = ability {
            &activated.body.program
        } else if let NodeAbility::Triggered(triggered) = ability {
            &triggered.body.program
        } else {
            return;
        };
        for operation in &program.operations {
            let Operation::ApplyAction { kind, inputs, .. } = operation else {
                continue;
            };
            let (list, position) = if *kind == ActionKind::MarkLandWithCounteredBasicLandType {
                (&mut self.marked_lands, 1)
            } else if *kind == ActionKind::CreateMarkedLandCounterCleanup {
                (&mut self.land_cleanups, 0)
            } else {
                continue;
            };
            let counter = inputs.get(position);
            list.extend(program.operations.iter().find_map(|constant| {
                if let Operation::ConstInt { out, value } = constant
                    && Some(out) == counter
                {
                    Some(*value)
                } else {
                    None
                }
            }));
        }
    }
}

pub(crate) fn lower_printed<'a>(
    ordinal: usize,
    ability: &ir::Ability,
    card: &ir::Card,
    ruleset: Option<&'a vizier_rules::Ruleset>,
    display: Option<&'a dyn Fn() -> Option<&'a crate::SourceDisplay>>,
    links: &mut LinkInputs,
) -> Result<NodeAbility, Vec<NodeRefusal>> {
    let mut lowering = Lowering::default();
    lowering.placement = chosen_color::placement(ability);
    lowering.display = display;
    lowering.ruleset = ruleset;
    lowering.spell_name = matches!(ability, ir::Ability::Spell { .. }).then(|| card.name.clone());
    // The definition of a face holds a printed number (rule 306.5b). The first
    // ability carries the refusal of the whole face.
    if ordinal == 0
        && let Some(loyalty) = &card.characteristics.loyalty
        && !matches!(loyalty, ir::Expr::Constant(_) | ir::Expr::AnnouncedX)
    {
        lowering.refuse(
            "Expr",
            loyalty,
            NodeCapability::Engine("starting loyalty that the cast announces"),
        );
    }
    lowering.mana_x = card.characteristics.mana_cost.as_ref().is_some_and(|cost| {
        cost.iter()
            .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
    });
    lowering.spell_x = lowering.mana_x || cost_x::binds_spell(ordinal, &card.abilities);
    lowering.paid_x = paid_x::binds(ordinal, &card.abilities);
    // A later text reads the counted number as X, which an {X} of the mana
    // cost already states.
    lowering.counted_part =
        counted_cost::CountedPart::casting(ordinal, &card.abilities).filter(|_| !lowering.mana_x);
    lowering.host = static_ability::card_host(card);
    lowering.enchanted_controller = static_ability::enchanted_controller(&card.abilities);
    lowering.enchanted_land = aura_return::enchanted_land(&card.abilities);
    lowering.repeated_casualty = mechanic_trigger::repeats_casualty(&card.abilities);
    lowering.spliced = mechanic_cast::splices(&card.abilities);
    lowering.optional_object_cost = mechanic_trigger::takes_optional_object(&card.abilities);
    lowering.emerge = mechanic_cast::emerge_declaration(&card.abilities);
    lowering.kicker_costs = kicker::printed_costs(&card.abilities);
    lowering.multikicker = kicker::multikicker(&card.abilities);
    lowering.alternative_cost = kicker::printed_alternative(&card.abilities);
    lowering.casting_input = payment_input::PaidObject::casting(ordinal, &card.abilities);
    if matches!(ability, ir::Ability::Spell { .. })
        && let [(declaration, costs)] = links.casting_costs.as_slice()
        && matches!(costs.as_slice(), [crate::AdditionalCostSpec::Exile(
            crate::TargetSpecPredicate::SourceControllerPermanentTypes(types)
        )] if types == &[crate::PermanentType::Creature])
    {
        lowering.casting_input = Some(payment_input::PaidObject::CastingExileCreature(
            *declaration,
        ));
    }
    lowering.entry_value = replacement::entry_value(&card.abilities)
        .or_else(|| replacement::name_chosen_on_entering(&card.abilities));
    if lowering.entry_value.is_none() {
        let binding = chosen::LastPlayer::binding(ordinal, &card.abilities);
        if binding == chosen::LastPlayer::Writer
            || lowering.placement == chosen_color::Placement::DirectStatic
        {
            lowering.last_player = binding;
        }
    }
    lowering.saga = saga::scope(ability, &card.abilities);
    lowering.source_creature = card.characteristics.card_types.iter().any(|kind| {
        matches!(
            kind,
            oracle_ir_grammar::model::mtg_types::CardType::Creature
        )
    });
    lowering.source_has_power = card.characteristics.power_toughness.is_some();
    lowering.starting_intensity = intensity::starting(&card.abilities);
    lowering.printed_land_type = card
        .characteristics
        .subtypes
        .iter()
        .filter_map(vocabulary::permanent_subtype_name)
        .any(|name| {
            vizier_content_magic::noncreature_subtype_card_type(name)
                == Some(crate::PermanentType::Land)
        });
    lowering.single_spell_target = card.abilities.iter().any(|part| {
        matches!(part, ir::Ability::Spell { announcement, .. }
            if announcement.modes.is_none()
                && matches!(announcement.targets.as_slice(), [target]
                    if matches!(&target.count, ir::Count::Exactly(ir::Expr::Constant(1)))))
    });
    lowering.printed_face = Some(context::PrintedFace {
        name: card.name.clone(),
        modal_spell: card.abilities.iter().any(context::modal_spell),
        optional_cost: cast_facts::optional_cost(&card.abilities),
        card_types: card.characteristics.card_types.clone(),
        reveals_top: card.abilities.iter().any(context::reveals_top),
        entry: context::EntryTakes {
            other_than_creatures: card
                .abilities
                .iter()
                .any(context::devours_other_than_creatures),
            creature_devour: scoped::creature_devour_face(&card.abilities),
            forests: card.abilities.iter().any(context::sacrifices_forests),
        },
    });
    // The printed diagram numbers rooms in source order. An entry
    // restriction is metadata and does not occupy a room.
    let room = if matches!(ability, ir::Ability::DungeonRoom { .. })
        && matches!(
            card.characteristics.card_types.as_slice(),
            [oracle_ir_grammar::model::mtg_types::CardType::Dungeon]
        ) {
        let first = usize::from(matches!(
            card.abilities.first(),
            Some(ir::Ability::Unique(ir::UniqueAbility::VentureOnlyByName))
        ));
        ordinal
            .checked_sub(first)
            .and_then(|n| u16::try_from(n).ok())
            .and_then(|n| n.checked_add(1))
            .map(vizier_content_magic::dungeon::DungeonRoomId)
    } else {
        None
    };
    lower_with(lowering, ordinal, ability, links, room)
}

/// A normalized diagram may supply room IDs independently of source order.
pub(crate) fn lower_room(
    ordinal: usize,
    room: vizier_content_magic::dungeon::DungeonRoomId,
    ability: &ir::Ability,
    ruleset: Option<&vizier_rules::Ruleset>,
    links: &mut LinkInputs,
) -> Result<NodeAbility, Vec<NodeRefusal>> {
    let mut lowering = Lowering::default();
    lowering.ruleset = ruleset;
    lower_with(lowering, ordinal, ability, links, Some(room))
}

fn lower_with(
    mut lowering: Lowering,
    ordinal: usize,
    ability: &ir::Ability,
    links: &mut LinkInputs,
    room: Option<vizier_content_magic::dungeon::DungeonRoomId>,
) -> Result<NodeAbility, Vec<NodeRefusal>> {
    lowering.freerunning_x_costs = links.freerunning_x_costs;
    lowering.exile = links.exile.at(ordinal);
    let lowered = lowering.at(PathStep::Field("abilities"), |lowering| {
        lowering.at(PathStep::Index(ordinal), |lowering| match room {
            Some(room) => frame::lower_room(lowering, room, ability),
            None => frame::lower_ability(lowering, ability),
        })
    });
    let lowered =
        lowered.and_then(|node| continuous::check_grant_links(&mut lowering, ability, node));
    if let Some(stage) = lowering.meld.take() {
        if let meld::Stage::Complete {
            partner,
            result,
            attacking,
        } = stage
            && (!attacking || meld::attack_event(lowered.as_ref().ok()))
            && links.meld.is_none()
        {
            links.meld = Some((partner, result));
        } else {
            lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("meld outside the fixed exile-and-meld program"),
            );
        }
    }
    let forest_definition = lowering.forest_definition.take();
    if forest_definition.is_some() && !matches!(ability, ir::Ability::Conditional { .. }) {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Binding("nested combat characteristic"),
        );
    }

    if let Some(role) = lowering.player_link
        && let Ok(node) = &lowered
        && !links.remembered_player.bind(node, role)
    {
        lowering.refuse(
            "Ability",
            ability,
            context::NodeCapability::Binding("ambiguous or misplaced player link"),
        );
    }
    let names = std::mem::take(&mut lowering.card_names);
    let token_links = std::mem::take(&mut lowering.token_links);
    let exile = lowering.exile;
    let crafted_materials = lowering.crafted_materials.is_some();
    let global_color = lowering.global_color.take();
    let number_entry = lowering.stored_number.entry;
    let number_reader = lowering.stored_number.reader;
    let refusals = lowering.into_refusals();
    match lowered {
        Ok(ability) if refusals.is_empty() => {
            if let NodeAbility::Group(group) = &ability
                && let Some(NodeDeclaration::AdditionalCosts(costs)) = &group.declaration
                && let Ok(declaration) = u32::try_from(ordinal)
            {
                links.casting_costs.push((declaration, costs.clone()));
            }
            if let NodeAbility::Group(group) = &ability
                && let Some(NodeDeclaration::Freerunning(cost, _)) = &group.declaration
                && cost
                    .symbols
                    .iter()
                    .any(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
            {
                links.freerunning_x_costs += 1;
            }
            if let Err(detail) = links.token_links.merge(token_links) {
                let mut collision = Lowering::default();
                collision.refuse("Ability", &ordinal, context::NodeCapability::Slot(detail));
                return Err(collision.into_refusals());
            }
            if let Some(definition) = forest_definition {
                links.forest_definitions.push((ordinal, definition));
            }
            links.exile = exile;
            links.crafted_materials |= crafted_materials;
            if let Some(fact) = global_color {
                links.global_colors.push((ordinal, fact));
            }
            links.number_entries += usize::from(number_entry);
            links.number_reader |= number_reader;
            links.card_names.extend(names);
            links.record_land_marks(&ability);
            Ok(ability)
        }
        Ok(_) | Err(_) => Err(refusals),
    }
}

/// Run node lowering over every ability of one face.
#[must_use]
pub fn audit_face(face: usize, card: &ir::Card) -> Vec<AbilityAudit> {
    card.abilities
        .iter()
        .enumerate()
        .map(|(ordinal, ability)| {
            let (lowered, refusals) = match lower_in(ordinal, ability, card) {
                Ok(lowered) => (Some(lowered), Vec::new()),
                Err(refusals) => (None, refusals),
            };
            AbilityAudit {
                face,
                ordinal,
                refusals,
                lowered,
            }
        })
        .collect()
}

mod aura_group;
mod entry_exile;
#[cfg(test)]
mod entry_exile_tests;
#[cfg(test)]
mod life_replacement_tests;
#[cfg(test)]
mod mechanic_tests;
#[cfg(test)]
mod mechanic_trigger_tests;
#[cfg(test)]
mod mechanics3_tests;
#[cfg(test)]
mod player_rule_tests;
#[cfg(test)]
mod point_replacement_tests;
#[cfg(test)]
mod prevention_tests;
#[cfg(test)]
mod prohibit_tests;
#[cfg(test)]
mod redirection_tests;
#[cfg(test)]
mod replacement_redirection_tests;
#[cfg(test)]
mod replacement_tests;
#[cfg(test)]
mod replacements2_tests;
#[cfg(test)]
mod replacements3_tests;
#[cfg(test)]
mod replacements_tests;
#[cfg(test)]
mod rule_changes_tests;
mod subgame;
#[cfg(test)]
mod supplemental_tests;
#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
mod attachment_tests;
#[cfg(test)]
mod attachments_tests;
#[cfg(test)]
mod become_copy_tests;
#[cfg(test)]
pub(crate) mod bindings_tests;
#[cfg(test)]
mod casting_tests;
#[cfg(test)]
mod graveyard_successor_tests;
#[cfg(test)]
mod open_moves_tests;
#[cfg(test)]
mod rules_tests;
#[cfg(test)]
mod scoped_tests;
#[cfg(test)]
mod self_cost_condition_tests;
#[cfg(test)]
mod sequence_tests;

#[cfg(test)]
mod granted_abilities_tests;
#[cfg(test)]
mod keyword_grants_tests;
#[cfg(test)]
mod keyword_tests;
#[cfg(test)]
mod keywords4_tests;
#[cfg(test)]
mod protection_tests;
#[cfg(test)]
mod values44_tests;
#[cfg(test)]
mod values80_tests;

#[cfg(test)]
mod catalog_repair_tests;
#[cfg(test)]
mod components_tests;
#[cfg(test)]
mod faces_tests;
#[cfg(test)]
mod land_tests;
#[cfg(test)]
mod readers_tests;

#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod remove_counters_tests;
#[cfg(test)]
mod returned_card_tests;

#[cfg(test)]
mod bridge_tests;
#[cfg(test)]
mod return_after_tests;
mod scan;
#[cfg(test)]
mod scavenge_tests;
#[cfg(test)]
mod search_quality_tests;
#[cfg(test)]
mod search_selected_tests;
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod sequence_search_tests;

#[cfg(test)]
mod sequence_decisions_tests;

#[cfg(test)]
mod entry_tests;

#[cfg(test)]
mod entry_payment_tests;

#[cfg(test)]
mod battlefield_entry_tests;

#[cfg(test)]
mod addcost_tests;

#[cfg(test)]
mod selectors_tests;
#[cfg(test)]
mod set_algebra_tests;

#[cfg(test)]
mod object_set_tests;

#[cfg(test)]
mod object_sets_tests;

#[cfg(test)]
mod disclosure_tests;

#[cfg(test)]
mod explore_lki_tests;

#[cfg(test)]
mod grants34_tests;
#[cfg(test)]
mod parts46_tests;

#[cfg(test)]
mod grants3_tests;

#[cfg(test)]
mod source_binding_tests;

#[cfg(test)]
mod source_tapped_tests;

#[cfg(test)]
mod source_zone_tests;

#[cfg(test)]
mod attached_condition_tests;

#[cfg(test)]
mod permission_tests;

#[cfg(test)]
mod play_permission_tests;

#[cfg(test)]
mod play_permissions_tests;
#[cfg(test)]
mod play_rules_tests;

#[cfg(test)]
mod conditional_rule_tests;

#[cfg(test)]
mod cost_parts2_tests;
#[cfg(test)]
mod cost_parts_tests;
#[cfg(test)]
mod costs3_tests;
#[cfg(test)]
mod created_tokens_tests;
#[cfg(test)]
mod event_history_tests;
#[cfg(test)]
mod facts_tests;
#[cfg(test)]
mod lethal_power_tests;
#[cfg(test)]
#[path = "limits_tests.rs"]
mod limits_tests;
#[cfg(test)]
mod live_conditions_tests;
#[cfg(test)]
mod perms53_tests;
#[cfg(test)]
mod perms55_tests;
#[cfg(test)]
mod player_condition_tests;
#[cfg(test)]
mod player_facts_tests;
#[cfg(test)]
mod rules53_tests;
#[cfg(test)]
mod rules54_tests;
#[cfg(test)]
mod rules55_tests;
#[cfg(test)]
mod rules56_tests;
#[cfg(test)]
mod rules57_tests;
#[cfg(test)]
mod rules58_tests;
#[cfg(test)]
mod rules59_tests;
#[cfg(test)]
mod rules60_tests;
#[cfg(test)]
mod rules62_tests;
#[cfg(test)]
mod static_condition_tests;
#[cfg(test)]
mod static_count_tests;
#[cfg(test)]
mod static_guard_tests;
#[cfg(test)]
mod static_rules_tests;

#[cfg(test)]
#[path = "activation_window_tests.rs"]
mod activation_window_tests;

#[cfg(test)]
mod attacking_condition_tests;

#[cfg(test)]
mod suspend_tests;

#[cfg(test)]
mod trigger_damage_event_tests;

mod characteristic;

#[cfg(test)]
mod characteristic_tests;

#[cfg(test)]
mod changeling_tests;

#[cfg(test)]
mod multiple_static_keywords_tests;

#[cfg(test)]
mod movement_mana_tests;

#[cfg(test)]
mod attached_control_tests;

#[cfg(test)]
mod chaos_control_tests;

mod intensity;
#[cfg(test)]
mod owner_evasion_tests;
#[cfg(test)]
mod tail_reads_tests;
#[cfg(test)]
mod tap_cost_tests;
#[cfg(test)]
mod timed_rules_tests;
#[cfg(test)]
mod timed_sets_tests;
#[cfg(test)]
mod values_tests;
#[cfg(test)]
mod votes_piles_tests;
#[cfg(test)]
mod zone_choice_tests;
#[cfg(test)]
mod zone_costs_tests;
mod zone_groups;
#[cfg(test)]
mod zone_groups_tests;

mod linked_payment;

mod command_zone;

#[cfg(test)]
mod events49_tests;
#[cfg(test)]
mod events53_tests;
#[cfg(test)]
mod events54_tests;
#[cfg(test)]
mod events55_tests;
#[cfg(test)]
mod events56_tests;
#[cfg(test)]
mod events57_tests;
#[cfg(test)]
mod events58_tests;
#[cfg(test)]
mod events59_tests;
#[cfg(test)]
mod events60_tests;
#[cfg(test)]
mod events61_tests;
#[cfg(test)]
mod events62_tests;
#[cfg(test)]
mod events63_tests;
#[cfg(test)]
mod events64_tests;
#[cfg(test)]
mod forms43_tests;
#[cfg(test)]
mod moves53_tests;
mod planar_rules;
mod prior_casts;
#[cfg(test)]
mod rules51_tests;
#[cfg(test)]
mod scenario_faults2_tests;
#[cfg(test)]
#[path = "scenario-faults_tests.rs"]
mod scenario_faults_tests;
#[cfg(test)]
mod sets52_tests;
#[cfg(test)]
mod sets53_tests;
#[cfg(test)]
mod sets54_tests;
#[cfg(test)]
mod sets55_tests;
#[cfg(test)]
mod sets56_tests;

#[cfg(test)]
mod conformity_tests;

#[cfg(test)]
mod heliod_modal_catalog_tests;

#[cfg(test)]
mod woods_reveal_tests;

#[cfg(test)]
mod wonderscape_sage_tests;

#[cfg(test)]
mod equipment_created_tests;
