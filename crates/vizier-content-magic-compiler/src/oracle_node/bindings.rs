//! The binding environment of one frame: what a reference can read.

use std::collections::{BTreeMap, BTreeSet};

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, Register, ValueType};

use super::emit::Emitter;

#[derive(Clone, Copy, Debug)]
pub(super) enum AlternateTopCount {
    AnnouncedX,
    Fixed(u16),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct AlternateTop {
    pub paid: u32,
    pub ordinary: u32,
    pub count: u16,
    pub joined: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BatchPayment {
    pub result: u32,
    pub damage: i64,
    pub sacrifice: Option<(crate::PermanentType, u16)>,
    pub opponents_only: bool,
}

/// A single controller-owned copy of the currently attached artifact.
#[derive(Clone, Copy, Debug)]
pub(super) struct AttachedArtifactCopy;

/// Source-owned slot used by the paid-kind recorder and its reader.
pub(super) const PAID_MANA_KIND_SLOT: u16 = 0;

/// Operands of a delayed optional action, retained until its consumer checks
/// the event subject and the payment receipt.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DelayedCombatFact {
    EventSubjectPowerDamage {
        slot: u16,
        index: u16,
    },
    EventSubjectNoCombatAssignment,
    SourceCounter(crate::CounterKind),
    GainLifePower {
        slot: u16,
        index: u16,
    },
    NoCombatAssignment {
        slot: u16,
        index: u16,
    },
    OptionalAction {
        result: u32,
        action: Vec<DelayedCombatFact>,
    },
    PaymentChoice {
        result: u32,
        paid: Vec<DelayedCombatFact>,
        declined: Vec<DelayedCombatFact>,
    },
}

/// Independently read instructions in a per-point replacement branch.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum PointReplacementFact {
    RemoveSourceCounter(crate::CounterKind),
    PreventPoint,
}

/// Facts produced by individual instructions in a draw replacement body.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DrawReplacementFact {
    Cancel,
    LookControllerTopX {
        result: u32,
    },
    ChooseObservedOne {
        observed: u32,
        result: u32,
    },
    BottomRandomRemainder {
        observed: u32,
        selected: u32,
    },
    DrawControllerOne,
    DrawControllerEventAmount,
    DrawEventPlayerOne,
    GainControllerLife(i64),
    OptionalControllerAction {
        result: u32,
        action: Vec<DrawReplacementFact>,
    },
    WishControllerAnyUnrevealed,
    RevealTop {
        result: u32,
        player: DrawPlayer,
    },
    OptionalLifePayment {
        result: u32,
        life: i64,
    },
    MoveToOwnersGraveyard(DrawObject),
    PaymentChoice {
        result: u32,
        paid: Vec<DrawReplacementFact>,
        declined: Vec<DrawReplacementFact>,
    },
    CreatureObservedChoice {
        result: u32,
        matched: Vec<DrawReplacementFact>,
        otherwise: Vec<DrawReplacementFact>,
    },
    ControllerAttackExceptionUntilNextTurn,
    Choice(Vec<Vec<DrawReplacementFact>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DrawPlayer {
    Controller,
    EventSubject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DrawObject {
    LibraryTop(DrawPlayer),
    Observed(u32),
}

/// One independently lowered damage-event modification.
#[derive(Debug)]
pub(super) enum DamageReplacementFact {
    RedirectAllTo(ir::PlayerRef),
}

/// Ordered operations in a destruction replacement.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DestructionReplacementFact {
    Cancel,
    RemoveDamageFromEventSubject,
}

/// A target tap and its payment receipt, before or inside the paid branch.
#[derive(Clone, Copy, Debug)]
pub(super) struct TapManaPayment {
    pub result: u32,
    pub target: Register,
    pub in_branch: bool,
}

/// A source capture is declared for the entire damage program. When an
/// instruction first names a target, earlier implicit sources must be bound.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum DamageSource {
    #[default]
    None,
    Implicit,
    Explicit,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum ChosenDamageSource {
    /// The colors of an actual payment or of the objects named by a query.
    MatchingColors {
        result: u32,
        mask: Register,
    },
    Filtered {
        result: u32,
        kind: vizier_rules::ChosenSourceFilterKind,
        mask: i64,
    },
    Unblocked {
        result: u32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum AttachedCounter {
    Placed,
    Checked(u32),
    HostPlaced,
    HostChecked(u32),
    HostDamaged(u32),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SourceCounterRemoval {
    Removed(crate::CounterKind),
    Checked(crate::CounterKind),
}

/// Independently lowered operands waiting for the deployed source restriction contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceUntapFact {
    Shroud,
    Skip,
    Tapped,
}

/// Operands collected independently for a counted token and life branch.
pub(super) enum CountedBranchFact {
    Tokens(Box<crate::TokenSpec>, ir::Expr),
    Life(ir::Expr),
}

/// Facts for a cast-origin guarded exile receipt and its optional consumer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum EnergyCastFact {
    Gain(u32),
    ExileNonland(u32),
    CastForEnergy(u32),
    CastFromHand {
        then: Vec<Self>,
        otherwise: Vec<Self>,
    },
    OptionalController(Vec<Self>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ObservedSnowBonus {
    pub color: crate::ManaColor,
    pub normal: u32,
    pub extra: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ObservedRewardStage {
    Optional,
    Mana,
}

#[derive(Debug)]
pub(super) struct DestructionPayment {
    pub destroyed: u32,
    pub land: crate::BasicLandType,
    pub regeneration: bool,
    pub payment: Option<(u32, u32)>,
    pub player: Option<u32>,
}

/// Independent operands awaiting the deployed two-group counter/control procedure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CounterControl {
    Candidate(u16),
    Announced { counters: u16, control: u16 },
    Counters { control: u16 },
    Control { control: u16 },
    Untapped { control: u16 },
    Complete,
}

/// One chosen set under the name that the consuming operation reads.
#[derive(Clone, Copy, Debug)]
pub(super) struct Prepared {
    pub(super) binding: u32,
    pub(super) set: Register,
    pub(super) maximum: u16,
    /// The set was chosen among permanents on the battlefield.
    pub(super) permanents: bool,
    pub(super) read: bool,
}

/// A clash observed by this trigger. Allocate the parameter on the first read.
#[derive(Debug, Default)]
pub(super) struct ClashOutcome {
    pub(super) amount: Option<Register>,
}

/// The program under construction and what its references can read.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent frame admission facts"
)]
#[derive(Debug, Default)]
pub struct Scope {
    /// Player sets of a completed vote, bound only when the trigger reads them.
    pub(super) voter_sets: Option<[Option<Register>; 2]>,
    /// One mandatory private choice and the pending guess about it.
    pub(super) single_hand_choice: Option<(u32, Register)>,
    pub(super) guess: Option<super::guess::Receipt>,
    /// Result of this controller's observed clash, if the frame admits it.
    pub(super) clash_outcome: Option<ClashOutcome>,
    /// The abilities of the emblem that this program creates.
    pub(super) emblem: Vec<super::frame::NodeAbility>,
    /// The body that follows the prevention of a created effect.
    pub(super) effect_body: Option<Box<super::NodeBody>>,
    /// The one source of the prevented damage, as such a body reads it.
    pub(super) dealer: Option<Register>,
    /// The parameter for the object that would have received prevented
    /// damage.
    pub(super) replaced_object: Option<Register>,
    /// The announced target that a prevention body names, as its parameter.
    pub(super) rider_target: Option<Register>,
    /// The cards that the next offer casts copies of.
    pub(super) offered_copies: Option<super::offered_copies::OfferedCopies>,
    /// Independently lowered operands for the labeled combat partition action.
    pub(super) combat_partition: Option<CombatPartition>,
    /// The members of the grouped event of this program's trigger.
    pub(super) event_members: Option<super::event_members::Members>,
    /// A whole declaration by creatures controlled by this ability's controller.
    pub(super) controlled_attack_declaration: bool,
    /// The program states the X of an activation, so a number of "the exiled
    /// card" is the sum over each such card (rule 607.3).
    pub(super) stated_x: bool,
    /// A cost is being determined, before the spell's cast is recorded.
    pub(super) spell_unrecorded: bool,
    /// A condition program that is read only while its source is in its
    /// zone, so a relation of the source is current.
    pub(super) live_condition: bool,
    /// A condition program whose observer supplies the object of its event,
    /// which a test can also take as an operand.
    pub(super) condition_object: bool,
    /// A condition program of an event of the source, where a test that
    /// compares with the event's object compares with the source.
    pub(super) condition_source_subject: bool,
    /// A program of an entry: the event's subject is the entering source,
    /// whose controller is the ability's controller.
    pub(super) entering_source: bool,
    /// The condition has tested that the source is attacking, so its
    /// defending player exists (rule 508.5).
    pub(super) defending_player_tested: bool,
    /// A targeted payment receipt and its conversion consumer, in order.
    pub(super) counter_mana_conversion:
        Option<(crate::ManaColor, crate::ManaSpendRestrictionSpec, bool)>,

    /// A history-selected battlefield move awaiting its control-loss consumer.
    pub(super) damage_death_move: Option<u32>,
    pub(super) damage_death_complete: bool,
    pub(super) scheduled_successor_payload: bool,
    pub(super) scheduled_successor_complete: bool,
    pub(super) counter_control: Option<CounterControl>,
    pub(super) spent_x_face_down: Option<SpentXFaceDown>,
    pub(super) spent_x_consumed: bool,
    /// Source converted by the immediately preceding executable action.
    pub(super) converted_source: Option<Register>,
    /// Mandatory conversion payment awaiting its tested receipt.
    pub(super) conversion_payment: Option<(u32, Register, Register)>,
    /// Stages of a bounded event-amount repetition, consumed in order.
    pub(super) life_loss_repeat: Option<LifeLossRepeat>,
    pub(super) snow_mana_bonus: Option<ObservedSnowBonus>,
    pub(super) observed_reward_stage: Option<ObservedRewardStage>,
    pub(super) observed_reward: Option<super::mana::ObservedManaReward>,
    /// Destruction and object-payment operands waiting for their damage consumer.
    pub(super) destruction_payment: Option<DestructionPayment>,
    /// Damage awaiting the matching performed-sacrifice exile.
    pub(super) sacrifice_power_damage: Option<Register>,
    /// The declaration supplies its player and the exact declared attacker set.
    pub(super) attack_declaration: bool,
    /// The most recent single-target counter placement, available to a
    /// consecutive counter-dependent continuous effect.
    pub(super) target_counter_placement: Option<(u16, u16, crate::CounterKind)>,
    /// A first, single-target counter placement whose next instruction may
    /// read the resulting characteristics for a conditional ability grant.
    pub(super) conditional_grant_counter_prefix: Option<(u16, u16)>,
    /// Resolution payment receipt available to the paid continuation.
    pub(super) moved_payment_count: Option<(u32, Option<Register>)>,
    /// What each part of an open resolution payment took.
    pub(super) paid: BTreeMap<(u32, u32), super::paid::Paid>,
    /// The single move payment whose result is read in its paid branch.
    pub(super) recorded_payment: Option<u32>,
    /// Counters removed by the active resolution payment.
    pub(super) removed_counter_count: Option<(u32, Option<Register>)>,
    /// The change of a counter removal that the current payment made, for
    /// the paid branch.
    pub(super) paid_removal: Option<Register>,
    /// The top card revealed by the immediately enclosing paid continuation.
    pub(super) paid_revealed_top: Option<Register>,
    /// Ordered typed operands awaiting the named library action.
    pub(super) consultation: Option<super::consultation::Stage>,
    /// Receipt for cards actually put into a graveyard by a bounded mill.
    pub(super) milled_creatures: Option<u32>,
    /// Named value and reveal receipt awaiting their conditional consumers.
    pub(super) named_top: Option<super::named_top::Binding>,
    /// Active player captured for a live attack requirement and its delayed consumer.
    pub(super) registered_attack_player: Option<Register>,
    /// Receipt and independently lowered attack requirement awaiting its delayed consumer.
    pub(super) target_mana_payment: Option<(u32, u8)>,
    pub(super) target_mana_payment_complete: bool,
    /// Delayed body reads the player and turn captured at registration.
    pub(super) registration_turn_payload: bool,
    /// Subgame receipt and its selected result set, consumed by the aftermath.
    pub(super) subgame: Option<(u32, Option<crate::SubgameResultPlayers>, bool)>,
    /// A target group whose sequential connive decisions need their subset consumer.
    pub(super) connive_group: Option<u16>,
    /// A private hand selection awaiting a face-down consumer.
    pub(super) face_down_hand: Option<u32>,
    /// A resolution-time subset of a previously announced target group.
    pub(super) prepared_target_subset: Option<(u32, u16)>,
    /// A resolved spell's combat observer supplies the unblocked attacker,
    /// independently of the spell object that created the ability.
    pub(super) unblocked_attacker: Option<Register>,
    /// An independently emitted untap can be promoted to the deployed
    /// combat subscription producer while its exact program remains intact.
    pub(super) block_untap: Option<Box<(crate::ObjectSetSelector, vizier_rules::Program)>>,
    /// A created block subscription asks its payload to bind its own pump.
    pub(super) block_pump: Option<bool>,
    /// An opponent-selected target needs a consumer with the deployed chooser contract.
    pub(super) opponent_target_chooser: bool,
    /// The first target is one object that an opponent controls.
    pub(super) first_target_of_opponent: bool,
    /// Equal damage to two independently announced targets was bound by the damage owner.
    pub(super) opponent_target_damage: bool,
    /// Cards publicly revealed from one player's hand in the previous step.
    pub(super) revealed_hand: Option<(Register, Register)>,
    /// An announced graveyard attachment group awaiting its movement consumer.
    pub(super) attachment_return_group: Option<u16>,
    /// A plain departure of the creature attached to the source Aura.
    pub(super) attached_departure: bool,
    pub(super) attached_graveyard_event: bool,
    pub(super) aura_host_return: Option<u32>,
    pub(super) aura_payload_host: Option<u32>,
    pub(super) aura_payload_seen: bool,
    pub(super) aura_schedule_complete: bool,
    /// The departure's source-successor and controller operands were consumed.
    pub(super) attached_departure_return: bool,
    /// Hand-to-library transition and the search that consumes its receipt.
    pub(super) hand_exchange: Option<HandExchange>,
    /// A hand discard that precedes an independent top-library move.
    pub(super) discarded_hand: Option<Register>,
    /// An optional single-target move waiting for the frame's target contract.
    pub(super) optional_target_hand_move: bool,
    /// Owned graveyard cards awaiting the shuffle that makes their library order immaterial.
    pub(super) library_transfer: Option<super::library_transfer::LibraryTransfer>,
    pub(super) draw_settlement: Option<super::body::draw_settlement::Stage>,
    /// Candidates sampled by an uncalled per-object coin series.
    pub(super) object_coins: Option<Register>,
    pub(super) repeated_choice: Option<super::body::repeated_choice::State>,
    pub(super) in_repeated_choice: bool,
    /// Facts collected from one repeating uncalled-coin process.
    pub(super) coin_process: Option<super::coin::Process>,
    pub(super) life_stakes: Option<super::coin::LifeStakes>,
    pub(super) permanent_round: Option<super::permanent_round::State>,
    pub(super) coordinated_taps: Option<super::coordinated_taps::Stage>,
    /// A paid look, its tested relation and its reveal are distinct choices.
    pub(super) inspection: Option<super::flow::inspection::Stage>,
    /// The grant's incarnation is supplied only for a validated companion program.
    pub(super) granting_object_available: bool,
    /// A single creation whose receipt can feed the attachment-counter action.
    pub(super) attachment_token_receipt: Option<u32>,
    /// An attached artifact copy awaits its independently lowered name-group guard.
    pub(super) attached_artifact_copy: Option<AttachedArtifactCopy>,
    pub(super) granting_object: Option<Register>,
    pub(super) aura_change: Option<Box<super::reversible_aura::Pending>>,
    /// Resolution tap payment awaiting its guarded mana production.
    pub(super) tap_mana_payment: Option<TapManaPayment>,
    /// A step player's optional mana payment awaiting its result test.
    pub(super) step_host_payment: Option<(u32, crate::ManaCostExpr)>,
    /// Source ante payment and its exact receipt while lowering its continuation.
    pub(super) source_ante_payment: Option<(u32, Register, Register, bool)>,
    /// The declined continuation is being lowered against the captured host.
    pub(super) step_host_payment_branch: bool,
    /// A face-down top-library exile awaiting its scheduled successor move.
    pub(super) face_down_top_exile: Option<u32>,
    pub(super) cloak_target_pile: Option<(u32, u16, Register)>,
    /// Choice and exile receipts awaiting the disguise pile consumer.
    pub(super) cloak_disguise_pile: Option<super::cloak::Pile>,
    /// The delayed payload may consume precisely this exile successor.
    pub(super) face_down_return: Option<u32>,
    pub(super) face_down_return_consumed: bool,
    pub emitter: Emitter,
    /// Counter kind that the final instruction needs after a source placement.
    pub(super) source_count_dependency: Option<crate::CounterKind>,
    /// A source counter proposal whose post-change count may be tested.
    pub(super) source_counter_placement: Option<(crate::CounterKind, Register, Register)>,
    /// The count that a condition reads after that proposal.
    pub(super) source_counter_test: Option<Register>,
    /// A number read counters after a counter change of the same resolution.
    pub(super) counts_after_change: bool,
    pub(super) source_untap: Option<SourceUntapFact>,
    /// A conditional emitted a decision requiring whole-program admission.
    pub(super) branch_decision: bool,
    /// A bounded top-library move awaiting its immediately following grant.
    pub(super) top_play_candidate: bool,
    pub(super) top_play_move: Option<u32>,
    pub(super) alternate_top_branch: bool,
    pub(super) alternate_top_move: Option<(u32, AlternateTopCount)>,
    pub(super) alternate_top: Option<AlternateTop>,
    /// Share repeated initial amounts, including both axes of a pump.
    pub(super) last_aggregate: Option<Box<super::aggregate::Read>>,
    /// A damage proposal can inherit a previously captured source.
    pub damage_source: DamageSource,
    /// A source spell's creature-damage protection awaiting its damage instruction.
    pub(super) creature_damage_protection: bool,
    /// A single-target damage proposal whose committed receipt may be read
    /// by a later instruction in this straight-line body.
    pub(super) damage_receipt: Option<(u32, i64)>,
    /// A mixed damage recipient narrowed to a creature in the current branch.
    pub(super) creature_recipient: Option<(u16, u16, Register)>,
    /// A shield result that a later delayed instruction may consume.
    pub(super) prevention_receipt: Option<(u32, u16, u16)>,
    /// Delayed counter payload being lowered independently of its shield.
    pub(super) prevention_payload: bool,
    pub(super) prevention_counter: Option<(u32, u16, u16, crate::CounterKind)>,
    /// Pending source decision, consumed by the immediately following replacement.
    pub(super) chosen_damage_source: Option<ChosenDamageSource>,
    /// An unannounced random opponent awaiting its combat requirement.
    pub(super) random_opponent: bool,
    /// A source-relative action reads the attachment relation at resolution.
    pub(super) uses_attached_object: bool,
    pub bindings: Bindings,
    /// The only chosen cost object and its parameter, allocated on first read.
    pub(super) payment_input: Option<super::payment_input::PaidObject>,
    /// An object paid for the activation occupies the preselected slot.
    pub(super) chooses_cost_object: bool,
    pub(super) paid_object: Option<Register>,
    /// A face keyword whose action the engine runs when resolution begins.
    pub(super) resolution_keyword: Option<super::keyword::NodeKeyword>,
    /// The keyword actions the body performs, such as "Mill" (rule 701).
    pub keyword_actions: BTreeSet<&'static str>,
    /// Goad's optional action uses its own Boolean continuation.
    pub(super) goad_action: bool,
    /// The token definitions the program binds, in the order of its
    /// definition parameters.
    pub tokens: Vec<crate::TokenSpec>,
    /// The contribution programs of the continuous effect the body creates.
    pub continuous: Vec<vizier_rules::Program>,
    /// A chosen landwalk contribution awaiting its captured-target schedule.
    pub(super) chosen_snow_landwalk: bool,
    /// A target-bound grant that snapshots its source's recorded color.
    pub(super) source_chosen_color_protection: bool,
    /// A source counter proposal awaiting its source-bound value choice.
    pub(super) source_counter_choice: Option<Register>,
    /// A source subtype test awaiting its source-only continuous effect.
    pub(super) source_subtype_guard: bool,
    /// The source incarnation captured by a preceding continuous effect.
    pub(super) continuous_source: Option<Register>,
    /// A departure subscription supplies this fixed payload incarnation.
    pub(super) departure_payload: Option<Register>,
    /// First reciprocal departure subscription, awaiting its opposite.
    pub(super) exile_payment: Option<Box<super::flow::exile_payment::Exile>>,
    pub(super) departure_pair: Option<(bool, u16, u16)>,
    /// A sacrifice of that incarnation by the subscription's controller.
    pub(super) departure_controller_sacrifice: bool,
    /// The first creation permits another independently captured pump.
    pub(super) continuous_repeatable: bool,
    /// The locked pump target with an additional conditional keyword.
    pub(super) conditional_keyword: Option<Register>,
    /// The keywords the body grants, which the catalog registers.
    pub keywords: Vec<crate::GrantedKeyword>,
    /// The one printed name that the program conjures.
    pub(super) conjured: Vec<String>,
    /// The kinds an activated mana ability lets its controller choose
    /// between, in printed order. The choice is the program's last
    /// parameter, which the engine binds from the activation command.
    pub mana_choice: Option<Vec<crate::ManaColor>>,
    /// The result and kind register of a single-color production. A later
    /// color change reads that result, never the last unrelated choice.
    pub(super) produced_color: Option<(u32, Register)>,
    /// Narrows `mana_choice` to the colors of the permanents it accepts.
    pub mana_colors_among: Option<crate::TargetSpecPredicate>,
    /// One production can restrict the use of all the mana it adds.
    pub mana_restriction: Option<crate::ManaSpendRestrictionSpec>,
    /// A placed event-subject counter awaiting its threshold and consumer.
    pub(super) attached_counter: Option<AttachedCounter>,
    pub(super) source_counter_removal: Option<SourceCounterRemoval>,
    /// A branch guard consumed by a resolution sacrifice choice.
    pub(super) sacrifice_unless: Option<vizier_content_magic::OpponentCounterThreshold>,
    /// A single permanent chosen by the trigger controller on resolution.
    pub controller_sacrifice: Option<Box<crate::ResolutionSacrificeSpec>>,
    /// The result of a mandatory single-object resolution sacrifice.
    pub(super) sacrifice_receipt: Option<u32>,
    /// A subtype guard over that receipt, awaiting its effect.
    pub(super) sacrifice_subtype: Option<&'static str>,
    pub(super) sacrifice_subtype_used: bool,
    /// An opponent-selected sacrifice awaiting its staged payment consumer.
    pub(super) opponent_sacrifice_pending: bool,
    /// The selected object and controller facts inside a player action.
    pub(super) player_control_choice: Option<super::operation::players_do::Choice>,
    /// A player action waiting for its unavailable-payment continuation.
    pub(super) unpaid_opponent_control: bool,
    /// The current payment branch runs only after sacrificing this source.
    pub(super) paid_source_sacrifice: bool,
    /// A mandatory nontoken sacrifice awaiting its shortfall consumer.
    pub(super) damage_sacrifice: Option<u32>,
    /// How many mana productions the body lowered.
    pub mana_productions: u16,
    /// The result of an instruction that always adds mana.
    pub(super) mana_result: Option<u32>,
    /// A final instruction records the one mana unit paid for this activation.
    pub(super) notes_paid_mana_kind: bool,
    pub(super) linked_payment: Option<super::linked_payment::Stage>,
    /// This production reads the source-owned stored mana kind.
    pub(super) reads_noted_mana_kind: bool,
    /// A number of earlier casts that the trigger stores for this body.
    pub(super) prior_casts: Option<super::prior_casts::Read>,
    /// The linked-exile receipt is read from the source after activation costs.
    pub(super) restores_linked_exile_mana: bool,
    /// What resolves the body. A decision waits for a player, and the
    /// engine resumes only some shapes in some frames.
    pub resolution: Resolution,
    /// A public value decision and the continuation that consumes it.
    pub(super) choice: Option<super::chosen::Choice>,
    /// The creature type that this resolution chose, for later reads.
    pub(super) chosen_subtype: Option<Register>,
    /// Public creature type answers in player visit order.
    pub(super) chosen_subtypes: Option<Register>,
    /// Public color answers in player visit order.
    pub(super) chosen_colors: Option<Register>,
    /// The color that this resolution chose, once a filter has asked for it.
    pub(super) chosen_color: Option<Register>,
    /// The card name that this resolution chose.
    pub(super) chosen_name: Option<Register>,
    /// One branch of a public choice between granted keywords.
    pub(super) chosen_keyword: Option<crate::GrantedKeyword>,
    /// A listed keyword choice that this resolution made (rule 608.2d).
    pub(super) listed_keywords: Option<super::listed_choice::ListedKeywords>,
    /// A protection quality that waits for its grant.
    pub(super) protection_choice: Option<super::protection_choice::ProtectionChoice>,
    /// The basic land type that this resolution chose.
    pub(super) chosen_basic_land: Option<Register>,
    /// The deck card type that this resolution chose (rules 205.2a and 608.2d).
    pub(super) chosen_card_type: Option<Register>,
    /// The number that this resolution chose from a bounded range (rule 608.2d).
    pub(super) chosen_number: Option<Register>,
    /// The odd or even that this resolution chose: 0 for even, 1 for odd.
    pub(super) chosen_parity: Option<Register>,
    /// Seat direction chosen by this resolution in printed order (left, right).
    pub(super) chosen_direction: Option<Register>,
    /// The step from seat to seat in that direction: one to the left, minus
    /// one to the right.
    pub(super) direction_step: Option<Register>,
    /// The set of zero or one planeswalkers. Empty names the bound player.
    pub(super) chosen_recipient: Option<Register>,
    /// A chosen value that no later instruction has read yet.
    pub(super) unread_choice: Option<Register>,
    /// The player that this resolution chose (CR 608.2d): "that player".
    pub(super) resolution_player: Option<Register>,
    /// The players that this resolution chose, in the order of the choices:
    /// "the second player" is the second entry.
    pub(super) named_players: Vec<Register>,
    /// The set that a prepared selection chose, for the operation that
    /// consumes it.
    pub(super) prepared_set: Option<Prepared>,
    /// How many choices this resolution placed among its instructions.
    pub(super) placed_choices: u8,
    /// The winner and amount produced by a prior auction in this resolution.
    pub(super) winning_bid: Option<(Register, Register)>,
    pub(super) vote: Option<Box<super::voting::Vote>>,
    /// Pending source copy and its creation receipt for a linked move.
    pub(super) copy_creation: Option<(u32, crate::GrantedKeyword)>,
    /// A delayed payload may consume this exact creation receipt.
    pub(super) copy_exile_receipt: Option<u32>,
    /// The proposal inputs of each token creation, by its result. An empty
    /// list marks a result that more than one creation writes.
    pub(super) creations: BTreeMap<u32, Vec<Register>>,
    pub(super) copy_exile_seen: bool,
    pub(super) copy_schedule_complete: bool,
    /// An ordered destruction awaiting damage to the same host controller.
    pub(super) attached_tap_source: bool,
    pub(super) attached_tap_source_bound: bool,
    pub(super) attached_destroy_pending: bool,
    pub(super) attached_destroy_damage_complete: bool,
    pub(super) reattachment: Option<super::reattach::Reattachment>,
    pub(super) target_reattachment: Option<super::reattach::TargetChoice>,
    /// Role of the observing creature when a combat pair triggers.
    pub pair: Option<crate::TriggerSubject>,
    /// The counterpart captured when an ordinary combat pair occurred.
    pub(super) pair_object: Option<Register>,
    /// The attacker and the blocker of the observed pair, after `pair_object`.
    pub(super) pair_members: Option<[Register; 2]>,
    /// Individual instructions of the player-Aura combat continuation.
    pub(super) aura_combat_facts: Vec<super::aura_combat::Fact>,
    pub(super) aura_combat_optional: bool,
    /// The attached object supplied to a source-entry trigger at resolution.
    pub(super) entry_attached_target: Option<Register>,
    /// The opposite creature locked by the parent schedule.
    pub scheduled_pair: Option<(crate::TriggerSubject, Register)>,
    /// A beginning-of-combat declined payment can arm a pair subscription.
    pub(super) beginning_combat: bool,
    pub(super) declined_combat_payment: bool,
    pub(super) combat_pair_scheduled: bool,
    /// The created pair subscription asks its payload for one keyword grant.
    pub(super) pair_keyword_payload: bool,
    pub(super) pair_keyword: Option<crate::GrantedKeyword>,
    /// A delayed payload can read the target captured at registration.
    pub(super) combat_history_target: bool,
    pub(super) color_words_bound: bool,
    /// A mana cost with X or a minus-X loyalty cost binds the announcement.
    pub variable_x: bool,
    /// The receipt of the {X} payment whose consequence is being lowered.
    /// The grammar reads that X as this receipt's number.
    pub(super) offered_x: Option<u32>,
    /// The amount of life paid, while the program that reads it lowers.
    pub(super) life_paid: Option<super::life_payment::LifePaid>,
    /// The program follows a mandatory life payment.
    pub(super) life_payment_open: bool,
    /// The objects each earlier choice selected, by result number: the
    /// register that holds them and the most they can hold.
    pub selections: BTreeMap<u32, (Register, u16)>,
    /// The choices of as many objects as the player wants.
    pub(super) any_number_choices: BTreeSet<u32>,
    /// The choices that the controller made among their own graveyard or
    /// hand, so the chosen cards are theirs.
    pub(super) own_pile_choices: BTreeSet<u32>,
    /// The objects each of those choices offered. "The rest" is this set
    /// without the chosen objects.
    pub(super) offered: BTreeMap<u32, Register>,
    /// The parts of the domain of each search, by result number. Their union
    /// is built only when an instruction names "the rest".
    pub(super) searched_domains: BTreeMap<u32, Vec<Register>>,
    /// The library cards that earlier instructions looked at or revealed.
    pub(super) card_sets: super::card_sets::CardSets,
    /// The objects that chance drew for the selection being lowered.
    pub(super) random_picks: super::chance::Picks,
    /// The result of the amass being lowered, when a later instruction names
    /// it.
    pub(super) amass_read: Option<u32>,
    /// The result that names the Army of the last amass (rule 701.47c).
    pub(super) amassed: Option<u32>,
    /// An amass of this program is staged, so only the instruction cursor
    /// runs it.
    pub(super) amass_staged: bool,
    /// The selections that a choice of permanents made.
    pub(super) chosen_results: std::collections::BTreeSet<u32>,
    /// The selections that note announced permanent targets.
    pub(super) noted_targets: std::collections::BTreeSet<u32>,
    /// The zone of the objects that a choice offered, where one zone held
    /// them all.
    pub(super) selection_origins: BTreeMap<u32, super::return_after::Origin>,
    /// Choices among cards in a zone other than the battlefield or the stack.
    pub(super) card_results: std::collections::BTreeSet<u32>,
    /// The new object of each move that a later instruction names by its
    /// result, with the zone that the move put it into.
    pub(super) moved_objects: BTreeMap<u32, (Register, vizier_rules::RegionKind)>,
    /// The choices that each player of a loop made, by result number.
    pub(super) joint_choices: BTreeMap<u32, JointChoice>,
    /// The cards that the players of a loop revealed from their own hands.
    /// The owner of each card is the player who revealed it.
    pub(super) revealed_by_each: Option<Register>,
    /// The top cards of libraries that an instruction of this resolution
    /// revealed.
    pub(super) revealed_tops: Option<Register>,
    /// Last-known members of a committed destruction, available to counts.
    pub(super) destroyed: Option<DestroyedSet>,
    /// A battlefield exile awaiting its previous-controller draw consumer.
    pub(super) exile_draw: Option<(u32, Register, u16)>,
    pub(super) exile_draw_loop: Option<u32>,
    /// Untapped basic lands selected for a pending tap-result consumer.
    pub(super) tapped_basic_lands: Option<(u32, crate::BasicLandType)>,
    /// Exact live arrivals from committed zone moves, keyed by IR result.
    pub transitions_after: BTreeMap<u32, (Register, u16)>,
    /// The arrivals of the moves that exiled cards face down, by IR result
    /// (rule 406.3a).
    pub(super) face_down_moves: BTreeMap<u32, super::movement::face_down::FaceDownMove>,
    /// The arrivals of the exile whose own parts the loop of this pass
    /// permits.
    pub(super) own_arrivals: Option<Register>,
    /// The counter into exile whose card a later permission names.
    pub(super) countered: Option<super::play_grant::Countered>,
    /// The exile of an offer whose cards a later permission names.
    pub(super) offered_exile: Option<super::play_offered_exile::OfferedExile>,
    /// How many cards of each library "the top cards of the libraries" are
    /// in the instruction that is lowered now; `None` is one card.
    pub(super) library_depth: Option<u16>,
    /// The arrivals of the mill just before the current instruction, when
    /// that instruction measures them.
    pub(super) milled: Option<vizier_rules::Register>,
    /// Mills and exiles of card sets whose arrivals a later read can bind.
    pub(super) batch_moves: BTreeMap<u32, super::move_results::Producer>,
    /// The open blocks that are a branch of "if" or "may", which runs at most
    /// once. A receipt of such a block holds until the block ends.
    pub(super) branch_blocks: usize,
    /// The choices whose whole domain is cards of one zone, by IR result.
    pub(super) card_selections: BTreeMap<u32, vizier_rules::PlayZone>,
    /// The arrivals that the description of a library scan holds, keyed by
    /// the IR result of the scan.
    pub(super) scan_matches: BTreeMap<u32, Register>,
    /// The scans that stop at one card, so that "that card" names all that
    /// their description holds.
    pub(super) scan_single: BTreeSet<u32>,
    /// The objects that a note or a counter selection named, keyed by its
    /// result. Only a later read of that result takes them; they are no
    /// pending choice.
    pub(super) named_sets: BTreeMap<u32, (Register, u16)>,
    /// In a delayed body, the results of the creating program that moved
    /// objects. The body can read only those that the trigger captured.
    pub(super) outer_moves: BTreeSet<u32>,
    /// A single named removal, identified by the instruction result and
    /// its signed delta. Allocate its receipt only if a later operand reads it.
    pub(super) removal: Option<CounterRemoval>,
    /// The subjects fixed by earlier continuous effects in this block.
    pub affected_sets: BTreeMap<u32, (Register, u16)>,
    /// The member that an effect on a set is being created for, while its
    /// values are read.
    pub(super) affected_item: Option<Register>,
    /// A player rule's beneficiary when its use triggers another program.
    pub(super) affected_player: Option<Register>,
    /// The effect being lowered grants a static ability for a duration, so
    /// the recipient holds an instance of it.
    pub(super) static_instance: bool,
    /// Moves that can be promoted when their arrivals are first read.
    pub transition_producers: BTreeSet<u32>,
    /// The exiles of cards from the top of the ability controller's own
    /// library, by IR result. That player owns each of the arrivals.
    pub(super) own_top_exiles: BTreeSet<u32>,
    /// A successor grant waiting for its departure replacement.
    pub(super) arrival_grant: Option<(u32, Box<super::group::NodePart>)>,
    /// Plain single-target battlefield moves available to a linked followup.
    pub(super) battlefield_transition_producers: BTreeMap<u32, Register>,
    /// An activated ability whose cost leaves its source in place.
    pub(super) activated_source_stays: bool,
    /// Whether the triggering event is the source's own entry or exit.
    pub source_event: bool,
    /// The enclosing trigger observes a step or phase.
    pub step_event: bool,
    /// An acquisition-history query awaits the supported trigger invocation.
    pub(super) source_acquisition_history: bool,
    pub(super) exploit_read: bool,
    /// The body reads the stack incarnation from an activation event.
    pub(super) activated_stack_read: bool,
    /// The parameter that holds the spell or ability that chose the target
    /// of the triggering event.
    pub(super) targeting_stack: Option<Register>,
    /// The instructions that move the cast spell of the event.
    pub(super) stack_movers: BTreeSet<u32>,
    /// The parameter that holds the cast spell which a copy names.
    pub(super) observed_stack_object: Option<Register>,
    /// The triggering event is the source entering the battlefield.
    pub source_entry: bool,
    /// The event's object is the source: "it" names the source.
    pub(super) event_is_source: bool,
    /// The source is the dealer of the event's damage.
    pub(super) source_deals_damage: bool,
    /// Source-entry context, including mode bodies without event bindings.
    pub(super) attachment_source_entry: bool,
    /// A triggered mode reads its source's attachment at resolution, with LKI.
    pub(super) triggered_mode: bool,
    /// A mode of an activated ability reads the attachment in the same way.
    pub(super) activated_mode: bool,
    /// The body of a triggered ability that the card prints or an effect
    /// grants. A delayed or reflexive body does not set it.
    pub(super) own_trigger: bool,
    /// The object produced by this event's move to the graveyard.
    pub graveyard_successor: EventBinding,
    /// The destination of a single zone event whose successor can be captured.
    pub(super) event_successor_zone: Option<crate::AbilityZone>,
    /// The trigger observed a card reach a graveyard (rule 603.6c).
    pub(super) graveyard_arrival: bool,
    /// The card of that event, once an instruction reads it.
    pub(super) event_card: super::event_successor::EventCard,
    /// A payment bound the event's new card, so the trigger must capture it.
    pub(super) arrival_paid: bool,
    /// One card discarded by the controller, wherever it ended up.
    pub(super) discarded_card: Option<super::objects::DiscardedCard>,
    /// The target value of the permanent observed by a step or payment owner.
    pub event_subject: Option<Register>,
    pub(super) subject_role: super::event_subject::Role,
    /// The original attacking, tapped or activated object (608.2h).
    pub(super) subject_reference: Option<Register>,
    /// The body is the value of a static ability, read with characteristics.
    pub(super) static_value: bool,
    /// That value reads the permanent that the source is attached to.
    pub(super) reads_attached_value: bool,
    /// Whether that effect consumed its event subject.
    pub event_subject_read: bool,
    /// The zone capture and its shared object parameter, allocated on first use.
    pub(super) observed_permanent: Option<super::event_subject::ObservedPermanent>,
    pub observed_object: Option<Register>,
    /// A turn boundary or combat damage event may supply a player.
    pub event_player: EventPlayer,
    /// Result of the source-relative active-player chosen-color count.
    pub(super) active_chosen_color_count: Option<Register>,
    /// Only the enclosed loop body can read this player's register.
    pub loop_player: Option<(u32, Register)>,
    /// The open loop runs one whole visit after another, so a choice of the
    /// visited player can wait inside the visit.
    pub(super) whole_visit: bool,
    /// The results of the looks and the searches of the visited player in
    /// such a visit. No other player sees their cards.
    pub(super) visitor_saw: BTreeSet<u32>,
    /// Only the enclosed body of a loop over objects can read this object's
    /// register.
    pub(super) loop_object: Option<(u32, Register)>,
    /// The binding of the visited object, its controller and its owner.
    pub(super) visited_players: Option<(u32, Register, Register)>,
    /// The process of the enclosing program starts where the resolution does.
    pub(super) restartable: bool,
    /// The number of runs of the enclosing process, when it has one.
    pub(super) repeat_runs: Option<Register>,
    /// The program has the mark of a process, which holds one.
    pub(super) process_mark: bool,
    /// The player of the current visit of an offer in turn order, whom
    /// "any player" names in the cost (rule 101.4).
    pub(super) willing: Option<Register>,
    /// Results by which a loop of all players moved each player's own cards,
    /// so that a later loop can name "the cards they" moved.
    pub(super) each_player_moves: std::collections::BTreeSet<u32>,
    /// Results by which each visit of a loop moved only objects that its
    /// player owns. The loop need not visit all players.
    pub(super) own_card_moves: std::collections::BTreeSet<u32>,
    /// Those of them that put cards into the library of that player.
    pub(super) cards_to_library: std::collections::BTreeSet<u32>,
    /// The result of the loop whose visits kept how many objects each player
    /// moved.
    pub(super) moved_tally: Option<u32>,
    /// The cards of the last joint discard of this program.
    pub(super) joint_discard: Option<Register>,
    /// The friends that the controller chose.
    pub(super) friends: Option<super::friend_or_foe::Friends>,
    /// The instruction results that conditions of this program name.
    pub(super) named_takers: Option<super::loop_takers::Named>,
    /// Whether the next instruction is a loop in which each player draws.
    pub(super) draw_loop_follows: bool,
    /// By the result of a loop in which each opponent discards one card: the
    /// discarded cards, one for each opponent who could discard.
    pub(super) one_card_discards: std::collections::BTreeMap<u32, Register>,
    /// The player currently drawing cards or gaining or losing life.
    pub acting_player: Option<Register>,
    /// The history of the acting player holds each earlier instruction, so a
    /// total of it can be read inside the loop over those players.
    pub(super) acting_history: bool,
    /// The opponent named by the promise, only in a gift delivery (702.174).
    pub gift_recipient: Option<Register>,
    /// The exact permanent a resolving spell became (rule 400.7).
    pub spell_permanent: Option<Register>,
    /// The amount in this damage event, bound only if the body reads it.
    pub damage_amount: EventAmount,
    /// Original stack incarnation carried by an ordinary spell-cast event.
    pub(super) cast_spell: Option<Register>,
    /// The announced objects that earlier instructions moved, by result.
    /// The announced cards that a move took to a hand or a library.
    pub(super) hidden_departures: std::collections::BTreeSet<u16>,
    /// Whose zones a search looked through, by the result of the search and
    /// of the moves of what it found: every found card has that owner.
    pub(super) searched_owners: BTreeMap<u32, ir::PlayerRef>,
    /// The one card that each result moved to a hidden zone, as it was.
    pub(super) hidden_moves: BTreeMap<u32, Register>,
    /// A choice of one of two targets, and the move of the chosen one.
    pub(super) pairs: super::target_pair::Pairs,
    /// The results that exiled an announced permanent or spell.
    pub(super) moved_permanents: std::collections::BTreeSet<u32>,
    pub(super) moved_targets: BTreeMap<u32, super::object_condition::Moved>,
    /// The answer to the offer of each move that its player can decline. The
    /// target of a declined move keeps its facts, but nothing moved "this way".
    pub(super) declinable_moves: BTreeMap<u32, Register>,
    pub(super) spell_payment: Option<Register>,
    /// Kicker payments for this source are captured when it enters.
    pub(super) times_kicked: Option<Register>,
    /// X is captured before the entering spell's stack incarnation disappears.
    pub(super) source_cast_x: Option<Register>,
    /// Turn-start snapshot requested by an `AsOf` expression.
    pub(super) turn_start_untapped_lands: Option<Register>,
    /// Which part of the resolution the current instruction can govern.
    pub extent: Extent,
    /// This instruction ends a straight-line body. A live-source guard
    /// must never discard an independent later effect (rule 113.7a).
    pub final_step: bool,
    /// The current instruction belongs directly to the whole body.
    pub(super) whole_step: bool,
    /// The next instruction tests a condition, so it can read what this one
    /// did.
    pub(super) test_follows: bool,
    /// The next instruction sacrifices the source if it has no counter left.
    /// The counter removal before it then compiles together with it.
    pub(super) counter_sacrifice_follows: bool,
    /// A source-only combat shield uses a capture shared by the program.
    pub(super) source_combat_marker: bool,
    /// Created-replacement program decoders accept spell and activated
    /// resolution programs; true identifies an activated source permanent.
    pub(super) created_replacement_frame: Option<bool>,
    /// The program ends with a later registration. Keep fixed values in
    /// the contribution so they do not become trigger payload slots.
    pub before_delay: bool,
    /// A later registration uses the capture slots even when other steps follow.
    pub(super) pending_registration: bool,
    /// This body executes as a separately linked step-boundary trigger.
    pub(super) delayed_boundary_payload: bool,
    /// A delayed payload that reads an object of its creator. It acts on
    /// that object only while it is the same object (rule 603.7c).
    pub(super) delayed_captured: bool,
    /// The reference of the creator that a delayed body reads, with the
    /// payload's target value of that one object.
    pub(super) scheduled_object: Option<(super::delayed_captures::Captured, Register)>,
    /// The parameter for the number that the creator of this created
    /// ability kept.
    pub(super) kept_number: Option<Register>,
    /// The parameters of the object and of the player that the creator of
    /// this created ability kept.
    pub(super) held_object: Option<Register>,
    pub(super) held_player: Option<Register>,
    /// The intervening "if" of the delayed trigger that is being lowered,
    /// until the schedule that attaches it takes it.
    pub(super) presence: Option<super::delayed_presence::Presence>,
    /// The zone that the set being read is restricted to, as in "the exiled
    /// cards" that are still in exile.
    pub(super) zone_restriction: Option<ir::EventZone>,
    /// A number or a test is being read, so the objects count as they were
    /// (rule 608.2h). No action takes such a set.
    pub(super) past_read: bool,
    /// The card moves of a repeated process.
    pub(super) pass_moves: BTreeSet<u32>,
    /// The choices that only cards can answer, by IR result.
    pub(super) card_choices: BTreeSet<u32>,
    /// The movers of a repeated process that starts its resolution.
    pub(super) process_movers: BTreeSet<u32>,
    /// Why an instruction with no receipt has none, for the name of the gap.
    pub(super) unreported: BTreeMap<u32, &'static str>,
    /// The results whose cards went into a hand, which is hidden.
    pub(super) hand_results: BTreeSet<u32>,
    /// The capture that holds, for the result of a payment that each object of
    /// a loop was offered, the objects that nobody paid for.
    pub(super) unpaid_sets: BTreeMap<u32, u16>,
    /// What this ability can prove about itself when it creates a delayed
    /// trigger.
    pub(super) schedule_parent: super::delayed::general::Parent,
    /// In a delayed body, the creator's event subject is the captured source.
    pub(super) scheduled_source_subject: bool,
    /// The creator observed its own departure. The delayed ability keeps that
    /// source as LKI, separately from any captured successor (603.7e).
    pub(super) scheduled_departure: bool,
    /// The result number of the instruction being lowered.
    pub result: Option<u32>,
    /// Discover's single optional result, identified by the producer's IR binding.
    pub(super) discovered: Option<u32>,
    /// The die results of earlier instructions.
    pub(super) die_rolls: super::die_roll::Rolls,
    /// The coin flips that later instructions can read.
    pub(super) coins: super::coin_receipt::Receipts,
    /// The amounts that payers chose and paid, by the result of the payment.
    pub(super) paid_amounts: BTreeMap<u32, Register>,
    /// A bounded number of payments and its result, for a later reflexive ability.
    pub(super) repeated_mana: Option<(u32, u16)>,
    /// The result of the payments of any amount of life that the players of a
    /// loop made. The tally holds the amount of each.
    pub(super) tallied_payment: Option<u32>,
    /// The greatest number of cards that one player discards in a discard of
    /// every hand, read before the discards.
    pub(super) most_discarded: Option<Register>,
    /// The discard whose per-player numbers a later instruction reads.
    pub(super) discard_share: Option<super::discard_share::Share>,
    /// The set of the players who paid life in this pass of a repeat.
    pub(super) paid_this_pass: Option<u16>,
    /// The piles that earlier instructions made.
    pub(super) piles: super::piles::Receipts,
    /// What the visits of earlier player loops did.
    pub(super) participation: super::participation::Receipts,
    /// A number computed once for later instructions in this program.
    pub bound_numbers: Vec<BoundNumber>,
    /// The choice the engine makes as the ability resolves, before its
    /// program runs: what a library search may find.
    pub object_choice: Option<crate::ResolutionObjectChoiceSpec>,
    /// A controller's hand selection awaiting its reveal and symbol consumer.
    pub(super) hand_symbols: Option<HandSymbols>,
    /// The next instruction reveals what the current one selects.
    pub(super) revealed_next: bool,
    /// The next instruction creates a continuous effect.
    pub(super) continuous_next: bool,
    /// The opponent that the current instruction gives its choice to.
    pub(super) choosing_opponent: Option<Register>,
    /// The opponent of the clash of this program (rule 701.30b).
    pub(super) clash_opponent: Option<Register>,
    pub(super) private_hand_choice: Option<PrivateHandChoice>,
    /// A number chosen on resolution. The upper bound can read announced X.
    pub number_choice: Option<Box<crate::ResolutionNumberChoiceDefinition>>,
    /// A complete single-object library search, emitted by the search owner.
    pub single_library_search: bool,
    /// A private library choice whose filter is emitted before its effects.
    pub instruction_library: Option<InstructionLibraryBinding>,
    /// A single search selection awaiting its independently lowered consumers.
    pub(super) search_single: Option<SearchSingle>,
    /// A complete search of a block waited in its place.
    pub(super) searched_in_place: bool,
    /// Operands for the deployed search-and-move action.
    pub(super) compound_search: Option<SearchSingle>,
    /// A private choice bound to the top cards inspected by this instruction.
    pub inspected_library: bool,
    /// Private top-window facts awaiting their ordered consumer.
    pub(super) library_decision: Option<super::library_decisions::Stage>,
    /// A private fixed-window permutation owns the full continuation.
    pub reorder_observed: bool,
    /// An ordinary spell mode can own its private selection policy.
    pub spell_mode: bool,
    /// This modal lowering is a complete alternative spell body, not one
    /// selectable mode of a larger announcement.
    pub(super) whole_spell_form: bool,
    /// This scope lowers the program of the printed ability itself, not a
    /// scheduled or nested body. A fact of the whole ability reaches the
    /// definition only from here.
    pub(super) owns_program: bool,
    /// The reserved viewer set for a selected library revelation.
    pub selected_viewers: Option<Register>,
    /// This library choice reveals the selected cards before a hand move.
    pub revealed_hand_library: bool,
    /// The payment the engine asks of a player as the ability resolves,
    /// before its program runs: a trigger's "you may pay {N}. If you do".
    pub payment: Option<crate::ResolutionPaymentSpec>,
    /// The optional instruction owns a payment decision and its result.
    pub(super) optional_payment_context: bool,
    /// The two permanent references that must still permit an optional counter move.
    pub(super) optional_counter_transfer: Option<(Register, Register)>,
    pub(super) evidence_receipt: Option<u32>,
    /// What each noted effect instruction did, by its result.
    pub(super) receipts: BTreeMap<u32, super::receipt::Receipt>,
    /// Instructions that a reflexive trigger can test without a receipt.
    pub(super) elected: BTreeMap<u32, super::receipt::elected::Elected>,
    /// Where each instruction with a performed amount is in the program.
    pub(super) performed: BTreeMap<u32, super::performed::Instruction>,
    /// The effect instructions that can change the zone of an object.
    pub(super) movers: BTreeSet<u32>,
    /// The movers that state no result. "The cards put into a graveyard this
    /// way" names the only one without a number.
    pub(super) unnumbered: Vec<super::performed::Instruction>,
    /// Those whose record does not say which of the moved objects "those
    /// cards" names.
    pub(super) unnamed: BTreeSet<u32>,
    /// The counts that later instructions read, bound once for each result.
    pub(super) counted: BTreeMap<u32, super::receipt::Counted>,
    /// The number that the sweep of the stack being lowered leaves for a
    /// later "countered this way", until the instruction is noted.
    pub(super) swept_now: Option<Register>,
    /// Those numbers by their result.
    pub(super) swept: BTreeMap<u32, Register>,
    /// The target slot of the ability that an instruction countered, by its
    /// result.
    pub(super) countered_abilities: BTreeMap<u32, u16>,
    /// The sacrificed permanent that later instructions read, by result.
    pub(super) sacrificed: BTreeMap<u32, Register>,
    /// One controller's share, scoped to the successful test of that result.
    pub(super) sacrifice_share: Option<super::receipt::Share>,
    /// A resolution payment's actual amount and its player, retained for a
    /// later expression that reads this instruction result.
    pub(super) variable_payment: Option<(u32, Register, Register)>,
    /// An unresolved batch election and its fixed damage operand.
    pub(super) batch_payment: Option<BatchPayment>,
    /// The instructions being lowered are the payment of an accepted cost, so
    /// an owner may read an operand that only a payment makes exact.
    pub(super) paying_cost: bool,
    /// The acting player when a cost assigns its action to someone other
    /// than the resolving spell or ability's controller.
    pub(super) other_payer: Option<Register>,
    /// The payment is one visit of a loop, so what it takes is gathered.
    pub(super) gathered_payment: Option<super::flow::accepted_payment::Taken>,
    /// The result of the payments of any amount that the players of a loop
    /// joined in.
    pub(super) joined_payment: Option<u32>,
    /// Selected counter payment awaiting its receipt consumer.
    pub(super) counter_payment: Option<u32>,
    /// Optional action payment whose public color choice awaits its receipt.
    pub(super) color_choice_payment: Option<u32>,
    /// The optional untap's receipt and its announced permanent target.
    pub(super) untap_payment: Option<(u32, Register)>,
    /// The paid branch must emit the source untap before the receipt closes.
    pub(super) untap_payment_branch: bool,
    pub(super) untap_payment_complete: bool,
    /// Attached payment receipt awaiting its conditional consumer.
    pub(super) attached_payment: Option<AttachedPayment>,
    /// Controller of the tapped object retained by the payment executor.
    pub(super) attached_payment_player: Option<Register>,
    /// The controller of the permanent that the source is attached to, once
    /// an instruction outside every block read it.
    pub(super) host_controller: Option<Register>,
    /// A host tap waiting for the combat-removal consumer in a paid branch.
    pub(super) attached_combat_payment: bool,
    pub(super) attached_combat_tap: bool,
    pub(super) payment_alternate: Option<vizier_rules::Program>,
    /// An earlier instruction countered the spell of the triggering event.
    pub(super) countered_subject: bool,
    /// The counter payment continuation holds the Amass that follows it.
    pub(super) amass_after_counter: bool,
    /// Legal group of a plain owner-hand move, available to later consumers.
    pub(super) optional_hand_move: Option<TargetGroup>,
    /// Spell targets whose mana value can be saved before a counter action.
    pub(super) countered_spell_targets: BTreeSet<Register>,
    /// The controller may decline this whole trigger at resolution (rule 603.5).
    pub optional_resolution: bool,
    /// The triggered keyword that the next spell gains. The linked part in
    /// `scheduled` is its ability.
    pub(super) granted_spell_trigger: Option<ir::Mechanic>,
    /// The linked step or reflexive trigger, with its own resolution.
    pub scheduled: Option<Box<super::group::NodePart>>,
    /// Independently granted abilities, separate from any delayed payload.
    pub(super) continuous_grants: Vec<super::group::NodePart>,
    /// The event player may pay to cancel this specific registration.
    pub cancellable_payer: Option<Register>,
    pub land_targets: std::collections::BTreeSet<u16>,
    /// Announced battlefield targets whose filter requires the land type.
    pub(super) land_type_targets: std::collections::BTreeSet<u16>,
    pub land_return: Option<Register>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CombatPartition {
    Defender(u32),
    Divided,
    Attacker(u32),
    Chosen(u32),
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LifeLossRepeat {
    Start,
    Payment,
    Complete,
}

#[derive(Debug)]
pub(super) enum AttachedPayment {
    Sacrifice(u32),
    SacrificeOther(u32, crate::PermanentType),
    Mana(u32, crate::ManaCostExpr),
    ControllerMana(u32, crate::ManaCostExpr),
}

/// Typed operands retained until the hand exchange procedure is complete.
#[derive(Clone, Copy, Debug)]
pub(super) enum HandExchange {
    Moved { result: u32, player: Register },
    Searched { result: u32, player: Register },
    Returned { player: Register },
}

/// A zone change binds one new object. The same query cannot be
/// repeated after an effect has moved it again (rule 400.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventBinding {
    /// The attached creature died. The resolving trigger can read
    /// the Aura that went to the graveyard in the same batch.
    Aura,
    AuraRead {
        target: Register,
        owner: Register,
    },
    #[default]
    Unavailable,
    Read {
        target: Register,
        owner: Register,
    },
}

/// A single observed player is shared by all references to "that player".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventPlayer {
    #[default]
    Unavailable,
    Available,
    /// The player activating the tapped permanent's mana ability (106.12).
    /// `own` is set when the trigger observes only its controller, so "you"
    /// is that player.
    ManaActivator {
        own: bool,
        /// A production filter binds the recipient of the addition or
        /// the controller of the tapped permanent, respectively.
        chosen_color: bool,
    },
    /// One immediate mana reward whose extra parameter can name the
    /// produced kind or the source of the trigger (605.4a).
    ManaRecipient(Register),
    /// The player whose turn supplies a single step trigger.
    TurnPlayer,
    /// The caster of one spell event and its supported payment outcome.
    SpellCaster(crate::ResolutionPaymentOutcome),
    /// Only a body that reads the actor requests a player capture.
    CaptureOnRead,
    /// The controller of the resolving cause is distinct from the discarder.
    DiscardCause(Option<Register>),
    /// The engine stores this player for a program that names it by role.
    Requested,
    /// The person putting a permanent onto the battlefield. This need
    /// not be the new permanent's controller.
    EntryActor,
    /// The defending player for this attacking source, distinct from
    /// the event subject and the controller of the ability (rule 508.5).
    Defender(Option<Register>),
    /// The one player that an attack group names and that is attacked: "that
    /// player", also read as the other player of the event (rule 508.5).
    GroupDefender(Option<Register>),
    /// A declaration of another player, grouped by the attacked player: "that
    /// player" is the attacking player, who is the active player (rule
    /// 506.2), and the attacked player is the other player of the event.
    GroupAttacked(Option<Register>),
    Read(Register),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EventAmount {
    #[default]
    Unavailable,
    Available,
    /// The number of cards that a grouped discard event discarded. The
    /// program reads it by its role.
    Counted,
    /// One damage event with several damaged players. Its total is not the
    /// number that the text of such a card asks for, and the text model does
    /// not tell the two apart.
    SeveralPlayers,
    /// An amount of the event that this trigger's observer does not store:
    /// the engine part that is missing.
    Unstored(&'static str),
    Read(Register),
    /// The number of players that the damage event damaged, which the text
    /// reads as "for each opponent dealt damage".
    PlayerCount(Register),
    /// The amount that the prevention of an event body removed. The text
    /// reads it as the result of that instruction (rule 615.5).
    Prevented {
        result: u32,
        read: Option<Register>,
    },
}

impl EventAmount {
    /// Whether the program takes the amount as a parameter.
    pub(super) const fn is_read(self) -> bool {
        matches!(
            self,
            Self::Read(_) | Self::PlayerCount(_) | Self::Prevented { read: Some(_), .. }
        )
    }

    /// Whether that amount is the number of damaged players.
    pub(super) const fn counts_players(self) -> bool {
        matches!(self, Self::PlayerCount(_))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BoundNumber {
    pub result: u32,
    pub value: Register,
    pub signed: bool,
    /// The public, at-most-one-card set whose mana value this binding read.
    pub revealed: Option<Register>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CounterRemoval {
    pub result: u32,
    pub delta: Register,
    pub receipt: Option<Register>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DestroyedSet {
    pub result: u32,
    pub objects: Register,
    pub maximum: u16,
}

/// What a later instruction can read of a choice that each player made.
#[derive(Clone, Debug)]
pub(super) struct JointChoice {
    /// The candidates that no player chose (`ObjectSet::Unselected`), while
    /// they are still in their zone.
    pub unchosen: Option<Register>,
    /// Which permanents were candidates, when the candidates are permanents
    /// and not cards in a hand or a graveyard.
    pub permanents: Option<oracle_ir_grammar::model::ir::ObjectFilter>,
    /// The candidates are cards in the players' hands.
    pub hands: bool,
    /// Each player chooses at most one object.
    pub single: bool,
    /// The players who chose.
    pub choosers: vizier_rules::ChoosingPlayers,
}

/// Whole-program choices and source validation cannot guard an individual
/// step in a sequence or one side of a conditional.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Extent {
    #[default]
    Whole,
    Step,
    Branch,
}

/// The typed operands retained until the complete search body is emitted.
#[derive(Debug)]
pub struct InstructionLibraryBinding {
    pub filter: vizier_content_magic::bound_library_search::SearchFilter,
    pub chosen_x: Option<Register>,
    pub count: Option<Register>,
    pub chooser: Register,
    pub owner: Register,
    pub objects: Register,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum PrivateHandChoice {
    Observed { result: u32, owner: Register },
    Selected { result: u32, owner: Register },
}

#[derive(Clone, Copy, Debug)]
pub(super) enum HandSymbols {
    Selected(u32),
    Revealed(u32),
}

#[derive(Debug)]
pub(super) struct SearchSingle {
    pub result: u32,
    pub step: SearchStep,
    pub restricted: bool,
    /// Target player and mandatory count, retained until that player shuffles.
    pub target_exile: Option<(Register, u16)>,
    /// The search waits among other instructions, at this place.
    pub in_place: Option<InPlaceSearch>,
}

/// The place of a search that waits at its own instruction.
#[derive(Clone, Copy, Debug)]
pub(super) struct InPlaceSearch {
    /// The block that holds the search. Its reveal, move and shuffle must be
    /// in the same block, so that they run exactly when it does.
    pub depth: usize,
    /// The player orders the found cards as they choose them.
    pub ordered: bool,
    /// The move to exile and the shuffle end the block, so no instruction
    /// here reads the exiled card.
    pub exile_ends: bool,
}

impl InPlaceSearch {
    /// Whether a move at this place can take the found cards. A later
    /// instruction can read exiled cards (rule 607.2a), and the owner of a
    /// graveyard orders several cards (rule 404.3).
    pub fn takes(
        self,
        depth: usize,
        destination: vizier_content_magic::bound_library_move::Destination,
        maximum: u16,
    ) -> bool {
        use vizier_content_magic::bound_library_move::Destination;
        depth == self.depth
            && match destination {
                Destination::OwnersHand | Destination::Battlefield { .. } => true,
                Destination::OwnersGraveyard => maximum == 1 || self.ordered,
                Destination::Exile => maximum == 1 && self.exile_ends,
            }
    }
}

/// A search can move the selection and then shuffle, or shuffle the
/// remaining library before putting the selection on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SearchStep {
    Selected,
    Revealed,
    Moved,
    ShuffledRemainder,
    Complete,
}

/// What resolves a body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Resolution {
    /// A spell that is not one mode of a modal spell.
    Spell,
    Activated,
    Triggered,
    /// One mode of a modal spell, or a body without a frame.
    #[default]
    Other,
}

impl Scope {
    /// The spell cursor can preview the resolving event before the first
    /// operation of a nonmodal, untargeted spell.
    pub(super) fn spell_entry(&self) -> bool {
        self.resolution == Resolution::Spell
            && !self.optional_resolution
            && self.payment.is_none()
            && !self.bindings.announces()
            && self.emitter.program_is_empty()
    }

    /// Whether the player is the one of the open loop.
    pub(super) fn visits(&self, player: &ir::PlayerRef) -> bool {
        matches!((player, self.loop_player), (ir::PlayerRef::Bound(named), Some((open, _))) if named.0 == open)
    }

    /// Whether the player is the visited one and saw the cards of `result` in
    /// this visit.
    pub(super) fn visitor_sees(&self, player: &ir::PlayerRef, result: u32) -> bool {
        self.whole_visit && self.visits(player) && self.visitor_saw.contains(&result)
    }

    /// The ability's controller.
    pub fn controller(&mut self) -> Register {
        self.bindings.controller(&mut self.emitter)
    }

    /// One choice of X supplies all occurrences, including multiple reads
    /// in distinct instructions of the program (rule 107.3i).
    pub fn announced_x(&mut self) -> Option<Register> {
        self.variable_x.then(|| {
            *self
                .bindings
                .announced_x
                .get_or_insert_with(|| self.emitter.parameter(ValueType::Int))
        })
    }

    /// The ability itself, which names its announced target groups.
    pub fn ability(&mut self) -> Register {
        self.bindings.ability(&mut self.emitter)
    }

    /// The ability's source object, or `None` when the frame does not bind
    /// it.
    pub fn source(&mut self) -> Option<Register> {
        self.bindings.source(
            &mut self.emitter,
            vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
        )
    }

    /// An untargeted spell receives its resolving source as the implicit
    /// target parameter. Chosen cost objects cannot occupy this slot.
    pub(super) fn spell_source_target(&mut self) -> Option<Register> {
        if !self.whole_spell_form || self.bindings.announces() {
            return None;
        }
        Some(self.implicit_target())
    }

    /// The same parameter for a spell whose cost object takes the parameter
    /// that would otherwise name it.
    pub(super) fn spell_target_beside_cost_object(&mut self) -> Option<Register> {
        if self.resolution != Resolution::Spell || self.bindings.announces() {
            return None;
        }
        Some(self.implicit_target())
    }

    fn implicit_target(&mut self) -> Register {
        *self
            .bindings
            .spell_source_target
            .get_or_insert_with(|| self.emitter.target(ValueType::Target))
    }

    /// A resolving spell's own stack object supplies source-relative counts.
    pub(super) fn spell_source_count(&mut self) -> Option<Register> {
        if self.resolution != Resolution::Spell {
            return None;
        }
        Some(
            *self
                .bindings
                .source_object
                .get_or_insert_with(|| self.emitter.parameter(ValueType::Object)),
        )
    }

    /// Rule 701.21. Only the permanent's controller can sacrifice it.
    /// The validation applies to the entire program.
    pub fn controlled_source(&mut self) -> Option<Register> {
        if self.extent != Extent::Whole || self.bindings.source != SourceBinding::Available {
            return None;
        }
        self.bindings.source(
            &mut self.emitter,
            vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC,
        )
    }

    /// The ability's source object as an object value, or `None` when the
    /// frame does not bind it. Unlike `source`, it reads no target slot, so
    /// a frame that announces targets binds it too.
    pub fn source_object(&mut self) -> Option<Register> {
        // "When you cast this spell": the spell that the event captured is the
        // source, once the program reads it.
        let own = (self.subject_role == super::event_subject::Role::OwnCast)
            .then_some(self.observed_stack_object)
            .flatten();
        self.bindings.source_object(&mut self.emitter).or(own)
    }

    /// Bind the original source only for an identity comparison. A departure
    /// frame can compare the old incarnation even though it cannot act on it.
    pub(super) fn source_identity(&mut self) -> Option<Register> {
        if self.bindings.source == SourceBinding::IdentityOnly {
            return Some(self.bindings.identity_parameter(&mut self.emitter));
        }
        self.source_object()
            .or_else(|| self.bindings.source_characteristics(&mut self.emitter))
    }

    /// Bind the source's identity for an information-only action (rule 113.7a).
    pub fn source_information_target(&mut self) -> Option<Register> {
        self.bindings.source_information_target(&mut self.emitter)
    }
}

/// Whether a frame binds its source object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceBinding {
    /// A spell's source is the spell itself, which no reference reads.
    #[default]
    Unavailable,
    /// The last known characteristics of a departed permanent. This
    /// binding cannot be used as a live effect recipient.
    Departed,
    /// The resolving ability's source is available only for identity tests.
    IdentityOnly,
    /// An activated ability's source permanent. The engine supplies it to
    /// a target parameter when the ability announces no targets.
    Available,
    /// The creator of a delayed trigger captured its source (rule 603.7c).
    /// The first read declares the payload input.
    Captured,
    Bound(Register),
}

/// One announced target and the register its validated value arrives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetBinding {
    pub register: Register,
    /// Only a battlefield object supports the permanent property queries.
    pub permanent: bool,
}

/// Two views of the same legal group (rule 608.2b). Rule effects
/// take targets directly. Other instructions act on the objects.
#[derive(Clone, Copy, Debug)]
pub struct TargetGroup {
    pub targets: Register,
    pub objects: Register,
    pub maximum: u16,
    pub permanent: bool,
}

/// What a frame supplies to its body. A reference that reads a binding the
/// frame lacks is refused at the reading node.
#[derive(Debug, Default)]
pub struct Bindings {
    /// Whose graveyard each card group names, by target slot.
    pub(super) graveyard_groups: BTreeMap<u16, super::zone_groups::CardOwners>,
    /// Target slots that can be announced with no object.
    pub(super) optional_groups: BTreeSet<u16>,
    /// Target slots whose objects must share one controller.
    pub(super) shared_controller_groups: BTreeSet<u16>,
    /// Target slots of at most one object for each opponent: each object is
    /// of an opponent and no two have one owner.
    pub(super) one_per_opponent_groups: BTreeSet<u16>,
    /// The first slot of the announcement that this frame lowers. A frame
    /// inside another one numbers its slots after those of the outer one.
    pub(super) slot_base: u16,
    /// Target slots whose objects are surely cards, not tokens or copies.
    pub(super) card_groups: BTreeSet<u16>,
    /// Target slots that name abilities on the stack.
    pub(super) ability_slots: BTreeSet<u16>,
    /// The target slots that can be a spell or an ability.
    pub(super) spell_or_ability_slots: BTreeSet<u16>,
    /// A group proved empty at announcement. Only a set consumer can use it.
    pub empty_creature_group: Option<u16>,
    /// X distinct creatures controlled by the caster, in the only target slot.
    pub(super) controlled_creature_x: Option<u16>,
    /// A group of player targets: its slot, its legal targets and its bound.
    pub(super) player_targets: Option<(u16, Register, u16)>,
    controller: Option<Register>,
    ability: Option<Register>,
    targets: BTreeMap<(u16, u16), TargetBinding>,
    /// Player targets validated as opponents of the ability controller.
    pub(super) opponent_targets: BTreeSet<Register>,
    /// Announced cards in the shared ante zone.
    pub(super) ante_targets: BTreeSet<Register>,
    /// Targets that the text names as cards of the controller's graveyard.
    pub(super) own_graveyard_targets: BTreeSet<Register>,
    /// Exile-card targets linked to this source at announcement (607.2a).
    pub(super) linked_exile_targets: BTreeSet<Register>,
    /// A card in the controller's graveyard has that player as its owner.
    pub(super) controller_graveyard_targets: BTreeSet<Register>,
    /// Unqualified creature cards in the controller's graveyard. A return to
    /// the battlefield can expose its single successor to another instruction.
    pub(super) returnable_creatures: BTreeSet<Register>,
    /// Exact permanent type, if the first slot requires just one type.
    pub(super) first_target_type: Option<crate::PermanentType>,
    /// The unqualified single required target is a creature.
    pub(super) ordinary_creature_target: bool,
    pub(super) active_player_target: bool,
    /// The body names a target player after the first by its place.
    pub(super) names_members: bool,
    slot_sizes: BTreeMap<u16, u16>,
    /// The object set of each slot that announces a group of targets, and
    /// the group's maximum.
    groups: BTreeMap<u16, TargetGroup>,
    /// A mixed player/permanent target group cannot be projected to objects.
    pub(super) mixed_targets: Option<(u16, Register, u16)>,
    /// A target division has a total and a legal target set, including
    /// players. It must never be projected to an object set.
    pub(super) division: Option<super::target_division::Division>,
    /// Announcement and progress of a combat assignment decision.
    pub(super) combat_targets: Option<super::targets::CombatTargets>,
    /// A player slot after a group cannot bind a scalar parameter.
    pub(super) player_group: Option<(u16, Register)>,
    /// Each group of a printed number of targets: its place among the
    /// groups and that number.
    fixed_groups: BTreeMap<u16, (u32, u16)>,
    pub(super) source: SourceBinding,
    source_object: Option<Register>,
    spell_source_target: Option<Register>,
    information_target: Option<Register>,
    pub(super) announced_x: Option<Register>,
    /// The announced spell whose single target can be reassigned (115.7).
    pub(super) single_target_spell: Option<Register>,
    /// Only these validated targets can be inspected privately.
    pub(super) spell_targets: std::collections::BTreeSet<Register>,
    /// Targets whose announced domain consists of spells and permanents.
    pub(super) spell_or_permanent_targets: BTreeSet<Register>,
    /// Targets that are spells or abilities on the stack (rule 115.7).
    pub(super) stack_targets: std::collections::BTreeSet<Register>,
    /// The ones among them that have exactly one target.
    pub(super) sole_stack_targets: std::collections::BTreeSet<Register>,
    /// Targets, and target groups, that are cards in a graveyard.
    pub(super) card_targets: std::collections::BTreeSet<Register>,
    pub(super) face_down_targets: std::collections::BTreeSet<Register>,
}

impl Bindings {
    /// The scheduler supplies this already captured source as its payload input.
    pub(super) fn bind_captured_source(&mut self, source: Register) {
        self.source = SourceBinding::Bound(source);
    }

    /// The source as an object parameter and its target form, for a delayed
    /// body whose one capture is another object. No target parameter reads
    /// the source, which would take that capture.
    pub(super) fn bind_object_source(&mut self, object: Register, target: Register) {
        self.source = SourceBinding::Bound(target);
        self.source_object = Some(object);
        self.information_target = Some(target);
    }

    /// The cast spell is the source of its own cast trigger. A filter that
    /// reads the source reads the parameter of the observed spell.
    pub(super) fn bind_cast_source(&mut self, spell: Register) {
        self.source = SourceBinding::Captured;
        self.source_object = Some(spell);
    }

    /// A delayed body whose creator can capture its source. The payload input
    /// is declared only if the body reads the source.
    pub(super) fn with_captured_source() -> Self {
        Self {
            source: SourceBinding::Captured,
            ..Self::default()
        }
    }

    /// The controller parameter, if the body read it.
    pub(super) const fn bound_controller(&self) -> Option<Register> {
        self.controller
    }

    /// A frame whose body may read its source object.
    #[must_use]
    pub fn with_source() -> Self {
        Self {
            source: SourceBinding::Available,
            ..Self::default()
        }
    }

    pub(super) fn with_source_identity() -> Self {
        Self {
            source: SourceBinding::IdentityOnly,
            ..Self::default()
        }
    }

    fn identity_parameter(&mut self, emitter: &mut Emitter) -> Register {
        *self
            .source_object
            .get_or_insert_with(|| emitter.parameter(ValueType::Object))
    }

    pub(super) fn source_departed(&self) -> bool {
        self.source == SourceBinding::Departed
    }

    pub(super) fn with_departed_source() -> Self {
        Self {
            source: SourceBinding::Departed,
            ..Self::default()
        }
    }

    /// The source object, bound once as a target parameter that resolution
    /// validates as the live source (rule 400.7: a source that left its
    /// zone is a new object). A frame that announces targets cannot bind
    /// it: the engine supplies the source only when no target is announced.
    fn source(&mut self, emitter: &mut Emitter, target_spec: u32) -> Option<Register> {
        match self.source {
            SourceBinding::Unavailable | SourceBinding::Departed | SourceBinding::IdentityOnly => {
                None
            }
            SourceBinding::Bound(register) => Some(register),
            SourceBinding::Captured => {
                let register = emitter.parameter(ValueType::Target);
                self.source = SourceBinding::Bound(register);
                Some(register)
            }
            SourceBinding::Available => {
                if !self.targets.is_empty() || self.has_groups() {
                    return None;
                }
                let register = emitter.target(ValueType::Target);
                emitter.require(Capability::TargetValidation);
                emitter.push_prelude(Operation::ValidateTarget {
                    target: register,
                    target_spec,
                });
                self.source = SourceBinding::Bound(register);
                Some(register)
            }
        }
    }

    /// A source information reference is not an announced target and must
    /// remain readable after its source leaves (rule 113.7a).
    fn source_information_target(&mut self, emitter: &mut Emitter) -> Option<Register> {
        if matches!(
            self.source,
            SourceBinding::Unavailable
                | SourceBinding::Departed
                | SourceBinding::IdentityOnly
                | SourceBinding::Captured
        ) || !self.targets.is_empty()
            || self.has_groups()
        {
            return None;
        }
        Some(
            *self
                .information_target
                .get_or_insert_with(|| emitter.target(ValueType::Target)),
        )
    }

    pub(super) fn has_source(&self) -> bool {
        matches!(
            self.source,
            SourceBinding::Available | SourceBinding::Bound(_)
        )
    }

    /// The source object as an object parameter. The engine binds an object
    /// parameter that no chosen object claims to the ability's source, which
    /// may be a last-known object (rule 400.7), so the value identifies the
    /// source without validating it as a target.
    pub fn source_object(&mut self, emitter: &mut Emitter) -> Option<Register> {
        if matches!(
            self.source,
            SourceBinding::Departed | SourceBinding::IdentityOnly
        ) {
            return None;
        }
        self.source_characteristics(emitter)
    }

    /// Only the source-departure frame identifies its event subject with
    /// the former incarnation of this ability's source.
    pub(super) fn departed_subject(&mut self, emitter: &mut Emitter) -> Option<Register> {
        if self.source != SourceBinding::Departed {
            return None;
        }
        self.source_characteristics(emitter)
    }

    /// Property queries may use a departed source (rule 608.2h).
    pub(super) fn source_characteristics(&mut self, emitter: &mut Emitter) -> Option<Register> {
        if matches!(
            self.source,
            SourceBinding::Unavailable | SourceBinding::IdentityOnly
        ) {
            return None;
        }
        Some(
            *self
                .source_object
                .get_or_insert_with(|| emitter.parameter(ValueType::Object)),
        )
    }

    /// The source as the object that made something, also in a frame whose
    /// event binds no source.
    pub(super) fn creating_source(&mut self, emitter: &mut Emitter) -> Register {
        *self
            .source_object
            .get_or_insert_with(|| emitter.parameter(ValueType::Object))
    }

    /// The existing source information parameter, if the body read it.
    pub(super) const fn bound_information_target(&self) -> Option<Register> {
        self.information_target
    }

    /// The existing source object parameter, if the body read it.
    pub(super) const fn bound_source_object(&self) -> Option<Register> {
        self.source_object
    }

    /// The ability's controller, bound once as a parameter.
    pub fn controller(&mut self, emitter: &mut Emitter) -> Register {
        *self
            .controller
            .get_or_insert_with(|| emitter.parameter(ValueType::Player))
    }

    /// The ability, bound once as a parameter.
    pub fn ability(&mut self, emitter: &mut Emitter) -> Register {
        *self
            .ability
            .get_or_insert_with(|| emitter.parameter(ValueType::Ability))
    }

    /// Bind a slot that announces a group to the set of its objects.
    /// The group of targets that a slot of this announcement fills: its
    /// place among the announced groups, from one.
    #[must_use]
    pub fn announced_group(&self, slot: u16) -> Option<u16> {
        slot.checked_sub(self.slot_base)?.checked_add(1)
    }

    pub fn bind_group(&mut self, slot: u16, group: TargetGroup) {
        self.graveyard_groups.remove(&slot);
        self.groups.insert(slot, group);
    }

    pub(super) fn bind_fixed_group(&mut self, slot: u16, position: u32, count: u16) {
        self.fixed_groups.insert(slot, (position, count));
    }

    /// The place and size of a group of a printed number of targets.
    pub(super) fn fixed_group(&self, slot: u16) -> Option<(u32, u16)> {
        self.fixed_groups.get(&slot).copied()
    }

    /// The legal targets and objects of a slot that announces a group.
    #[must_use]
    pub fn group(&self, slot: u16) -> Option<TargetGroup> {
        self.groups.get(&slot).copied()
    }

    /// Whether the frame announces a target or a group.
    #[must_use]
    pub fn announces(&self) -> bool {
        !self.targets.is_empty() || self.has_groups()
    }

    /// Binds the player of a group of one at most while its visit is lowered.
    pub(super) fn visit_player_target(&mut self, slot: u16, player: Option<Register>) {
        if let Some(register) = player {
            let binding = TargetBinding {
                register,
                permanent: false,
            };
            self.targets.insert((slot, 0), binding);
        } else {
            self.targets.remove(&(slot, 0));
        }
    }

    /// The "any targets" that each take the same amount, and their bound: the
    /// group of the slot, or the targets that an amount is divided among when
    /// a branch deals to each of them instead (rule 601.2d).
    pub(super) fn any_targets(&self, slot: u16) -> Option<(Register, u16)> {
        if let Some((bound_slot, targets, maximum)) = self.mixed_targets
            && slot == bound_slot
        {
            return Some((targets, maximum));
        }
        self.division
            .as_ref()
            .filter(|division| slot == 0 && !division.objects)
            .map(|division| (division.targets, vizier_rules::MAXIMUM_BOUNDED_ITEMS))
    }

    /// Whether an earlier slot announces a group.
    #[must_use]
    pub fn has_groups(&self) -> bool {
        self.division.is_some()
            || self.mixed_targets.is_some()
            || self.player_targets.is_some()
            || !self.groups.is_empty()
    }

    /// Whether `slot` announces a fixed pair of players, one parameter each.
    #[must_use]
    pub(super) fn player_pair(&self, slot: u16) -> bool {
        !self.has_groups()
            && [0, 1].into_iter().all(|index| {
                self.target(slot, index)
                    .is_some_and(|binding| binding.register.value_type == ValueType::Player)
            })
    }

    pub fn bind_target(&mut self, slot: u16, index: u16, register: Register, permanent: bool) {
        self.targets.insert(
            (slot, index),
            TargetBinding {
                register,
                permanent,
            },
        );
        let size = self.slot_sizes.entry(slot).or_default();
        *size = (*size).max(index + 1);
    }

    /// Whether `register` holds an announced permanent.
    pub(super) fn permanent_target(&self, register: Register) -> bool {
        self.targets
            .values()
            .any(|target| target.register == register && target.permanent)
    }

    /// Whether `register` holds an announced target.
    #[must_use]
    pub fn is_target(&self, register: Register) -> bool {
        self.targets
            .values()
            .any(|target| target.register == register)
    }

    /// The registers of the announced targets.
    pub(super) fn target_registers(&self) -> Vec<Register> {
        self.targets
            .values()
            .map(|target| target.register)
            .collect()
    }

    #[must_use]
    pub fn target(&self, slot: u16, index: u16) -> Option<TargetBinding> {
        self.targets.get(&(slot, index)).copied()
    }

    /// The only announced target, whether an object or mixed recipient.
    pub(super) fn single_target(&self) -> Option<TargetBinding> {
        if self.has_groups() || self.targets.len() != 1 {
            return None;
        }
        self.sole_target(0)
    }

    /// Whether the frame holds this target as a permanent, alone or as the
    /// only member of a group of at most one.
    pub(super) fn holds_permanent_target(&self, slot: u16, index: u16) -> bool {
        self.target(slot, index).map_or_else(
            || {
                index == 0
                    && self
                        .group(slot)
                        .is_some_and(|group| group.permanent && group.maximum == 1)
            },
            |binding| binding.permanent,
        )
    }

    /// The only target of the entire announcement is one permanent.
    pub(super) fn single_permanent_target(&self) -> bool {
        !self.has_groups()
            && self.targets.len() == 1
            && self.target(0, 0).is_some_and(|target| target.permanent)
    }

    pub(super) fn single_player_target(&self) -> bool {
        !self.has_groups()
            && self.targets.len() == 1
            && self
                .sole_target(0)
                .is_some_and(|target| target.register.value_type == ValueType::Player)
    }

    /// The single target of a slot that announces exactly one.
    #[must_use]
    pub fn sole_target(&self, slot: u16) -> Option<TargetBinding> {
        (self.slot_sizes.get(&slot) == Some(&1))
            .then(|| self.target(slot, 0))
            .flatten()
    }
}

/// Independent facts for a source-entry replacement which selects cards and
/// reads the resulting zone-change receipts.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum EntryExileFact {
    SelectCreatureCards {
        result: u32,
    },
    ExileSelection {
        selection: u32,
        result: u32,
    },
    CompareExiledToCastX {
        result: u32,
        then: Vec<Self>,
        otherwise: Vec<Self>,
    },
    EntryCounters {
        result: u32,
        kinds: Vec<crate::CounterKind>,
    },
    OwnersGraveyard,
}

/// Ordered modifications to a proposed object untap event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UntapReplacementFact {
    Cancel,
    RemoveEventCounters(crate::CounterKind),
}

/// Independent receipts for a paid choice and its cast successor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SpentXFaceDown {
    Choosing,
    Selected(u32),
    Paid { payment: u32, selected: u32 },
    Casting(u32),
    Cast(u32),
    Complete,
}

/// Typed operands of the mandatory choice and its two arrival branches.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum AuraReturnFact {
    Choose(u32),
    MoveAttached {
        result: u32,
        selected: u32,
    },
    MoveNonAura(u32),
    NoteController(u32),
    Change {
        result: u32,
        damage: i64,
    },
    SelectedBranch {
        selected: u32,
        then: Vec<Self>,
        otherwise: Vec<Self>,
    },
}
