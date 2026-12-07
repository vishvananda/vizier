//! Typed rule-query and effect-IR contracts shared by content and game crates.

#[macro_use]
mod tagged_kinds;

mod action_contract;
mod airbend_action_contract;
mod alternative_counted_token_program;
pub use alternative_counted_token_program::{
    AlternativeCountCost, alternative_counted_tokens_and_life,
    decode_alternative_counted_tokens_and_life,
};
mod amplify_action_contract;
mod ascend_action_contract;
mod attached_aura_return_contract;
pub use attached_aura_return_contract::AttachedAuraReturnKind;
mod attached_creation_contract;
mod attacking_copy_action_contract;
mod attacking_tokens_contract;
mod awaken_action_contract;
mod bolster_contract;
mod captured_rule;
mod chosen_source_filter;
mod cipher_action_contract;
mod clash_action_contract;
mod cloak_action_contract;
mod combat_membership;
mod contribution_kind;
mod copy_card_action_contract;
mod copy_object_contract;
mod counter;
pub use cloak_action_contract::CloakProcedure;
pub(crate) mod bounded_draw_action;
mod counter_move_action_contract;
mod craft_action_contract;
mod crafted_attacker_action_contract;
mod day_entry_action_contract;
mod detach_attached_object_contract;
mod detach_source_contract;
mod duration;
mod embalm_action_contract;
mod entry_value;
mod exclusive_designation_action_contract;
mod exploit_action_contract;
mod hand_discard_action_contract;
pub use hand_discard_action_contract::RevealedHandSpellTypes;
pub mod graveyard_cast_permission;
mod hideaway_contract;
mod job_select_action_contract;
mod learn_action_contract;
pub mod library_pile_action;
mod licid_action_contract;
pub mod milled_creature_action;
mod model;
mod object_status_removal;
pub use object_status_removal::ObjectStatusRemoval;
mod monarch_action_contract;
mod mutate_program;
mod phase_mana_contract;
mod plot_action_contract;
mod procedure_kind;
pub mod program_hash;
mod program_invocations;
mod query_contract;
mod random_missing_counter;
mod remove_all_counters_action_contract;
use model::venture_action_contract::resources as resource_payment;
mod object_selection_contract;
mod region_card_move_contract;
mod resource_production_contract;
mod revealed_creature_action_contract;
mod ruleset;
mod scalar_choice;
mod simultaneous;
mod soulbond_action_contract;
mod token_copy_action_contract;
pub use resource_production_contract::ResourceLifetime;
mod verify;
mod voting_action_contract;
pub use object_selection_contract::{
    LibrarySelectionPolicy, PERFORMED_SACRIFICES_CAPTURE, SELECTED_OBJECTS_CAPTURE,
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
pub use counter::CounterKind;
pub use duration::{
    DurationCharacteristic, DurationComparison, DurationCondition, DurationKind, DurationObject,
    DurationPlayer, DurationStep, MAXIMUM_DURATION_CONDITIONS, ScheduleBoundaryKind, ScheduleStep,
};
pub use entry_value::EntryValueKind;
pub use model::*;
pub use random_missing_counter::RandomMissingCounterKinds;
mod hand_restock_program;
mod hand_shuffle_program;
pub use hand_restock_program::{HandRestockPlan, hand_discard_restock_program, hand_restock_plan};
pub use hand_shuffle_program::{HandLibraryTransfer, HandShufflePlayers, hand_shuffle_players};
mod top_exile_play_program;
pub use mutate_program::mutate_resolution_program;
pub use procedure_kind::{
    HideawayProcedureKind, LinkedExileProcedureKind, ObjectSetZoneChangeMode,
    RandomHandProcedureKind, ResourceSequenceKind, ResourceSequenceMode,
};
pub use program_invocations::{ActionInvocation, ProgramInvocations, inspect_invocations};
pub use query_contract::{ProgramQuery, QueryContract, QueryContractIr};
pub use resource_payment::ResourcePaymentKind;
pub use ruleset::{
    RULESET_VERSION, Ruleset, RulesetBuilder, RulesetBuilderIr, RulesetError, RulesetErrorIr,
    RulesetIr, SemanticDescriptor, SemanticDescriptorIr, SemanticNamespace,
};
pub use scalar_choice::ScalarChoiceKind;
pub use simultaneous::simultaneous_proposal_kind;
pub use top_exile_play_program::{
    TopExilePlay, freerunning_top_exile_program, is_top_exile_grant, top_exile_grant_program,
    top_exile_play,
};
pub use verify::{
    MAXIMUM_OPERATION_DEPTH, NativeRegistry, NativeRegistryIr, NativeSignature, NativeSignatureIr,
    NativeSuspension, NativeVisibility, VerificationError, VerificationErrorKind,
    VerificationReport, verify,
};
pub use voting_action_contract::{
    VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE, VOTE_OBJECTS_CAPTURE,
    VOTE_OPTIONS_CAPTURE, VOTE_SECOND_COUNT_CAPTURE, VOTE_SECOND_VOTERS_CAPTURE, VoteDomain,
};
