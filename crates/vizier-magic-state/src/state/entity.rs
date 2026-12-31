use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_content_magic::{
    AbilityDefId, CardDefId, ColorSet, FaceDefId, KeywordAbilityId, ProgramId, TokenDefId, TypeLine,
};
use vizier_core::{EventSeq, Hash256, ObjectId, PlayerId, Shared};

use super::{
    AbilityInstanceId, ActionOccurrenceId, CardComponentId, Color, CostComponentId,
    DesignationOccurrenceId, EffectId, EffectKindId, FlowId, FormatRuleId, GameInstanceId, GameInt,
    LastKnownId, ManaRestrictionId, ManaRiderId, ModeId, ObjectLineageId, ObjectLocation,
    ObjectReference, OwnerBindingId, OwnerBindingKindId, PredicateId, RecordId, RecordSchemaId,
    RegionContainerId, RegionId, RelationId, ReplacementClassId, RuleTag, SelectorId, TeamId,
    Timestamp, TransactionId, TurnId, TypedValue, VariableId,
};

pub use vizier_engine::counter::CounterBag;

pub type DesignationState<
    I = DesignationOccurrenceId,
    V = TypedValue,
    S = RulesSource,
    T = Timestamp,
    D = Duration,
> = vizier_engine::designation::DesignationState<I, V, S, T, D>;

pub type DesignationSet = Vec<DesignationState>;

/// Copy-on-write designation list on `ObjectState`: `None` when empty (zero
/// heap allocations and zero atomic ops on clone/drop), `Some(Arc<_>)` when
/// non-empty (O(1) refcount clone across chunk copies and search forks).
#[derive(Debug, Default, Eq)]
pub struct SharedDesignationSet(Option<Arc<DesignationSet>>);

impl SharedDesignationSet {
    #[must_use]
    #[inline]
    pub const fn new() -> Self {
        Self(None)
    }

    #[must_use]
    #[inline]
    pub fn from_vec(vec: DesignationSet) -> Self {
        if vec.is_empty() {
            Self(None)
        } else {
            Self(Some(Arc::new(vec)))
        }
    }

    #[must_use]
    #[inline]
    pub fn as_slice(&self) -> &[DesignationState] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }

    #[must_use]
    #[inline]
    pub fn to_vec(&self) -> DesignationSet {
        self.0.as_deref().cloned().unwrap_or_default()
    }

    #[inline]
    pub fn push(&mut self, value: DesignationState) {
        self.make_vec_mut().push(value);
    }

    #[inline]
    pub fn clear(&mut self) {
        self.0 = None;
    }

    #[inline]
    pub fn extend<I: IntoIterator<Item = DesignationState>>(&mut self, iter: I) {
        let mut iter = iter.into_iter();
        if let Some(first) = iter.next() {
            let vec = self.make_vec_mut();
            vec.push(first);
            vec.extend(iter);
        }
    }

    #[inline]
    pub fn retain(&mut self, f: impl FnMut(&DesignationState) -> bool) {
        if let Some(arc) = self.0.as_mut() {
            Arc::make_mut(arc).retain(f);
            self.normalize();
        }
    }

    #[inline]
    pub fn replace_from_vec(&mut self, vec: &DesignationSet) {
        if vec.is_empty() {
            self.0 = None;
        } else if let Some(arc) = self.0.as_mut()
            && let Some(existing) = Arc::get_mut(arc)
        {
            existing.clone_from(vec);
        } else {
            self.0 = Some(Arc::new(vec.clone()));
        }
    }

    #[inline]
    pub fn make_vec_mut(&mut self) -> &mut DesignationSet {
        Arc::make_mut(self.0.get_or_insert_with(|| Arc::new(Vec::new())))
    }

    #[inline]
    pub fn normalize(&mut self) {
        if self.0.as_deref().is_some_and(Vec::is_empty) {
            self.0 = None;
        }
    }
}

impl Clone for SharedDesignationSet {
    #[inline]
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl std::ops::DerefMut for SharedDesignationSet {
    #[inline]
    fn deref_mut(&mut self) -> &mut [DesignationState] {
        match &mut self.0 {
            None => &mut [],
            Some(arc) => Arc::make_mut(arc).as_mut_slice(),
        }
    }
}

impl PartialEq for SharedDesignationSet {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(left), Some(right)) => Arc::ptr_eq(left, right) || left == right,
            (Some(entries), None) | (None, Some(entries)) => entries.is_empty(),
        }
    }
}

impl PartialEq<DesignationSet> for SharedDesignationSet {
    #[inline]
    fn eq(&self, other: &DesignationSet) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl PartialEq<SharedDesignationSet> for DesignationSet {
    #[inline]
    fn eq(&self, other: &SharedDesignationSet) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl std::ops::Deref for SharedDesignationSet {
    type Target = [DesignationState];

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl<'a> IntoIterator for &'a SharedDesignationSet {
    type Item = &'a DesignationState;
    type IntoIter = std::slice::Iter<'a, DesignationState>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl From<DesignationSet> for SharedDesignationSet {
    #[inline]
    fn from(value: DesignationSet) -> Self {
        Self::from_vec(value)
    }
}

impl From<SharedDesignationSet> for DesignationSet {
    #[inline]
    fn from(value: SharedDesignationSet) -> Self {
        value.to_vec()
    }
}

impl FromIterator<DesignationState> for SharedDesignationSet {
    #[inline]
    fn from_iter<T: IntoIterator<Item = DesignationState>>(iter: T) -> Self {
        Self::from_vec(iter.into_iter().collect())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentOwner {
    Player(PlayerId),
    Binding(OwnerBindingId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardComponentState {
    pub id: CardComponentId,
    pub owner: ComponentOwner,
    pub definition: CardDefId,
    pub origin: ComponentOrigin,
    pub current_object: Option<ObjectId>,
    pub designations: DesignationSet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentOrigin {
    Deck {
        seat: super::SeatId,
        slot: u32,
    },
    OutsideGame,
    CreatedByRule {
        event: EventSeq,
    },
    CarriedIntoRestart {
        event: EventSeq,
    },
    /// A temporary card present at match setup, never campaign inventory.
    Scenario {
        slot: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerBindingState {
    pub id: OwnerBindingId,
    pub game: GameInstanceId,
    pub kind: OwnerBindingKindId,
    pub effective_owner: PlayerId,
    pub source: RulesSource,
    pub changed_at: EventSeq,
    pub retired_at: Option<EventSeq>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectState {
    pub id: ObjectId,
    pub game: GameInstanceId,
    pub location: ObjectLocation,
    pub representation: Representation,
    pub role: ObjectRole,
    pub counters: CounterBag,
    pub keyword_counter_stamps: super::KeywordCounterStamps,
    pub designations: SharedDesignationSet,
    pub provenance: ObjectProvenance,
    pub created_at: Timestamp,
    pub entered_location_at: Timestamp,
}

impl ObjectState {
    /// A copied permanent spell becomes a token only after it leaves the stack.
    #[must_use]
    #[inline]
    pub fn is_token(&self) -> bool {
        !matches!(self.role, ObjectRole::Spell(_))
            && self
                .representation
                .card_like()
                .is_some_and(CardLikeRepresentation::is_token)
    }

    #[inline]
    pub fn stored_integer(&self, slot: u16, default: GameInt) -> GameInt {
        self.designations
            .iter()
            .rev()
            .find_map(|designation| {
                if designation.kind == super::CHOSEN_INTEGER_DESIGNATION
                    && designation.slot == slot
                    && let TypedValue::Integer(value) = designation.value
                {
                    Some(value)
                } else {
                    None
                }
            })
            .unwrap_or(default)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Representation {
    CardLike(CardLikeRepresentation),
    Ability {
        instance: AbilityInstanceId,
        definition: AbilityDefId,
        source: ObjectReference,
    },
    InherentAbility(super::InherentAbilityState),
    Emblem {
        definition: CardDefId,
        owner: PlayerId,
        /// Absent for an emblem with which a variant starts the game.
        source: Option<ObjectReference>,
    },
}

impl Representation {
    #[must_use]
    #[inline]
    pub const fn card_like(&self) -> Option<&CardLikeRepresentation> {
        match self {
            Self::CardLike(value) => Some(value),
            Self::Ability { .. } | Self::InherentAbility(_) | Self::Emblem { .. } => None,
        }
    }
}

impl<O, C, T, E> CardLikeRepresentation<O, C, T, E> {
    /// How often a spell merged with this permanent (rule 702.140c). The
    /// count belongs to the permanent and not to a copy of it.
    #[must_use]
    #[inline]
    pub const fn times_mutated(&self) -> u32 {
        if let CardSubstrate::Components {
            arrangement: ComponentArrangement::Mutated { mutations, .. },
            ..
        } = &self.substrate
        {
            *mutations
        } else {
            0
        }
    }

    #[must_use]
    #[inline]
    pub fn top_component(&self) -> &Self {
        match &self.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Mutated { parts, .. },
                ..
            } => parts.first().map_or(self, Self::top_component),
            _ => self,
        }
    }

    /// Token substrate, or a copy with its copiable values: a copy of a spell,
    /// which can resolve as a permanent, and a copy of a card that waits to be
    /// cast. The next check of state-based actions removes such a copy outside
    /// the stack and the battlefield (rule 704.5e). No check happens while the
    /// effect that offers the copies resolves (rule 707.12).
    /// For an object that may still be on the stack, use `ObjectState::is_token`.
    #[must_use]
    #[inline]
    pub fn is_token(&self) -> bool {
        let top = self.top_component();
        match top.substrate {
            CardSubstrate::Token { .. } => true,
            CardSubstrate::Virtual {
                kind: VirtualObjectKind::SpellCopy,
                ..
            } => top.copy.is_some(),
            CardSubstrate::Components { .. }
            | CardSubstrate::Opaque { .. }
            | CardSubstrate::Virtual {
                kind: VirtualObjectKind::Conjured | VirtualObjectKind::RulesCreated,
                ..
            } => false,
        }
    }

    #[must_use]
    #[inline]
    pub fn card_definition(&self) -> Option<CardDefId> {
        match &self.substrate {
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Mutated { parts, .. },
                ..
            } => parts.first().and_then(Self::card_definition),
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => Some(*definition),
            CardSubstrate::Token { .. } | CardSubstrate::Opaque { .. } => None,
        }
    }

    #[must_use]
    #[inline]
    pub fn components(&self) -> &[C] {
        match &self.substrate {
            CardSubstrate::Components { components, .. } => components,
            CardSubstrate::Token { .. }
            | CardSubstrate::Virtual { .. }
            | CardSubstrate::Opaque { .. } => &[],
        }
    }

    #[must_use]
    #[inline]
    pub fn intrinsic_owner(&self) -> Option<PlayerId> {
        match &self.substrate {
            CardSubstrate::Token { owner, .. }
            | CardSubstrate::Virtual { owner, .. }
            | CardSubstrate::Opaque { owner } => Some(*owner),
            CardSubstrate::Components {
                arrangement: ComponentArrangement::Mutated { parts, .. },
                ..
            } => parts.iter().find_map(Self::intrinsic_owner),
            CardSubstrate::Components { .. } => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct CardLikeRepresentation<
    O = ObjectReference,
    C = CardComponentId,
    T = Timestamp,
    E = EventSeq,
> {
    pub substrate: CardSubstrate<O, C, E, T>,
    pub face: FaceState,
    pub copy: Option<Box<CopyState<O, T>>>,
}

impl<O: Clone, C: Clone, T: Clone, E: Clone> Clone for CardLikeRepresentation<O, C, T, E> {
    #[inline]
    fn clone(&self) -> Self {
        if self.copy.is_none() {
            Self {
                substrate: self.substrate.clone(),
                face: self.face.clone(),
                copy: None,
            }
        } else {
            self.clone_with_copy()
        }
    }
}

impl<O: Clone, C: Clone, T: Clone, E: Clone> CardLikeRepresentation<O, C, T, E> {
    #[cold]
    #[inline(never)]
    fn clone_with_copy(&self) -> Self {
        Self {
            substrate: self.substrate.clone(),
            face: self.face.clone(),
            copy: self.copy.clone(),
        }
    }
}

/// The numbers that a creating instruction gave a token (rule 111.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreationSize {
    /// The X of the definition's numbers, and so the power.
    pub x: i64,
    /// The toughness, where it is another number than `x`.
    pub toughness: Option<i64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CardSubstrate<O = ObjectReference, C = CardComponentId, E = EventSeq, T = Timestamp> {
    /// Ephemeral cost-query witness for an observed face-down occurrence.
    /// It has no printed identity or physical component and cannot be encoded
    /// as a durable card. The containing face-down rule fixes its public face.
    Opaque { owner: PlayerId },
    Components {
        definition: CardDefId,
        /// Shared by every clone of the object and its snapshots: one
        /// component for an ordinary card, written only by a merge.
        components: Arc<Vec<C>>,
        arrangement: ComponentArrangement<C, O, T, E>,
    },
    Token {
        definition: TokenDefId,
        owner: PlayerId,
        created_by: O,
        /// Front-face colors specified by the creating effect after text changes.
        creation_colors: Option<ColorSet>,
        /// The X of the definition's power and toughness, given when the
        /// token was created (111.3). It is part of its copiable values.
        /// Boxed so `CardSubstrate` stays 32 bytes for ordinary cards.
        creation_x: Option<Box<CreationSize>>,
    },
    Virtual {
        definition: CardDefId,
        owner: PlayerId,
        kind: VirtualObjectKind,
        created_by: E,
    },
}

impl<O: Clone, C: Clone, E: Clone, T: Clone> Clone for CardSubstrate<O, C, E, T> {
    fn clone(&self) -> Self {
        match self {
            Self::Components {
                definition,
                components,
                arrangement: ComponentArrangement::Single { component },
            } => Self::Components {
                definition: *definition,
                components: Arc::clone(components),
                arrangement: ComponentArrangement::Single {
                    component: component.clone(),
                },
            },
            other => clone_substrate_slow(other),
        }
    }
}

#[cold]
#[inline(never)]
fn clone_substrate_slow<O: Clone, C: Clone, E: Clone, T: Clone>(
    substrate: &CardSubstrate<O, C, E, T>,
) -> CardSubstrate<O, C, E, T> {
    match substrate {
        CardSubstrate::Opaque { owner } => CardSubstrate::Opaque { owner: *owner },
        CardSubstrate::Components {
            definition,
            components,
            arrangement,
        } => CardSubstrate::Components {
            definition: *definition,
            components: Arc::clone(components),
            arrangement: arrangement.clone(),
        },
        CardSubstrate::Token {
            definition,
            owner,
            created_by,
            creation_colors,
            creation_x,
        } => CardSubstrate::Token {
            definition: *definition,
            owner: *owner,
            created_by: created_by.clone(),
            creation_colors: *creation_colors,
            creation_x: creation_x.clone(),
        },
        CardSubstrate::Virtual {
            definition,
            owner,
            kind,
            created_by,
        } => CardSubstrate::Virtual {
            definition: *definition,
            owner: *owner,
            kind: *kind,
            created_by: created_by.clone(),
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentArrangement<C = CardComponentId, O = ObjectReference, T = Timestamp, E = EventSeq>
{
    Single {
        component: C,
    },
    Merged {
        top: C,
    },
    Melded {
        result: CardDefId,
    },
    /// Ordered top-to-bottom components, retaining each face, copy and substrate.
    Mutated {
        parts: Arc<Vec<CardLikeRepresentation<O, C, T, E>>>,
        mutations: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtualObjectKind {
    Conjured,
    RulesCreated,
    SpellCopy,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FaceState {
    pub face: FaceDefId,
    pub face_down: Option<RuleTag>,
    pub orientation: FaceOrientation,
    pub cast_method: Option<RuleTag>,
    /// Public mana facts from an alternative face-down cast. Source and event
    /// identities are deliberately not retained here.
    pub mask_payment: Option<Box<Vec<FaceDownCastMana>>>,
}

impl Clone for FaceState {
    #[inline]
    fn clone(&self) -> Self {
        if self.mask_payment.is_none() {
            Self {
                face: self.face,
                face_down: self.face_down,
                orientation: self.orientation,
                cast_method: self.cast_method,
                mask_payment: None,
            }
        } else {
            self.clone_with_mask_payment()
        }
    }
}

impl FaceState {
    #[cold]
    #[inline(never)]
    fn clone_with_mask_payment(&self) -> Self {
        Self {
            face: self.face,
            face_down: self.face_down,
            orientation: self.orientation,
            cast_method: self.cast_method,
            mask_payment: self.mask_payment.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceDownCastMana {
    pub kind: ManaKind,
    pub amount: GameInt,
    pub snow: bool,
    pub restrictions: Vec<ManaRestrictionId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceOrientation {
    Normal,
    Transformed,
    Flipped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyState<O = ObjectReference, T = Timestamp> {
    pub copiable: CopiableValues,
    pub copied_from: O,
    pub established_at: T,
    /// The permanent that created the token whose values these are, which
    /// the abilities of those values still name on a copy (rule 201.5a).
    /// Absent when no permanent did, or it had left when the copy was made.
    pub creator: Option<O>,
    /// Older copy layers that this one hides, oldest first (CR 613.7).
    /// Their own lists are empty. A copy without a duration keeps none.
    pub beneath: Vec<CopyState<O, T>>,
    /// The values of the other face of a double-faced token; `copiable` holds
    /// those of the face that is up (rule 707.8a). Absent for all other
    /// copies.
    pub other_face: Option<Box<CopiableValues>>,
    /// The two faces are those of a nonmodal double-faced card, so the back
    /// face has the mana value of the front (rule 712.8e). A modal face has
    /// its own (rule 712.8f).
    pub other_face_nonmodal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiableValues {
    /// Printed or copied mana cost; absent for ordinary tokens and face-down values.
    /// Printed/copied cost; the meld result itself has no mana cost.
    pub mana_cost: Option<vizier_content_magic::CostExprId>,
    pub name: vizier_content_magic::CardNameId,
    pub colors: ColorSet,
    pub type_line: TypeLine,
    pub abilities: vizier_content_magic::TypeList<AbilityDefId>,
    pub keywords: vizier_content_magic::TypeList<KeywordAbilityId>,
    pub power: Option<GameInt>,
    pub toughness: Option<GameInt>,
    pub loyalty: Option<GameInt>,
    pub defense: Option<GameInt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectRole {
    ZoneCard,
    Permanent(PermanentState),
    /// Stack-only payloads must not set the row size of every library card
    /// and permanent. Shared handles keep chunk copies and last-known
    /// snapshots O(1) without deep-cloning target, cost, or payment vectors.
    Spell(Shared<SpellState>),
    StackAbility(Shared<StackAbilityState>),
    InherentAbility(super::InherentAbilityState),
    Emblem {
        controller: PlayerId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermanentState<R = ObjectReference, T = Timestamp, E = EventSeq, U = TurnId> {
    pub base_controller: PlayerId,
    pub controlled_since: T,
    pub tapped: bool,
    pub tap_state_epoch: T,
    pub phased_out: bool,
    pub damage: DamageState<R, E>,
    pub battlefield_timestamp: T,
    pub last_declared_attacker_turn: Option<U>,
}

impl PermanentState {
    #[inline]
    pub fn set_tapped(&mut self, tapped: bool, epoch: Timestamp) {
        if self.tapped != tapped {
            self.tapped = tapped;
            self.tap_state_epoch = epoch;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageState<R = ObjectReference, E = EventSeq> {
    pub marked: GameInt,
    pub deathtouch_sources: Vec<R>,
    pub last_marked_at: Option<E>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellState {
    pub controller: PlayerId,
    pub cast_from: ObjectLocation,
    pub cast_via: CastMethod,
    pub program: ProgramId,
    pub choices: StackChoices,
    pub cost: LockedCost,
    pub payment: PaymentRecord,
    pub cast_event: EventSeq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastMethod {
    Normal,
    Alternative(RuleTag),
    Copy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackAbilityState {
    /// Copies retain announcement facts but did not activate or trigger again.
    pub is_copy: bool,
    pub instance: AbilityInstanceId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub kind: StackAbilityKind,
    pub definition: AbilityDefId,
    pub source: ObjectReference,
    pub captured: Vec<super::TypedValue>,
    pub program: ProgramId,
    pub choices: StackChoices,
    pub activation_cost: Option<LockedCost>,
    /// The tap that paid for an activation whose effect lasts while its source remains tapped.
    pub source_tap_epoch: Option<Timestamp>,
    /// The continuous control interval active when a source-bound ability was announced.
    pub source_control_epoch: Option<Timestamp>,
    pub payment: PaymentRecord,
    pub created_by: EventSeq,
}

impl StackAbilityState {
    /// Information follows the old incarnation; target choices deliberately do
    /// not, because a departed target must fail its own legality check.
    pub fn try_map_information_references<E>(
        &mut self,
        mut map: impl FnMut(&mut ObjectReference) -> Result<(), E>,
    ) -> Result<(), E> {
        map(&mut self.source)?;
        // Paid activation selections retain the incarnation that paid the cost.
        if self.activation_cost.is_some() {
            for reference in &mut self.choices.ordered_objects {
                map(reference)?;
            }
        }
        for value in &mut self.captured {
            if let super::TypedValue::Object(reference) = value {
                map(reference)?;
            }
        }
        // Additional-cost selections are information, not targets. Their old
        // incarnation remains available to resolution after a zone change.
        for reference in &mut self.choices.ordered_objects {
            map(reference)?;
        }
        for payment in &mut self.payment.payments {
            if let super::RulesSource::Object(reference) = &mut payment.source {
                map(reference)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackAbilityKind {
    Activated,
    Triggered { trigger: super::TriggerId },
    ReflexiveTriggered { trigger: super::TriggerId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SneakCostElection;

/// One counter that the payer names for a cost: the permanent and the kind
/// of the counter (CR 601.2h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CounterPick {
    pub object: vizier_core::ObjectId,
    pub kind: super::CounterKindId,
}

/// Rarely populated announcement fields stored behind `Option<Box<...>>` on
/// `StackChoices` so ordinary spells, abilities, and payment cursors stay compact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StackChoiceExtras {
    /// Locked collect-evidence alternative cost and its graveyard subset.
    pub collect_evidence: Option<(u16, Vec<ObjectReference>)>,
    /// The other player who chose the modes of this spell (rule 700.2e).
    pub mode_chooser: Option<vizier_core::PlayerId>,
    /// The opponent who chose targets of this object (rule 601.2c). "Target
    /// creature they control" stays about that player.
    pub target_chooser: Option<vizier_core::PlayerId>,
    /// The opponent whom the payer chose for a cost that gives life (rules
    /// 118.9 and 601.2h).
    pub cost_recipient: Option<vizier_core::PlayerId>,
    /// Ordered text copied onto this spell during casting (CR 702.47).
    pub splices: Vec<super::SplicedText>,
    /// Caster of this spell in their own main phase; copies were never cast.
    pub main_phase_caster: Option<vizier_core::PlayerId>,
    /// Repeat counts keyed by the exact additional-cost ability elected at casting.
    /// The historical wire field name is retained for replicate and squad alike.
    pub replicate_payments: BTreeMap<vizier_content_magic::AbilityDefId, u32>,
    /// Defender locked before the sneak cost removes its attacker from combat.
    pub sneak_defender: Option<(super::DefenderRef, PlayerId)>,
    /// The counters that a payment names for its cost, in order. A payment
    /// is committed whole, so no wait and no stack object keeps them.
    pub counter_picks: Vec<CounterPick>,
}

impl StackChoiceExtras {
    #[must_use]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.collect_evidence.is_none()
            && self.mode_chooser.is_none()
            && self.target_chooser.is_none()
            && self.cost_recipient.is_none()
            && self.splices.is_empty()
            && self.main_phase_caster.is_none()
            && self.replicate_payments.is_empty()
            && self.sneak_defender.is_none()
            && self.counter_picks.is_empty()
    }
}

static EMPTY_REPLICATE_PAYMENTS: BTreeMap<vizier_content_magic::AbilityDefId, u32> =
    BTreeMap::new();

#[derive(Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the announcement flags track independent elections"
)]
pub struct StackChoices {
    /// The spell elected its CR 702.188 alternative cost and creature return.
    pub web_slinging: bool,
    pub gift: super::GiftPromise,
    /// The condition that the card reads "as you cast this spell" held when
    /// the casting was completed (rule 601.2i); copies were not cast.
    pub held_as_cast: bool,
    /// CR 601.2: locked before the spell is put on the stack; copies were not cast.
    pub cast_outside_sorcery_timing: crate::state::CastTiming,
    pub times_kicked: u32,
    /// The second printed kicker was one of those kicks.
    pub second_kicker: crate::state::SecondKickerPayment,
    /// Teamwork was elected; its total-power tap cost must be paid before commit.
    pub teamwork_paid: crate::state::TeamworkPayment,
    /// Bargain was elected; the additional sacrifice must be paid before casting commits.
    pub bargained: super::BargainPayment,
    /// This spell elected and paid its printed casualty additional cost.
    pub casualty_paid: crate::state::CasualtyPayment,
    /// CR 702.175: the spell elected and paid its offspring additional cost.
    pub offspring: crate::state::OffspringCost,
    /// Buyback was elected and must be paid before this spell is committed.
    pub buyback_paid: bool,
    /// This spell was announced using its evoke alternative cost.
    pub evoked: bool,
    /// The surge alternative cost was elected before this spell was counted.
    pub surged: crate::state::SurgeCost,
    /// The ability whose offered alternative cost the caster chose (CR 118.9
    /// and 601.2b).
    pub offered: Option<vizier_content_magic::AbilityDefId>,
    /// The caster chose to pay for a spell that a permission lets them cast
    /// without paying its mana cost (rules 118.9 and 601.2b).
    pub waiver_declined: bool,
    /// CR 702.119: the emerge alternative cost was elected.
    pub emerged: crate::state::EmergeCost,
    /// Warp alternative cost elected during announcement (CR 702.185).
    pub warped: super::WarpCost,
    /// Blitz alternative cost elected during announcement (CR 702.152).
    pub blitzed: crate::state::BlitzCost,
    pub dashed: crate::state::DashCost,
    /// The spell elected its conditional freerunning alternative mana cost.
    pub freerunning: crate::state::FreerunningCost,
    /// The spell elected its printed prowl alternative cost.
    pub prowl: crate::state::ProwlCost,
    pub spectacle: crate::state::SpectacleCost,
    /// The spell's sneak alternative cost was elected.
    pub sneak: Option<crate::state::SneakCostElection>,
    pub modes: Vec<ModeId>,
    /// A completed optional modal announcement that selected no modes.
    /// This must be false whenever `modes` contains an elected mode.
    pub empty_modes_selected: bool,
    pub variables: BTreeMap<VariableId, GameInt>,
    pub target_groups: Vec<TargetGroup>,
    pub divisions: Vec<DivisionAssignment>,
    pub ordered_objects: Vec<ObjectReference>,
    /// Rarely populated announcement fields; kept `None` when empty so
    /// `StackChoices`, `SpellState`, and `InFlightAction` stay compact.
    pub extras: Option<Box<StackChoiceExtras>>,
}

impl PartialEq for StackChoices {
    /// Names each field, so that a new one cannot be left out.
    fn eq(&self, other: &Self) -> bool {
        let Self {
            web_slinging,
            gift,
            held_as_cast,
            cast_outside_sorcery_timing,
            times_kicked,
            second_kicker,
            teamwork_paid,
            bargained,
            casualty_paid,
            offspring,
            buyback_paid,
            evoked,
            surged,
            offered,
            waiver_declined,
            emerged,
            warped,
            blitzed,
            dashed,
            freerunning,
            prowl,
            spectacle,
            sneak,
            modes,
            empty_modes_selected,
            variables,
            target_groups,
            divisions,
            ordered_objects,
            extras,
        } = self;
        *web_slinging == other.web_slinging
            && *gift == other.gift
            && *held_as_cast == other.held_as_cast
            && *cast_outside_sorcery_timing == other.cast_outside_sorcery_timing
            && *times_kicked == other.times_kicked
            && *second_kicker == other.second_kicker
            && *teamwork_paid == other.teamwork_paid
            && *bargained == other.bargained
            && *casualty_paid == other.casualty_paid
            && *offspring == other.offspring
            && *buyback_paid == other.buyback_paid
            && *evoked == other.evoked
            && *surged == other.surged
            && *offered == other.offered
            && *waiver_declined == other.waiver_declined
            && *emerged == other.emerged
            && *warped == other.warped
            && *blitzed == other.blitzed
            && *dashed == other.dashed
            && *freerunning == other.freerunning
            && *prowl == other.prowl
            && *spectacle == other.spectacle
            && *sneak == other.sneak
            && *modes == other.modes
            && *empty_modes_selected == other.empty_modes_selected
            && *variables == other.variables
            && *target_groups == other.target_groups
            && *divisions == other.divisions
            && *ordered_objects == other.ordered_objects
            && extras.as_deref().filter(|value| !value.is_empty())
                == other.extras.as_deref().filter(|value| !value.is_empty())
    }
}

impl Eq for StackChoices {}

impl StackChoices {
    /// True when no alternative/additional/modal/variable cost election was made.
    #[must_use]
    pub fn has_no_cost_elections(&self) -> bool {
        !self.web_slinging
            && self.gift == super::GiftPromise::default()
            && self.times_kicked == 0
            && self.second_kicker == crate::state::SecondKickerPayment::default()
            && self.teamwork_paid == crate::state::TeamworkPayment::default()
            && self.bargained == super::BargainPayment::default()
            && self.casualty_paid == crate::state::CasualtyPayment::default()
            && self.offspring == crate::state::OffspringCost::default()
            && !self.buyback_paid
            && !self.evoked
            && self.surged == crate::state::SurgeCost::default()
            && self.offered.is_none()
            && !self.waiver_declined
            && !self.emerged.is_paid()
            && self.warped == super::WarpCost::default()
            && self.blitzed == crate::state::BlitzCost::default()
            && self.dashed == crate::state::DashCost::default()
            && self.freerunning == crate::state::FreerunningCost::default()
            && self.prowl == crate::state::ProwlCost::default()
            && self.spectacle == crate::state::SpectacleCost::default()
            && self.sneak.is_none()
            && self.modes.is_empty()
            && !self.empty_modes_selected
            && self.variables.is_empty()
            && self
                .extras
                .as_deref()
                .is_none_or(StackChoiceExtras::is_empty)
    }

    #[must_use]
    #[inline]
    pub fn extras(&self) -> Option<&StackChoiceExtras> {
        self.extras.as_deref()
    }

    #[inline]
    pub fn extras_mut(&mut self) -> &mut StackChoiceExtras {
        self.extras
            .get_or_insert_with(|| Box::new(StackChoiceExtras::default()))
    }

    #[inline]
    pub fn normalize_extras(&mut self) {
        if self
            .extras
            .as_deref()
            .is_some_and(StackChoiceExtras::is_empty)
        {
            self.extras = None;
        }
    }

    #[must_use]
    #[inline]
    pub fn collect_evidence(&self) -> Option<&(u16, Vec<ObjectReference>)> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.collect_evidence.as_ref())
    }

    #[inline]
    pub fn set_collect_evidence(&mut self, value: Option<(u16, Vec<ObjectReference>)>) {
        if value.is_some() {
            self.extras_mut().collect_evidence = value;
        } else if let Some(extras) = self.extras.as_deref_mut() {
            extras.collect_evidence = None;
            self.normalize_extras();
        }
    }

    #[must_use]
    #[inline]
    pub fn mode_chooser(&self) -> Option<vizier_core::PlayerId> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.mode_chooser)
    }

    #[inline]
    pub fn set_mode_chooser(&mut self, value: Option<vizier_core::PlayerId>) {
        if value.is_some() {
            self.extras_mut().mode_chooser = value;
        } else if let Some(extras) = self.extras.as_deref_mut() {
            extras.mode_chooser = None;
            self.normalize_extras();
        }
    }

    #[must_use]
    #[inline]
    pub fn target_chooser(&self) -> Option<vizier_core::PlayerId> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.target_chooser)
    }

    #[inline]
    pub fn set_target_chooser(&mut self, value: Option<vizier_core::PlayerId>) {
        if value.is_some() {
            self.extras_mut().target_chooser = value;
        } else if let Some(extras) = self.extras.as_deref_mut() {
            extras.target_chooser = None;
            self.normalize_extras();
        }
    }

    #[must_use]
    #[inline]
    pub fn cost_recipient(&self) -> Option<vizier_core::PlayerId> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.cost_recipient)
    }

    #[inline]
    pub fn set_cost_recipient(&mut self, value: Option<vizier_core::PlayerId>) {
        if value.is_some() {
            self.extras_mut().cost_recipient = value;
        } else if let Some(extras) = self.extras.as_deref_mut() {
            extras.cost_recipient = None;
            self.normalize_extras();
        }
    }

    #[must_use]
    #[inline]
    pub fn splices(&self) -> &[super::SplicedText] {
        self.extras
            .as_deref()
            .map_or(&[], |extras| extras.splices.as_slice())
    }

    #[must_use]
    #[inline]
    pub fn main_phase_caster(&self) -> Option<vizier_core::PlayerId> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.main_phase_caster)
    }

    #[inline]
    pub fn set_main_phase_caster(&mut self, value: Option<vizier_core::PlayerId>) {
        if value.is_some() {
            self.extras_mut().main_phase_caster = value;
        } else if let Some(extras) = self.extras.as_deref_mut() {
            extras.main_phase_caster = None;
            self.normalize_extras();
        }
    }

    #[must_use]
    #[inline]
    pub fn replicate_payments(&self) -> &BTreeMap<vizier_content_magic::AbilityDefId, u32> {
        self.extras
            .as_deref()
            .map_or(&EMPTY_REPLICATE_PAYMENTS, |extras| {
                &extras.replicate_payments
            })
    }

    #[must_use]
    #[inline]
    pub fn sneak_defender(&self) -> Option<&(super::DefenderRef, PlayerId)> {
        self.extras
            .as_deref()
            .and_then(|extras| extras.sneak_defender.as_ref())
    }

    #[inline]
    pub fn set_sneak_defender(&mut self, value: Option<(super::DefenderRef, PlayerId)>) {
        if value.is_some() {
            self.extras_mut().sneak_defender = value;
        } else if let Some(extras) = self.extras.as_deref_mut() {
            extras.sneak_defender = None;
            self.normalize_extras();
        }
    }

    #[must_use]
    #[inline]
    pub fn counter_picks(&self) -> &[CounterPick] {
        self.extras
            .as_deref()
            .map_or(&[], |extras| extras.counter_picks.as_slice())
    }

    #[inline]
    pub fn clear_counter_picks(&mut self) {
        if let Some(extras) = self.extras.as_deref_mut() {
            extras.counter_picks.clear();
            self.normalize_extras();
        }
    }

    /// The kicks that are of the first or only printed kicker.
    #[must_use]
    #[inline]
    pub fn first_kicks(&self) -> u32 {
        let second = u32::from(self.second_kicker == crate::state::SecondKickerPayment::Paid);
        self.times_kicked.saturating_sub(second)
    }

    /// Whether mode announcement completed, including an explicit empty choice.
    #[must_use]
    #[inline]
    pub fn modes_announced(&self) -> bool {
        self.empty_modes_selected || !self.modes.is_empty()
    }

    #[inline]
    pub fn targets(&self) -> impl Iterator<Item = &TargetRef> {
        self.target_groups
            .iter()
            .flat_map(|group| group.targets.iter())
    }
}

pub type TargetGroup = vizier_engine::target::TargetGroup<TargetRef>;
pub use vizier_engine::target::DivisionAssignment;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetRef {
    Object(ObjectId),
    Player(PlayerId),
    Team(TeamId),
}

/// Shared cost storage; import [`super::MagicCost`] for Magic constructors.
pub type LockedCost<S = RulesSource> =
    vizier_engine::cost::LockedCost<CostComponentKind, S, VariableId, GameInt>;

pub type CostAlternative<S = RulesSource> =
    vizier_engine::cost::CostAlternative<CostComponentKind, S>;
pub type CostComponent<S = RulesSource> = vizier_engine::cost::CostComponent<CostComponentKind, S>;
pub type CostAdjustment<S = RulesSource> = vizier_engine::cost::CostAdjustment<S>;
pub type CostMinimum<S = RulesSource> = vizier_engine::cost::CostMinimum<S>;
pub use vizier_engine::cost::CostStage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostComponentKind {
    Mana(ManaRequirement),
    NonMana(RuleTag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaRequirement {
    Generic(GameInt),
    Colored(Color, GameInt),
    Hybrid(Color, Color, GameInt),
    Colorless(GameInt),
    Snow(GameInt),
}

pub type PaymentRecord<S = RulesSource, E = EventSeq> =
    vizier_engine::payment_record::PaymentRecord<Payment<S, E>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payment<S = RulesSource, E = EventSeq> {
    pub requirement: CostComponentId,
    pub source: S,
    pub produced_by: E,
    pub amount: GameInt,
    pub riders: Vec<ManaRiderId>,
    pub kind: ManaKind,
    pub snow: bool,
    pub restrictions: Vec<ManaRestrictionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaUnit {
    pub kind: ManaKind,
    pub amount: GameInt,
    pub source: ObjectReference,
    pub produced_by: EventSeq,
    pub restrictions: Vec<ManaRestrictionId>,
    pub cast_only: Option<ManaCastRestriction>,
    pub riders: Vec<ManaRiderId>,
    pub snow: bool,
    pub expires: ManaExpiry,
}

impl ManaUnit {
    /// Whether a rule limits what this mana can pay for (rule 106.6). The
    /// mark of what produced the mana limits nothing.
    #[must_use]
    #[inline]
    pub fn is_restricted(&self) -> bool {
        self.restrictions.iter().any(|restriction| {
            !matches!(
                restriction.definition(),
                Some(vizier_content_magic::ManaSpendRestrictionDefinition::ProducedBy(_))
            )
        })
    }
}

/// A spending restriction fixed when the mana was produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaCastRestriction<O = ObjectReference> {
    /// The permitted spell's exact incarnation, if one existed at production.
    pub spell: Option<O>,
}

impl<O> ManaCastRestriction<O> {
    /// Maps the permitted spell when one is present.
    ///
    /// # Errors
    /// Returns an error from `map` if the permitted spell cannot be mapped.
    #[inline]
    pub fn try_map<T, E>(
        &self,
        map: impl FnOnce(&O) -> Result<T, E>,
    ) -> Result<ManaCastRestriction<T>, E> {
        Ok(ManaCastRestriction {
            spell: self.spell.as_ref().map(map).transpose()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaKind {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaExpiry {
    Step,
    Phase,
    Turn,
    Never,
}

#[path = "entity_effect.rs"]
mod effect;
#[path = "entity_record.rs"]
mod record;

pub use effect::*;
pub use record::*;
