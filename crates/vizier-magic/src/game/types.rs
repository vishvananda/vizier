use super::{CommandRejection, EngineFault, ManaPaymentChoice};

pub use mana_decision::{VisibleManaAbilityDecision, VisibleManaPaymentDecision};
use venture::mana_decision;

#[path = "types_action_offer.rs"]
mod action_offer;
pub use action_offer::{
    ActionOffer, VisibleActionKind, VisibleActionPreview, VisibleDamageDefault,
    VisibleDecisionSource, VisibleManaRequirement, VisibleManaSourceOffer, VisibleSacrificeOffer,
    VisibleTerminal,
};

#[path = "types_combat.rs"]
mod combat;
pub use combat::{
    VisibleAttackDemand, VisibleAttackLimit, VisibleAttackOption, VisibleAttacker,
    VisibleBlockGroup, VisibleBlockOption, VisibleBlocker, VisibleCombat, VisibleCombatLimits,
};

#[path = "types_payment.rs"]
mod payment;
use crate::state::{
    CardComponentId, EffectId, GameInt, ModeId, PhaseKind, StepKind, VariableId, ZoneKind,
};
#[path = "types_teamwork.rs"]
mod teamwork;
pub use payment::{BargainAvailability, BuybackAvailability, PhyrexianLifeAvailability};
pub use teamwork::TeamworkAvailability;
use vizier_content_magic::{
    AbilityDefId, BasicLandType, CardDefId, CardNameId, TextWordDomain, TokenDefId,
};
use vizier_core::{
    ActorId, ClientCommandId, DecisionId, EventSeq, MatchId, ObjectId, PlayerId, StateRevision,
};
#[path = "types_proliferate.rs"]
pub(crate) mod proliferate;
pub(in crate::game) use crate::game::dungeon::venture_types as venture;
pub use proliferate::{PendingProliferateDecision, VisibleProliferateDecision};
pub use venture::{
    PendingVentureDecision, VentureOption, VisibleDungeonProgress, VisibleDungeonVisit,
    VisibleVentureDecision,
};
mod visible_mana_requirement_kind;
pub use visible_mana_requirement_kind::VisibleManaRequirementKind;

#[path = "types_value.rs"]
mod value;
pub use value::{PendingValueDecision, VisibleValueDecision};

pub type MagicBatch = crate::state::CommittedBatch;
pub type MagicEvent = crate::state::CommittedEvent;
pub use crate::state::DamageInterception;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Player(PlayerId),
    Object(ObjectId),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MagicCommand {
    ChooseValue {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        value: crate::state::DecisionValue,
    },
    ChooseTriggerOrder {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        order: Vec<u32>,
    },
    ChooseStartingPlayer {
        on_play: bool,
    },
    KeepOpeningHand,
    Mulligan,
    Concede,
    PlayLand {
        object: ObjectId,
    },
    PlayBackFace {
        object: ObjectId,
    },
    ActivateManaAbility {
        activation: ManaAbilityActivation,
    },
    /// Activates a mana ability while selecting which optional triggered mana
    /// abilities produced by that activation are accepted.
    ActivateManaAbilityWithTriggeredMana {
        activation: ManaAbilityActivation,
        accepted: Vec<TriggeredManaSelection>,
    },
    ActivateAbility {
        activation: AbilityActivation,
    },
    TakeSpecialAction {
        effect: EffectId,
    },
    CastSpell {
        object: ObjectId,
    },
    ChooseModes {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        modes: Vec<ModeId>,
    },
    ChooseVariables {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        variables: Vec<VariableSelection>,
    },
    ChooseTargets {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        groups: Vec<TargetSelection>,
    },
    ChooseObject {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        object: ObjectId,
    },
    ChooseTappedState {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        tapped: bool,
    },
    ChooseBasicLandType {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        land_type: BasicLandType,
    },
    ChooseTextWordSubstitution {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        substitution: crate::state::TextWordSubstitution,
    },
    ChooseManaAbility {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        activation: ManaAbilityActivation,
    },
    ChooseDamageInterception {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        option: u32,
    },
    ChooseReplacement {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        option: u32,
    },
    ChooseObjectGroup {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        objects: Vec<ObjectId>,
    },
    ChooseVenture {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        option: VentureOption,
    },
    ChooseProliferate {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        objects: Vec<ObjectId>,
        players: Vec<PlayerId>,
    },
    ChooseComponent {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        component: CardComponentId,
    },
    ChooseDiscardPlacement {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        library_top: Vec<ObjectId>,
    },
    DecisionCancellation {
        decision_id: DecisionId,
        decision_revision: StateRevision,
    },
    ChoosePayment {
        decision_id: DecisionId,
        decision_revision: StateRevision,
        choice: ManaPaymentChoice,
    },
    DeclareAttackers {
        attacker_defenders: Vec<super::AttackerDefender>,
        attackers: Vec<ObjectId>,
        defender: PlayerId,
        bands: Vec<AttackBand>,
    },
    DeclareBlockers {
        blocks: Vec<BlockAssignment>,
    },
    AssignCombatDamage {
        assignments: Vec<CombatDamageChoice>,
    },
    PassPriority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ManaAbilityActivation {
    pub source: ObjectId,
    pub ability_ordinal: u32,
    pub mana_kind: Option<crate::state::ManaPick>,
    /// The exact number of source counters paid by this activation.
    pub counters_removed: Option<u32>,
    /// The chosen permanent paid for this mana activation, if it has one.
    pub sacrifice: Option<ObjectId>,
}

impl ManaAbilityActivation {
    pub(super) const fn offer(self) -> Self {
        Self {
            counters_removed: None,
            ..self
        }
    }

    pub(super) fn hash_cost_choices(self, hash: &mut vizier_core::CanonicalHasher) {
        if let Some(amount) = self.counters_removed {
            hash.bytes(b"mana-counters-removed");
            hash.u32(amount);
        }
        if let Some(object) = self.sacrifice {
            hash.bytes(b"mana-sacrifice");
            hash.u32(object.slot);
            hash.u32(object.generation);
        }
    }
}

/// A chosen positive reward from an optional triggered mana ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriggeredManaSelection {
    pub source: ObjectId,
    pub ability: AbilityDefId,
    pub amount: std::num::NonZeroU32,
    /// Which type this trigger copies when the activated source made several.
    pub produced_kind: Option<crate::state::ManaKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleTriggeredManaSelection {
    pub source: u64,
    pub ability: AbilityDefId,
    pub amount: std::num::NonZeroU32,
    pub produced_kind: Option<crate::state::ManaKind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AbilityActivation {
    pub source: ObjectId,
    pub ability_ordinal: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSelection {
    pub group_id: u32,
    pub targets: Vec<Target>,
    pub divisions: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VariableSelection {
    pub variable: VariableId,
    pub value: GameInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockAssignment {
    pub blocker: ObjectId,
    pub attacker: ObjectId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackBand {
    pub attackers: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatDamageChoice {
    pub source: ObjectId,
    pub recipient: CombatDamageTarget,
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatDamageTarget {
    Object(ObjectId),
    Player(PlayerId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicCommandMeta {
    pub match_id: MatchId,
    pub command_id: ClientCommandId,
    pub actor: ActorId,
    pub player: PlayerId,
    pub base_revision: StateRevision,
    pub origin: CommandOrigin,
}

pub use vizier_magic_state::CommandOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTargetDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub spell: ObjectId,
    pub expected_revision: StateRevision,
    pub groups: Vec<PendingTargetGroup>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingModeDecision {
    pub allow_repetition: bool,
    /// The weights of the modes and their total (rule 700.2i).
    pub budget: Option<vizier_engine::mode_selection::WeightBudget>,
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub spell: ObjectId,
    pub expected_revision: StateRevision,
    pub minimum: u32,
    pub maximum: u32,
    pub modes: Vec<ModeId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCardNameDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: ObjectId,
    pub expected_revision: StateRevision,
    pub candidates: Vec<CardNameId>,
}

impl PendingCardNameDecision {
    #[must_use]
    pub fn from_value_choice(value: &PendingValueDecision) -> Option<Self> {
        let candidates = value
            .candidates
            .iter()
            .copied()
            .map(|value| match value {
                crate::state::DecisionValue::CardName(name) => Some(name),
                crate::state::DecisionValue::VoteOption(_)
                | crate::state::DecisionValue::Color(_)
                | crate::state::DecisionValue::Bool(_)
                | crate::state::DecisionValue::BasicLandType(_)
                | crate::state::DecisionValue::CounterKind(_)
                | crate::state::DecisionValue::LandType(_)
                | crate::state::DecisionValue::CardType(_)
                | crate::state::DecisionValue::Player(_)
                | crate::state::DecisionValue::CreatureType(_) => None,
            })
            .collect::<Option<Vec<_>>>()?;
        (!candidates.is_empty()).then_some(Self {
            id: value.id,
            player: value.player,
            authority: value.authority,
            source: value.source,
            expected_revision: value.expected_revision,
            candidates,
        })
    }

    #[must_use]
    pub fn choose(&self, card_name: CardNameId) -> Option<MagicCommand> {
        self.candidates
            .contains(&card_name)
            .then_some(MagicCommand::ChooseValue {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                value: crate::state::DecisionValue::CardName(card_name),
            })
    }

    #[must_use]
    pub const fn cancel(&self) -> MagicCommand {
        MagicCommand::DecisionCancellation {
            decision_id: self.id,
            decision_revision: self.expected_revision,
        }
    }
}

impl PendingModeDecision {
    #[must_use]
    pub fn choose_one(&self, mode: ModeId) -> Option<MagicCommand> {
        self.choose_modes(vec![mode])
    }

    #[must_use]
    pub const fn cancel(&self) -> MagicCommand {
        MagicCommand::DecisionCancellation {
            decision_id: self.id,
            decision_revision: self.expected_revision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingVariableDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub spell: ObjectId,
    pub expected_revision: StateRevision,
    pub variables: Vec<PendingVariable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingObjectChoiceDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: ObjectId,
    pub expected_revision: StateRevision,
    pub candidates: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTapStateDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: ObjectId,
    pub target: ObjectId,
    pub expected_revision: StateRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingBasicLandTypeDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: ObjectId,
    pub expected_revision: StateRevision,
    pub excluded: Option<BasicLandType>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTextWordDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: ObjectId,
    pub target: ObjectId,
    pub domain: TextWordDomain,
    pub expected_revision: StateRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingManaAbilityDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub spell: ObjectId,
    pub expected_revision: StateRevision,
    pub sources: Vec<ManaAbilityActivation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDamageOrderDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub expected_revision: StateRevision,
    pub options: Vec<PendingDamageInterceptionOption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplacementChoiceKind {
    SkipDraw,
    SkipTurn,
    LifeGainWithDraw,
    DeathExile,
    DeathReturnToHand,
    Regeneration,
    UmbraArmor,
    AuraIndestructible,
    DestructionRemoveDamage,
    /// Remove a shield counter instead of the destruction (CR 122.1c).
    ShieldCounter,
    /// A permanent's own move to its owner's library instead of dying.
    DeathToLibrary,
    /// Lose that much life instead of gaining it.
    LifeGainAsLoss,
    /// Gain no life.
    LifeGainPrevented,
    /// Put that many times as many counters.
    CountMultiplied,
    /// Put that many more counters, or add tokens.
    CountIncreased,
    /// Put half as many counters.
    CountHalved,
    /// Create other tokens.
    CountOfTokens,
    /// May create as many copies of the attached permanent instead.
    CopyAttachedTokens,
    /// Optional replacement. Choosing it requires a separate creature choice.
    MayCopyCreatureTokens,
    /// Choose one creature as the model for the whole token event.
    TokenCopyCreature,
}

impl ReplacementChoiceKind {
    pub(in crate::game) const fn is_death_zone_move(self) -> bool {
        match self {
            Self::DeathExile | Self::DeathReturnToHand | Self::DeathToLibrary => true,
            Self::SkipDraw
            | Self::SkipTurn
            | Self::LifeGainWithDraw
            | Self::LifeGainAsLoss
            | Self::LifeGainPrevented
            | Self::Regeneration
            | Self::UmbraArmor
            | Self::AuraIndestructible
            | Self::DestructionRemoveDamage
            | Self::ShieldCounter
            | Self::CountMultiplied
            | Self::CountIncreased
            | Self::CountHalved
            | Self::CopyAttachedTokens
            | Self::MayCopyCreatureTokens
            | Self::TokenCopyCreature
            | Self::CountOfTokens => false,
        }
    }

    /// A replacement of one life gain.
    #[must_use]
    pub const fn is_life_gain(self) -> bool {
        matches!(
            self,
            Self::LifeGainWithDraw | Self::LifeGainAsLoss | Self::LifeGainPrevented
        )
    }

    #[must_use]
    pub(in crate::game) const fn optional_token_copy(self) -> bool {
        match self {
            Self::CopyAttachedTokens | Self::MayCopyCreatureTokens => true,
            Self::TokenCopyCreature
            | Self::DeathExile
            | Self::DeathReturnToHand
            | Self::DeathToLibrary
            | Self::SkipDraw
            | Self::SkipTurn
            | Self::LifeGainWithDraw
            | Self::LifeGainAsLoss
            | Self::LifeGainPrevented
            | Self::Regeneration
            | Self::UmbraArmor
            | Self::AuraIndestructible
            | Self::DestructionRemoveDamage
            | Self::ShieldCounter
            | Self::CountMultiplied
            | Self::CountIncreased
            | Self::CountHalved
            | Self::CountOfTokens => false,
        }
    }

    /// A rule that changes a number of counters or tokens.
    #[must_use]
    pub const fn is_count(self) -> bool {
        matches!(
            self,
            Self::CountMultiplied
                | Self::CountIncreased
                | Self::CountHalved
                | Self::CountOfTokens
                | Self::CopyAttachedTokens
                | Self::MayCopyCreatureTokens
                | Self::TokenCopyCreature
        )
    }

    #[must_use]
    pub const fn is_destruction_protection(self) -> bool {
        matches!(
            self,
            Self::Regeneration
                | Self::UmbraArmor
                | Self::AuraIndestructible
                | Self::DestructionRemoveDamage
                | Self::ShieldCounter
                | Self::CountMultiplied
                | Self::CountIncreased
                | Self::CountHalved
                | Self::CountOfTokens
        )
    }

    #[must_use]
    pub const fn requires_destruction_effect(self) -> bool {
        matches!(self, Self::Regeneration | Self::DestructionRemoveDamage)
    }

    /// Whether an option of this kind can have, or lack, a stored effect. A
    /// permanent's rule regenerates it, or removes its counters, with none.
    #[must_use]
    pub const fn admits_effect(self, present: bool) -> bool {
        matches!(self, Self::Regeneration | Self::DestructionRemoveDamage)
            || present == self.requires_destruction_effect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingReplacementOption {
    pub id: u32,
    pub kind: ReplacementChoiceKind,
    pub source: Option<ObjectId>,
    pub effect: Option<crate::state::EffectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingReplacementDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub expected_revision: StateRevision,
    pub options: Vec<PendingReplacementOption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectGroupChoiceKind {
    MiracleReveal,
    CleanupDiscard,
    SacrificePermanents,
    LibrarySelection,
    CostPayment,
    OpeningHandBottom,
    CoordinatedLandSelection,
    PutPermanentFromHand,
    PhaseOutSubset,
    RevealHandCards,
    CommanderReturn,
    /// The creature that a permanent is attached to as it is turned face up.
    FaceUpHost,
    /// Empty selects the player. A singleton selects their planeswalker.
    PlayerOrPlaneswalker,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingObjectGroupDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: Option<ObjectId>,
    pub expected_revision: StateRevision,
    pub kind: ObjectGroupChoiceKind,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub candidates: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDiscardPlacementDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: Option<ObjectId>,
    pub expected_revision: StateRevision,
    pub cards: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingComponentDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub source: Option<ObjectId>,
    pub expected_revision: StateRevision,
    pub candidates: Vec<CardComponentId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTriggerOrderDecision {
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub expected_revision: StateRevision,
    /// Bottom-to-top stack placement order.
    pub candidates: Vec<crate::state::TriggerId>,
}

impl PendingTriggerOrderDecision {
    #[must_use]
    pub fn choose(&self, triggers: Vec<crate::state::TriggerId>) -> Option<MagicCommand> {
        if triggers.len() != self.candidates.len() {
            return None;
        }
        let mut options = self
            .candidates
            .iter()
            .enumerate()
            .map(|(index, id)| Some((*id, u32::try_from(index + 1).ok()?)))
            .collect::<Option<std::collections::BTreeMap<_, _>>>()?;
        let order = triggers
            .into_iter()
            .map(|id| options.remove(&id))
            .collect::<Option<Vec<_>>>()?;
        Some(MagicCommand::ChooseTriggerOrder {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            order,
        })
    }
}

impl PendingReplacementDecision {
    /// Chooses an offered replacement, or declines all offers with zero.
    #[must_use]
    pub fn choose(&self, option: u32) -> Option<MagicCommand> {
        (option == 0 || self.options.iter().any(|candidate| candidate.id == option)).then_some(
            MagicCommand::ChooseReplacement {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                option,
            },
        )
    }
}

impl PendingObjectGroupDecision {
    /// Answers a simultaneous non-target object choice when the list is legal.
    #[must_use]
    pub fn choose(&self, objects: Vec<ObjectId>) -> Option<MagicCommand> {
        let count = u32::try_from(objects.len()).ok()?;
        let unique = objects
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        (count >= self.minimum
            && count <= self.maximum
            && unique.len() == objects.len()
            && objects
                .iter()
                .all(|object| self.candidates.contains(object)))
        .then_some(MagicCommand::ChooseObjectGroup {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            objects,
        })
    }
}

impl PendingDiscardPlacementDecision {
    /// Chooses and orders the subset placed on top of its owners' libraries.
    #[must_use]
    pub fn choose(&self, library_top: Vec<ObjectId>) -> Option<MagicCommand> {
        let unique = library_top
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        (unique.len() == library_top.len()
            && library_top.iter().all(|card| self.cards.contains(card)))
        .then_some(MagicCommand::ChooseDiscardPlacement {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            library_top,
        })
    }
}

impl PendingComponentDecision {
    /// Chooses one bounded card component from a private candidate set.
    #[must_use]
    pub fn choose(&self, component: CardComponentId) -> Option<MagicCommand> {
        self.candidates
            .contains(&component)
            .then_some(MagicCommand::ChooseComponent {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                component,
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingDamageInterceptionOption {
    pub id: u32,
    pub kind: DamageInterceptionKind,
    pub source: Option<ObjectId>,
    pub share: Option<DamageOrderShare>,
}

/// The amount that one option takes from the damage of one source to one
/// recipient, out of a shared amount (rule 615.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageOrderShare {
    pub dealer: Option<ObjectId>,
    pub recipient: DamageAffected,
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageInterceptionKind {
    Prevention,
    Redirection,
    Decline,
    Replacement,
}

pub use vizier_magic_state::DamageAffected;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageInterceptionOption {
    pub id: u32,
    pub interception: DamageInterception,
    pub kind: DamageInterceptionKind,
    pub source: Option<ObjectId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageInterceptionBasis {
    CreatedEffect,
    StaticAbility,
    CounterBacked,
}

/// The share that this interception gives, if it is one part of a shared
/// amount.
pub(super) const fn damage_order_share(
    interception: DamageInterception,
) -> Option<DamageOrderShare> {
    match interception {
        DamageInterception::EffectPart {
            dealer,
            affected,
            amount,
            ..
        } => Some(DamageOrderShare {
            dealer: match dealer {
                crate::state::DamageDealer::Live(object) => Some(object),
                crate::state::DamageDealer::LastKnown(_) => None,
            },
            recipient: affected,
            amount: amount.get(),
        }),
        DamageInterception::Effect(_)
        | DamageInterception::EffectForObject { .. }
        | DamageInterception::DeclineForObject { .. }
        | DamageInterception::StaticAbility { .. }
        | DamageInterception::StaticAbilityForOccurrence { .. }
        | DamageInterception::StaticAbilityForAffected { .. }
        | DamageInterception::CounterBacked { .. }
        | DamageInterception::ShieldCounter { .. } => None,
    }
}

impl DamageInterceptionOption {
    #[must_use]
    pub const fn share(&self) -> Option<DamageOrderShare> {
        damage_order_share(self.interception)
    }

    pub(super) const fn basis(&self) -> DamageInterceptionBasis {
        match self.interception {
            DamageInterception::Effect(_)
            | DamageInterception::EffectForObject { .. }
            | DamageInterception::DeclineForObject { .. }
            | DamageInterception::EffectPart { .. } => DamageInterceptionBasis::CreatedEffect,
            DamageInterception::StaticAbility { .. }
            | DamageInterception::StaticAbilityForOccurrence { .. }
            | DamageInterception::StaticAbilityForAffected { .. } => {
                DamageInterceptionBasis::StaticAbility
            }
            DamageInterception::CounterBacked { .. } | DamageInterception::ShieldCounter { .. } => {
                DamageInterceptionBasis::CounterBacked
            }
        }
    }
}

impl PendingDamageOrderDecision {
    /// Chooses the next applicable damage prevention or redirection effect.
    #[must_use]
    pub fn choose(&self, option: u32) -> Option<MagicCommand> {
        self.options
            .iter()
            .any(|candidate| candidate.id == option)
            .then_some(MagicCommand::ChooseDamageInterception {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                option,
            })
    }
}

impl PendingBasicLandTypeDecision {
    pub(super) fn options(&self) -> impl Iterator<Item = BasicLandType> + '_ {
        BasicLandType::ALL
            .into_iter()
            .filter(|land_type| self.excluded != Some(*land_type))
    }

    #[must_use]
    pub const fn choose(&self, land_type: BasicLandType) -> MagicCommand {
        MagicCommand::ChooseBasicLandType {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            land_type,
        }
    }
}

impl PendingTextWordDecision {
    #[must_use]
    pub fn choose(&self, substitution: crate::state::TextWordSubstitution) -> Option<MagicCommand> {
        (self.domain.admits(substitution.domain()) && substitution.has_distinct_words()).then_some(
            MagicCommand::ChooseTextWordSubstitution {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                substitution,
            },
        )
    }
}

impl PendingTapStateDecision {
    #[must_use]
    pub const fn choose(&self, tapped: bool) -> MagicCommand {
        MagicCommand::ChooseTappedState {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            tapped,
        }
    }

    #[must_use]
    pub const fn cancel(&self) -> MagicCommand {
        MagicCommand::DecisionCancellation {
            decision_id: self.id,
            decision_revision: self.expected_revision,
        }
    }
}

impl PendingObjectChoiceDecision {
    /// Chooses one object from the pending rules instruction.
    #[must_use]
    pub fn choose(&self, object: ObjectId) -> Option<MagicCommand> {
        self.candidates
            .contains(&object)
            .then_some(MagicCommand::ChooseObject {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                object,
            })
    }

    /// Declines an optional rules instruction.
    #[must_use]
    pub const fn cancel(&self) -> MagicCommand {
        MagicCommand::DecisionCancellation {
            decision_id: self.id,
            decision_revision: self.expected_revision,
        }
    }
}

impl PendingVariableDecision {
    /// Chooses one named variable from the pending rules instruction.
    #[must_use]
    pub fn choose(&self, variable: VariableId, value: GameInt) -> Option<MagicCommand> {
        let pending = self
            .variables
            .iter()
            .find(|pending| pending.id == variable)?;
        pending
            .contains(value)
            .then(|| MagicCommand::ChooseVariables {
                decision_id: self.id,
                decision_revision: self.expected_revision,
                variables: vec![VariableSelection { variable, value }],
            })
    }

    /// Announces the value of X for the pending cast.
    #[must_use]
    pub fn choose_x(&self, value: GameInt) -> Option<MagicCommand> {
        self.choose(VariableId(0), value)
    }

    /// Cancels this private casting transaction before it commits.
    #[must_use]
    pub const fn cancel(&self) -> MagicCommand {
        MagicCommand::DecisionCancellation {
            decision_id: self.id,
            decision_revision: self.expected_revision,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingVariable {
    pub id: VariableId,
    pub minimum: GameInt,
    pub maximum: GameInt,
    /// Empty for a continuous interval, otherwise the sorted exact legal values.
    pub allowed_values: Vec<GameInt>,
}

impl PendingVariable {
    #[must_use]
    pub const fn interval(id: VariableId, minimum: GameInt, maximum: GameInt) -> Self {
        Self {
            id,
            minimum,
            maximum,
            allowed_values: Vec::new(),
        }
    }

    pub(crate) fn from_sorted_values(id: VariableId, allowed_values: Vec<GameInt>) -> Option<Self> {
        let minimum = *allowed_values.first()?;
        let maximum = *allowed_values.last()?;
        let result = Self {
            id,
            minimum,
            maximum,
            allowed_values,
        };
        result.valid_domain().then_some(result)
    }

    #[must_use]
    pub fn valid_domain(&self) -> bool {
        self.minimum <= self.maximum
            && self.allowed_values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            && (self.allowed_values.is_empty()
                || (self.allowed_values.first() == Some(&self.minimum)
                    && self.allowed_values.last() == Some(&self.maximum)
                    && self.allowed_values.windows(2).all(|pair| pair[0] < pair[1])))
    }

    #[must_use]
    pub fn contains(&self, value: GameInt) -> bool {
        value >= self.minimum
            && value <= self.maximum
            && (self.allowed_values.is_empty() || self.allowed_values.binary_search(&value).is_ok())
    }
}

impl PendingTargetDecision {
    /// Builds the common one-target answer for this decision's first group.
    #[must_use]
    pub fn choose_single(&self, target: Target) -> Option<MagicCommand> {
        let group = self.groups.first()?;
        if group.maximum == 0 || !group.legal_targets.contains(&target) {
            return None;
        }
        Some(MagicCommand::ChooseTargets {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: vec![target],
                divisions: Vec::new(),
            }],
        })
    }

    /// Builds the empty answer for this decision's first group.
    ///
    /// An optional group is how an ability offers a target its chooser may
    /// decline, so declining is an answer rather than a cancellation.
    #[must_use]
    pub fn decline(&self) -> Option<MagicCommand> {
        let group = self.groups.first()?;
        if group.minimum != 0 {
            return None;
        }
        Some(MagicCommand::ChooseTargets {
            decision_id: self.id,
            decision_revision: self.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: Vec::new(),
                divisions: Vec::new(),
            }],
        })
    }

    /// Cancels this private casting transaction before it commits.
    #[must_use]
    pub const fn cancel(&self) -> MagicCommand {
        MagicCommand::DecisionCancellation {
            decision_id: self.id,
            decision_revision: self.expected_revision,
        }
    }
}

#[path = "target_request_types.rs"]
mod target_request_types;
pub use target_request_types::{
    PendingTargetGroup, TargetGroupRelation, TargetGroupRequest, TargetGroupRule, WeightBudget,
};

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one offer of the payment"
)]
pub struct PendingManaPaymentDecision {
    pub replicate_available: Vec<vizier_content_magic::AbilityDefId>,
    pub teamwork_available: TeamworkAvailability,
    pub kicker_available: bool,
    /// The second printed kicker can be elected.
    pub second_kicker_available: bool,
    pub bargain_available: BargainAvailability,
    pub buyback_available: bool,
    pub id: DecisionId,
    pub player: PlayerId,
    pub authority: PlayerId,
    pub subject: PaymentSubject,
    pub sources: Vec<ManaAbilityActivation>,
    pub special_sources: Vec<EffectId>,
    pub sacrifices: Vec<ObjectId>,
    /// The counters that the payer can name, for a cost that takes counters
    /// of any kind.
    pub counters: Vec<crate::state::CounterPick>,
    pub expected_revision: StateRevision,
    pub cancelable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentSubject {
    Spell(ObjectId),
    ActivatedAbility(AbilityActivation),
    ResolutionAbility(ObjectId),
    SpecialAction(EffectId),
    /// What declaring attackers or blockers costs.
    CombatDeclaration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MagicOutcome {
    SuspendedValueChoice(PendingValueDecision),
    Rejected(CommandRejection),
    SuspendedVariables(PendingVariableDecision),
    SuspendedModes(PendingModeDecision),
    Suspended(PendingTargetDecision),
    SuspendedObjectChoice(PendingObjectChoiceDecision),
    SuspendedTapState(PendingTapStateDecision),
    SuspendedBasicLandType(PendingBasicLandTypeDecision),
    SuspendedTextWord(PendingTextWordDecision),
    SuspendedManaAbility(PendingManaAbilityDecision),
    SuspendedDamageOrder(PendingDamageOrderDecision),
    SuspendedReplacement(PendingReplacementDecision),
    SuspendedObjectGroup(PendingObjectGroupDecision),
    SuspendedProliferate(PendingProliferateDecision),
    SuspendedVenture(PendingVentureDecision),
    SuspendedComponent(PendingComponentDecision),
    SuspendedDiscardPlacement(PendingDiscardPlacementDecision),
    SuspendedPayment(PendingManaPaymentDecision),
    DecisionAborted,
    WorkYield(PendingWork),
    Committed(MagicBatch),
    Faulted(EngineFault),
}

impl MagicOutcome {
    /// Whether the command was refused and changed nothing. A commit that
    /// leaves a choice of its own in flight -- a trigger's modes, chosen as
    /// it is put on the stack -- was not refused.
    pub(crate) const fn refused(&self) -> bool {
        matches!(self, Self::Rejected(_) | Self::Faulted(_))
    }

    /// Whether an answer was accepted. A commit can open a choice of its
    /// own, so a caller must not restore the answered decision over it.
    pub(crate) const fn accepted_boundary(&self) -> bool {
        matches!(
            self,
            Self::Committed(_)
                | Self::WorkYield(_)
                | Self::SuspendedDamageOrder(_)
                | Self::SuspendedModes(_)
        )
    }

    pub(crate) const fn accepted_payment_boundary(&self) -> bool {
        matches!(
            self,
            Self::Committed(_)
                | Self::SuspendedDamageOrder(_)
                | Self::WorkYield(_)
                | Self::Suspended(_)
                | Self::SuspendedObjectChoice(_)
                | Self::SuspendedObjectGroup(_)
                | Self::SuspendedPayment(_)
                | Self::SuspendedValueChoice(_)
                | Self::SuspendedModes(_)
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingWork {
    pub stage: crate::state::BoundaryStage,
    pub completed_iterations: u64,
    pub completed_slices: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicSubmission {
    pub outcome: MagicOutcome,
    pub replayed: bool,
    /// Accepted continuations finish their original command, even when another
    /// actor answers. Rejected submissions retain the submitting identity.
    pub receipt_identity: (ActorId, ClientCommandId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicView {
    pub viewer: PlayerId,
    pub revision: StateRevision,
    pub players: Vec<VisibleMagicPlayer>,
    pub battlefield: Vec<VisiblePermanent>,
    pub stack: Vec<VisibleStackObject>,
    pub variable: Option<VisibleVariableDecision>,
    pub mode: Option<VisibleModeDecision>,
    pub decision: Option<VisibleTargetDecision>,
    pub decision_source: Option<VisibleDecisionSource>,
    pub object_choice: Option<VisibleObjectChoiceDecision>,
    pub value_choice: Option<VisibleValueDecision>,
    pub tap_state: Option<VisibleTapStateDecision>,
    pub basic_land_type: Option<VisibleBasicLandTypeDecision>,
    pub text_word: Option<VisibleTextWordDecision>,
    pub mana_ability: Option<VisibleManaAbilityDecision>,
    pub damage_order: Option<VisibleDamageOrderDecision>,
    pub replacement: Option<VisibleReplacementDecision>,
    pub object_group: Option<VisibleObjectGroupDecision>,
    pub venture: Option<VisibleVentureDecision>,
    pub proliferate: Option<VisibleProliferateDecision>,
    pub component: Option<VisibleComponentDecision>,
    pub trigger_order: Option<VisibleTriggerOrderDecision>,
    pub discard_placement: Option<VisibleDiscardPlacementDecision>,
    pub payment: Option<VisibleManaPaymentDecision>,
    pub turn: VisibleTurn,
    pub priority: VisiblePriorityContext,
    pub zones: Vec<VisibleZone>,
    pub permanent_details: Vec<VisiblePermanentDetail>,
    pub combat: Option<VisibleCombat>,
    pub actions: Vec<ActionOffer>,
    pub terminal: Option<VisibleTerminal>,
    pub projected_event: EventSeq,
    /// What the viewer knows of the game's past that its rules read: the
    /// facts of this turn and of the game in the active flow.
    pub history: Vec<super::VisibleHistoryFact>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTurn {
    pub id: u64,
    pub ordinal: u64,
    pub active_player: Option<PlayerId>,
    pub phase: PhaseKind,
    pub step: Option<StepKind>,
    pub step_ordinal: u64,
    pub cleanup_iteration: u32,
    pub upcoming_players: Vec<PlayerId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorityGrantCause {
    TurnBoundary,
    ActionCommitted,
    StackChanged,
    ObjectResolved,
    DecisionCompleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisiblePriorityContext {
    pub grant_id: u64,
    pub holder: Option<PlayerId>,
    pub cause: PriorityGrantCause,
    pub stack_size: u32,
    pub has_useful_actions: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleZone {
    pub kind: ZoneKind,
    pub owner: Option<PlayerId>,
    pub count: u32,
    pub cards: Vec<VisibleCard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleMagicPlayer {
    pub id: PlayerId,
    pub dungeon: VisibleDungeonProgress,
    pub life: i64,
    pub monarch: bool,
    pub speed: u8,
    pub speed_increase_triggered: bool,
    pub hand_size: u32,
    pub hand: Vec<VisibleCard>,
    pub library_size: u32,
    pub graveyard: Vec<CardDefId>,
    pub mana: VisibleMana,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VisibleMana {
    pub white: i64,
    pub blue: i64,
    pub black: i64,
    pub red: i64,
    pub green: i64,
    pub colorless: i64,
    pub unlimited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleCard {
    pub handle: u64,
    pub definition: CardDefId,
    /// Current rules owner. Unlike control, ownership can change only when a
    /// rule or effect explicitly changes it.
    pub owner: PlayerId,
    /// Per-viewer identity that survives a zone change; see
    /// `ViewerProjection::lineage`.
    pub lineage: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisiblePermanent {
    pub handle: u64,
    pub definition: VisiblePermanentDefinition,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub damage: i64,
    pub power: Option<i64>,
    pub toughness: Option<i64>,
    pub lineage: u64,
    pub face_down: bool,
    pub colors: Vec<vizier_content_magic::ManaColor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisiblePermanentDefinition {
    Card(CardDefId),
    Token(TokenDefId),
    FaceDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleCounter {
    pub kind: u32,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent projected facts are not mutually exclusive states"
)]
pub struct VisiblePermanentDetail {
    pub handle: u64,
    pub counters: Vec<VisibleCounter>,
    pub phased_out: bool,
    pub summoning_sick: bool,
    pub cant_be_blocked: bool,
    pub blocking_restrictions: Vec<String>,
    pub protection_colors: Option<vizier_content_magic::ColorSet>,
    pub attachments: Vec<u64>,
    pub rules_text: Vec<VisibleRulesTextBlock>,
    pub rules_text_complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleRulesTextTokenKind {
    Text,
    ManaSymbol,
    TapSymbol,
    UntapSymbol,
    Number,
    CardName,
    Keyword,
    CardType,
    Subtype,
    Color,
    Zone,
    PlayerReference,
    Counter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleRulesTextProvenance {
    Printed,
    Copied,
    Granted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRulesTextToken {
    pub kind: VisibleRulesTextTokenKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleRulesTextBlock {
    pub tokens: Vec<VisibleRulesTextToken>,
    pub provenance: VisibleRulesTextProvenance,
    pub ability: Option<AbilityDefId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleStackObject {
    /// Selected physical split half (0 or 1); never disclosed for face-down spells.
    pub split_face_index: Option<u32>,
    /// Public stack-entry time, stable across projection-handle rotation.
    pub entered_at: Option<u64>,
    pub handle: u64,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub definition: Option<CardDefId>,
    pub targets: Vec<VisibleTarget>,
    pub variables: Vec<VisibleVariable>,
    pub lineage: u64,
    pub face_down: bool,
    pub rules_text: Vec<VisibleRulesTextBlock>,
    pub rules_text_complete: bool,
    pub colors: Vec<vizier_content_magic::ManaColor>,
    /// Optional presentation metadata; absent in historical projections.
    pub object_kind: Option<VisibleStackObjectKind>,
    pub source: Option<u64>,
    /// The visible source card, including public last-known information.
    /// This is distinct from the definition of a spell on the stack.
    pub source_definition: Option<CardDefId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleStackObjectKind {
    Spell,
    ActivatedAbility,
    TriggeredAbility,
    ReflexiveTriggeredAbility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleVariable {
    pub id: VariableId,
    pub value: GameInt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleVariableDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub variables: Vec<PendingVariable>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleModeDecision {
    pub allow_repetition: bool,
    /// The weights of the modes and their total (rule 700.2i).
    pub budget: Option<vizier_engine::mode_selection::WeightBudget>,
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub minimum: u32,
    pub maximum: u32,
    pub modes: Vec<ModeId>,
    pub labels: std::collections::BTreeMap<u32, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VisibleTarget {
    Player(PlayerId),
    Handle(u64),
    Team(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTargetDecision {
    pub id: DecisionId,
    pub options: Vec<VisibleTarget>,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub groups: Vec<TargetGroupRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleObjectChoiceDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub candidates: Vec<u64>,
    /// Public survivor answers already made in this simultaneous legend batch.
    pub chosen: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTapStateDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub target: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleBasicLandTypeDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub options: Vec<BasicLandType>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTextWordDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub target: u64,
    pub domain: TextWordDomain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleDamageOrderDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub options: Vec<VisibleDamageInterceptionOption>,
    /// The shares of a shared amount that the player gave already.
    pub given: Vec<VisibleDamageShare>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleDamageInterceptionOption {
    pub id: u32,
    pub kind: DamageInterceptionKind,
    pub source: Option<u64>,
    pub basis: Option<DamageInterceptionBasis>,
    /// Public source identity, including a disclosed last-known spell.
    pub source_definition: Option<vizier_content_magic::CardDefId>,
    /// Finite capacity of an eligible prevention shield.
    pub prevention_capacity: Option<i64>,
    /// Which part of a shared amount the option takes, and how much.
    pub share: Option<VisibleDamageShare>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleDamageShare {
    pub dealer: Option<u64>,
    pub recipient: VisibleTarget,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleReplacementDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub options: Vec<VisibleReplacementOption>,
}

impl VisibleReplacementDecision {
    pub(in crate::game) fn mandatory_order(&self) -> bool {
        if self
            .options
            .iter()
            .any(|option| option.kind.optional_token_copy())
        {
            return self
                .options
                .iter()
                .any(|option| !option.kind.optional_token_copy());
        }
        self.options.first().is_some_and(|option| {
            option.kind == ReplacementChoiceKind::LifeGainWithDraw
                || option.kind.is_count()
                || option.kind.is_death_zone_move()
                || option.kind.is_destruction_protection()
        })
    }

    pub(in crate::game) fn death_order(&self) -> bool {
        self.options
            .first()
            .is_some_and(|option| option.kind.is_death_zone_move())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleReplacementOption {
    pub id: u32,
    pub kind: ReplacementChoiceKind,
    pub source: Option<u64>,
    pub source_definition: Option<vizier_content_magic::CardDefId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleObjectGroupDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub kind: ObjectGroupChoiceKind,
    pub minimum: u32,
    pub maximum: u32,
    pub ordered: bool,
    pub candidates: Vec<u64>,
    pub prior_selections: Vec<VisibleObjectGroupSelection>,
    /// Only opening-hand bottoming exposes the next declaration's availability.
    pub mulligan_again_available: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleObjectGroupSelection {
    pub player: PlayerId,
    pub objects: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleComponentDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub candidates: Vec<VisibleComponentCandidate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleComponentCandidate {
    pub component: VisibleComponentId,
    pub definition: CardDefId,
}

/// Legacy snapshots name the host's physical component. A unified player
/// view instead names an ordinal scoped to its current component decision;
/// the host resolves it only against that still-current private choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum VisibleComponentId {
    Host(CardComponentId),
    Recipient(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTriggerOrderDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub candidates: Vec<VisibleTriggerOrderCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTriggerOrderCandidate {
    pub id: u32,
    pub source: Option<u64>,
    pub ability: Option<AbilityDefId>,
    pub rules_text: Vec<VisibleRulesTextBlock>,
    pub rules_text_complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleDiscardPlacementDecision {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub cancelable: bool,
    pub prompt: String,
    pub cards: Vec<u64>,
}
