use vizier_content_magic::KeywordAbilityId;

use super::{
    AbilityDefId, AbilityInstanceId, ActionOccurrenceId, CardComponentId, ColorSet, EffectId,
    EffectKindId, EventSeq, FlowId, FormatRuleId, GameInstanceId, GameInt, LastKnownId, ObjectId,
    ObjectLineageId, ObjectReference, ObjectState, PlayerId, PredicateId, ProgramId, RegionId,
    RelationId, ReplacementClassId, RuleTag, SelectorId, TeamId, Timestamp, TransactionId,
    TypeLine, TypedValue,
};
use crate::state::{StepKind, TextWordSubstitution};

/// Built-in predicate for a regeneration shield's one destruction replacement.
///
/// It is intentionally distinct from a generic zone-move interception: moving
/// the permanent for any other reason must not consume or trip the shield.
pub const REGENERATION_DESTROY_PREDICATE: PredicateId = PredicateId(1);
pub const REGENERATION_REPLACEMENT_CLASS: ReplacementClassId = ReplacementClassId(1);
pub const LOCKED_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(2);
pub const CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(3);
/// The next damage event from the chosen source to one protected incarnation.
pub const CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(25);
pub const CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE: PredicateId = PredicateId(27);
pub const ATTACHED_OBJECT_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE: PredicateId = PredicateId(26);
/// A chosen source whose evaluated color or type restriction is rechecked at damage time.
pub const FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(24);
pub const CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE: PredicateId = PredicateId(4);
pub const COMBAT_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(5);
pub const CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(6);
pub const CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE: PredicateId = PredicateId(7);
pub const DAMAGE_REDIRECTION_TO_PLAYER_PREDICATE: PredicateId = PredicateId(8);
pub const DAMAGED_CREATURE_DIES_EXILE_PREDICATE: PredicateId = PredicateId(9);
pub const OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(10);
pub const CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE: PredicateId = PredicateId(11);
pub const CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE: PredicateId = PredicateId(16);
/// Applies only while the normal untap-step planner is choosing whether the
/// captured permanent untaps. Explicit untap effects do not use this predicate.
pub const UNTAP_STEP_RESTRICTION_PREDICATE: PredicateId = PredicateId(12);
/// A one-shot restriction that follows the captured permanent's controller.
pub const UNTAP_NEXT_CONTROLLER_PREDICATE: PredicateId = PredicateId(28);
/// A one-shot restriction for the player recorded by the effect.
pub const UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE: PredicateId = PredicateId(29);
/// Applies only while the captured permanent still has the captured counter.
pub const UNTAP_STEP_RESTRICTION_WHILE_COUNTER_PREDICATE: PredicateId = PredicateId(19);
/// Replaces one destruction of the captured permanent by removing its marked
/// damage without changing its zone, tap state, or combat participation.
pub const DESTRUCTION_REMOVE_DAMAGE_PREDICATE: PredicateId = PredicateId(13);
pub const DAMAGE_PREVENTION_REPLACEMENT_CLASS: ReplacementClassId = ReplacementClassId(2);
pub const DIES_EXILE_REPLACEMENT_CLASS: ReplacementClassId = ReplacementClassId(3);
pub const LIBRARY_SELECTION_DRAW_REPLACEMENT_CLASS: ReplacementClassId = ReplacementClassId(4);
pub const UNTAP_STEP_RESTRICTION_CLASS: ReplacementClassId = ReplacementClassId(5);
pub const DESTRUCTION_REMOVE_DAMAGE_CLASS: ReplacementClassId = ReplacementClassId(6);
pub const OUTSIDE_GAME_DRAW_REPLACEMENT_CLASS: ReplacementClassId = ReplacementClassId(7);
/// Replaces any zone move of the captured permanent away from the battlefield.
pub const LEAVES_BATTLEFIELD_EXILE_PREDICATE: PredicateId = PredicateId(14);
pub const LEAVES_BATTLEFIELD_EXILE_CLASS: ReplacementClassId = ReplacementClassId(8);
/// A resolution replaces the next draw of one player with the event body of
/// its ability.
pub const NEXT_DRAW_BODY_CLASS: ReplacementClassId = ReplacementClassId(9);
/// Prevents only the combat damage the captured object would deal. Unlike
/// [`OBJECT_COMBAT_DAMAGE_PREVENTION_PREDICATE`] it never matches combat damage
/// dealt *to* that object, so a shielded attacker still takes blocker damage.
pub const SOURCE_COMBAT_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(15);
/// Its own tag: it shared 58 with "can't attack" and "can't be blocked by
/// Walls", so a creature Wall of Dust stopped from attacking also took damage
/// nothing could prevent.
pub const CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT: RuleTag = RuleTag(61);
pub const EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING: RuleTag = RuleTag(59);
/// No damage can be prevented (rule 615.12). It names no object and no player.
pub const DAMAGE_CANT_BE_PREVENTED: RuleTag = RuleTag(615_012);
/// The damage of the source of the effect can't be prevented (rule 615.12).
pub const SOURCE_DAMAGE_CANT_BE_PREVENTED: RuleTag = RuleTag(615_013);
pub const EXILE_DYING_CREATURES: RuleTag = RuleTag(614_633);
pub const EXILE_DYING_OPPOSING_CREATURES: RuleTag = RuleTag(614_634);
pub const EXILE_DAMAGED_PERMANENTS_INSTEAD_OF_DYING: RuleTag = RuleTag(614_635);
pub const EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD: RuleTag = RuleTag(614_636);
/// A planeswalk that a roll of the planar die would cause is chaos instead.
pub const PLANESWALK_BY_DIE_IS_CHAOS: RuleTag = RuleTag(901_900);
/// Each blank roll of the planar die is a chaos roll.
pub const BLANK_PLANAR_ROLLS_ARE_CHAOS: RuleTag = RuleTag(901_901);
pub const FLYING_CREATURE_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(17);
pub const CREATURE_DAMAGE_REDIRECTION_TO_CONTROLLER_PREDICATE: PredicateId = PredicateId(18);
/// Prevents damage dealt by one captured object to any recipient.
pub const OBJECT_DAMAGE_PREVENTION_PREDICATE: PredicateId = PredicateId(20);
/// Prevents damage dealt to the captured player by attacking creatures without flying.
pub const ATTACKING_CREATURE_WITHOUT_FLYING_DAMAGE_PREVENTION_PREDICATE: PredicateId =
    PredicateId(21);
pub const CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE: PredicateId = PredicateId(23);
pub const TARGET_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE: PredicateId = PredicateId(22);
/// Combat damage that unblocked creatures would deal to the captured player
/// is dealt to the source of the effect instead (rule 614.9).
pub const UNBLOCKED_COMBAT_DAMAGE_REDIRECTION_TO_SOURCE_PREDICATE: PredicateId = PredicateId(50);
/// A damage effect that a resolution creates: its captured values name the
/// damage, what happens instead, both sides and one rider.
pub const CREATED_DAMAGE_EFFECT_PREDICATE: PredicateId = PredicateId(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectState<
    I = EffectId,
    G = GameInstanceId,
    F = FlowId,
    S = RulesSource,
    T = Timestamp,
    D = Duration,
    K = EffectKind,
    V = TypedValue,
> {
    pub id: I,
    pub game: G,
    pub flow: Option<F>,
    pub source: S,
    pub controller: Option<PlayerId>,
    pub created_at: T,
    pub duration: D,
    pub program: ProgramId,
    pub kind: K,
    pub captured: Vec<V>,
}

impl EffectState {
    pub(crate) fn next_untap_subject(&self) -> Option<(ObjectId, Option<PlayerId>)> {
        let EffectKind::Replacement(ReplacementEffect {
            proposal_kind: vizier_rules::ProposalKind::TapState,
            predicate,
            priority: UNTAP_STEP_RESTRICTION_CLASS,
            remaining: None,
        }) = &self.kind
        else {
            return None;
        };
        self.flow?;
        let player = match predicate {
            Some(UNTAP_NEXT_CONTROLLER_PREDICATE) => None,
            Some(UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE) => Some(self.controller?),
            _ => return None,
        };
        let (
            Duration::WhileSource(ObjectReference::Live(target)),
            [TypedValue::Object(ObjectReference::Live(captured))],
        ) = (&self.duration, self.captured.as_slice())
        else {
            return None;
        };
        (target == captured).then_some((*target, player))
    }

    /// The one source that a damage effect names. The effect follows a
    /// permanent spell to the permanent that it becomes (rule 400.7c).
    pub(in crate::state) fn chosen_damage_source_mut(&mut self) -> Option<&mut ObjectReference> {
        let predicate = match &self.kind {
            EffectKind::Prevention(value) => value.predicate,
            EffectKind::Replacement(value) => value.predicate,
            _ => None,
        }?;
        // A general damage effect captures its source after four numbers.
        let slot = if predicate == CREATED_DAMAGE_EFFECT_PREDICATE {
            4
        } else {
            1
        };
        if !matches!(
            predicate,
            CREATED_DAMAGE_EFFECT_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_OBJECT_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_TO_TARGET_PREDICATE
                | FILTERED_CHOSEN_SOURCE_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_PREVENTION_GAIN_LIFE_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_HALF_PREVENTION_PREDICATE
                | CHOSEN_UNBLOCKED_COMBAT_DAMAGE_PREVENTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_REDIRECTION_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE
                | CHOSEN_SOURCE_DAMAGE_REFLECTION_PREDICATE
        ) {
            return None;
        }
        match self.captured.get_mut(slot)? {
            TypedValue::Object(reference) => Some(reference),
            _ => None,
        }
    }
}

/// Result of rebinding a complete effect occurrence into a caller-owned domain.
pub type EffectMappingResult<I, G, F, S, T, D, K, V, X> =
    Result<EffectState<I, G, F, S, T, D, K, V>, X>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectKind<O = ObjectReference, T = Timestamp, I = EffectId, E = EventSeq> {
    Continuous(ContinuousEffect<O, T, I>),
    Replacement(ReplacementEffect),
    Prevention(PreventionEffect),
    Query(RuleQueryEffect),
    DelayedTrigger(DelayedTriggerEffect),
    Scheduled(ScheduledEffect<O, E>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuousEffect<O = ObjectReference, T = Timestamp, I = EffectId> {
    pub affected: AffectedSetPolicy<O>,
    pub duration_conditions: Vec<vizier_rules::DurationCondition>,
    pub parts: Vec<LayerPart<T, I>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AffectedSetPolicy<O = ObjectReference> {
    Dynamic(SelectorId),
    Locked(Vec<O>),
    /// Follows only the rules-defined spell-to-permanent successor, then
    /// expires when that permanent changes zones.
    LockedSpellToPermanent(Vec<O>),
    PerPart(Vec<PartAffectedSet<O>>),
}

pub const SOURCE_ATTACHMENT_SELECTOR: SelectorId = SelectorId(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartAffectedSet<O = ObjectReference> {
    pub part: u16,
    pub objects: Vec<O>,
}

/// One continuous-effect part in a Magic layer, on the kernel's layer part.
pub type LayerPart<T = Timestamp, I = EffectId> =
    vizier_engine::effect::LayerPart<ContinuousLayer, T, I>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContinuousLayer {
    Copy,
    Control,
    Text,
    Type,
    Color,
    Ability,
    PowerToughness(PowerToughnessLayer),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PowerToughnessLayer {
    CharacteristicDefining,
    Set,
    Modify,
    Counters,
    Switch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacementEffect {
    pub proposal_kind: vizier_rules::ProposalKind,
    pub predicate: Option<PredicateId>,
    pub priority: ReplacementClassId,
    pub remaining: Option<GameInt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreventionEffect {
    pub proposal_kind: vizier_rules::ProposalKind,
    pub predicate: Option<PredicateId>,
    pub priority: ReplacementClassId,
    pub shield: GameInt,
}

/// A resolved ability granting protection from the captured five-color mask.
pub const CAPTURED_COLOR_PROTECTION: RuleTag = RuleTag(116_008);
pub(crate) const REPLACEABLE_TOP_EXILE_GRANT: RuleTag = RuleTag(116_009);
/// A permission that a resolution gives for one card. With a duration of
/// its source, it lasts while its player controls that source.
pub(crate) const PLAY_GRANTED_CARD: RuleTag = RuleTag(116_012);
pub const GOAD_REQUIREMENT: RuleTag = RuleTag(7015);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleQueryEffect {
    pub kind: RuleQueryKind,
    pub query: RuleTag,
    pub predicate: Option<PredicateId>,
    pub priority: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleQueryKind {
    Permission,
    Restriction,
    Requirement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayedTriggerEffect {
    pub event_kind: RuleTag,
    pub ability: AbilityDefId,
    pub predicate: Option<PredicateId>,
    pub source_policy: SourceSnapshotPolicy,
    pub cancellation_cost: Option<GameInt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceSnapshotPolicy {
    Live,
    LastKnownAtCreation,
    LastKnownAtTrigger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledEffect<O = ObjectReference, E = EventSeq> {
    pub operation: EffectKindId,
    pub event_kind: RuleTag,
    pub armed_at: E,
    pub tracked: Vec<O>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Duration<
    O = ObjectReference,
    T = Timestamp,
    E = EventSeq,
    U = super::TurnId,
    G = GameInstanceId,
    F = FlowId,
> {
    Permanent,
    UntilEndOfTurn(TurnIdRef<G, F, U>),
    UntilEndOfCombat(TurnIdRef<G, F, U>),
    UntilNextTurn {
        game: G,
        flow: F,
        player: PlayerId,
        created_during: U,
    },
    UntilNextStep {
        game: G,
        flow: F,
        player: PlayerId,
        step: StepKind,
        created_during: U,
    },
    /// Forecast remains revealed only in this upkeep and this hand incarnation.
    ForecastReveal {
        source: O,
        scope: TurnIdRef<G, F, U>,
    },
    /// Ends at the start of this object's current controller's next untap step.
    UntilControllerUntap(O),
    WhileSource(O),
    /// Rule 611.2b: while the effect's controller controls this object. The
    /// state-based pass removes the effect once it stops; it does not start
    /// again.
    WhileSourceControlled(O),
    /// Rule 611.2a: applies only during this player's first turn after the
    /// one that created the effect, and ends with it.
    DuringNextTurn {
        game: G,
        flow: F,
        player: PlayerId,
        created_during: U,
    },
    /// CR 702.94b: the revealed incarnation and its linked waiting/stack trigger.
    MiracleReveal {
        source: O,
        ability: vizier_content_magic::AbilityDefId,
    },
    WhileSourceRemainsTapped {
        source: O,
        tap_state_epoch: T,
    },
    UntilEvent(E),
    Uses(GameInt),
    /// Rule 611.2a: lasts until this happens in the game. The event that
    /// makes it happen removes the effect.
    UntilOccurrence {
        scope: TurnIdRef<G, F, U>,
        event: vizier_rules::DurationEvent,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnIdRef<G = GameInstanceId, F = FlowId, U = super::TurnId> {
    pub game: G,
    pub flow: F,
    pub turn: U,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationState {
    pub id: RelationId,
    pub game: GameInstanceId,
    pub kind: RelationKind,
    pub from: RelationEndpoint,
    pub to: RelationEndpoint,
    pub source: RulesSource,
    pub created_at: Timestamp,
    pub duration: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationKind {
    Attachment,
    Paired,
    Protector,
    Goad,
    Creator,
    CombatOpponent,
    CombatBandmate,
    /// Only in last known information: the player or team that the creature
    /// was attacking (rule 508.1b).
    CombatAttacking,
    /// Only in last known information: the creature was a blocking creature,
    /// also one whose attacker had left combat (rule 509.1g). The player is the
    /// controller without continuous effects, and no rule reads it.
    CombatBlocking,
    /// Only in last known information: the creature was the Ring-bearer of
    /// the player (rule 701.54e).
    RingBearer,
    /// Only in last known information: the creature was attacking the player
    /// itself, not a planeswalker or a battle of the player.
    AttackingPlayer,
    /// Only in last known information: the creature was goaded by the player
    /// (rule 701.15a). One relation for each player who goaded it.
    Goaded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelationEndpoint<O = ObjectId> {
    Object(O),
    Component(CardComponentId),
    Player(PlayerId),
    Team(TeamId),
    Region(RegionId),
    Effect(EffectId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastKnownState {
    pub id: LastKnownId,
    pub game: GameInstanceId,
    pub observed_at: EventSeq,
    pub object: ObjectState,
    pub effective_owner: PlayerId,
    pub characteristics: CurrentCharacteristics,
    pub relations: Vec<RelationSnapshot>,
    pub visibility: VisibilityScope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisibilityScope {
    Public,
    Players(Vec<PlayerId>),
    Private,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentCharacteristics {
    pub name: vizier_content_magic::CardNameId,
    pub colors: ColorSet,
    pub type_line: TypeLine,
    pub abilities: vizier_content_magic::TypeList<AbilityDefId>,
    pub keywords: vizier_content_magic::TypeList<KeywordAbilityId>,
    pub controller: Option<PlayerId>,
    pub power: Option<GameInt>,
    pub toughness: Option<GameInt>,
    /// The base power and toughness (rule 208.4b), only where a later effect
    /// or counter made the current values differ from them.
    pub base: Option<(GameInt, GameInt)>,
    pub loyalty: Option<GameInt>,
    pub defense: Option<GameInt>,
    pub text_substitutions: Vec<TextWordSubstitution>,
    pub mana_replacements: Vec<(
        vizier_content_magic::BasicLandType,
        vizier_content_magic::ManaColor,
    )>,
    pub landwalk_land_types: Vec<vizier_content_magic::LandType>,
    pub landwalk_snow_land_types: Vec<vizier_content_magic::LandType>,
}

impl CurrentCharacteristics {
    /// The base power and toughness (rule 208.4b). An undefined number is
    /// zero (rule 208.5).
    #[must_use]
    pub fn base_power_toughness(&self) -> (i64, i64) {
        self.base.map_or_else(
            || {
                (
                    self.power.map_or(0, GameInt::get),
                    self.toughness.map_or(0, GameInt::get),
                )
            },
            |(power, toughness)| (power.get(), toughness.get()),
        )
    }
}

pub type RelationSnapshot<O = ObjectId> =
    vizier_engine::relation::RelationSnapshot<RelationKind, RelationEndpoint<O>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectProvenance {
    pub created_by: EventSeq,
    pub prior_object: Option<ObjectId>,
    pub lineage: ObjectLineageId,
}

impl ObjectProvenance {
    /// Start a lineage for a freshly allocated object. A zone successor
    /// instead inherits the lineage of its previous incarnation.
    pub(crate) fn created(object: ObjectId, event: EventSeq) -> Self {
        let generation = u64::from(object.generation.saturating_sub(1));
        Self {
            created_by: event,
            prior_object: None,
            lineage: ObjectLineageId((generation << 32) | u64::from(object.slot)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesSource {
    Object(ObjectReference),
    Ability(AbilityInstanceId),
    Rule(RuleTag),
    Format(FormatRuleId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CauseRef {
    Command(vizier_core::ClientCommandId),
    Event(EventSeq),
    Action(ActionOccurrenceId),
    Rule(RuleTag),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventProvenance {
    pub source: RulesSource,
    pub cause: CauseRef,
    pub parent: Option<EventSeq>,
    pub transaction: TransactionId,
}
