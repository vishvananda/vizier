//! Canonical runtime card definitions, artifact codec, and rules-text rendering.

pub mod attached_creature_return;
pub mod attached_trigger_programs;
pub mod attached_type_grant;
pub mod attached_upkeep_object_return;
mod card_types;
mod casting_grant;
pub use card_types::DeckCardType;
/// The capture that marks a mana production change of every nonbasic land, of
/// any player, among the changes that name no land type.
pub const NONBASIC_LAND_MANA_MARKER_CAPTURE: u16 = 8;
pub mod chosen_color_mana_choice;
mod chosen_mana_reward;
pub use chosen_mana_reward::chosen_mana_recipient;
pub mod chosen_color_protection;
pub mod chosen_colors;
pub mod chosen_creature_type;
pub use casting_grant::GrantedCasting;
mod chosen_type_pump_program;
mod combat_counter_untap_program;
mod commander_rules;
pub mod keyword_family;
pub use commander_rules::{
    CommanderAllowance, CommanderCardGroup, CommanderCharacter, CommanderPairing,
};
mod retarget_rule;
mod snow_mana_bonus;
pub use retarget_rule::{RetargetChange, RetargetControl, RetargetRule};
mod stack_object_target;
mod target_relation;
pub use snow_mana_bonus::SnowManaBonus;
pub use stack_object_target::{SoleTarget, StackController, StackKinds, StackObjectTarget};
pub use target_relation::{TargetLimit, TargetRelation, TargetTotal};
pub mod aura_reanimation;
mod caster_damage_program;
pub mod damage_history_return;
pub mod damage_regeneration_program;
pub mod delayed_aura_return;
pub use chosen_type_pump_program::chosen_type_pump_program;
pub use combat_counter_untap_program::combat_counter_untap_program;
mod ability_contract;
mod ability_equivalence;
pub use ability_contract::trigger_controller_parameter;
pub mod completed_vote;
pub mod event_members;
mod exile_record;
pub use exile_record::{reads_exile_record, targets_read_exile_record};
mod event_values;
pub use ability_equivalence::equivalent_counter_payment_trigger;
pub use event_values::{
    EVENT_AMOUNT_CAPTURE, EVENT_DEALER_CAPTURE, EVENT_OBJECT_CAPTURE, EVENT_PLAYER_CAPTURE,
    EventRole, StoredEventValues, event_parameter, names_role, reads_damaged_only,
    reads_event_player_only, reads_event_values, stored_event_values, stores_player_on_request,
    tag_event_parameter,
};
mod attached_return_program;
pub use attached_return_program::attached_owner_hand_return_program;
mod activated_shape;
pub mod adapt_program;
mod annihilator;
pub mod annihilator_control_program;
pub mod attached_land_animation;
pub mod attached_shared_type_return;
pub mod attached_source_return;
pub mod devour_count;
pub mod granting_object;
pub mod granting_object_controller;
pub mod nontoken_death_filter;
pub mod optional_basic_land_search;
pub mod optional_draw_program;
pub mod optional_equipment_attachment;
pub mod optional_token_program;
pub mod unblocked_assignment_and_discard;
pub mod unleash;
pub mod zone_change_return;
pub use annihilator::annihilator_amount;
mod artifact;
mod attached_creation;
pub mod attached_player_trigger_programs;
#[cfg(test)]
mod test_packs;
pub use attached_creation::decode_attached_creation_reflexive;
mod blight;
mod bushido_amount;
pub use bushido_amount::{BushidoAmount, BushidoAmountError};
mod capture_alias;
mod captured_set_exile;
mod casting_form_ability;
pub use casting_form_ability::casting_form_ability;
pub mod captured_set_sacrifice;
pub mod continuous_group;
pub mod crafted_attacker_program;
pub mod created_departure;
pub mod delayed_arrivals;
pub mod discarded_card_exile;
pub mod radiance_program;
pub mod read_ahead;
pub mod riot;
pub mod scheduled_count;
/// The last-known battlefield object of the creating trigger's event
/// passed to a scheduled ability (rules 603.7c, 603.10a and 608.2h).
pub const SCHEDULED_PREDECESSOR_CAPTURE: u16 = 65_395;
pub mod scheduled_exile_return;
pub mod selected_sacrifice;
pub mod simultaneous_sacrifice;
pub mod suspect_program;
pub mod tribute;
pub use captured_set_exile::{
    captured_exile_set_return_to_battlefield_program, captured_set_destroy_program,
    captured_set_exile_program, captured_set_exile_unless_blessed_program,
    captured_set_exile_unless_source_ring_bearer_program, is_captured_set_destroy,
    is_captured_set_exile_unless_blessed, is_captured_set_exile_unless_source_ring_bearer,
    selected_owned_nonland_exile_return_program,
};
mod card_identity;
mod emblem;
pub mod named_conjure;
pub use emblem::{
    contains_only_official_and_embedded_definitions, embedded_emblem_identity, emblem_ability_face,
    emblem_cost_modifier_supported, guarded_emblem_rule_supported, is_ring_emblem,
    ring_emblem_identity,
};
mod card_name_filter;
mod card_name_hash;
mod card_name_shapes;
mod card_self_reference;
pub use card_self_reference::short_card_name;
mod card_shape;
mod card_shape_draw;
mod card_shape_enters_pump;
pub mod catalog_closure;
mod catalog_extension;
mod catalog_indexes;
mod catalog_table;
mod program_table;
mod release_flags;
pub use release_flags::{
    ReleaseFlags, any_operation, changes_control, counts_own_resolutions, observes_departure,
    works_only_in_graveyard,
};
pub mod token_lifecycle_program;
pub use catalog_table::{CatalogTable, CatalogTableError, Indices as CatalogTableIndices};
pub use program_table::ProgramTable;
pub mod bound_inspection_filter;
pub mod bound_library_choice;
pub mod bound_library_inspection;
pub mod bound_library_move;
pub mod bound_library_remainder;
pub mod bound_library_search;
pub mod casualty;
pub mod champion_program;
mod characteristic_count;
#[cfg(test)]
#[path = "characteristic_source_graveyard_tests.rs"]
mod characteristic_source_graveyard_tests;
pub mod chosen_attacking_program;
pub mod chroma_reveal;
pub mod cipher_program;
mod companion;
pub mod mana_symbol_count;
pub use companion::{CompanionCondition, companion_program, decode_companion};
mod attached_damage_redirection;
pub mod combat_destruction_followup;
mod compiler_draw_replacement;
pub mod convert_adapt_program;
pub mod convert_program;
pub mod counter_adjustment;
pub mod counter_distribution;
pub mod counter_mana_convert_program;
mod counter_move;
mod counter_payment;
mod coverage;
pub mod craft;
mod creature_subtypes;
mod defined_characteristics;
pub use defined_characteristics::{
    apply_defined_characteristics, apply_defined_colors, apply_defined_subtypes,
    defined_characteristics,
};
mod cycling_shape;
mod definition_index;
pub mod delayed_damage_life_gain;
mod discover;
mod dredge;
pub mod linked_exile_schedule;
pub mod next_spell_copy;
pub mod ordered_gift_phase_program;
mod remove_all_counters;
pub use discover::{
    discover_limit, is_computed_discover_program, is_discover_procedure, is_staged_discover_program,
};
mod discard_followup;
pub mod dungeon;
pub mod optional_discard_followup;
use dungeon::catalog as dungeon_catalog;
pub mod controller_creature_power_condition;
mod dethrone;
pub mod energy_cast;
mod equip_shape;
mod evolve;
pub mod player_counter_payment;
pub use source_object_condition::{ignores_source_object, tests_source_object};
pub use static_guard_program::{
    asked_only_at_declaration, asks_guard_where_read, counts_for_modifier,
    counts_for_power_toughness, guards_declared_rule, guards_static_ability,
    reads_before_type_layer, reads_only,
};
pub mod escaped_entry_condition;
mod source_object_condition;
mod static_grant_rule;
pub use static_grant_rule::{
    applies_from_a_grant, changes_types, removes_abilities_in_type_layer,
    starts_before_ability_layer,
};
pub mod source_toughness_condition;
pub use dethrone::is_dethrone_keyword;
mod exalted;
mod expansion_code;
pub mod exploit;
pub mod fabricate_program;
pub mod filtered_source_damage;
pub mod flanking;
pub mod graveyard_count_program;
mod hash;
mod hideaway_program;
mod increment;
pub mod mass_damage_program;
pub mod opponent_control_program;
pub mod ordered_counter_doubling;
pub mod paid_creature_damage_draw;
pub mod paradox_program;
pub mod upkeep_opponent_control_program;
pub use hideaway_program::decode_hideaway;
pub mod attached_token_copy_program;
mod cast_fact;
mod kicker_cost;
mod replicate_cost;
mod squad_cost;
pub mod squad_program;
pub use replicate_cost::ReplicateCost;
pub use squad_cost::SquadCost;
pub mod bounded_player_draws;
pub mod counted_reveal;
pub mod inspection;
pub mod kinship;
pub mod land_entry_return;
mod learn;
pub mod library_mill_walk;
pub mod public_library_piles;
pub mod public_object_selection;
mod recruit;
pub use recruit::recruit_program;
pub mod aura_reattachment;
pub mod aura_reincarnation;
pub mod licid;
pub use cast_fact::{ArrivalZone, CastCostKind, CastFact, CastOrigin, CastOriginOwner, CastTest};
pub use kicker_cost::KickerCost;
pub mod endure_program;
mod enlist;
mod life_fraction;
pub mod linked_target_exile_program;
mod mana;
mod mana_next_untap;
pub use enlist::{enlist_contribution, enlist_resolution, enlist_trigger, is_enlist_keyword};
pub mod melee;
mod mentor;
pub use mentor::is_mentor_keyword;
mod mana_value {
    //! One cost valuation for printed faces and captured copy values.
    use crate::{CostExprId, DefinitionCatalog, ManaSymbol};
    impl DefinitionCatalog {
        #[must_use]
        pub fn cost_mana_value(&self, cost: CostExprId, chosen_x: i64) -> Option<i64> {
            self.cost(cost)?
                .symbols
                .iter()
                .try_fold(0_i64, |total, symbol| {
                    let contribution = match symbol {
                        ManaSymbol::Generic(value) => i64::from(*value),
                        ManaSymbol::GenericHybrid(value, _) => i64::from(*value),
                        ManaSymbol::Kind(_)
                        | ManaSymbol::Snow
                        | ManaSymbol::Hybrid(_, _)
                        | ManaSymbol::Phyrexian(_)
                        | ManaSymbol::PhyrexianHybrid(_, _) => 1,
                        ManaSymbol::Variable => chosen_x,
                    };
                    total.checked_add(contribution)
                })
        }
    }
}
mod meld;
mod specialize;
use meld::attack_program as meld_attack_program;
pub mod land_entry_counter_choice;
mod land_subtypes;
mod mobilize;
pub use land_subtypes::{LandType, is_land_subtype};
mod model;
mod type_list;
pub use type_list::TypeList;
mod morph_shape;
pub use mobilize::{is_mobilize, mobilize_count};
pub mod encore_program;
pub mod mobilize_program;
mod myriad;
mod registry_storage;
pub use morph_shape::decode_morph;
pub use myriad::is_myriad_keyword;
pub mod native;
mod opponent_counter_condition;
pub mod opponent_target_groups;
pub use opponent_counter_condition::OpponentCounterThreshold;
mod permanent_set;
mod prototype;
pub mod provoke;
pub mod random_missing_counter_placement;
pub use prototype::prototype_face;
mod rampage;
pub mod regeneration_control_program;
pub mod regeneration_shield_rider;
mod region_card_selection;
pub mod return_with_counter;
mod room;
pub use room::{ROOM_TOGGLE_OFFSET, RoomDoor, RoomUnlock, room_unlock_selection};
pub mod compleated;
mod rules_text;
mod saga_trigger;
pub mod source_counter_fallback;
pub mod source_counter_transfer;
pub mod sunburst;
pub mod time_travel;
pub(crate) use rules_text::AbilitySource;
mod affinity;
pub mod ascend_program;
pub mod attack_player;
pub mod backup;
pub mod case_program;
mod commander_draw_life_program;
pub mod converge_entry_draw_program;
pub mod draw_life_program;
mod evidence_requirement;
pub mod haunt_program;
pub mod ingest_program;
pub mod initiative_program;
pub mod monarch_program;
pub use evidence_requirement::EvidenceRequirement;
pub mod entry_counter_choice;
mod semantic_hash;
pub mod soulbond_program;
pub mod source_count_condition;
mod source_zone_trigger_contract;
pub mod speed_program;
mod static_collect_evidence;
mod static_cost_offer;
mod static_count_rule;
mod static_damage_rule;
mod static_draw_rule;
pub use static_damage_rule::{DamageRuleInput, StaticDamageRule};
mod static_graveyard_exile;
pub use static_graveyard_exile::{GraveyardExileInput, StaticGraveyardExile};
mod player_rule_contribution;
mod static_block_rule;
mod static_cost;
mod static_cost_bargain;
mod static_cost_chosen_card_type;
mod static_cost_condition;
mod static_cost_counted;
mod static_cost_filtered;
mod static_cost_graveyard_name;
mod static_cost_instant_sorcery;
mod static_cost_opponent_counters;
mod static_cost_raid;
mod static_cost_tapped_target;
mod static_guard_program;
mod static_land_play_permission;
mod static_library_top_permission;
mod static_look_rule;
pub use player_rule_contribution::{
    DIRECTION_CAPTURE, PlayerRuleContribution, SeatDirection, chosen_color_protection_contribution,
    decode_player_rule_contribution, directional_player_rule_contribution,
    is_fixed_player_restriction, named_player_rule_contribution, player_rule_contribution,
};
pub use static_look_rule::{
    LookControllers, StaticLookRule, decode_static_look_rule, static_look_rule_program,
};
mod static_opening_battlefield;
mod static_permission;
mod static_play_permission;
mod static_play_rider;
mod static_program;
mod timed_object_rule;
pub use timed_object_rule::{
    TimedBlockRequirement, decode_timed_block_requirement, decode_timed_object_rule,
};
mod static_action_rule;
pub use static_action_rule::ReplacedAction;
mod static_additional_vote;
mod static_player_protection;
pub use static_player_protection::PlayerProtectionQuality;
mod static_prohibition;
mod static_restriction;
mod static_spell_payment;
mod static_spell_rule;
mod static_unspent_mana;
mod total_power_cost;
mod trigger_rule;
pub use total_power_cost::TotalPowerCost;
pub use trigger_rule::{
    TriggerCause, TriggerCauseEvent, TriggerRuleDefinition, TriggerRuleEffect, TriggerRuleFilter,
};
pub mod support_temporary_control_program;
pub use target_counter_batch::target_counter_batch;
pub mod controller_draw_discard;
mod target_counter_batch;
mod teamwork;
mod teamwork_draw_discard;
pub use teamwork_draw_discard::decode as decode_teamwork_draw_discard;
mod text_word;
mod training;
pub use training::is_training_keyword;
pub mod token_copy_program;
mod validate;
mod validate_champion_link;
mod validate_linked_target_exile;
pub mod vivid;
pub mod voting_payoff_program;

pub use activated_shape::{
    ActivatedPump, ActivatedRegenerate, ActivatedTapMana, ActivatedTapTarget,
    decode_activated_pump, decode_activated_regenerate, decode_activated_tap_mana,
    decode_activated_tap_mana_any_color, decode_activated_tap_mana_choice,
    decode_activated_tap_mana_damage, decode_activated_tap_target,
};
pub use affinity::{AffinityQuality, decode_affinity};
pub use artifact::parts as content_parts;
pub use artifact::{
    AdmittedCatalog, ArtifactError, CARDPACK_ARTIFACT_VERSION, CardPackManifest,
    CatalogRulesTextPolicy, LoadedCardPack, ValidatedCardPackArtifact, artifact_hash,
    encode_cardpack, load_cardpack, load_cardpack_with_reports, validate_cardpack,
    validate_catalog, validate_catalog_with_policy, validate_release_catalog,
};
pub use attached_damage_redirection::is_attached_damage_redirection_to_target;
pub use blight::{BlightDefinition, blight_program, decode_blight};
pub use card_identity::{CardIdentity, LocalCardId, card_identity};
pub use card_name_hash::{
    card_name_by_semantic_hash, card_name_hash_from_words, card_name_semantic_hash,
};
pub use card_shape::{
    EntersDraw, EntersGainLife, SpellDamageAnyTarget, SpellPumpTarget, decode_attacks_each_combat,
    decode_block_only_flying, decode_cant_be_blocked, decode_cant_block, decode_enters_draw,
    decode_enters_explore, decode_enters_gain_life, decode_enters_scry, decode_enters_tapped,
    decode_spell_damage_any_target, decode_spell_pump_target, decode_spell_pump_trample,
};
pub use card_shape_draw::{SpellDraw, decode_spell_draw};
pub use card_shape_enters_pump::{EntersPumpTarget, decode_enters_pump_target};
pub use compiler_draw_replacement::{
    CHOSEN_SOURCE_DAMAGE_REDIRECTION_TARGET_CAPTURE, CreatedReplacement,
    DESTRUCTION_REPLACEMENT_TARGET_CAPTURE, DRAW_REPLACEMENT_COUNT_CAPTURE,
    TARGET_DAMAGE_REDIRECTION_CAPTURE, UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
    decode_created_replacement, is_chosen_source_damage_prevention_to_target,
    is_chosen_source_damage_redirection_to_target, is_library_selection_draw_replacement,
    is_outside_game_card_draw_replacement,
};
pub use counter_move::{
    counter_move_program, decode_counter_move, departed_counter_condition_program,
    duplicate_departed_counters_program, duplicate_departed_counters_source,
    duplicate_departed_counters_target_group_program, is_departed_counter_condition,
    move_chosen_counter_program,
};
pub use counter_payment::CounterPaymentSpec;
pub use coverage::{CardCoverage, CoverageReport, CoverageStatus, Diagnostic, UnsupportedReason};
pub use creature_subtypes::{CREATURE_SUBTYPES, apply_changeling, is_creature_subtype};
pub use cycling_shape::decode_cycling;
pub use discard_followup::{decode_discard_followup, discard_followup_program};
pub use equip_shape::{EquipPump, decode_equip_pump};
pub use evolve::{evolve_condition_program, is_evolve_keyword};
pub use exalted::{EXALTED_COUNTER_ORDINAL, is_exalted_keyword};
pub use expansion_code::{ExpansionCode, ExpansionCodeError};
pub use increment::{increment_condition_program, is_increment_keyword};
pub use learn::{
    LearnPrefix, decode_learn, decode_learn_prefix, decode_learn_suffix, learn_program,
    learn_program_with_controller_at, learn_program_with_prefix, learn_program_with_prefix_at,
};
#[doc(hidden)]
pub use life_fraction::{LifeFraction, decode_life_fraction};
pub use mana::{
    MANA_KINDS, ManaKindSet, ManaKindSetError, mana_kind_from_program_tag, mana_kind_program_tag,
};
pub use meld::MeldPair;
pub use meld_attack_program::meld_attack_life_prefix;
pub use model::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityLink, AbilityLinkRole, AbilityOwner,
    AbilityPrograms, AbilityTrait, AbilityZone, ActivationAuthority, ActivationCondition,
    ActivationConditionValue, ActivationCostAdjustment, ActivationCostCount,
    ActivationCostDirection, ActivationDefinition, ActivationManaCost, ActivationObjectCount,
    ActivationSourceDisposition, ActivationTargetNumber, ActivationTiming, ActivationTracking,
    AdditionalCostDefinition, AttackGroupDefenders, AwakenDefinition, BasicLandType, BeholdQuality,
    BuybackDefinition, CREATED_NEXT_LINK_ROLE, CREATED_WATCH_LINK_ROLE, CardCastingRestriction,
    CardDeckRestriction, CardDefId, CardDefinition, CardNameId, CardTypeId, CastingBranch,
    CatalogAssembler, CatalogError, CharacteristicCount, CharacteristicExpression,
    CleaveDefinition, ColorSet, ColorSetError, ComponentDefId, ComponentDefinition, ComponentKind,
    CostAmount, CostExprId, CostListAct, CostListPart, CostObjectRelation, CounterKind,
    DELAYED_FOLLOWUP_LINK_ROLE, DamageDealer, DamageKindFilter, DamageRecorded, DamageWatch,
    DamageWatchGrouping, DamagedPlayers, DefinitionCatalog, DiscardAlternative,
    EntryCharacteristicsOptionSpec, EntryValueKind, EntwineDefinition, EscapeDefinition, FaceDefId,
    FaceDefinition, GRANTED_SPELL_LINK_ROLE, GiftKind, GrantedKeyword, HexproofFromQuality,
    KeywordAbilityId, Layout, LibraryTopDestination, ListedTypes, MAGIC_PERMANENT_CARD_TYPES,
    MANA_SPENT_LINK_ROLE, MAXIMUM_ACTIVATION_CONDITIONS, MAXIMUM_COST_LIST_OBJECTS,
    MAXIMUM_MANA_SPEND_RESTRICTIONS, MAXIMUM_MANA_SPEND_RIDERS, MAXIMUM_MANA_SPEND_VALUE,
    ManaColor, ManaCostExpr, ManaKind, ManaPayments, ManaRiderEffect, ManaRiderSpell,
    ManaSpendAlternative, ManaSpendAtom, ManaSpendFact, ManaSpendLiteral, ManaSpendPredicateSpec,
    ManaSpendQuality, ManaSpendQualitySpec, ManaSpendRestrictionDefinition,
    ManaSpendRestrictionSpec, ManaSpendRider, ManaSpendSubjectFact, ManaSpendTerm, ManaSymbol,
    ManaWord, MayhemDefinition, MechanicId, ModeChoiceDefinition, ModeChooser, ModeCountCondition,
    ModeCountTest, ModeDefinition, ModeHistory, MutateDefinition, NameRestriction, NumberExpr,
    NumberQuery, NumberVariable, ObjectAct, ObjectlessAlternative, PLAY_RIDER_LINK_ROLE,
    PartnerAbility, PermanentAlternative, PermanentType, PlayerAction, PrintingDefinition,
    PrintingId, PriorCasts, ProgramId, REFLEXIVE_LINK_ROLE, RegionCardType,
    ResolutionNumberChoiceDefinition, ResolutionNumberExpression, ResolutionObjectChoiceDefinition,
    ResolutionObjectDefinition, ResolutionPaymentCost, ResolutionPaymentDefinition,
    ResolutionPaymentOutcome, ResolutionPaymentRepetition, ResolutionPermanentSelectionDefinition,
    ResolutionSacrificeChooser, ResolutionSacrificeDefinition, ResolutionSacrificeOutcome,
    ResolutionSubgameDefinition, RevealedCard, SECOND_CREATED_NEXT_LINK_ROLE,
    SECOND_CREATED_WATCH_LINK_ROLE, SelectionPredicateDefinition, SemanticRegistries,
    SemanticRegistry, SourceCounterCostDefinition, SourceTapCondition, SpellCastQualifier,
    SpellGrantFilter, SpliceDefinition, SpliceQualification, StackCauseKind, StatedX,
    StaticContribution, StaticContributionValue, StaticControllerScope, StaticObjectFilter,
    StaticObjectRelation, StaticSelectorDefinition, StaticTypeMatch, StaticZoneDomain,
    StaticZoneSubject, StaticZones, SubgameDeckSource, SubgameResultPlayers, SubtypeId, Supertype,
    SupertypeId, SuspendDefinition, TargetCharacteristic, TargetCharacteristicComparison,
    TargetChooser, TargetComparison, TargetControllerRelation, TargetCountCostIncreaseDefinition,
    TargetGroupDefinition, TargetNumericComparison, TargetNumericValue, TargetObjectDomain,
    TargetObjectRole, TargetOwnerRelation, TargetPredicate, TargetPredicateInput,
    TargetingAbilitySource, TokenDefId, TokenDefinition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerCapture, TriggerConditionDefinition,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerObservationCondition,
    TriggerPlayer, TriggerStep, TriggerSubject, TriggerUseLimit, TypeLine, UntapRestrictionSubject,
    VariableMaximum, ZoneChangeReasonFilter, ZonePredicate, activation_keyword, cost_list_part,
    cost_list_parts_payable, cost_list_payable, mana_spend_label, mana_spend_name,
    mana_spend_sentence, mana_spend_terms, trigger_use_limit,
};
pub use model::{GraveyardDiscard, LoyaltyCost};
pub use model::{ManaProducer, SpellManaSource};
pub use model::{RowIds, RowTable};
pub use native::*;
pub use permanent_set::{
    PermanentSetColor, PermanentSetCondition, PermanentSetController, PermanentSetPredicate,
    PermanentSetQuantifier, SourceControllerTurnScope,
};
pub use rampage::{RampageKeyword, decode_rampage_keyword};
pub use region_card_selection::{RegionCardSelection, decode_region_card_selection};
pub use remove_all_counters::{
    is_remove_all_counters_program, remove_all_counters_program, target_remove_all_counters_program,
};
pub use rules_text::chosen_damage_division;
pub use rules_text::decode_attacks_self_pump;
pub use rules_text::decode_bushido;
pub use rules_text::decode_chosen_damage_division;
pub use rules_text::decode_kinship_payoff;
pub use rules_text::decode_mana_value_combination;
pub use rules_text::decode_source_entry_damage;
pub use rules_text::is_boast_activation;
pub use rules_text::scheduled_target_power_boundary;
#[doc(hidden)]
pub use rules_text::{
    ATTACHED_REANIMATION_ENTRY_TEXT, ATTACHED_REANIMATION_LEAVE_TEXT, characteristic_subtype_name,
    characteristic_subtype_tag, life_fraction_phrase, noncreature_subtype_card_type,
    subgame_opening_text, subgame_result_subject,
};
pub use rules_text::{
    CanonicalAbility, CurrentRulesTextError, CurrentRulesTextReport, DisplayTemplate, DisplayWord,
    DisplayWordForm, DisplayWordValue, NumberStyle, NumberToken, OPPONENT_GRAVEYARD_X_DEFINITION,
    OracleTextSidecar, OracleTextSidecarError, PlayerReference, ReminderPolicy, RulesTextBlock,
    RulesTextBlockSource, RulesTextCache, RulesTextCoverageError, RulesTextError,
    RulesTextErrorKind, RulesTextRenderReport, RulesTextRenderer, RulesTextSubstitution,
    RulesTextToken, RulesTextTokenKind, SemanticTokenKind, TermCase, casting_restriction_text,
    color_name, mana_kind_name, mana_symbol_text, parse_cardinal, parse_casting_restriction,
    parse_color_name, parse_mana_kind_name, parse_nonnegative_cardinal,
    validate_rules_text_coverage, variable_maximum_text,
};
pub use rules_text::{announced_division_total, divides_counted_total};
pub use rules_text::{basic_land_type_spelling, color_spelling};
pub use rules_text::{decode_entry_mill, source_sacrifice_mill_cost};
pub use rules_text::{
    destroys_nonattackers_from_observed_group, registered_turn_nonattacker_destruction,
    scheduled_cancellation, scheduled_face_down_return, scheduled_face_down_source,
    scheduled_land_type_choice_boundary, scheduled_spell_cast_duration,
};
pub use rules_text::{is_prowess_keyword, land_mana_scope};
pub use specialize::{SPECIALIZE_COLORS, SpecializeFamily};
mod mana_color_capture;
mod mana_kind_trigger;
pub use mana_color_capture::mana_color_capture;
mod mana_combination;
pub use mana_combination::mana_combination;
pub use semantic_hash::semantic_descriptor_hash;
pub use static_block_rule::RuleOperand;
pub use static_collect_evidence::decode_collect_evidence_alternative_cost;
pub use static_cost::{
    ColoredCostReduction, CostTargetRole, SpellCostPayer, StaticActivatedAbilityFilter,
    StaticActivatedAbilitySelector, StaticActivatedAbilityTargetRelation, StaticCostModifier,
    StaticCostModifierError, StaticGenericCostModification, decode_static_cost_modifier,
};
pub use static_cost_filtered::{
    ActivationClass, ActivationSourceControl, SpellFilterWords,
    activation_source_predicate_is_supported, granted_spell_predicate_is_supported,
    next_spell_predicate_is_supported, reads_targets, reduction_predicate_is_offerable,
    rule_adjustment_predicate_is_supported, spell_adjustment_predicate_is_supported,
    spell_cost_predicate_is_supported,
};
pub use static_cost_graveyard_name::spell_graveyard_name_reduction_program;
pub use static_cost_offer::{
    OfferedActivations, OfferedByValue, OfferedFrom, SpellCostOffer,
    decode_contributed_spell_cost_offer, decode_keyword_cost_offer, decode_permission_price,
    decode_spell_cost_offer, offer_bound, offered_predicate_is_supported, with_permission_price,
};
pub use static_count_rule::StaticCountRule;
pub use static_land_play_permission::{
    StaticLandPlayPermission, StaticLandPlayPermissionError, decode_static_land_play_permission,
};
pub use static_library_top_permission::{
    StaticLibraryTopPermission, StaticLibraryTopPermissionError,
    decode_static_library_top_permission,
};
pub use static_opening_battlefield::{
    OPENING_BATTLEFIELD_TEXT, is_opening_battlefield_program, opening_reveal,
};
pub use static_permission::{
    OWN_ABILITY_ANY_MANA, OWN_ABILITY_ANY_PLAYER, OWN_ABILITY_ANY_TYPE, OWN_ABILITY_BORROWED,
    OWN_ABILITY_EXCEPT_MANA, StaticManaPermission, StaticManaPermissionError,
    decode_static_mana_permission,
};
pub use static_play_permission::{
    PlayPermissionSpec, StaticPlayPermission, arrival_play_predicate, contributed_play_permissions,
    decode_static_play_permissions, has_static_play_permission, marked_play_predicate,
    play_permission_program,
};
pub use static_play_rider::{PlayGift, decode_play_rider, with_play_rider};
pub use static_program::object_protection::{
    protection_quality_is_supported, protection_quality_is_supported_with_source,
};
pub use static_program::{
    CardTypeChangeMode, DefinedChoice, DevourQuality, EntryAct, EntryChange,
    EntryCharacteristicsChoice, EntryCharacteristicsOption, EntryCopyChanges, EntryCopyCondition,
    EntryCopyCounter, EntryCopyPool, EntryCopyZone, EntryCost, EntryExiledCards, EntryInput,
    EntryObjects, EntryProducer, EntryProgram, EntryQuestion, EntryReader, EntryTest,
    KeptAttachments, LentAbilities, MAXIMUM_ENTRY_SACRIFICES, StaticOperation, StaticProgramError,
    StoredIntegerChoice, decode_entry_characteristics, decode_entry_life_payment,
    decode_entry_program, decode_entry_stored_integer, decode_object_stored_integer,
    decode_static_global_keyword_removal, decode_static_operation, decode_static_operations,
    entry_sacrifice_code, is_entry_event_program, is_entry_operation_program,
};
pub use static_prohibition::{
    MatchingBlockers, MatchingOperand, blocker_predicate_is_supported,
    entry_predicate_is_supported, matching_predicate_is_supported,
    played_card_predicate_is_supported, related_predicate_is_supported,
    untap_predicate_is_supported,
};
pub use static_restriction::{
    BlockOperand, CHOSEN_COLOR_SPELL_BIT, LandwalkLandQuality, MaximumHandSize,
    NO_LANDWALK_SUBTYPE, PERMANENT_DAMAGE_SOURCE_BIT, SpellLimitSubject, StaticDamageCardType,
    StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
    StaticPlayerReference, StaticRestriction, StaticRestrictionError, StaticTargetingOrigin,
    UNBLOCKED_CREATURE_DAMAGE_SOURCE, UntapLimited, decode_static_restriction,
};
pub use static_spell_rule::counted_cascade_predicate_is_supported;
pub use teamwork::decode_teamwork;
pub use text_word::TextWordDomain;
#[doc(hidden)]
pub use validate::catalog_ability_shapes;

/// Canonical hashing of rule-IR programs, shared with the content compiler so
/// that one owner defines every program, operation and kind tag.
pub mod program_hash {
    pub use crate::hash::program::{
        hash_action_kind, hash_capability, hash_capture_kind, hash_contribution_kind,
        hash_decision_kind, hash_duration_condition, hash_duration_kind, hash_duration_player,
        hash_duration_step, hash_iteration_authority, hash_number, hash_operation, hash_operations,
        hash_option_register, hash_program_kind, hash_programs, hash_proposal_kind,
        hash_query_kind, hash_region_kind, hash_register, hash_registers, hash_restriction_kind,
        hash_rule_operand, hash_schedule_boundary_kind, hash_selector_kind, hash_value_type,
    };
}
pub use vizier_rules::IntegerComparison;

mod surveil_sequence;
pub use surveil_sequence::split_trailing_surveil;

mod catalog_hash_cache;

mod catalog_static_cache;

mod opponent_discard_program;
pub use opponent_discard_program::{
    DiscardGroup, decode_group_discard, decode_opponent_discard, group_discard_program,
    opponent_discard_program,
};

pub mod cloak_program;
mod entry_permanent_threshold;
pub use entry_permanent_threshold::{
    EntryPermanentCountBound, EntryPermanentThreshold, enters_tapped_unless_permanents_program,
};
mod entry_tap_opponents;
pub use entry_tap_opponents::{EntryTapException, enters_tapped_unless_opponents_program};
pub mod inspected_library_hand;
pub mod inspected_top_placement;
pub mod inspected_top_reorder;
pub mod sequence_staging;
mod variable_cost;
pub use variable_cost::cost_announces_number;

pub mod artifact_name_group_program;
mod source_control_damage;
pub mod source_successor_program;
pub use source_control_damage::{source_control_damage_program, source_did_not_attack_condition};

mod attached_counter_power_damage;
pub mod attachment_counter_token;
pub use attached_counter_power_damage::attached_counter_power_damage_destroy_program;
pub mod attached_combat_power_damage_program;
pub mod attached_destroy_damage_program;
pub use attached_combat_power_damage_program::program as attached_combat_power_damage_program;

pub mod attached_entry_power_damage_program;

pub mod attached_counter_threshold;
pub mod attached_upkeep_discard;

pub mod attachment_return_program;

pub mod attached_controller_return;

pub mod combat_pair_keyword;

/// The total that a program states for a division of a number that the game
/// counted as the ability was announced: the announced shares hold it.
pub const COUNTED_DIVISION_TOTAL: i64 = -1;
/// The counted number of a division that need not give all of it: "distribute
/// up to that many +1/+1 counters".
pub const COUNTED_DIVISION_AT_MOST: i64 = -2;
/// Whether the announcement, and not the program, states the number divided.
#[must_use]
pub const fn counted_division(total: i64) -> bool {
    total == COUNTED_DIVISION_TOTAL || total == COUNTED_DIVISION_AT_MOST
}
