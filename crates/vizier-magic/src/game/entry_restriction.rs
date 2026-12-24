use vizier_content_magic::{
    FaceDefId, PermanentType, RegionCardType, StaticRestriction, Supertype, TypeLine,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ObjectPredicate, ProhibitedAct};

use super::{EngineFault, query::RulesQuery};
use crate::state::CopyState;

#[cfg(test)]
#[path = "entry_restriction_opponent_tests.rs"]
pub(super) mod opponent_tests;
#[cfg(test)]
#[path = "entry_restriction_root_maze_tests.rs"]
pub(super) mod root_maze_tests;

impl RulesQuery<'_> {
    pub(super) fn lands_can_enter_battlefield(&self) -> Result<bool, EngineFault> {
        Ok(!self.has_live_static_restriction(&StaticRestriction::LandsCantEnterBattlefield)?)
    }

    pub(super) fn battlefield_entry_prohibited(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        face: Option<FaceDefId>,
    ) -> Result<bool, EngineFault> {
        if self.lands_can_enter_battlefield()? {
            return Ok(false);
        }
        let Some(land) = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(PermanentType::Land.oracle_name())
        else {
            return Ok(false);
        };
        Ok(self
            .prospective_permanent_types(object, controller, entering_copy, face)?
            .card_types
            .contains(&land))
    }

    pub(super) fn permanent_types_enter_tapped(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
    ) -> Result<bool, EngineFault> {
        self.permanent_types_enter_tapped_selected_face(object, controller, entering_copy, None)
    }

    pub(super) fn permanent_types_enter_tapped_selected_face(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        selected_face: Option<vizier_content_magic::FaceDefId>,
    ) -> Result<bool, EngineFault> {
        self.permanent_types_enter_tapped_with_types(controller, || {
            self.prospective_permanent_types(object, controller, entering_copy, selected_face)
        })
    }

    pub(super) fn permanent_types_enter_tapped_with_types(
        &self,
        controller: PlayerId,
        types: impl Fn() -> Result<TypeLine, EngineFault>,
    ) -> Result<bool, EngineFault> {
        let restrictions = self.live_static_restrictions()?;
        let mut prospective = None;
        for live in restrictions.iter() {
            if live.restriction == StaticRestriction::PermanentsEnterTapped {
                return Ok(true);
            }
            if let StaticRestriction::Prohibition {
                act:
                    act @ (ProhibitedAct::EntersUntapped | ProhibitedAct::EntersUntappedUnderOpponent),
                predicate,
                words,
            } = &live.restriction
            {
                if *act == ProhibitedAct::EntersUntappedUnderOpponent
                    && !self.opponent_of_rule(live.fixed_player, live.source, controller)?
                {
                    continue;
                }
                let Some(predicate) = predicate else {
                    return Ok(true);
                };
                let line = if let Some(line) = &prospective {
                    line
                } else {
                    prospective.insert(types()?)
                };
                if self.type_line_satisfies(line, predicate, words)? {
                    return Ok(true);
                }
                continue;
            }
            let (permanent_types, opponents_only) = match &live.restriction {
                StaticRestriction::OpponentsPermanentTypesEnterTapped { permanent_types } => {
                    (permanent_types, true)
                }
                StaticRestriction::PermanentTypesEnterTapped { permanent_types } => {
                    (permanent_types, false)
                }
                _ => continue,
            };
            if opponents_only
                && !self.opponent_of_rule(live.fixed_player, live.source, controller)?
            {
                continue;
            }
            let line = if let Some(line) = &prospective {
                line
            } else {
                prospective.insert(types()?)
            };
            let type_registry = &self.pack.catalog().registries.card_types;
            if permanent_types.iter().any(|permanent_type| {
                type_registry
                    .id_for(permanent_type.oracle_name())
                    .is_some_and(|id| line.card_types.contains(&id))
            }) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether `player` is an opponent of the player that a rule means by
    /// "you": the player that a resolution fixed, or else the controller of
    /// the rule's source.
    fn opponent_of_rule(
        &self,
        fixed: Option<PlayerId>,
        source: ObjectId,
        player: PlayerId,
    ) -> Result<bool, EngineFault> {
        let you = match fixed {
            Some(you) => Some(you),
            None => self
                .current_controller(source)
                .map_err(|_| EngineFault::Characteristics)?,
        };
        Ok(you.is_some_and(|you| you != player))
    }

    /// The type line atoms of an entry prohibition. The verifier and the
    /// decoder admit no other atom.
    fn type_line_satisfies(
        &self,
        line: &TypeLine,
        predicate: &ObjectPredicate,
        words: &[String],
    ) -> Result<bool, EngineFault> {
        let registries = &self.pack.catalog().registries;
        Ok(match predicate {
            ObjectPredicate::All(members) => {
                for member in members {
                    if !self.type_line_satisfies(line, member, words)? {
                        return Ok(false);
                    }
                }
                true
            }
            ObjectPredicate::Any(members) => {
                for member in members {
                    if self.type_line_satisfies(line, member, words)? {
                        return Ok(true);
                    }
                }
                false
            }
            ObjectPredicate::Not(member) => !self.type_line_satisfies(line, member, words)?,
            ObjectPredicate::CardTypes(mask) => RegionCardType::ALL
                .into_iter()
                .filter(|kind| kind.runtime_bit() & mask != 0)
                .filter_map(|kind| self.pack.region_card_type_id(kind))
                .any(|id| line.card_types.contains(&id)),
            ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag)
                .ok_or(EngineFault::AbilityDefinition)
                .map(|supertype| {
                    registries
                        .supertypes
                        .id_for(supertype.oracle_name())
                        .is_some_and(|id| line.supertypes.contains(&id))
                })?,
            ObjectPredicate::Subtype(input) => words
                .get(usize::from(*input))
                .ok_or(EngineFault::AbilityDefinition)
                .map(|word| {
                    registries
                        .subtypes
                        .id_for(word)
                        .is_some_and(|id| line.subtypes.contains(&id))
                })?,
            ObjectPredicate::Colors(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::Token
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::Compare { .. }
            | ObjectPredicate::CompareInput { .. }
            | ObjectPredicate::ControlledBy(_)
            | ObjectPredicate::ControlledByOpponentOf(_)
            | ObjectPredicate::OwnedBy(_)
            | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::Modified
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::Tapped
            | ObjectPredicate::Attacking
            | ObjectPredicate::Blocking
            | ObjectPredicate::State(_)
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::HasColorInput(_)
            | ObjectPredicate::CardProperty(_)
            | ObjectPredicate::HasCardNameInput(_)
            | ObjectPredicate::AttachedTo(_)
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::AttackingPlayer { .. }
            | ObjectPredicate::InSet { .. }
            | ObjectPredicate::AttachedToPlayer { .. }
            | ObjectPredicate::HasAttached(_)
            | ObjectPredicate::InBlockWith { .. }
            | ObjectPredicate::PairedWith(_)
            | ObjectPredicate::TargetsPermanent(_)
            | ObjectPredicate::TargetsPlayer(_)
            | ObjectPredicate::OnStack(_)
            | ObjectPredicate::AbilityOf(_)
            | ObjectPredicate::Shares { .. }
            | ObjectPredicate::CastFrom { .. }
            | ObjectPredicate::BlockRelation { .. }
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::DamagedThisTurnBy(_)
            | ObjectPredicate::DamagedPlayerThisTurn(_)
            | ObjectPredicate::NonManaActivatedAbility
            | ObjectPredicate::HasBasicLandType
            | ObjectPredicate::ManaSpentFrom { .. } => {
                return Err(EngineFault::AbilityDefinition);
            }
        })
    }
}
