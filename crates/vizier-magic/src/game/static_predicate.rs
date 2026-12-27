//! The shared object predicate of a static ability's affected set (rule
//! 611.3a). It reads the candidate as the layers have left it, and never
//! derives the candidate again, which would ask for this selector (613.8).
//! The compiler admits only atoms that the layers before the contribution
//! have settled.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    BasicLandType, CardNameId, ColorSet, DefinitionCatalog, RegionCardType,
    SelectionPredicateDefinition, SubtypeId, Supertype, TargetPredicateInput, TypeLine,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ObjectPredicate, ObjectStateFact, RegionKind};

use super::evaluator::{
    ChosenQuality, EvaluationError, PredicateInput, QualityValue, RuntimeQueries, predicate_holds,
};
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::characteristics::{derive_before_abilities, is_modified, settled_object_state};
use crate::state::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, MagicState, ObjectLocation,
    ObjectReference, ObjectRole, TargetRef, TextWordSubstitution,
};

#[cfg(test)]
#[path = "static_predicate_tests.rs"]
mod tests;

/// Whether `object` is one that the predicate of a contribution of `source`
/// describes. Each atom costs one fact of one object, or one walk of its
/// attachments.
pub(crate) fn selector_predicate_holds(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (object, current): (ObjectId, &CurrentCharacteristics),
    (source, controller): (ObjectId, PlayerId),
    definition: &SelectionPredicateDefinition,
) -> Result<bool, CharacteristicError> {
    let pack = rules
        .pack
        .as_ref()
        .ok_or(CharacteristicError::UnknownDefinition)?;
    crate::state::note_board_read();
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    let address = state
        .active_or_enclosing_flow(game)
        .ok_or(CharacteristicError::UnknownObject)?
        .address();
    let view = LayerView {
        state,
        catalog,
        rules,
        pack,
        // A read of another object stops before the layers that apply.
        raw: RulesQuery::for_flow(state, address, pack, rules)
            .map_err(|_| CharacteristicError::UnknownObject)?
            .for_guard(&[]),
        object,
        current,
    };
    let source = ObjectReference::Live(source);
    let inputs = definition
        .inputs
        .iter()
        .map(|input| {
            Ok(match input {
                TargetPredicateInput::Source => PredicateInput::Object(&source),
                TargetPredicateInput::Controller => PredicateInput::Player(controller),
                TargetPredicateInput::Subtype(subtype) => PredicateInput::Subtype(*subtype),
                TargetPredicateInput::Counted { program, register } => {
                    // A value that a guard cannot read is measured after
                    // every layer. Only the reader of a requirement asks
                    // for one (rule 613.8).
                    let late = catalog
                        .program(*program)
                        .is_some_and(|found| !vizier_content_magic::guards_static_ability(found));
                    let query = if late {
                        view.raw.after_every_layer()
                    } else {
                        view.raw
                    };
                    let value = super::condition_program::count(
                        query, *program, *register, &source, controller,
                    )
                    .map_err(|_| CharacteristicError::ConditionProgram)?;
                    PredicateInput::Int(value)
                }
                // Only a target reads the other computed values.
                TargetPredicateInput::ChosenX
                | TargetPredicateInput::EventPlayer
                | TargetPredicateInput::SourceSuccessor
                | TargetPredicateInput::EventSuccessor
                | TargetPredicateInput::DefendingPlayer
                | TargetPredicateInput::ActivePlayer
                | TargetPredicateInput::EventObject(_)
                | TargetPredicateInput::SourceTimesKicked
                | TargetPredicateInput::ScaledX { .. }
                | TargetPredicateInput::EventAmount => {
                    return Err(CharacteristicError::ConditionProgram);
                }
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    // The caller has already respelled the words of the source (rule 612.2).
    predicate_holds(
        &view,
        &ObjectReference::Live(object),
        &definition.predicate,
        &inputs,
        &[],
    )
    .map_err(|_| CharacteristicError::ConditionProgram)
}

/// Respell the color words of a predicate (rule 612.2).
pub(crate) fn respell_colors(
    predicate: &mut ObjectPredicate,
    substitutions: &[TextWordSubstitution],
) {
    match predicate {
        ObjectPredicate::Colors(mask) => {
            *mask = super::text_words::color_bits(*mask, substitutions);
        }
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            for member in members {
                respell_colors(member, substitutions);
            }
        }
        ObjectPredicate::Not(member)
        | ObjectPredicate::AttachedTo(member)
        | ObjectPredicate::HasAttached(member)
        | ObjectPredicate::InBlockWith { member, .. }
        | ObjectPredicate::ActedWith {
            partner: member, ..
        }
        | ObjectPredicate::PairedWith(member)
        | ObjectPredicate::TargetsPermanent(member)
        | ObjectPredicate::AbilityOf(member)
        | ObjectPredicate::ManaSpentFrom { source: member, .. }
        | ObjectPredicate::SharesWithPresent { member, .. }
        | ObjectPredicate::ExtremeAmongPresent { member, .. } => {
            respell_colors(member, substitutions);
        }
        ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType => {}
    }
}

/// The facts of one object that the layers settle before its abilities.
struct Settled {
    name: CardNameId,
    colors: ColorSet,
    type_line: TypeLine,
    controller: Option<PlayerId>,
}

struct LayerView<'a> {
    state: &'a MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &'a CharacteristicRules,
    pack: &'a CardPack,
    /// Facts that no layer changes.
    raw: RulesQuery<'a>,
    object: ObjectId,
    current: &'a CurrentCharacteristics,
}

impl LayerView<'_> {
    fn live(reference: &ObjectReference) -> Option<ObjectId> {
        match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        }
    }

    fn is_candidate(&self, reference: &ObjectReference) -> bool {
        Self::live(reference) == Some(self.object)
    }

    /// The candidate as it is now, or another object, an attachment of the
    /// candidate, through the layers before abilities.
    fn settled(&self, reference: &ObjectReference) -> Option<Settled> {
        let object = Self::live(reference)?;
        if object == self.object {
            return Some(Settled {
                name: self.current.name,
                colors: self.current.colors,
                type_line: self.current.type_line.clone(),
                controller: self.current.controller,
            });
        }
        let current = derive_before_abilities(self.state, self.catalog, self.rules, object).ok()?;
        Some(Settled {
            name: current.name,
            colors: current.colors,
            type_line: current.type_line,
            controller: current.controller,
        })
    }

    fn has_subtype(&self, reference: &ObjectReference, subtype: SubtypeId) -> Option<bool> {
        Some(
            self.settled(reference)?
                .type_line
                .subtypes
                .contains(&subtype),
        )
    }
}

impl RuntimeQueries for LayerView<'_> {
    fn object_has_any_region_card_type(
        &self,
        object: &ObjectReference,
        types: &[RegionCardType],
    ) -> Option<bool> {
        let current = self.settled(object)?;
        Some(
            types
                .iter()
                .filter_map(|kind| self.pack.region_card_type_id(*kind))
                .any(|kind| current.type_line.card_types.contains(&kind)),
        )
    }
    fn object_has_supertype(&self, object: &ObjectReference, supertype: Supertype) -> Option<bool> {
        let current = self.settled(object)?;
        let id = self
            .catalog
            .registries
            .supertypes
            .id_for(supertype.oracle_name());
        Some(id.is_some_and(|id| current.type_line.supertypes.contains(&id)))
    }
    fn object_has_any_colors(&self, object: &ObjectReference, colors: ColorSet) -> Option<bool> {
        let current = self.settled(object)?.colors;
        Some(if colors.bits() == 0 {
            current.bits() == 0
        } else {
            current.bits() & colors.bits() != 0
        })
    }
    fn object_has_keyword(
        &self,
        object: &ObjectReference,
        keyword: vizier_content_magic::GrantedKeyword,
    ) -> Option<bool> {
        // Only the candidate is read after layer 6.
        self.is_candidate(object).then(|| {
            self.catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .is_some_and(|id| self.current.keywords.contains(&id))
        })
    }
    fn object_has_subtype_id(&self, object: &ObjectReference, subtype: SubtypeId) -> Option<bool> {
        self.has_subtype(object, subtype)
    }
    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        self.catalog
            .registries
            .subtypes
            .id_for(subtype)
            .map_or(Some(false), |id| self.has_subtype(object, id))
    }
    fn object_has_basic_land_type(
        &self,
        object: &ObjectReference,
        land_type: BasicLandType,
    ) -> Option<bool> {
        self.object_has_subtype(object, land_type.oracle_name())
    }
    fn object_counters_put(
        &self,
        object: &crate::state::ObjectReference,
        by: Option<vizier_core::PlayerId>,
        kind: Option<vizier_content_magic::CounterKind>,
    ) -> Option<bool> {
        self.raw.object_counters_put(object, by, kind)
    }
    fn resolve_card_name(&self, hash: vizier_core::Hash256) -> Option<CardNameId> {
        self.raw.resolve_card_name(hash)
    }
    fn object_has_card_name(&self, object: &ObjectReference, name: CardNameId) -> Option<bool> {
        Some(self.settled(object)?.name == name)
    }
    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.settled(object)?.controller
    }
    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.raw.object_owner(object)
    }
    fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> Option<bool> {
        Some(self.raw.players_are_opponents(left, right))
    }
    fn object_is_token(&self, object: &ObjectReference) -> Option<bool> {
        let object = self.state.objects().get(Self::live(object)?)?;
        Some(object.is_token())
    }
    fn object_is_tapped(&self, object: &ObjectReference) -> Option<bool> {
        let object = self.state.objects().get(Self::live(object)?)?;
        Some(matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped))
    }
    fn object_is_attacking(&self, object: &ObjectReference) -> Option<bool> {
        self.raw.object_is_attacking(object)
    }
    fn object_is_blocking(&self, object: &ObjectReference) -> Option<bool> {
        self.raw.object_is_blocking(object)
    }
    // Which creature blocks which is a fact of the combat, which no layer
    // changes.
    fn object_blocks(&self, blocker: &ObjectReference, attacker: &ObjectReference) -> Option<bool> {
        self.raw.object_blocks(blocker, attacker)
    }
    fn object_attacks_player(
        &self,
        object: &ObjectReference,
        defender: vizier_rules::AttackedKind,
        player: PlayerId,
    ) -> Option<bool> {
        self.raw.object_attacks_player(object, defender, player)
    }
    // No layer changes the card that represents an object or its printed
    // cost, so these read no derived value.
    fn object_has_card_property(
        &self,
        object: &ObjectReference,
        property: vizier_rules::CardProperty,
    ) -> Option<bool> {
        self.raw.object_has_card_property(object, property)
    }
    fn object_has_state(&self, object: &ObjectReference, fact: ObjectStateFact) -> Option<bool> {
        let object = Self::live(object)?;
        settled_object_state(self.state, self.catalog, self.rules, object, fact).ok()?
    }
    fn object_is_modified(&self, object: &ObjectReference) -> Option<bool> {
        if !self.is_candidate(object) {
            return None;
        }
        is_modified(
            self.state,
            self.catalog,
            self.rules,
            self.object,
            self.current,
        )
        .ok()
    }
    fn object_reference_has_counter(&self, object: &ObjectReference) -> Option<bool> {
        self.raw.object_reference_has_counter(object)
    }
    fn object_reference_counter_count(
        &self,
        object: &ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        self.raw
            .object_reference_counter_count(object, counter_kind)
    }
    fn creator_counter_count(&self, token: &ObjectReference, counter_kind: i64) -> Option<i64> {
        self.raw.creator_counter_count(token, counter_kind)
    }
    fn object_block_partners(
        &self,
        object: &ObjectReference,
        role: vizier_rules::BlockRole,
    ) -> Option<Vec<ObjectReference>> {
        self.raw.object_block_partners(object, role)
    }
    fn object_paired_partner(&self, object: &ObjectReference) -> Option<Option<ObjectReference>> {
        self.raw.object_paired_partner(object)
    }
    fn mana_sources(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.raw.mana_sources(object)
    }
    fn object_attachments(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.raw.object_attachments(object)
    }
    // What an object is attached to is a relation, which no layer changes.
    fn attached_object(
        &self,
        source: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<ObjectReference> {
        crate::game::evaluator::RuntimeQueries::attached_object(&self.raw, source)
    }
    fn chosen_quality(
        &self,
        source: &ObjectReference,
        kind: vizier_rules::EntryValueKind,
    ) -> Result<Option<ChosenQuality>, EvaluationError> {
        self.raw.chosen_quality(source, kind)
    }
    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        self.raw.object_mana_value(object)
    }
    fn object_payable_mana_cost(
        &self,
        object: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        self.raw.object_payable_mana_cost(object)
    }
    fn object_power(&self, object: &ObjectReference) -> Option<i64> {
        self.is_candidate(object)
            .then(|| self.current.power.map_or(0, vizier_core::CheckedI64::get))
    }
    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        self.is_candidate(object).then(|| {
            self.current
                .toughness
                .map_or(0, vizier_core::CheckedI64::get)
        })
    }
    fn region(&self, _: RegionKind, _: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }
    fn present_objects(&self, set: vizier_rules::PresentSet) -> Option<Vec<ObjectReference>> {
        self.raw.present_objects(set)
    }
    fn present_bound(
        &self,
        ask: u64,
        fresh: &dyn Fn() -> Result<Option<i64>, EvaluationError>,
    ) -> Result<Option<i64>, EvaluationError> {
        match self.state.objects().get(self.object) {
            Some(object) => crate::state::present_bound(self.state, object.game, ask, fresh),
            None => fresh(),
        }
    }
    fn object_shared_values(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::SharedQuality,
    ) -> Option<Vec<QualityValue>> {
        use vizier_rules::{ObjectQuality, SharedQuality};
        let current = self.settled(object)?;
        let (quality, mask) = match quality {
            SharedQuality::Of(quality) => (quality, u8::MAX),
            SharedQuality::CardTypeAmong(mask) => (ObjectQuality::CardType, mask),
        };
        Some(match quality {
            ObjectQuality::Name => vec![QualityValue::Name(current.name)],
            ObjectQuality::Color => [1, 2, 4, 8, 16]
                .into_iter()
                .filter(|bit| current.colors.bits() & bit != 0)
                .map(QualityValue::Color)
                .collect(),
            ObjectQuality::CardType => {
                let admitted: Vec<_> = RegionCardType::ALL
                    .into_iter()
                    .filter(|kind| mask & kind.runtime_bit() != 0)
                    .filter_map(|kind| self.pack.region_card_type_id(kind))
                    .collect();
                current
                    .type_line
                    .card_types
                    .iter()
                    .filter(|kind| mask == u8::MAX || admitted.contains(kind))
                    .map(|kind| QualityValue::CardType(*kind))
                    .collect()
            }
            ObjectQuality::CreatureType => self
                .pack
                .creature_types
                .iter()
                .filter(|kind| current.type_line.subtypes.contains(kind))
                .map(|kind| QualityValue::CreatureType(*kind))
                .collect(),
            ObjectQuality::ColorSet => vec![QualityValue::ColorSet(current.colors.bits())],
            ObjectQuality::CardTypeSet => {
                vec![QualityValue::card_type_set(&current.type_line.card_types)?]
            }
            ObjectQuality::CounterKind => return None,
        })
    }
    fn target_is_legal(&self, _: u32, _: &TargetRef) -> bool {
        false
    }
    fn target_owner(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn object_chosen_basic_land_type(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_characteristic_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }
    fn player_life_total(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(&self, _: PlayerId, _: BasicLandType) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        self.raw.players_in_turn_order()
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        self.raw.players_of_the_game()
    }
    fn target_controller(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn target_power(&self, _: &TargetRef) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, _: &TargetRef, _: i64) -> Option<i64> {
        None
    }
    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }
}
