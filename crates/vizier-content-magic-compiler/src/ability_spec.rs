#[path = "ability_spec_cloak.rs"]
mod cloak;
use crate::{
    AbilityAst, AbilityKind, AbilityZone, ActivationAuthority, ActivationTiming, BasicLandType,
    CounterKind, GrantedKeyword, ManaColor, ManaCostExpr, ManaKind, ManaKindSet, MaximumHandSize,
    NumberExpr, PermanentSelector, PermanentType, SourceTapCondition, StaticPermanentSelector,
    StaticPlayerReference, TriggerControllerScope, TriggerEffect, TriggerEventKind, TriggerPlayer,
    TriggerStep, TriggerSubject, UntapRestrictionSubject, ZoneMoveDestination,
};
pub use cloak::{CloakSpec, FaceUpSubject};
use vizier_content_magic::{CardTypeChangeMode, LandwalkLandQuality};
pub use vizier_rules::{
    HandShufflePlayers, LinkedExileProcedureKind, RandomHandProcedureKind, ResourceSequenceKind,
};
mod additional_cost;
mod attachment_introspection;
mod builders;
mod composed;
mod condition;
mod damage;
mod duration;
mod effect_support;
mod effect_values;
mod fight;
mod from_ast;
mod mana_outputs;
pub use mana_outputs::{ManaKindSource, ManaValueOutput};
mod manifest_source;
mod mode_choice;
mod normalization;
mod object_set;
mod phasing;
mod rule_effect;
mod spell_copy;
mod target_count_cost;
mod target_move;
mod target_predicates;
pub use additional_cost::{
    AdditionalCostExtension, AdditionalCostSpec, DiscardAlternativeSpec, ObjectlessAlternativeSpec,
    PermanentAlternativeSpec,
};
#[cfg(test)]
pub(super) use builders::activation;
pub(super) use builders::{
    one, static_effect_ast, static_effect_ast_with_zones, step_trigger_ast, step_trigger_spec,
    trigger_ast, trigger_ast_with_targets,
};
pub use composed::{SpellEffectSpec, VariableDefinition};
pub(crate) use composed::{
    activated_effects, mana_ability, modal_spell_effects, ordinary_activation, spell_effects,
};
pub use condition::{EffectCondition, GraveyardCardFilter};
pub use damage::{DamageLifeGainLimit, SourcePowerDamage};
pub use duration::{EffectDuration, LifePaidManaPermissionSpec};
pub use effect_support::{
    BinaryBranchKind, BlockProhibition, BlockerRestrictionSpec, CounterChangeAmount,
    DestructionPaymentPayer, DestructionPaymentSelection, EvenlyDividedDamageRecipients,
    HandResetDraw, HandResetMovement, LibrarySearchPlan, ObjectSetZoneChangeFollowup,
    ObjectSetZoneChangeReason, ObjectSetZoneChangeSelection, PlayerCounterRecipients,
    ReplacementEffectSpec, ScheduledObjectAction, ScheduledPayload,
};
pub use effect_values::{
    BasePowerToughnessValue, BlockPowerRestriction, ChosenValueUse, CombatCountSpec,
    CombatParticipationRole, InspectionSubject, LibraryTopAction, UnblockedDamageAmount,
};
pub use fight::FightParticipant;
pub(crate) use mana_outputs::{single_mana_output, uniform_mana_outputs};
pub use manifest_source::ManifestSource;
pub use mode_choice::{
    AwakenSpec, CastingBranchSpec, CleaveCostSpec, EntwineCostSpec, ModeChoiceExtension,
    ModeChoiceSpec, ModeCountSpec, ModeCountTestSpec, ModeSpec,
};
pub use object_set::{
    EffectPlayer, EffectRecipient, ObjectCount, ObjectCountAmount, ObjectCountComparison,
    ObjectCountConsumer, ObjectNumericValue, ObjectRelationKind, ObjectSetExtremum,
    ObjectSetFilter, ObjectSetOperand, ObjectSetSelection, ObjectSetSelector, ObjectSetTapHistory,
    RelatedObjectSetSelector,
};
pub use phasing::{PhasingReturn, PhasingSubject};
pub use rule_effect::{CapturedRuleProcedure, CapturedRuleSelection};
pub use spell_copy::SpellCopySpec;
pub use target_count_cost::TargetCountCostIncreaseSpec;
pub use target_move::{GrantedMoveAbility, TargetMoveSpec};
pub use target_predicates::{TargetSpecControllerRelation, TargetSpecOwnerRelation};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilitySpec {
    pub kind: AbilityKind,
    pub active_zones: Vec<AbilityZone>,
    pub activation: Option<ActivationSpec>,
    pub additional_costs: Vec<AdditionalCostSpec>,
    pub target_count_cost_increase: Option<TargetCountCostIncreaseSpec>,
    pub variable_mana_requirement: Option<ManaKindSet>,
    /// Optional limit read from X's payment by a damage-result action.
    pub variable_mana_life_gain_bound: Option<ManaKind>,
    pub variable_maximum: Option<crate::VariableMaximum>,
    pub variable_definition: Option<VariableDefinition>,
    pub targets: Vec<TargetSpec>,
    pub mode_choice: Option<ModeChoiceSpec>,
    pub trigger: Option<TriggerSpec>,
    pub resolution_payment: Option<ResolutionPaymentSpec>,
    pub resolution_sacrifice: Option<ResolutionSacrificeSpec>,
    pub resolution_object_choice: Option<ResolutionObjectChoiceSpec>,
    pub resolution_objects: Vec<ResolutionObjectSpec>,
    pub resolution_mana_spend_restrictions: Vec<crate::ManaSpendRestrictionSpec>,
    pub effects: Vec<EffectSpec>,
    pub duration: Option<EffectDuration>,
}
mod static_permanent_effect;
pub use crate::ability_static_rule::StaticRuleEffect;
pub use static_permanent_effect::StaticPermanentEffect;
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the ability"
)]
pub struct ActivationSpec {
    pub loyalty_cost: Option<vizier_content_magic::LoyaltyCost>,
    pub mana_cost: Option<ManaCostExpr>,
    pub dynamic_mana_cost: Option<vizier_content_magic::ActivationManaCost>,
    pub variable_mana_cost_counter: Option<crate::CounterKind>,
    /// "X is ...": the number that this program states.
    pub variable_mana_cost_value: Option<vizier_content_magic::StatedX<vizier_rules::Program>>,
    pub taps_source: bool,
    pub untaps_source: bool,
    pub active_zones: Option<Vec<AbilityZone>>,
    pub source_disposition: crate::ActivationSourceDisposition,
    pub source_counter_cost: Option<SourceCounterCostSpec>,
    pub mana_ability: bool,
    pub notes_mana_kind_slot: Option<u16>,
    pub mana_kind_choices: Vec<ManaColor>,
    pub mana_spend_restrictions: Vec<crate::ManaSpendRestrictionSpec>,
    pub timing: ActivationTiming,
    pub conditions: Vec<crate::ActivationCondition>,
    /// Interned into the canonical graveyard-subtype activation condition at linking.
    pub graveyard_subtype: Option<String>,
    pub tracking: crate::ActivationTracking,
    pub authority: ActivationAuthority,
    /// The ability is an equip ability (rule 702.6a). The declaration says
    /// so; no reader derives it from the cost, the target or the effect.
    pub equip: bool,
    pub resolution_payment: Option<Box<ResolutionPaymentSpec>>,
    pub resolution_object_choice: Option<Box<ResolutionObjectChoiceSpec>>,
    pub resolution_objects: Vec<ResolutionObjectSpec>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCounterCostSpec {
    pub counter: crate::CounterKind,
    pub count: u32,
}
mod target_spec;
pub use target_spec::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerSpec {
    pub observation_condition: Option<TriggerObservationCondition>,
    pub event: TriggerEventKind,
    pub additional_events: Vec<TriggerEventKind>,
    pub step: Option<TriggerStep>,
    pub source_tap_condition: SourceTapCondition,
    pub activation_cost_filter: crate::TriggerActivationCostFilter,
    pub activation_kind_filter: crate::TriggerActivationKindFilter,
    pub intervening_condition: Option<TriggerConditionSpec>,
    pub from_zone: Option<AbilityZone>,
    pub to_zone: Option<AbilityZone>,
    pub zone_change_reason: crate::ZoneChangeReasonFilter,
    pub object_filter: Option<TargetSpecPredicate>,
    pub controller_scope: TriggerControllerScope,
    pub exclude_source: bool,
    pub subject: TriggerSubject,
    pub resolution_payment: Option<ResolutionPaymentSpec>,
    pub resolution_sacrifice: Option<ResolutionSacrificeSpec>,
}

#[path = "ability_spec/trigger_observation.rs"]
mod trigger_observation;
pub use trigger_observation::TriggerObservationCondition;
mod trigger_condition;
pub use trigger_condition::TriggerConditionSpec;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionPaymentSpec {
    pub cost: ResolutionPaymentCostSpec,
    pub payer: TriggerPlayer,
    pub effect_on: crate::ResolutionPaymentOutcome,
    pub repetition: vizier_content_magic::ResolutionPaymentRepetition,
    pub preparation_effects: Vec<EffectSpec>,
    pub alternate_effects: Vec<EffectSpec>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionPaymentCostSpec {
    /// Mana and other cost parts that one payment takes together.
    CostList {
        mana: Option<ManaCostExpr>,
        parts: Vec<crate::AdditionalCostSpec>,
    },
    FixedPlayerCounters {
        counter: crate::CounterKind,
        amount: u16,
    },
    PlayerCounters {
        counter: crate::CounterKind,
        minimum: u16,
        reflexive: crate::compiler_collect_evidence::ReflexiveSpec,
    },
    /// Exile a chosen subset of the payer's graveyard with at least this mana value.
    CollectEvidence {
        /// Also exile the captured zone-change successor as a separate cost.
        /// It cannot contribute to the chosen cards' mana value.
        exile_event_card: bool,
        minimum_mana_value: u16,
        reflexive: Option<crate::compiler_collect_evidence::ReflexiveSpec>,
    },
    Fixed(ManaCostExpr),
    FixedReflexive {
        cost: ManaCostExpr,
        reflexive: crate::compiler_collect_evidence::ReflexiveSpec,
    },
    AnyAmount,
    /// The controller chooses how much life to pay (rule 119.4).
    AnyLife {
        optional: bool,
    },
    DynamicGeneric(ResolutionNumberExpressionSpec),
    SourceCounters {
        counter: crate::CounterKind,
        amount: ResolutionNumberExpressionSpec,
    },
    MoveSelectedPermanents {
        destination: crate::AbilityZone,
        selection: ResolutionPermanentSelectionSpec,
        mandatory: bool,
        quantity_variable: u16,
        minimum: u16,
        maximum: u16,
        exact_source_counter: Option<crate::CounterKind>,
    },
    PerSelectedPermanent {
        cost: ManaCostExpr,
        selection: ResolutionPermanentSelectionSpec,
    },
    /// Optionally move exactly `count` cards that the payer chooses on
    /// resolution (rule 608.2d) from `zone` to `destination`.
    MoveSelectedCards {
        zone: crate::AbilityZone,
        owner: crate::TargetOwnerRelation,
        object: Option<SelectionPredicateSpec>,
        count: u16,
        destination: crate::AbilityZone,
    },
    PerSourceCounter {
        cost: ManaCostExpr,
        counter: crate::CounterKind,
    },
    /// Life equal to the power of the source.
    SourcePowerLife,
    PerSourceCounterLife {
        amount: u16,
        counter: crate::CounterKind,
    },
    PerSourceCounterPlacement {
        counter: crate::CounterKind,
        placed_counter: crate::CounterKind,
        amount: u16,
    },
    PerSourceCounterAndLife {
        cost: ManaCostExpr,
        counter: crate::CounterKind,
        life: u16,
    },
    DiscardCards {
        count: u16,
    },
    /// Mill exactly this many cards from the payer's library.
    MillCards {
        count: u16,
    },
    Life {
        amount: u16,
    },
    AnteTopCardOfLibrary,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResolutionObjectSpec {
    Source,
    TargetGroup(u16),
}

pub type ResolutionNumberExpressionSpec = crate::ResolutionNumberExpression;

impl ResolutionPaymentCostSpec {
    /// The parts beside mana, whose names the registries must hold.
    #[must_use]
    pub fn parts(&self) -> &[crate::AdditionalCostSpec] {
        if let Self::CostList { parts, .. } = self {
            parts
        } else {
            &[]
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionObjectChoiceSpec {
    pub predicate: TargetSpecPredicate,
    pub source_player: TriggerPlayer,
    pub chooser: TriggerPlayer,
    pub minimum: u16,
    pub maximum: u16,
    pub reveal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionPermanentSelectionSpec {
    pub permanent_types: Vec<PermanentType>,
    pub required_subtypes: Vec<String>,
    pub color: Option<ManaColor>,
    pub tapped: Option<bool>,
    pub excluded_keywords: Vec<GrantedKeyword>,
    pub controller: Option<TriggerPlayer>,
    pub creator: Option<crate::ResolutionObjectDefinition>,
    /// What the fields above cannot state. A candidate satisfies both.
    pub object: Option<SelectionPredicateSpec>,
}

/// The shared object predicate over one permanent, with the values of the
/// resolving ability that its input atoms read by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionPredicateSpec {
    pub predicate: vizier_rules::ObjectPredicate,
    pub inputs: Vec<TargetSpecPredicateInput>,
}

impl ResolutionPermanentSelectionSpec {
    /// Every subtype the selection names, for the subtype registry.
    pub(crate) fn subtypes(&self) -> impl Iterator<Item = &str> {
        self.required_subtypes.iter().map(String::as_str).chain(
            self.object
                .iter()
                .flat_map(SelectionPredicateSpec::subtypes),
        )
    }
}

impl SelectionPredicateSpec {
    pub(crate) fn subtypes(&self) -> impl Iterator<Item = &str> {
        self.inputs.iter().filter_map(|input| match input {
            TargetSpecPredicateInput::Subtype(subtype) => Some(subtype.as_str()),
            TargetSpecPredicateInput::Source
            | TargetSpecPredicateInput::Controller
            | TargetSpecPredicateInput::ChosenX
            | TargetSpecPredicateInput::Counted(_)
            | TargetSpecPredicateInput::EventPlayer
            | TargetSpecPredicateInput::SourceSuccessor
            | TargetSpecPredicateInput::EventSuccessor
            | TargetSpecPredicateInput::DefendingPlayer
            | TargetSpecPredicateInput::ActivePlayer
            | TargetSpecPredicateInput::EventObject(_)
            | TargetSpecPredicateInput::ControllerGraveyardSize
            | TargetSpecPredicateInput::SourceTimesKicked
            | TargetSpecPredicateInput::ScaledX { .. }
            | TargetSpecPredicateInput::EventAmount => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionSacrificeSpec {
    pub unless_opponent_counters: Option<vizier_content_magic::OpponentCounterThreshold>,
    pub predicate: TargetSpecPredicate,
    pub controller: TriggerPlayer,
    pub chooser: crate::ResolutionSacrificeChooser,
    pub exclude_source: bool,
    /// Restrict the selection to the resolving ability's source object.
    pub source_only: bool,
    pub minimum: u16,
    pub effect_on: crate::ResolutionSacrificeOutcome,
}

include!("ability_spec/prevention.rs");

include!("ability_spec/delayed_object_event.rs");

#[path = "ability_spec/basic_land_type_scaled.rs"]
mod basic_land_type_scaled;
pub use basic_land_type_scaled::BasicLandTypeScaledEffect;
#[path = "ability_spec/effect_primitive.rs"]
mod effect_primitive;
pub use effect_primitive::{
    EffectPrimitive, MagicAttachedMovementPolicy, MagicCharacteristic, MagicCharacteristicKeys,
    MagicCharacteristicSetRelation, MagicCharacteristicSetSelection, MagicCounterSetSelection,
    MagicDesignation, MagicEffectVocabulary, MagicLibraryRegion, MagicMovementSetSelection,
    ObjectDesignation, ResourceRecipient, SourceMovement, SourceMovementFollowup,
};
#[path = "ability_spec/exploit.rs"]
mod exploit;
pub use exploit::ExploitPayoff;
/// The domain of an as-enters choice, including fixed characteristic profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryChoiceSpec {
    Values(Vec<crate::EntryValueKind>),
    Characteristics(Vec<crate::EntryCharacteristicsOptionSpec>),
}

impl From<Vec<crate::EntryValueKind>> for EntryChoiceSpec {
    fn from(values: Vec<crate::EntryValueKind>) -> Self {
        Self::Values(values)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetDestruction {
    Immediate,
    Scheduled(vizier_rules::ScheduleBoundaryKind),
    UncalledCoinTails,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectedLibraryEffect {
    Reveal,
    OrderRemainder,
    Move {
        objects: LibraryMoveSet,
        destination: vizier_content_magic::bound_library_move::Destination,
        controller: EffectPlayer,
    },
    Shuffle {
        player: EffectPlayer,
        excluding_selected: bool,
    },
    Place {
        objects: LibraryMoveSet,
        bottom: bool,
        random: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryMoveSet {
    Selected,
    ObservedInLibrary,
    OrderedRemainder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibrarySearchCount {
    AnnouncedX,
    Objects(Box<ObjectSetSelector>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibrarySelection {
    ResolutionChoice(Box<ResolutionObjectChoiceSpec>),
    Inspected(vizier_content_magic::bound_library_inspection::InspectedSelection),
    Instruction {
        filter: vizier_content_magic::bound_library_search::SearchFilter,
        count: Option<LibrarySearchCount>,
    },
}

impl LibrarySelection {
    pub(crate) fn maximum(&self) -> u16 {
        match self {
            Self::ResolutionChoice(choice) => choice.maximum,
            Self::Inspected(selection) => selection.maximum,
            Self::Instruction { filter, .. } => filter.maximum,
        }
    }

    pub(crate) fn uses_chosen_x(&self) -> bool {
        match self {
            Self::ResolutionChoice(_) | Self::Inspected(_) => false,
            Self::Instruction { filter, count } => {
                matches!(count, Some(LibrarySearchCount::AnnouncedX))
                    || filter.mana_value.as_ref().is_some_and(
                        vizier_content_magic::bound_library_search::ManaValueFilter::uses_chosen_x,
                    )
            }
        }
    }
}

/// Authoring scope for a continuous activated-cost modifier. The permanent
/// selector retains its existing runtime encoding; controller-wide nonmana
/// abilities include sources in any zone and do not assume source control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivatedCostScope {
    Permanent(crate::StaticActivatedAbilitySelector),
    ControllerNonmana,
}

/// The number of counters that a permanent of the typed spec enters with.
/// A counted number is a program and has no spec form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryCounterAmount {
    Expression(crate::NumberExpr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectSpec {
    /// Apply an effect to each object in a bounded, current object set.
    /// Within `effect`, `EffectRecipient::Target` binds the current set item,
    /// not an announced target. Unsupported nested effects fail closed.
    ForEachObjectSet {
        selector: ObjectSetOperand,
        effect: Box<EffectSpec>,
    },
    /// Reveal the targeted opponent's hand; the controller selects one spell
    /// card of the specified positive type set for that player to discard.
    RevealHandSpellDiscard {
        filter: vizier_rules::RevealedHandSpellTypes,
    },
    /// Bind a library selection for the instruction body.
    SelectedLibraryEffects {
        selection: LibrarySelection,
        chooser: EffectPlayer,
        library_owner: EffectPlayer,
        optional: bool,
        steps: Vec<SelectedLibraryEffect>,
    },
    PublicObjectChoice {
        actor: vizier_content_magic::public_object_selection::ChoiceActor,
        selection: vizier_content_magic::public_object_selection::Selection,
        effect: vizier_content_magic::public_object_selection::SelectedEffect,
    },
    MillUntilAndReanimate,
    MillAllThenReturnEvenCreature {
        count: u16,
    },
    BoundedPlayerDraws(vizier_content_magic::bounded_player_draws::Terms),
    CountedObjects {
        amount: ObjectCountAmount,
        consumer: ObjectCountConsumer,
    },
    MoveChosenCounterBetweenTargets,
    DuplicateDepartedCounters,
    DistributeCountersAtResolution {
        counter: CounterKind,
        amount: vizier_content_magic::counter_distribution::DistributionAmount,
    },
    SimultaneousSacrifice {
        pair: vizier_content_magic::simultaneous_sacrifice::SacrificePair,
        followup: Option<crate::compiler_simultaneous_sacrifice::Followup>,
    },
    /// Command-zone template installed for the announced player.
    EmblemCreation {
        abilities: Vec<AbilityAst>,
    },
    AdjustExistingCounters,
    PlaceCountersByObjectValue {
        counter: CounterKind,
        amount: ObjectNumericValue,
        selection: ObjectSetSelector,
    },
    TimeTravel {
        times: u16,
    },
    Airbend {
        optional: bool,
    },
    /// CR 207.2c: look, compare creature types, optionally reveal, then execute.
    Radiance {
        effects: Vec<EffectSpec>,
    },
    Kinship {
        effects: Vec<EffectSpec>,
    },
    CraftReturnTransformed,
    CraftColorsMana,
    ControlledColorsMana,
    LandQualifiedMana(vizier_rules::LandManaScope),
    Learn,
    Recruit {
        token: crate::TokenSpec,
    },
    Meld(crate::MeldSpec),
    Primitive(EffectPrimitive),
    Exploit,
    ExploitPayoff(ExploitPayoff),
    DiscardUnlessWaterbend {
        cost: u32,
        count: u16,
    },
    Backup {
        amount: i64,
        keywords: Vec<GrantedKeyword>,
        abilities: Vec<u32>,
    },
    Champion(TargetSpecPredicate),
    Haunt,
    Soulbond,
    PlotSource,
    AdvanceClassLevel {
        level: u32,
    },
    RoomDoorChange {
        selection: crate::RoomUnlock,
        unlock: bool,
        recipient: EffectRecipient,
    },
    Incubate {
        amount: crate::ResolutionNumberExpression,
        token: crate::TokenSpec,
    },
    Populate {
        times: NumberExpr,
    },
    /// Choose a controlled creature during resolution and put -1/-1 counters on it.
    PerformBlight {
        amount: u16,
    },
    Proliferate {
        times: NumberExpr,
    },
    Bolster {
        amount: u16,
    },
    Amass {
        subtype: String,
        amount: u16,
        token: crate::TokenSpec,
    },
    FlipSource,
    Transform {
        recipient: EffectRecipient,
    },
    CopiedCardCastThenConvertSource,
    ConvertThenCreateToken {
        token: crate::TokenSpec,
    },
    /// Put N +1/+1 counters on a nonmonstrous source and make it monstrous.
    Monstrosity {
        amount: NumberExpr,
    },
    /// CR 702.112: counters and renowned status on the source incarnation.
    Renown {
        amount: i64,
    },
    BecomeSaddled,
    /// The enlist combat permission and its reflexive trigger (CR 702.154).
    Enlist,
    ExertObject,
    PrepareObject {
        recipient: EffectRecipient,
    },
    /// Two creatures deal damage equal to their power to each other.
    AttributedPowerDamage(SourcePowerDamage),
    Fight {
        first: FightParticipant,
        second: FightParticipant,
        optional: bool,
    },

    PlaySubgame {
        definition: crate::ResolutionSubgameDefinition,
        aftermath: Box<EffectSpec>,
    },
    SelectedPlayersLoseLifeFraction {
        divisor: u16,
        rounding: vizier_rules::IntegerDivisionRounding,
    },
    BinaryBranch {
        kind: BinaryBranchKind,
        success: Vec<EffectSpec>,
        failure: Vec<EffectSpec>,
    },
    ManaProduction {
        land_type: Option<BasicLandType>,
        controller: Option<EffectRecipient>,
        output: ManaColor,
        amount: Option<u32>,
    },
    RepeatCoinFlipDamageUntilBothHeads,
    ChangeCombatMembership {
        kind: vizier_rules::CombatMembershipKind,
        selection: ObjectSetSelection,
    },
    CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind,
        recipient: EffectRecipient,
        duration: EffectDuration,
    },
    ApplyCapturedRules(CapturedRuleProcedure),
    AddControllerManaFromObjectManaValue {
        output: ManaValueOutput,
        object_index: u16,
        additional: u32,
        spend_restrictions: Vec<crate::ManaSpendRestrictionSpec>,
    },
    AnteDiscardHandDrawSeven,
    ResetHands {
        players: HandShufflePlayers,
        movement: HandResetMovement,
        draw: HandResetDraw,
    },
    GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn,
    GainLifeEqualToDamageByPermanentTypeThisTurn {
        permanent_type: PermanentType,
        multiplier: i64,
    },
    AnteEachPlayerTopCard {
        life_total_after_ante: Option<i64>,
    },
    AnteExchangeTargetWithLibraryTop,
    ReassignCombatBlocks {
        /// Exchange the blockers of two attackers; otherwise remove a blocker
        /// from combat and let its spell's controller choose a new attacker.
        exchange_attackers: bool,
    },
    ForceBlockAllAttackers,
    OpponentDamage {
        amount: NumberExpr,
    },
    /// Deals damage equal to the power of the additional-cost object set,
    /// then exiles that set and the activating source.
    SacrificedCreaturesPowerDamageAndExile {
        recipient: EffectRecipient,
    },
    /// Reveals a target player's hand, then deals damage equal to its white
    /// card count.
    RevealTargetHandAndDealDamageForWhiteCards,
    /// Damage whose amount is derived from the ability controller's basic
    /// land count. `rounding` is absent for the full count and present for a
    /// divided count such as half X rounded up.
    ControlledBasicLandDamage {
        land_type: BasicLandType,
        recipient: EffectRecipient,
        rounding: Option<vizier_rules::IntegerDivisionRounding>,
    },
    CreateDyingCreatureExileReplacement {
        recipient: EffectRecipient,
    },
    GainLifeEqualToDamageDealt {
        recipient: EffectRecipient,
        limit: DamageLifeGainLimit,
    },
    /// Look at the top `count` objects of a region and order them back on
    /// top. With a destination, one of them goes there first.
    ReorderRegionTop {
        count: u16,
        destination: Option<ZoneMoveDestination>,
    },
    LibraryTop(LibraryTopAction),
    /// Hideaway's linked entry procedure or its linked leave-the-battlefield payoff.
    Hideaway {
        kind: vizier_rules::HideawayProcedureKind,
        count: u16,
    },
    /// A creature explores and resolves its revealed card.
    Ascend,
    Explore,
    Clash {
        success: Vec<EffectSpec>,
        repeat_process: bool,
    },
    VentureIntoDungeon,
    /// A resolution-time hand choice enters in combat without being declared.
    HandCreatureCombatEntry {
        subtypes: Vec<String>,
    },
    MayShuffleTargetLibrary,
    PartitionDefendersAndRestrictBlocks,
    ReplaceBlockDeclarationWithRandomPiles,
    ControlOpponentToPlayChosenHandCard,
    EqualizeLandsHandsCreatures,
    MayCastCreatureCardFaceDown,
    ResolveMadness,
    MiracleCastInstruction,
    ReboundChoice,
    CipherEncode,
    CipherCastCopy,
    Cloak(CloakSpec),
    Manifest {
        source: ManifestSource,
        count: u16,
    },
    TurnSourceFaceUp {
        subject: FaceUpSubject,
    },
    TurnSourceFaceUpWithPlusOneCounter,
    EvenlyDividedDamage {
        amount: NumberExpr,
        recipients: EvenlyDividedDamageRecipients,
    },
    DividedDamage {
        amount: NumberExpr,
    },

    BasicLandTypeScaled {
        recipient: EffectRecipient,
        effect: BasicLandTypeScaledEffect,
    },

    Cascade,
    /// Exile through the first nonland, then optionally replace mana with energy.
    ExileNonlandForEnergyCastFromHand,
    Discover {
        limit: NumberExpr,
    },
    Connive {
        recipient: EffectRecipient,
        count: NumberExpr,
    },
    SubsetPhaseOut,
    LibraryTopChoiceAfterDraw {
        draw_count: u16,
        put_count: u16,
        recipient: EffectRecipient,
    },
    ThisTurnDrawnCardsLifeSettlement {
        draw_count: u16,
        choose_count: u16,
        life_cost: u32,
        recipient: EffectRecipient,
    },
    DrawRevealDiscardUnlessCardTypes {
        allowed_types: Vec<PermanentType>,
        recipient: EffectRecipient,
    },
    ReplacementEffect(ReplacementEffectSpec),
    OptionalDraw {
        count: u32,
        recipient: EffectRecipient,
    },
    Inspect(InspectionSubject),
    RandomDiscard {
        count: NumberExpr,
        recipient: EffectRecipient,
    },
    RandomHandProcedure {
        recipient: EffectRecipient,
        kind: RandomHandProcedureKind,
    },
    ScalarValueChoice(ValueChoiceSpec),
    /// An ordered resource procedure performed once for every player.
    ResourceSequence(ResourceSequenceKind),
    LoseLife {
        amount: NumberExpr,
        recipient: EffectRecipient,
    },
    ObjectValueChange {
        object: EffectRecipient,
        player: EffectRecipient,
        value: ObjectNumericValue,
        proposal: vizier_rules::ProposalKind,
        divisor: u32,
    },
    PumpPowerByTargetPower {
        recipient: EffectRecipient,
    },
    /// Applies a fixed power bonus and chooses between a fixed toughness
    /// change and the negative of the target's toughness minus a threshold.
    TargetToughnessConditionalPump {
        threshold: i64,
        power: i64,
        high_toughness: i64,
        low_toughness_subtract: i64,
        recipient: EffectRecipient,
    },
    TargetPumpThenOptionalEquipment {
        power: i64,
        toughness: i64,
        subtype: String,
        untap: bool,
    },
    PutCounterSetBasicLandType {
        counter: CounterKind,
        land_type: BasicLandType,
    },
    SetBasicLandTypeUntilSourceLeaves {
        land_type: BasicLandType,
        until_controller_untap: bool,
        duration: Option<EffectDuration>,
    },
    ArmCounterCleanup {
        counter: CounterKind,
    },
    SourceOwnerLosesHalfLifeRoundedUp,
    PlayerLosesGame {
        recipient: EffectRecipient,
    },
    ControllerSacrificesNontokenPermanentsOrLoses,
    Pump {
        power: NumberExpr,
        toughness: NumberExpr,
        recipient: EffectRecipient,
    },
    RampageGrant {
        only_if_absent: bool,
        amount: i64,
        recipient: EffectRecipient,
        granted_ability_ordinal: u32,
    },
    /// The recipient gets the given modification multiplied by a combat count.
    CombatCountPowerToughness {
        power: NumberExpr,
        toughness: NumberExpr,
        count: CombatCountSpec,
        recipient: EffectRecipient,
    },

    /// Changes power/toughness and card types for every object selected at
    /// resolution, retaining the locked object set for the continuous effect.
    /// CR 701.66; the ordinal identifies the delayed return definition.
    Earthbend {
        amount: u16,
        return_ability_ordinal: u32,
    },
    /// Internal payload bound to the successor observed by earthbend.
    EarthbendReturn,
    AnimateObjectSet {
        power: NumberExpr,
        toughness: NumberExpr,
        selector: ObjectSetSelector,
        card_types: Vec<PermanentType>,
        subtype: Option<String>,
        type_change: CardTypeChangeMode,
    },

    Conditional {
        condition: EffectCondition,
        effect: Box<EffectSpec>,
        otherwise: Option<Box<EffectSpec>>,
    },
    ScheduleEffect {
        boundary: vizier_rules::ScheduleBoundaryKind,
        unless_paid: Option<(EffectRecipient, u32)>,
        effect: ScheduledPayload,
    },
    CreateDelayedZoneChangeTrigger {
        event: DelayedObjectEvent,
        subject: EffectRecipient,
        effect: Box<EffectSpec>,
    },
    DealPowerDamageToTargetAndPreventCombatDamage,
    /// Sacrifices the object a scheduled move put onto the battlefield once the
    /// scheduling source changes controller.
    LinkedObjectControlLossSacrifice,
    DelayedTrigger {
        event: TriggerEventKind,
        effect: Box<EffectSpec>,
    },
    ChangeCardTypes {
        recipient: EffectRecipient,
        card_types: Vec<PermanentType>,
        subtype: Option<String>,
        type_change: CardTypeChangeMode,
    },
    GrantKeyword {
        keyword: GrantedKeyword,
        recipient: EffectRecipient,
    },
    ModifySupertype {
        supertype: crate::Supertype,
        recipient: EffectRecipient,
        add: bool,
    },
    RelatedObjectsGainKeyword {
        keyword: GrantedKeyword,
        selector: RelatedObjectSetSelector,
    },
    /// Puts one counter on each related permanent, taps those permanents, and
    /// installs their counter-backed untap restriction.
    ModifyRelatedObjects {
        counter: crate::CounterKind,
        selector: RelatedObjectSetSelector,
    },
    AcquireControlOfRelatedObjects {
        controller: EffectPlayer,
        selector: RelatedObjectSetSelector,
    },
    GiveAbility {
        recipient: EffectRecipient,
        granted: Box<AbilityAst>,
        granted_syntax: &'static str,
        granted_mechanic: &'static str,
        granted_ability_ordinal: u32,
    },
    /// Allows attacks ignoring defender. A selector installs a persistent static
    /// contribution; without one, the source gains the permission until end of turn.
    CanAttackAsThoughNoDefenderUntilEndOfTurn {
        selector: Option<StaticPermanentSelector>,
    },
    RemoveKeywordFromAttachedWhileSource {
        keyword: GrantedKeyword,
    },
    RemoveKeyword {
        keyword: GrantedKeyword,
        recipient: EffectRecipient,
    },
    CantBeBlockedUntilEndOfTurn {
        recipient: EffectRecipient,
    },
    WallEvasionUntilEndOfTurn,
    CantBeRegeneratedUntilEndOfTurn,
    SetTapped {
        tapped: bool,
        recipient: EffectRecipient,
    },
    /// Compatibility spelling; interpreted by the canonical phasing owner.
    PhaseOutUntilSourceLeaves {
        recipient: EffectRecipient,
        phase_in_tapped: bool,
    },
    /// Compatibility spelling; interpreted by the canonical phasing owner.
    PhaseOutAttachedObjectUntilNextUntap,
    Phasing {
        recipient: PhasingSubject,
        return_condition: PhasingReturn,
    },
    ReturnTargetAndAttachedAurasToOwnersHands {
        colors: Vec<ManaColor>,
    },
    SetChosenObjectsTapped {
        tapped: Option<bool>,
        selector: Option<ObjectSetSelector>,
        combat_roles: Vec<CombatParticipationRole>,
        restrict_next_untap: bool,
    },
    OptionalUnblockedDamage {
        amount: UnblockedDamageAmount,
        subject: EffectRecipient,
    },
    SetObjectTappedIfDamageDealtToTarget {
        tapped: bool,
    },
    TapLandsControlledByTargetPlayer {
        mana_ability_only: bool,
    },
    EmptyTargetPlayerManaPool,
    JobSelect(crate::TokenSpec),
    Gift {
        kind: vizier_content_magic::GiftKind,
        token: Option<crate::TokenSpec>,
    },
    TokenCopyWithKeywordException {
        token: crate::TokenSpec,
        keyword: GrantedKeyword,
        loses_soulbond: bool,
        boundary: vizier_rules::ScheduleBoundaryKind,
    },
    /// The Magic entry keyword; its alternatives lower to ordinary proposals.
    Fabricate {
        amount: i64,
        token: crate::TokenSpec,
    },
    /// Magic’s mobilize instruction binds its delayed sacrifice to the created set.
    AttackingTokenBatchWithDelayedSacrifice {
        count: u16,
        token: crate::TokenSpec,
    },
    CreateToken {
        count: ResolutionNumberExpressionSpec,
        token: crate::TokenSpec,
    },
    WinIfArtifactNameGroupAtLeast {
        minimum: u32,
    },
    /// Magic attachment counting: other Auras and Equipment on the granting host.
    CreateTokenWithAttachmentCounters {
        token: crate::TokenSpec,
    },
    OfferAttackingCopiesForOtherOpponents {
        token: crate::TokenSpec,
    },
    ChooseTappedState {
        recipient: EffectRecipient,
    },
    Regenerate {
        recipient: EffectRecipient,
        rider: Option<Box<crate::compiler_collect_evidence::ReflexiveSpec>>,
    },
    CounterTarget(EffectRecipient),
    CounterTargetUnlessControllerPays(crate::CounterPaymentSpec),
    CombatTargetPayment {
        full_payment: i64,
        partial_payment: i64,
        unpaid_blockers_gain_first_strike: bool,
    },
    CreateLifePaidManaPermission(LifePaidManaPermissionSpec),
    ForcedLandManaTransfer,
    DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount,
    CounterOrDestroyTarget,
    // The copied spell may be selected explicitly or captured as the trigger source.
    CopyTargetSpell(SpellCopySpec),
    RedirectTarget,
    AttachTargetToTarget,
    RequireAttackAtPlayer,
    RequireSourceAttackAtRandomOpponent,
    SampleMissingSourceCounter(vizier_rules::RandomMissingCounterKinds),
    AttachSourceToTarget {
        optional: bool,
    },
    /// Magic Aura return policy; immediate and delayed forms share one owner.
    AuraReturn(vizier_rules::AttachedAuraReturnKind),
    ReversibleAuraForm {
        end_cost: crate::ManaKind,
        enchant_ability_ordinal: u32,
    },
    BecomeCopyTargetCreature,
    DestroyObjectSet {
        method: ObjectSetDestruction,
        selector: ObjectSetSelector,
        conditions: Vec<EffectCondition>,
        regeneration_allowed: bool,
    },
    BindObjectResult {
        result: u32,
        effect: Box<Self>,
    },
    PaymentProtectedDestruction {
        selection: DestructionPaymentSelection,
        regeneration_allowed: bool,
        payer: DestructionPaymentPayer,
        mana: u32,
        life: u16,
    },
    DestroyRelatedObjects {
        selector: RelatedObjectSetSelector,
        regeneration_allowed: bool,
    },
    /// Exiles the battlefield tokens whose creator is this ability's source.
    /// The creator is typed provenance, rather than a card or ability name.
    RelocateTokensCreatedBySource,
    /// Sacrifices this triggered ability's source if its original incarnation
    /// still has a current permanent.
    ForceSourceToBeSacrificed,

    ObjectSetZoneChange {
        selection: ObjectSetZoneChangeSelection,
        excluded_types: Vec<PermanentType>,
        destination: ZoneMoveDestination,
        reason: ObjectSetZoneChangeReason,
        reveal: bool,
        followup: ObjectSetZoneChangeFollowup,
    },
    /// Exile the exact warped permanent and grant its owner later-turn casting permission.
    WarpExileSource,
    MoveTargetGroupToRegionInChosenOrder {
        target_group: u16,
        player: EffectPlayer,
        destination: ZoneMoveDestination,
    },
    OrderRegionCardsIntoRegion {
        count: u16,
    },
    RepeatedRegionCardChoiceWithOptionalManaPayment {
        mana_kind: ManaKind,
        amount: u16,
    },
    ChooseAndDestroyOneObject {
        selector: ObjectSetSelector,
        extremum: Option<ObjectSetExtremum>,
        regeneration_allowed: bool,
        optional: bool,
    },
    DestroyAll {
        selector: PermanentSelector,
        regeneration_allowed: bool,
    },
    ResolveLandDestructionPayment {
        selector: PermanentSelector,
        regeneration_allowed: bool,
        damage: u16,
        payment: u32,
    },
    ExileTargetGainLifeEqualPower,
    SetColor(ManaColor),
    SetControllerToUniqueGreatestLifePlayer {
        recipient: EffectRecipient,
    },
    SetController {
        recipient: EffectRecipient,
        controller: EffectPlayer,
    },
    /// Optional resolution control change that also removes the source from
    /// combat when accepted, as used by an unblocked-attacker trigger.
    ControlTargetForgoingCombatDamage,
    ChangeTextWords(crate::TextWordDomain),
    GrantExtraTurn,
    StaticPowerToughness {
        power: i64,
        toughness: i64,
        selector: StaticPermanentSelector,
        keyword: Option<GrantedKeyword>,
    },
    /// Domain's existing authoring form lowers through the shared count owner.
    DistinctLandTypePowerToughness {
        power: i64,
        toughness: i64,
        selector: StaticPermanentSelector,
    },

    StaticGrantAbility {
        selector: StaticPermanentSelector,
        granted_ability_ordinal: u32,
    },

    StaticAttachedPowerToughnessHalfControllerBasicLands {
        land_type: BasicLandType,
        selector: StaticPermanentSelector,
    },
    StaticAnimateNoncreatureArtifactManaValue {
        selector: StaticPermanentSelector,
        continues_until_end_of_turn_after_source_leaves: bool,
    },
    StaticRemoveAllAbilities {
        selector: StaticPermanentSelector,
        continues_until_end_of_turn_after_source_leaves: bool,
    },
    StaticSelectedPermanentEffects {
        selector: StaticPermanentSelector,
        effects: Vec<StaticPermanentEffect>,
    },
    StaticControl {
        selector: StaticPermanentSelector,
    },
    StaticBasicLandType {
        land_type: BasicLandType,
        selector: StaticPermanentSelector,
        nonbasic_only: bool,
    },
    StaticAttachedChosenBasicLandType {
        selector: StaticPermanentSelector,
    },
    StaticAnimateBasicLand {
        power: i64,
        toughness: i64,
        color: Option<ManaColor>,
        selector: StaticPermanentSelector,
    },
    StaticBlockPowerRestriction(BlockPowerRestriction),
    AttackIfDefenderControlsUntappedCreaturePowerAtLeast(i64),
    StaticAdditionalBlockCapacity(u16),
    CanBlockAnyNumber,
    StaticAttackUnlessDefenderControlsBasicLand(BasicLandType),
    StaticAttacksEachCombatIfAble,
    /// Intrinsic block prohibition; the existing Wall carrier also covers all blockers.
    StaticCantBeBlockedByWalls(BlockProhibition),
    StaticUntapRestriction(UntapRestrictionSubject),
    StaticOptionalSourceUntap,
    StaticUntapMaximum {
        permanent_type: PermanentType,
        maximum: u16,
        source_tap_condition: SourceTapCondition,
    },
    StaticPlayersSkipUntapSteps,
    StaticOriginalExpansionActionRestriction {
        expansion: crate::ExpansionCode,
    },
    ForbidLandPlaying,
    ForbidLandBattlefieldEntry,
    AnyPlayerMaySacrificePermanentsOrTakeDamage {
        permanent_type: PermanentType,
        count: u16,
        damage: i64,
    },
    BatchOptionalSacrificeOrDamage {
        permanent_type: PermanentType,
        count: u16,
        damage: i64,
        opponents_only: bool,
        sacrifice_source: bool,
    },
    StaticOptionalSkipTurnWhileTapped,
    OmitDrawStep {
        optional: bool,
        life_gain: Option<i64>,
    },
    StaticMaximumHandSize {
        player: StaticPlayerReference,
        maximum: MaximumHandSize,
    },
    /// The registered rule this static ability installs. The variant keeps
    /// the name of its first rule because the published middle-tier census
    /// names it.
    StaticEffectDiscardMayTopdeck(StaticRuleEffect),
    StaticCantLoseForLifeTotal,
    StaticReplaceLifeGainWithDraw,
    RevealedDrawDeniableForLife {
        life: i64,
    },
    StaticDamageInterception {
        source: crate::StaticDamageSource,
        recipient: crate::StaticDamageRecipient,
        condition: crate::StaticDamageCondition,
        outcome: crate::StaticDamageOutcome,
    },
    StaticCantBeBlockedByPermanentTypes {
        restriction: BlockerRestrictionSpec,
    },
    StaticLandwalkSubtype {
        subtype: String,
    },
    LandwalkLandQuality(LandwalkLandQuality),
    SnowLandwalkSubtype {
        subtype: String,
    },
    /// Landwalk abilities grant no evasion while this ability applies.
    LandwalkDoesNotApply,
    BasicLandManaReplacement {
        replacements: Vec<(BasicLandType, ManaColor)>,
        selector: StaticPermanentSelector,
    },
    SacrificeObjectSet {
        selector: ObjectSetSelector,
        /// How many of the selected objects to sacrifice. The whole set when
        /// absent; the controller chooses which ones when a count is given.
        count: Option<u16>,
        /// Effects that replace the sacrifice when the set cannot supply
        /// `count` objects. Empty when the clause has no fallback.
        otherwise: Vec<EffectSpec>,
    },
    LandPlayAllowance {
        additional: u32,
    },
    StaticUnlimitedLandPlays,
    StaticManaSpendAs {
        actual: ManaKind,
        allowed_as: ManaKind,
    },
    StaticSpellCostIncrease {
        color: Option<ManaColor>,
        modification: crate::StaticGenericCostModification,
    },
    ChosenCardTypeSpellCostReduction {
        amount: u32,
    },
    InstantSorcerySpellCostReduction {
        amount: u32,
    },
    Affinity {
        quality: crate::AffinityQuality,
    },
    /// Spell-owned reduction. Existing shorthand forms share its typed owner.
    SelfSpellCostReductionIfBargained {
        amount: u32,
        basis: crate::self_spell_cost_reduction::Basis,
    },
    SpellCostReduction {
        amount: u32,
        basis: crate::self_spell_cost_reduction::Basis,
    },
    ActivatedAbilitiesFromCards(crate::activated_ability_cards::Source),
    MorphCostIncrease {
        generic: u32,
    },
    AdditionalSacrificeSwampPerBlackManaSymbol {
        subject: CostModificationSubject,
    },
    StaticActivatedAbilityCostModification {
        selector: ActivatedCostScope,
        modification: crate::StaticGenericCostModification,
    },
    /// Intrinsic numeric keyword; its static ability contributes to combat damage.
    /// None denotes Bloodthirst X, the total damage dealt to opponents this turn.
    Bloodthirst(Option<u32>),
    Toxic(u32),
    StaticProtectionFromColor(vizier_content_magic::PermanentSetColor),
    StaticAttachedProtectionFromColor {
        color: vizier_content_magic::PermanentSetColor,
        selector: StaticPermanentSelector,
        source_attachment_exempt: bool,
    },
    StaticAttachedBlockableOnlyByWalls {
        selector: StaticPermanentSelector,
    },
    StaticAttachedMustBeBlockedByAllAble {
        selector: StaticPermanentSelector,
        flying_only: bool,
    },
    StaticAttachedCanAttackAsThoughHaste {
        selector: StaticPermanentSelector,
        unless_entered_this_turn: bool,
    },
    StaticRedirectUnblockedCombatDamageToSelf,
    EntersTapped {
        unless: Option<vizier_content_magic::EntryTapException>,
    },
    EntersLoseControllerLifeTotal,
    EntersAsCopy {
        permanent_type: PermanentType,
        copy_colors: bool,
        retain_companion_ability: bool,
    },
    EntersChooseValues {
        choices: EntryChoiceSpec,
    },
    LifePaymentOnEntry {
        slot: u16,
        maximum: crate::CharacteristicCount,
    },
    /// Scale an ordinary counted effect by the distinct colors actually paid to cast its source.
    ManaColorsSpent {
        effect: Box<EffectSpec>,
    },
    /// Magic's type-dependent, actual-payment entry keyword (CR 702.44).
    Sunburst,
    EntersWithCounters {
        counter: crate::CounterKind,
        count: crate::EntryCounterAmount,
    },
    EntersWithVariableCounters {
        counter: crate::CounterKind,
    },
    StaticCounterBackedSelfPrevention {
        counter: crate::CounterKind,
    },
    ChangeSourceCounters {
        counter: crate::CounterKind,
        amount: crate::ResolutionNumberExpression,
        maximum: Option<u32>,
    },
    SetChangeBySourceCounters {
        counter: crate::CounterKind,
        proposal: vizier_rules::ProposalKind,
        permanent_types: Vec<PermanentType>,
        players: bool,
    },
    SourceCounterDamage {
        counter: crate::CounterKind,
        recipient: EffectRecipient,
    },

    PutSourceCountersUpToActivationX {
        counter: crate::CounterKind,
        maximum: u32,
    },
    AddSourceCountersForCreaturesDiedThisTurn {
        counter: crate::CounterKind,
    },
    AddSourceCountersEqualToCapturedDamage {
        counter: crate::CounterKind,
    },

    PositionAttachedObjectInLibrary {
        from_top: u32,
    },
    SacrificeBoundObject,
    DestroyObject {
        recipient: EffectRecipient,
        regeneration_allowed: bool,
    },
    MayAttachObject {
        player: crate::TriggerPlayer,
        source: EffectRecipient,
        selector: ObjectSetSelector,
    },
    ForEachObjectSetManaAndLife {
        selector: ObjectSetSelector,
        color: ManaColor,
        life: i64,
    },
    ConditionalSourceGraveyardReturn,
    ReanimateAttachedGraveyardCreature {
        tapped: bool,
    },
    AuraAttachment,
    DetachAttachedObject,
    TriggerPlayerChange {
        effect: TriggerEffect,
    },
    TapUntappedBasicLandsAndDealDamage {
        player: crate::TriggerPlayer,
        land_type: BasicLandType,
    },
    TriggerPlayerDraw {
        player: TriggerPlayer,
        count: u32,
    },
    PlayerMayDraw {
        player: TriggerPlayer,
        count: u32,
    },
    UpkeepAttachedControllerDamage {
        amount: i64,
    },
    /// `At the beginning of your upkeep, for each player, this permanent deals
    /// N damage to that player unless they pay one of two fixed mana costs.`
    DamageEachPlayerUnlessPaid {
        amount: i64,
        cost: ManaCostExpr,
        alternate_cost: ManaCostExpr,
    },
    UpkeepAttachedControllerDamagePreventedByPayment {
        amount: i64,
    },
    CreateDelayedDestroy,
    MoveSourceToOwnerGraveyardAsSacrifice,
}
#[path = "ability_spec/remaining.rs"]
mod remaining;
pub use remaining::{
    CostModificationSubject, CounterCountSource, DamageReplacementOutcome, ValueChoiceSpec,
};
