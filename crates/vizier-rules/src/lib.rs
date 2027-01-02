//! Typed rule-query and effect-IR contracts shared by content and game crates.

#[macro_use]
mod tagged_kinds;

mod action_contract;
mod airbend_action_contract;
mod alternative_counted_token_program;
/// Face-down profiles named by an effect (rule 708.2a). This one is a plain
/// 2/2 creature.
pub const FACE_DOWN_PLAIN: i64 = 0;
/// A 2/2 Cyberman artifact creature.
pub const FACE_DOWN_CYBERMAN: i64 = 1;
/// A Forest land with no other characteristics.
pub const FACE_DOWN_FOREST_LAND: i64 = 2;
/// A 5/5 artifact creature.
pub const FACE_DOWN_FIVE_FIVE_ARTIFACT: i64 = 3;

/// Creature characteristics specified by an effect. A land entry profile
/// cannot be the operand of a turn with stated creature characteristics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceDownCreature {
    Plain,
    Cyberman,
    FiveFiveArtifact,
}

impl FaceDownCreature {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Plain => FACE_DOWN_PLAIN,
            Self::Cyberman => FACE_DOWN_CYBERMAN,
            Self::FiveFiveArtifact => FACE_DOWN_FIVE_FIVE_ARTIFACT,
        }
    }

    #[must_use]
    pub const fn from_tag(value: i64) -> Option<Self> {
        match value {
            FACE_DOWN_PLAIN => Some(Self::Plain),
            FACE_DOWN_CYBERMAN => Some(Self::Cyberman),
            FACE_DOWN_FIVE_FIVE_ARTIFACT => Some(Self::FiveFiveArtifact),
            _ => None,
        }
    }
}

pub use alternative_counted_token_program::{
    AlternativeCountCost, alternative_counted_tokens_and_life,
    decode_alternative_counted_tokens_and_life,
};
pub use conjure_action_contract::ConjureZone;
pub use perpetual_action_contract::PerpetualCharacteristic;
mod amplify_action_contract;
mod ascend_action_contract;
mod attached_aura_return_contract;
pub use attached_aura_return_contract::AttachedAuraReturnKind;
mod attached_creation_contract;
mod attacking_copy_action_contract;
mod attacking_tokens_contract;
mod awaken_action_contract;
mod become_copy_contract;
mod bolster_contract;
mod captured_rule;
pub mod choice_prefix;
mod chosen_source_filter;
mod cipher_action_contract;
mod clash_action_contract;
mod cloak_action_contract;
mod combat_membership;
mod conjure_action_contract;
mod contribution_kind;
mod copy_card_action_contract;
mod copy_object_contract;
mod counter;
pub use cloak_action_contract::CloakProcedure;
pub(crate) mod bounded_draw_action;
mod count_rule;
mod counter_move_action_contract;
pub use counter_move_action_contract::EVERY_COUNTER_KIND;
mod craft_action_contract;
mod crafted_attacker_action_contract;
mod damage_prevention;
mod damage_rule;
mod day_entry_action_contract;
mod detach_attached_object_contract;
mod detach_source_contract;
mod draw_rule;
mod duration;
mod embalm_action_contract;
mod entry_value;
mod exclusive_designation_action_contract;
mod exploit_action_contract;
mod game_action_contract;
pub use game_action_contract::{AddedPhaseSet, TurnSkipPart};
mod hand_discard_action_contract;
pub use hand_discard_action_contract::RevealedHandSpellTypes;
pub mod graveyard_cast_permission;
mod hideaway_contract;
mod history_query;
pub use history_query::{
    DamageSourceRole, DamagedRole, HistoryEvent, HistoryMoveQuery, HistoryReduction, HistoryZone,
    history_predicate, reads_moved_traits,
};
mod job_select_action_contract;
pub mod library_pile_action;
mod library_selection_operands;
pub mod library_sight;
mod licid_action_contract;
mod mana_cost;
pub use mana_cost::{ManaCostColor, ManaCostOperand, ManaCostSymbol};
pub mod milled_creature_action;
mod model;
mod object_status_removal;
mod perpetual_action_contract;
pub use object_status_removal::ObjectStatusRemoval;
mod monarch_action_contract;
mod mutate_program;
mod phase_mana_contract;
mod play_permission;
mod plot_action_contract;
mod procedure_kind;
pub mod program_hash;
mod program_invocations;
mod query_contract;
mod random_missing_counter;
mod remove_all_counters_action_contract;
use model::venture_action_contract::resources as resource_payment;
mod counter_destination;
mod object_selection_contract;
pub use counter_destination::CounterDestination;
mod players_selection_contract;
mod region_card_move_contract;
pub mod register_flow;
mod resource_production_contract;
mod revealed_creature_action_contract;
mod ruleset;
mod scalar_choice;
mod simultaneous;
mod soulbond_action_contract;
mod token_copy_action_contract;
pub use resource_production_contract::ResourceLifetime;
mod bidding_action;
mod verify;
pub use bidding_action::{WINNING_BID_CAPTURE, WINNING_BIDDER_CAPTURE};
mod voting_action_contract;
pub use object_selection_contract::{
    DISCARDED_CARDS_CAPTURE, DISCARDED_COUNT_CAPTURE, FIRST_RESERVED_CAPTURE, FIRST_RESULT_CAPTURE,
    GATHERED_AMOUNT_CAPTURE, GATHERED_COLORS_CAPTURE, GATHERED_CREATURE_TYPES_CAPTURE,
    GATHERED_DISCARDS_CAPTURE, GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE,
    GATHERED_STEP_CAPTURE, GATHERED_STEP_CAPTURES, KEPT_NUMBER_CAPTURE, KEPT_OBJECT_CAPTURE,
    KEPT_PLAYER_CAPTURE, LibrarySelectionPolicy, MOVE_ORIGINS, OFFERED_ARRIVALS_CAPTURE,
    PERFORMED_ARRIVALS_CAPTURE, PERFORMED_ARRIVALS_FROM_CAPTURE, PERFORMED_COUNTERED_CAPTURE,
    PERFORMED_COUNTERS_PUT_CAPTURE, PERFORMED_COUNTERS_TAKEN_CAPTURE, PERFORMED_DAMAGE_CAPTURE,
    PERFORMED_DAMAGED_CAPTURE, PERFORMED_DAMAGED_PLAYERS_CAPTURE, PERFORMED_DEPARTURES_CAPTURE,
    PERFORMED_DEPARTURES_FROM_CAPTURE, PERFORMED_DEPARTURES_TO_CAPTURE, PERFORMED_DRAWS_CAPTURE,
    PERFORMED_ENTRIES_CAPTURE, PERFORMED_GAINERS_CAPTURE, PERFORMED_HAND_ARRIVALS_CAPTURE,
    PERFORMED_HAND_CARDS_CAPTURE, PERFORMED_LIBRARY_ARRIVALS_CAPTURE, PERFORMED_LIFE_GAIN_CAPTURE,
    PERFORMED_LIFE_LOSS_CAPTURE, PERFORMED_SACRIFICES_CAPTURE, PILE_CHOSEN_CAPTURE,
    PILE_FACES_CAPTURE, PILE_OTHER_CAPTURE, PROLIFERATE_TOTAL_CAPTURE, REFLEXIVE_OBJECT_CAPTURE,
    REFLEXIVE_PLAYER_CAPTURE, REFLEXIVE_VALUE_CAPTURE_BASE, REFLEXIVE_VALUE_CAPTURES,
    REPEAT_COUNT_CAPTURE, SACRIFICED_OBJECTS_CAPTURE, SCHEDULED_REFERENCE_CAPTURE,
    SCHEDULED_SET_CAPTURE, SCHEDULED_TURN_PLAYER_CAPTURE, SELECTED_OBJECTS_CAPTURE,
    SelectionSetTest, TALLIED_PLAYERS_CAPTURE, kept_by_created_ability, next_capture_tag,
    performed_move_capture, performed_total_capture,
};
pub use players_selection_contract::{
    ChoosingPlayers, MAXIMUM_DESCRIPTIONS, TESTED_CHOICE, UNSELECTED_OBJECTS_CAPTURE,
};
mod warp_action;
mod waterbend_action_contract;
pub mod work_price;

pub use action_contract::ProgramAction;
pub use captured_rule::CapturedRuleKind;
pub use chosen_source_filter::ChosenSourceFilterKind;
pub use clash_action_contract::{CLASH_WIN_CAPTURE, wins_clash};
pub use combat_membership::CombatMembershipKind;
pub use contribution_kind::{CONTROLLER_UNTAP_PLACEHOLDER_DURATION, ProgramContribution};
pub use count_rule::{
    CountChange, CountEvent, CountPlayers, CountRule, ENTRY_FORM_CARD_TYPES, EntryForm,
    MAXIMUM_COUNT_RULE_AMOUNT, MAXIMUM_ENTRY_FORM_STAT, MAXIMUM_ENTRY_FORM_SUBTYPE,
};
pub use counter::CounterKind;
pub use damage_prevention::{
    CHOSEN_DAMAGE_SOURCE_CAPTURE, DamageSideForm, PreventedDamage, PreventionRider,
    ProtectedPlayers, REDIRECT_DAMAGE_CHANGE,
};
pub use damage_rule::{
    DamageAmountChange, DamageChange, DamageCounterCount, DamageCounters, DamageMatch, DamageParty,
    DamageRule, DamageSourceKind, DamageThreshold, MAXIMUM_DAMAGE_RULE_EVENTS,
};
pub use draw_rule::{
    DrawRule, DrawRulePlayer, DrawRuleStep, MAXIMUM_DRAW_RULE_CARDS, MAXIMUM_DRAW_RULE_STEPS,
};
pub use duration::{
    DurationCharacteristic, DurationComparison, DurationCondition, DurationEvent, DurationKind,
    DurationObject, DurationPlayer, DurationStep, MAXIMUM_DURATION_CONDITIONS,
    ScheduleBoundaryKind, ScheduleStep,
};
pub use entry_value::{AnchorWord, EntryValueKind, ListedTypes, NameRestriction};
pub use model::*;
pub use random_missing_counter::RandomMissingCounterKinds;
mod hand_restock_program;
mod hand_shuffle_program;
pub use hand_restock_program::{HandRestockPlan, hand_discard_restock_program, hand_restock_plan};
pub use hand_shuffle_program::{HandLibraryTransfer, HandShufflePlayers, hand_shuffle_players};
mod target_roles;
mod top_exile_play_program;
pub use mutate_program::mutate_resolution_program;
pub use procedure_kind::{
    HideawayProcedureKind, LinkedExileProcedureKind, LinkedExileSetFollowup,
    ObjectSetZoneChangeMode, RandomHandProcedureKind, ResourceSequenceKind, ResourceSequenceMode,
};
pub use program_invocations::{
    ActionInvocation, ProgramInvocations, actions_are_isolated_beside, inspect_invocations,
};
mod play_offer;
pub use play_offer::{
    FaceTypes, MAXIMUM_CARD_COPIES, MAXIMUM_OFFERED_PLAYS, OfferFace, OfferTerms, OfferedPart,
    OfferedParts,
};
pub use query_contract::{
    CONVOKERS_SELECTOR, PERMANENT_DISTINCT_COLORS_SELECTOR, ProgramQuery, QueryContract,
    QueryContractIr, SNOW_MANA_SPENT_SELECTOR, TOTAL_MANA_SPENT_SELECTOR,
};
mod resolving_spell_exit;
pub use resolving_spell_exit::{
    MalformedSpellExit, ResolvingSpellExit, SpellExitZone, is_resolving_spell_exit_capability,
    resolving_spell_exit,
};
pub use resource_payment::ResourcePaymentKind;
pub use ruleset::{
    RULESET_VERSION, Ruleset, RulesetBuilder, RulesetBuilderIr, RulesetError, RulesetErrorIr,
    RulesetIr, SemanticDescriptor, SemanticDescriptorIr, SemanticNamespace,
};
pub use scalar_choice::{
    BRANCH_OPTIONS, BRANCH_SUBSET_MASKS, CARD_TYPE_SUBSET_MASKS, COLOR_SUBSET_MASKS,
    MAXIMUM_POSSIBLE_BRANCHES, NUMBER_RANGE_MAX, PLAYER_SUBSET_BITS, ScalarChoiceKind,
};
pub use simultaneous::{simultaneous_loses_game, simultaneous_proposal_kind};
mod prohibition;
pub use prohibition::{
    ActivationAllowance, ActivationClass, AttackCap, BlockEvasion, CombatCharge, CombatCostUnit,
    CombatTax, DeclarationCap, LiveRule, LiveWindow, MAXIMUM_ATTACK_CAP, ObjectChange,
    PlayerCombatRule, ProhibitedAct, ProhibitedPlayers, SpendScope, TargetedBy, ToughnessPayment,
};
mod spell_change;
mod spell_cost;
pub use play_permission::{
    EntryTerm, ExileMark, GrantCost, GrantCostChange, GrantMana, MAXIMUM_WINDOW_ATTACKERS,
    PlayActions, PlayFrequency, PlayPermission, PlayPermissionCards, PlayTerms, PlayWindow,
    PlayZone, RecordOwner, SpellGraveyard,
};
pub use spell_change::{
    CastOrigin, KeywordCast, MAXIMUM_SPELL_CHANGES, NextSpell, ResolveInstead, SpellAbility,
    SpellAffinity, SpellChange, SpellFrequency, StandingSpan, StandingSpells,
    spell_change_operands,
};
pub use spell_cost::SpellCostPayer;
pub use target_roles::{
    is_controlled_source, is_validated_target, validated_target_slots, validated_target_spec,
};
pub use top_exile_play_program::{
    TopExilePlay, freerunning_top_exile_program, is_top_exile_grant, top_exile_grant_program,
    top_exile_play,
};
pub use verify::{
    MAXIMUM_OPERATION_DEPTH, NativeRegistry, NativeRegistryIr, NativeSignature, NativeSignatureIr,
    NativeSuspension, NativeVisibility, VerificationError, VerificationErrorKind,
    VerificationReport, used_capabilities, verify, verify_predicate_inputs,
};
pub use voting_action_contract::{
    MAXIMUM_CHOSEN_NUMBER, SecretVoters, VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE,
    VOTE_OBJECTS_CAPTURE, VOTE_OPTIONS_CAPTURE, VOTE_SECOND_COUNT_CAPTURE,
    VOTE_SECOND_VOTERS_CAPTURE, VoteDomain,
};
