//! Runtime values and state queries consumed by verified rule programs.

use vizier_content_magic::{
    AbilityDefId, BasicLandType, ExpansionCode, GrantedKeyword, ManaColor, PermanentType,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{CardProperty, ObjectRelationKind, RegionKind, ValueType};

use super::EvaluationError;
use crate::state::{ObjectLocation, ObjectReference, TargetRef};

#[path = "evaluator_region_objects.rs"]
mod region_objects;
pub(in crate::game) use RegionObjectKnowledge as RuntimeRegionObjects;
pub use region_objects::RegionObjectKnowledge;

pub(in crate::game) use crate::state::{
    EvaluationRegisterFile as RegisterFile, EvaluationValue as RuntimeValue,
};

impl RegisterFile {
    pub(super) fn new(verified_register_count: usize) -> Self {
        Self {
            values: vec![None; verified_register_count],
        }
    }

    pub(super) fn get(&self, register: u16) -> Option<&RuntimeValue> {
        self.values.get(usize::from(register))?.as_ref()
    }

    pub(super) fn insert(&mut self, register: u16, value: RuntimeValue) -> Option<RuntimeValue> {
        let index = usize::from(register);
        if index >= self.values.len() {
            // The verifier reports maximum simultaneously-live registers.
            // A valid program may use a sparse or branch-local index beyond
            // that count, so retain vector lookup while growing for that
            // verified namespace rather than falling back to a map.
            self.values.resize_with(index + 1, || None);
        }
        self.values[index].replace(value)
    }

    pub(super) fn remove(&mut self, register: u16) -> Option<RuntimeValue> {
        self.values.get_mut(usize::from(register))?.take()
    }
}

/// One value of one quality of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::game) enum QualityValue {
    Name(vizier_content_magic::CardNameId),
    CardType(vizier_content_magic::CardTypeId),
    CreatureType(vizier_content_magic::SubtypeId),
    /// The runtime bit of one color.
    Color(u8),
    CounterKind(crate::state::CounterKindId),
    /// The card types of one object as bits of their catalog identities.
    CardTypeSet(u64),
    /// The runtime bits of all colors of one object.
    ColorSet(u8),
}

impl QualityValue {
    /// The card types of one object as one value, or `None` for a catalog
    /// with more identities than the value holds.
    pub(in crate::game) fn card_type_set<'a>(
        kinds: impl IntoIterator<Item = &'a vizier_content_magic::CardTypeId>,
    ) -> Option<Self> {
        kinds
            .into_iter()
            .try_fold(0_u64, |set, kind| {
                Some(set | 1_u64.checked_shl(kind.index())?)
            })
            .map(Self::CardTypeSet)
    }
}

/// Absence is a known rules fact, not a substitute for unavailable recipient
/// information. Only a proven absence may invalidate dependent instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum RuntimeLookup<T> {
    Present(T),
    Absent,
    Unavailable,
}

impl<T> RuntimeLookup<T> {
    /// A complete native query may prove absence. Partial adapters must choose
    /// `Unavailable` when their input cannot establish whether a value exists.
    pub(in crate::game) fn from_complete(value: Option<T>) -> Self {
        value.map_or(Self::Absent, Self::Present)
    }
}

/// What a spell or ability on the stack targets.
#[derive(Debug, Clone, Default)]
pub(in crate::game) struct StackTargets {
    pub permanents: Vec<ObjectReference>,
    pub players: Vec<PlayerId>,
}

/// The zone a spell was cast from, whose it was, and who cast the spell.
#[derive(Debug, Clone, Copy)]
pub(in crate::game) struct CastOriginRead {
    pub zone: vizier_rules::CastZone,
    pub owner: Option<PlayerId>,
    pub caster: PlayerId,
}

/// A test of one recorded partner of an act, through the queries that answer
/// from its record.
pub(in crate::game) type PartnerTest<'a> =
    dyn FnMut(&dyn RuntimeQueries, &ObjectReference) -> Result<bool, super::EvaluationError> + 'a;

pub(in crate::game) trait RuntimeQueries {
    fn target_object_reference(&self, object: ObjectId) -> ObjectReference {
        ObjectReference::Live(object)
    }

    /// The object that a live or last known reference names.
    fn object_incarnation(&self, object: &ObjectReference) -> Option<ObjectId> {
        match object {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        }
    }

    /// Whether the two permanents of the set can exchange controllers.
    fn control_exchange_possible(&self, objects: &[ObjectReference]) -> Option<bool> {
        let _ = objects;
        None
    }

    /// Complete declared target groups are authoritative when the program
    /// validates some targets directly and selects other groups separately.
    fn declared_targets_all_illegal(&self) -> Option<bool> {
        None
    }

    /// The controller of the resolving spell or ability, where these queries
    /// answer for one.
    fn resolving_controller(&self) -> Option<PlayerId> {
        None
    }

    /// The spells on the stack that are copies of one of these cards.
    fn stack_copies_of(&self, _cards: &[ObjectReference]) -> Option<usize> {
        None
    }

    /// The cards of this set that would enter the battlefield attached to
    /// the permanent.
    fn attachable_cards(
        &self,
        _cards: &[ObjectReference],
        _host: &ObjectReference,
    ) -> Option<Vec<ObjectReference>> {
        None
    }

    /// The cards that `player` may choose from outside the game (rule
    /// 400.11): those of the pool that satisfy the predicate, then the cards
    /// of `also`.
    fn outside_game_choices(
        &self,
        _player: PlayerId,
        _predicate: &vizier_rules::ObjectPredicate,
        _inputs: &[super::PredicateInput<'_>],
        _substitutions: &[crate::state::TextWordSubstitution],
        _also: &[ObjectReference],
    ) -> Option<Vec<crate::state::CardComponentId>> {
        None
    }

    /// The members of `objects` that would satisfy the predicate as
    /// permanents if they entered together (rule 614.12).
    fn entering_matches(
        &self,
        _objects: &[ObjectReference],
        _owners_control: bool,
        _predicate: &vizier_rules::ObjectPredicate,
        _inputs: &[super::PredicateInput<'_>],
        _substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<Vec<ObjectReference>> {
        None
    }

    /// The plane cards among these cards of a planar deck: a phenomenon is no
    /// plane card (rule 312).
    fn plane_cards(&self, _cards: &[ObjectReference]) -> Option<Vec<ObjectReference>> {
        None
    }

    fn source_text_substitutions(&self) -> Vec<crate::state::TextWordSubstitution> {
        Vec::new()
    }

    fn death_arrivals_of_creatures_damaged_by_source(
        &self,
        _source: &ObjectReference,
        _maximum: u16,
    ) -> Option<Vec<ObjectReference>> {
        None
    }
    fn aura_can_attach(&self, _aura: &ObjectReference, _target: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_can_host(
        &self,
        _host: &ObjectReference,
        _attachment: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    fn resolving_source_counter_count(&self, _counter: i64) -> Option<i64> {
        None
    }
    /// Whether the source of the resolving ability has not yet taken its
    /// once-each-turn action.
    fn ability_action_untaken(&self, _ability: AbilityDefId) -> Option<bool> {
        None
    }
    fn continuous_capture_tags(
        &self,
        _ability: AbilityDefId,
    ) -> Option<std::collections::BTreeSet<u16>> {
        None
    }
    fn library_top_shares_source_creature_type(
        &self,
        _source: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    /// The permanents and the players that a spell or ability on the stack
    /// targets (rule 115.1).
    fn object_stack_targets(&self, _object: &ObjectReference) -> Option<StackTargets> {
        None
    }
    /// Whether countering this object of the stack moves it (rule 701.6a).
    fn object_counterable(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    /// A fact about a spell or ability on the stack (rule 113.1). A
    /// permanent or a card has none.
    fn object_stack_fact(
        &self,
        _object: &ObjectReference,
        _fact: vizier_rules::StackFact,
    ) -> Option<bool> {
        None
    }
    /// The source of an ability on the stack (rule 113.7). `Some(None)` is an
    /// object that is no ability, or an ability that has no source.
    #[expect(
        clippy::option_option,
        reason = "an unknown fact differs from no source"
    )]
    fn object_ability_source(&self, _object: &ObjectReference) -> Option<Option<ObjectReference>> {
        None
    }
    /// How a spell was cast. `Some(None)` is a copy, which was not cast
    /// (rule 707.10).
    #[expect(
        clippy::option_option,
        reason = "no spell differs from a copy, which was not cast"
    )]
    fn object_cast_origin(&self, _object: &ObjectReference) -> Option<Option<CastOriginRead>> {
        None
    }
    /// Whether `source` dealt damage to the object this turn (rule 120.3).
    fn object_was_damaged_by(
        &self,
        _object: &ObjectReference,
        _source: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    /// Whether a convoke record of `source` names the object.
    fn object_convoked(
        &self,
        _object: &ObjectReference,
        _source: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    /// Whether such counters were put on the object this turn, by the player
    /// if one is named.
    fn object_counters_put(
        &self,
        _object: &ObjectReference,
        _by: Option<PlayerId>,
        _kind: Option<vizier_content_magic::CounterKind>,
    ) -> Option<bool> {
        None
    }
    /// Whether the object dealt damage to the player this turn.
    fn object_damaged_player(&self, _object: &ObjectReference, _player: PlayerId) -> Option<bool> {
        None
    }
    /// The queries that answer for an object other than the candidate, when
    /// these answer for the candidate alone.
    fn related_queries(&self) -> Option<&dyn RuntimeQueries> {
        None
    }
    fn spell_mana_spent(&self, _color: Option<ManaColor>) -> Option<i64> {
        None
    }
    fn spell_snow_mana_spent(&self) -> Option<i64> {
        None
    }
    fn spell_mana_total(&self) -> Option<i64> {
        None
    }
    fn meld_candidates(
        &self,
        _source: &ObjectReference,
        _controller: PlayerId,
        _ability: AbilityDefId,
        _attacking: bool,
    ) -> Option<Vec<ObjectReference>> {
        None
    }
    fn source_can_transform(&self, _target: &TargetRef) -> Option<bool> {
        None
    }
    fn spell_mana_colors_spent(&self) -> Option<i64> {
        None
    }
    fn object_casting_mana_colors(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    fn player_cards_drawn_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn gift_was_promised(&self) -> Option<bool> {
        None
    }
    fn gift_recipient(&self) -> Option<PlayerId> {
        None
    }
    fn mode_chooser(&self) -> Option<PlayerId> {
        None
    }
    fn spell_used_teamwork(&self) -> Option<bool> {
        None
    }
    fn spell_cast_during_own_main_phase(&self) -> Option<bool> {
        None
    }
    fn spell_was_kicked(&self) -> Option<bool> {
        None
    }
    fn spell_times_kicked(&self) -> Option<i64> {
        None
    }
    fn conjure_mark(&self) -> Option<i64> {
        None
    }
    fn conjured_since(&self, _mark: i64) -> Option<Vec<ObjectReference>> {
        None
    }
    fn intensity_added(&self, _card: &ObjectReference) -> Option<i64> {
        None
    }
    fn spell_prowl_paid(&self) -> Option<bool> {
        None
    }
    fn spell_cast_test(&self, _test: vizier_content_magic::CastTest) -> Option<bool> {
        None
    }
    /// `spell_cast_test` of a named object. A card that was not cast, or that
    /// is no spell now, has no record.
    fn object_cast_test(
        &self,
        _object: &ObjectReference,
        _test: vizier_content_magic::CastTest,
    ) -> Option<bool> {
        None
    }
    fn target_is_legal(&self, target_spec: u32, target: &TargetRef) -> bool;
    /// A chosen target that this resolution itself moved. A later instruction
    /// still names it and reads its last known information (rule 608.2h).
    fn departed_target(&self, _object: &ObjectReference) -> Option<TargetRef> {
        None
    }
    fn selected_legal_targets(&self, _ability: AbilityDefId) -> Option<Vec<TargetRef>> {
        None
    }
    fn selected_legal_targets_in_group(
        &self,
        _ability: AbilityDefId,
        _target_group: u16,
    ) -> Option<Vec<TargetRef>> {
        None
    }
    /// Whether the object is a card in a graveyard that says a spell of the
    /// name counts it as a card of that name.
    fn object_counts_as_named(
        &self,
        _object: &ObjectReference,
        _name: vizier_core::Hash256,
    ) -> Option<bool> {
        None
    }
    fn resolve_card_name(
        &self,
        _hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        None
    }
    fn object_has_any_card_name(
        &self,
        _object: &ObjectReference,
        _names: &[vizier_content_magic::CardNameId],
    ) -> Option<bool> {
        None
    }
    fn object_has_card_name(
        &self,
        _object: &ObjectReference,
        _name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        None
    }
    /// Every value that one object has of a quality (rules 105.2, 122.1,
    /// 201.2 and 205).
    fn object_qualities(
        &self,
        _object: &ObjectReference,
        _quality: vizier_rules::ObjectQuality,
    ) -> Option<Vec<QualityValue>> {
        None
    }

    /// Whether the object is attacking and `player` is what `defender` names
    /// of that attack (rules 508.1 and 508.5).
    fn object_attacks_player(
        &self,
        _object: &ObjectReference,
        _defender: vizier_rules::AttackedKind,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }

    /// Whether two references name one object. An object and its last known
    /// information have one identity (rules 400.7 and 608.2h).
    fn same_object(&self, left: &ObjectReference, right: &ObjectReference) -> bool {
        left == right
    }

    /// Whether `blocker` is blocking `attacker` in the current combat (rules
    /// 509.1g and 506.4).
    fn object_blocks(
        &self,
        _blocker: &ObjectReference,
        _attacker: &ObjectReference,
    ) -> Option<bool> {
        None
    }

    /// The creatures that the object blocks, or that block it (rule 509.1).
    fn object_block_partners(
        &self,
        _object: &ObjectReference,
        _role: vizier_rules::BlockRole,
    ) -> Option<Vec<ObjectReference>> {
        None
    }

    /// Whether this turn the object took the side `role` of `act` with some
    /// partner that `test` accepts. The test reads the partner as it was at
    /// the act.
    fn object_acted_with(
        &self,
        _object: &ObjectReference,
        _act: (vizier_rules::PairAct, vizier_rules::PairRole),
        _inputs: &[super::PredicateInput<'_>],
        _test: &mut PartnerTest<'_>,
    ) -> Option<Result<bool, super::EvaluationError>> {
        None
    }

    /// The creature that the object is paired with, if it has one.
    #[expect(
        clippy::option_option,
        reason = "an unknown fact differs from no partner"
    )]
    fn object_paired_partner(&self, _object: &ObjectReference) -> Option<Option<ObjectReference>> {
        None
    }

    /// The sources of the mana spent on the object (rule 601.2h).
    fn mana_sources(&self, _object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        None
    }
    /// The sources of the mana that cast the resolving spell, or the source
    /// of the resolving ability (rule 400.7d).
    fn casting_mana_sources(&self) -> Option<Vec<ObjectReference>> {
        None
    }
    /// The sources of the mana spent to activate the resolving ability.
    fn activation_mana_sources(&self) -> Option<Vec<ObjectReference>> {
        None
    }

    /// The permanents that are attached to the object (rule 301.5).
    fn object_attachments(&self, _object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        None
    }

    /// The permanents that are attached to the player (rule 303.4).
    fn player_attachments(&self, _player: PlayerId) -> Option<Vec<ObjectReference>> {
        None
    }

    /// Whether the object has a keyword of the family (rule 702).
    fn object_has_keyword_family(
        &self,
        _object: &ObjectReference,
        _family: vizier_rules::KeywordFamilyFact,
    ) -> Option<bool> {
        None
    }

    /// Whether the object has an activated ability that isn't a mana
    /// ability (rules 602.1 and 605.1a).
    fn object_has_nonmana_activated_ability(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    /// The values by which an object is compared with another (rules 105.2,
    /// 201.2a and 205). An object that left is read as it last was.
    fn object_shared_values(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::SharedQuality,
    ) -> Option<Vec<QualityValue>> {
        match quality {
            vizier_rules::SharedQuality::Of(quality) => self.object_qualities(object, quality),
            vizier_rules::SharedQuality::CardTypeAmong(_) => None,
        }
    }
    fn selected_target_division(&self, _target: &TargetRef, _target_group: i64) -> Option<i64> {
        None
    }
    fn selected_target_division_total(
        &self,
        _ability: vizier_content_magic::AbilityDefId,
        _target_group: i64,
    ) -> Option<i64> {
        None
    }
    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId>;
    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId>;
    fn current_object(&self, _object: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    /// The object as it is, or as it last was once it left (rule 608.2h).
    fn object_information(&self, _object: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    /// The values of `quality` that the cards in exile on the record of
    /// `source` have. `None` is a state that cannot answer. One pass over
    /// those cards.
    fn exiled_shared_values(
        &self,
        quality: vizier_rules::SharedQuality,
        source: &ObjectReference,
    ) -> Option<Vec<QualityValue>> {
        let mut values = Vec::new();
        for card in self.cards_exiled_with(source)? {
            values.extend(self.object_shared_values(&card, quality)?);
        }
        Some(values)
    }
    /// The cards in exile on the record of an object (rule 607.2a).
    fn cards_exiled_with(&self, _source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        None
    }
    /// The permanents that the resolving spell or ability can make their
    /// controllers sacrifice (rule 101.2).
    fn sacrificeable(&self, _objects: &[ObjectReference]) -> RuntimeLookup<Vec<ObjectReference>> {
        RuntimeLookup::Unavailable
    }

    fn attached_object(&self, _source: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    /// Whether `candidate` was attached to `host` as the host left (rule
    /// 608.2h). `None` for a host that did not leave.
    fn attached_to_departed(
        &self,
        _candidate: &ObjectReference,
        _host: &ObjectReference,
    ) -> Option<bool> {
        None
    }

    /// The object that the source chose as it entered (rule 607.2d).
    fn chosen_object(&self, _source: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    fn immediate_successor_in_region(
        &self,
        _object: &ObjectReference,
        _region: ObjectLocation,
    ) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }
    fn target_owner(&self, target: &TargetRef) -> Option<PlayerId>;
    fn immediate_successor(&self, _object: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        RuntimeLookup::Unavailable
    }

    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation>;
    /// The objects of a set that a rule or a target compares with. A query of
    /// one announced object asks the queries of the other objects.
    fn present_objects(&self, set: vizier_rules::PresentSet) -> Option<Vec<ObjectReference>> {
        self.related_queries()?.present_objects(set)
    }
    /// The greatest or smallest number among the present objects, as
    /// `fresh` walks them. Queries that a state derivation asks once per
    /// object remember it under `ask`. The key holds no input, so the
    /// evaluator asks only for a member that reads none.
    fn present_bound(
        &self,
        _ask: u64,
        fresh: &dyn Fn() -> Result<Option<i64>, EvaluationError>,
    ) -> Result<Option<i64>, EvaluationError> {
        fresh()
    }
    fn objects_in_region(&self, _region: ObjectLocation) -> Option<RuntimeRegionObjects> {
        None
    }
    fn region_object_count(&self, region: ObjectLocation) -> Option<i64> {
        self.objects_in_region(region)?.count().map(i64::from)
    }
    fn object_in_region(&self, object: &ObjectReference, region: ObjectLocation) -> Option<bool> {
        self.objects_in_region(region)?.contains(object)
    }
    fn object_can_move_to_region(
        &self,
        _object: &ObjectReference,
        _destination: ObjectLocation,
        _controller: PlayerId,
    ) -> Option<bool> {
        None
    }

    fn object_has_permanent_type(
        &self,
        _object: &ObjectReference,
        _permanent_type: PermanentType,
    ) -> Option<bool> {
        None
    }
    fn object_has_any_region_card_type(
        &self,
        object: &ObjectReference,
        types: &[vizier_content_magic::RegionCardType],
    ) -> Option<bool> {
        for kind in types {
            let vizier_content_magic::RegionCardType::Permanent(kind) = kind else {
                return None;
            };
            if self.object_has_permanent_type(object, *kind)? {
                return Some(true);
            }
        }
        Some(false)
    }
    fn object_has_deck_card_type(
        &self,
        _object: &ObjectReference,
        _kind: vizier_content_magic::DeckCardType,
    ) -> Option<bool> {
        None
    }
    fn object_has_supertype(
        &self,
        _object: &ObjectReference,
        _supertype: vizier_content_magic::Supertype,
    ) -> Option<bool> {
        None
    }

    fn object_has_color(&self, _object: &ObjectReference, _color: ManaColor) -> Option<bool> {
        None
    }
    fn object_has_any_colors(
        &self,
        object: &ObjectReference,
        colors: vizier_content_magic::ColorSet,
    ) -> Option<bool> {
        if colors == vizier_content_magic::ColorSet::default() {
            return self.object_has_color(object, ManaColor::Colorless);
        }
        for color in ManaColor::ALL
            .into_iter()
            .filter(|color| colors.contains(*color))
        {
            if self.object_has_color(object, color)? {
                return Some(true);
            }
        }
        Some(false)
    }

    fn object_has_basic_land_type(
        &self,
        _object: &ObjectReference,
        _land_type: BasicLandType,
    ) -> Option<bool> {
        None
    }
    fn object_has_keyword(
        &self,
        _object: &ObjectReference,
        _keyword: GrantedKeyword,
    ) -> Option<bool> {
        None
    }
    fn object_has_subtype_id(
        &self,
        _object: &ObjectReference,
        _subtype: vizier_content_magic::SubtypeId,
    ) -> Option<bool> {
        None
    }
    fn object_has_subtype(&self, _object: &ObjectReference, _subtype: &str) -> Option<bool> {
        None
    }
    /// The quality of this kind that `source` chose as it entered, or `None`
    /// when it has no recorded choice. An adapter that cannot read it fails.
    fn chosen_quality(
        &self,
        _source: &ObjectReference,
        _kind: vizier_rules::EntryValueKind,
    ) -> Result<Option<super::ChosenQuality>, super::EvaluationError> {
        Err(super::EvaluationError::MissingPredicateQuery)
    }
    fn attachment_information(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.related_objects(source, ObjectRelationKind::Attachment)
    }
    fn enchantable_objects(&self, _source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        None
    }
    fn objects_share_creature_type(
        &self,
        _left: &ObjectReference,
        _right: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    fn object_is_token(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_was_blocked_only_by_this_combat(
        &self,
        _object: &ObjectReference,
        _blocker: &ObjectReference,
    ) -> Option<bool> {
        None
    }

    fn object_was_created_by(
        &self,
        _object: &ObjectReference,
        _creator: &ObjectReference,
    ) -> Option<bool> {
        None
    }
    fn object_has_original_expansion(
        &self,
        _object: &ObjectReference,
        _expansion: ExpansionCode,
    ) -> Option<bool> {
        None
    }
    fn object_is_attacking(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_is_blocking(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_is_untapped(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_is_suspended(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    fn object_is_suspected(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    /// Whether the object is in the state, when the engine knows.
    fn object_has_state(
        &self,
        _object: &ObjectReference,
        _fact: vizier_rules::ObjectStateFact,
    ) -> Option<bool> {
        None
    }

    fn object_is_tapped(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    /// Whether the resolving spell or ability can make the player of this
    /// permanent or hand card give it up. `None` leaves it in the set.
    fn object_may_be_given_up(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_was_tapped_for_ability_this_turn(
        &self,
        _object: &ObjectReference,
        _ability_source: &ObjectReference,
    ) -> Option<bool> {
        None
    }

    fn object_is_snow(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    /// Reports whether a target object has any color in a color-bit mask.
    fn target_has_colors(&self, _target: &TargetRef, _colors: &[ManaColor]) -> Option<bool> {
        None
    }
    fn target_is_snow(&self, _target: &TargetRef) -> Option<bool> {
        None
    }
    fn related_objects(
        &self,
        _object: &ObjectReference,
        _relation_kind: ObjectRelationKind,
    ) -> Option<Vec<ObjectReference>> {
        None
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId>;
    /// Also the players who have left the game (rule 800.4i).
    /// `None` for a reader that cannot name them, which refuses the selection.
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>>;
    fn opponent_of(&self, player: PlayerId) -> Option<PlayerId> {
        self.players_in_turn_order()
            .into_iter()
            .find(|candidate| *candidate != player)
    }
    fn opponents_at_least(&self, _player: PlayerId, _minimum: u16) -> Option<bool> {
        None
    }

    fn controlled_permanents_meet_threshold(
        &self,
        _incoming: ObjectId,
        _controller: PlayerId,
        _threshold: vizier_content_magic::EntryPermanentThreshold,
    ) -> Option<bool> {
        None
    }

    fn players_are_opponents(&self, _left: PlayerId, _right: PlayerId) -> Option<bool> {
        None
    }
    fn targets_damaged_by_source(
        &self,
        _source: &ObjectReference,
        _controller: PlayerId,
    ) -> Option<Vec<TargetRef>> {
        None
    }
    fn object_excess_damage_this_turn(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_dealt_damage_to_opponent_this_turn(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
    ) -> Option<bool> {
        self.targets_damaged_by_source(source, controller)
            .map(|targets| {
                targets
                    .iter()
                    .any(|target| matches!(target, TargetRef::Player(_)))
            })
    }
    fn target_has_keyword(&self, target: &TargetRef, keyword: GrantedKeyword) -> Option<bool> {
        let TargetRef::Object(object) = target else {
            return Some(false);
        };
        self.object_has_keyword(&ObjectReference::Live(*object), keyword)
    }
    fn object_has_card_property(
        &self,
        _object: &ObjectReference,
        _property: CardProperty,
    ) -> Option<bool> {
        None
    }

    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64>;
    /// The casts from the command zone of the card (rule 903.8).
    fn object_command_casts(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    /// The sum of the toxic values of the object (rule 702.164b).
    fn object_toxic_value(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    /// The X announced for the spell, and 0 for another object.
    /// The objects that a spell or ability on the stack targets, each once.
    /// `None` is an object that has no announced choices.
    fn spell_object_targets(&self, _: &ObjectReference) -> Option<Vec<ObjectReference>> {
        None
    }
    fn spell_announced_x(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    /// How many times the spell was kicked (rule 702.33e).
    fn object_times_kicked(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    /// The mana that pays the object's mana cost, or `None` if it has none.
    fn object_payable_mana_cost(
        &self,
        _object: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        None
    }
    /// How often the permanent mutated, as it is or as it last was.
    fn object_times_mutated(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    fn emerge_sacrifice_toughness(
        &self,
        _object: &ObjectReference,
        _otherwise: i64,
    ) -> Option<i64> {
        None
    }
    fn object_toughness(&self, object: &ObjectReference) -> Option<i64>;
    /// The base power and toughness of rule 208.4b.
    fn object_base_power_toughness(&self, _object: &ObjectReference) -> Option<(i64, i64)> {
        None
    }
    fn object_power(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    /// Mana-kind tag, or colorless when no color was recorded.
    fn object_chosen_color(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64>;
    fn object_characteristic_count(&self, object: &ObjectReference, selector: i64) -> Option<i64>;
    fn object_other_controlled_subtype_count(
        &self,
        _object: &ObjectReference,
        _subtype: &str,
    ) -> Option<i64> {
        None
    }
    fn object_other_battlefield_subtype_count(
        &self,
        _object: &ObjectReference,
        _subtype: &str,
    ) -> Option<i64> {
        None
    }
    fn object_stored_integer(
        &self,
        _object: &ObjectReference,
        _slot: i64,
        _default: i64,
    ) -> Option<i64> {
        None
    }
    /// Only the context of a resolving ability knows which ability it is.
    /// The payment of the spell that the resolving ability's source was.
    fn permanent_casting_mana(&self, _selector: i64) -> Option<i64> {
        None
    }
    /// The number that `player` mills when a mill of `count` cards would
    /// happen.
    fn milled_number(&self, _player: PlayerId, _count: i64) -> Option<i64> {
        None
    }
    /// The number that `player` looks at when a scry of `count` cards would
    /// happen.
    fn scried_number(&self, _player: PlayerId, _count: i64) -> Option<i64> {
        None
    }
    /// Whether `player` draws cards in place of a scry.
    fn scry_is_drawn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    /// The number of times that `player` proliferates for one instruction to
    /// proliferate `times` times.
    fn proliferated_number(&self, _player: PlayerId, _times: i64) -> Option<i64> {
        None
    }
    fn ability_resolutions_this_turn(&self) -> Option<i64> {
        None
    }
    fn ability_activations_this_turn(
        &self,
        _object: &ObjectReference,
        _ability: AbilityDefId,
    ) -> Option<i64> {
        None
    }
    fn player_opponents_attacked_this_combat(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_attacked_this_turn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn turn_window_is_open(
        &self,
        _player: PlayerId,
        _window: vizier_rules::TurnWindow,
    ) -> Option<bool> {
        None
    }
    fn object_could_attack_this_turn(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_attacked_this_turn(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }
    fn object_blocked_or_was_blocked_since_last_upkeep(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn active_player(&self) -> RuntimeLookup<PlayerId> {
        RuntimeLookup::Unavailable
    }
    fn object_acquired_by_this_turn(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn object_continuously_controlled_by_since_turn_start(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
    ) -> Option<bool> {
        None
    }
    fn object_continuously_controlled_since_timestamp(
        &self,
        _object: &ObjectReference,
        _player: PlayerId,
        _timestamp: i64,
    ) -> Option<bool> {
        None
    }
    fn objects_above_source_by_card_type_count(
        &self,
        _source: &TargetRef,
        _permanent_types: &[PermanentType],
        _next_only: bool,
    ) -> Option<i64> {
        None
    }
    fn player_hand_size(&self, player: PlayerId) -> Option<i64> {
        let hand = self.region(RegionKind::Hand, Some(player))?;
        self.objects_in_region(hand)?.count().map(i64::from)
    }
    fn opponent_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_life_total(&self, player: PlayerId) -> Option<i64>;
    fn player_starting_life(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_fact(&self, _player: PlayerId, _fact: vizier_rules::PlayerFact) -> Option<i64> {
        None
    }
    /// The player that a relation of one object names.
    fn object_player(
        &self,
        _kind: vizier_rules::QueryKind,
        _object: &ObjectReference,
    ) -> RuntimeLookup<PlayerId> {
        RuntimeLookup::Unavailable
    }
    /// Whether the object's entry choice is the anchor word with this tag
    /// (rule 607.2d). `None` when the object cannot be read.
    fn object_chose_anchor_word(&self, _object: &ObjectReference, _word: i64) -> Option<bool> {
        None
    }

    /// The player or planeswalker that one attacker attacks.
    fn attacked_recipient(&self, _attacker: &ObjectReference) -> RuntimeLookup<TargetRef> {
        RuntimeLookup::Unavailable
    }
    /// Whether the first player attacks, or attacked, the second.
    fn players_relation(
        &self,
        _kind: vizier_rules::QueryKind,
        _first: PlayerId,
        _second: PlayerId,
    ) -> Option<bool> {
        None
    }
    /// The moves of this turn that `moves` reads and that satisfy `predicate`.
    fn moves_this_turn(
        &self,
        _moves: vizier_rules::HistoryMoveQuery,
        _predicate: Option<&vizier_rules::ObjectPredicate>,
        _inputs: &[crate::game::evaluator::PredicateInput<'_>],
        _substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<i64> {
        None
    }
    fn controlled_permanent_color_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn controlled_basic_land_type_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_controls_own_commander(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_speed(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(
        &self,
        player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64>;
    fn controlled_snow_land_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_controls_snow_swamp(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_life_may_become(&self, _player: PlayerId, _total: i64) -> Option<bool> {
        None
    }
    fn opponents_damage_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn opponents_cards_drawn_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64>;
    fn player_damage_by_permanent_type_this_turn(
        &self,
        _player: PlayerId,
        _permanent_type: PermanentType,
    ) -> Option<i64> {
        None
    }
    fn controlled_creature_distinct_power_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn owned_commanders_on_battlefield_or_command(
        &self,
        _player: PlayerId,
    ) -> Option<Vec<ObjectReference>> {
        None
    }

    /// The players of the game that `scope` names beside `reference`.
    fn players_in_scope(
        &self,
        _reference: PlayerId,
        _scope: vizier_rules::PlayerScope,
    ) -> Option<Vec<PlayerId>> {
        None
    }
    fn player_measure(
        &self,
        _player: PlayerId,
        _measure: vizier_rules::PlayerMeasure,
    ) -> Option<i64> {
        None
    }
    fn controller_devotion(&self, _player: PlayerId, _color: i64) -> Option<i64> {
        None
    }

    fn controlled_creature_count(&self, _player: PlayerId, _subtype: i64) -> Option<i64> {
        None
    }

    fn controlled_creatures_power_at_least_count(
        &self,
        _player: PlayerId,
        _threshold: i64,
    ) -> Option<i64> {
        None
    }

    fn controlled_creatures_with_counter_count(
        &self,
        _player: PlayerId,
        _counter: i64,
    ) -> Option<i64> {
        None
    }

    fn object_is_modified(&self, _object: &crate::state::ObjectReference) -> Option<bool> {
        None
    }
    fn object_reference_has_counter(
        &self,
        _object: &crate::state::ObjectReference,
    ) -> Option<bool> {
        None
    }
    fn object_reference_counter_count(
        &self,
        _object: &ObjectReference,
        _counter_kind: i64,
    ) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, target: &TargetRef, counter_kind: i64) -> Option<i64>;

    /// The counters on the permanent that created the token.
    fn creator_counter_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }

    /// How much more damage from `source` is lethal to the creature that
    /// `target` names (rules 120.4a and 702.2c). A recipient with no
    /// toughness takes all damage, so no amount of it is excess.
    fn damage_until_lethal(&self, _: &TargetRef, _: &ObjectReference) -> Option<i64> {
        None
    }
    /// `damage_until_lethal` for the damage of the resolving spell.
    fn resolving_damage_until_lethal(&self, _: &TargetRef) -> Option<i64> {
        None
    }
    fn departed_object_had_counters(&self, _object: &ObjectReference) -> Option<bool> {
        None
    }

    fn object_counter_kind_count(&self, _object: ObjectId) -> Option<usize> {
        None
    }
    fn player_counter_kind_count(&self, _player: PlayerId) -> Option<usize> {
        None
    }
    fn void_condition(&self) -> Option<bool> {
        None
    }

    fn filtered_creature_deaths_this_turn(
        &self,
        _player: vizier_core::PlayerId,
        _filter: vizier_rules::CreatureDeathFilter,
    ) -> Option<i64> {
        None
    }

    fn creatures_died_this_turn(&self) -> Option<i64>;
    fn player_nonhand_spells_cast_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn player_has_citys_blessing(&self, _player: PlayerId) -> Option<bool> {
        None
    }

    fn player_celebration(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_gained_life_this_turn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn player_spells_cast_this_turn(
        &self,
        _player: PlayerId,
        _qualifier: Option<vizier_content_magic::SpellCastQualifier>,
    ) -> Option<i64> {
        None
    }
    fn player_graveyard_card_type_count(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_party_size(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_life_gained_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }
    fn player_permanent_left_battlefield_this_turn(&self, _player: PlayerId) -> Option<bool> {
        None
    }
    fn target_controller(&self, target: &TargetRef) -> Option<PlayerId>;
    fn target_power(&self, target: &TargetRef) -> Option<i64>;
    fn target_toughness(&self, _target: &TargetRef) -> Option<i64> {
        None
    }
    fn target_matches_characteristics(
        &self,
        _target: &TargetRef,
        _types: &[PermanentType],
        _colors: &[vizier_content_magic::ManaColor],
    ) -> Option<bool> {
        None
    }
}

impl RuntimeValue {
    pub(crate) const fn value_type(&self) -> ValueType {
        match self {
            Self::Bool(_) => ValueType::Bool,
            Self::CardName(_) => ValueType::CardName,
            Self::Color(_) => ValueType::Color,
            Self::BasicLandType(_) => ValueType::BasicLandType,
            Self::DecisionOptions(_) | Self::CounterKindOptions(_) => ValueType::DecisionOptionSet,
            Self::CounterKind(_) => ValueType::CounterKind,
            Self::PendingChoice(kind) => kind.value_type(),
            Self::Int(_) => ValueType::Int,
            Self::Player(_) => ValueType::Player,
            Self::Ability(_) => ValueType::Ability,
            Self::Object(_) => ValueType::Object,
            Self::Region(_) => ValueType::Region,
            Self::TokenDefinition(_) => ValueType::Definition,
            Self::Duration(_) => ValueType::Duration,
            Self::ScheduleBoundary(_) => ValueType::ScheduleBoundary,
            Self::VoteDomain(_) => ValueType::VoteDomain,
            Self::EntryValueDomain(_) => ValueType::EntryValueDomain,
            Self::CapturedRule(_) => ValueType::CapturedRule,
            Self::CombatMembership(_) => ValueType::CombatMembership,
            Self::Target(_) => ValueType::Target,
            Self::TargetSet(_) => ValueType::TargetSet,
            Self::ObjectSet(_) => ValueType::ObjectSet,
            Self::PlayerSet(_) => ValueType::PlayerSet,
            Self::Subtype(_) | Self::CreatureType(_) => ValueType::Subtype,
            Self::DamageResult(_) | Self::ResolvedDamage(_) => ValueType::DamageResult,
        }
    }
}
