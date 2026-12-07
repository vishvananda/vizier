use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::ObjectId;

use super::MagicEngine;
use super::query::RulesQuery;

pub(super) const CORE_SPELL_PROGRAM: ProgramId = ProgramId::from_index(u32::MAX);

impl MagicEngine {
    pub(super) fn spell_ability(&self, object: ObjectId) -> Option<&AbilityDefinition> {
        if self
            .card_definition(object)
            .is_some_and(|id| self.pack.split_halves(id).is_some())
        {
            return self
                .pack
                .spell_ability_definition_for_face(self.selected_spell_face(object)?);
        }
        if self.chose_adventure_face(object) {
            let face = self
                .card_definition(object)
                .and_then(|id| super::adventure_layout::spell_face(&self.pack, id))?;
            return self.pack.spell_ability_definition_for_face(face);
        }
        if super::bestow::cost_id(self, object).is_some() {
            if super::bestow::selected(self, object) || super::bestow::bestowed(&self.state, object)
            {
                let face = self
                    .state
                    .objects()
                    .get(object)?
                    .representation
                    .card_like()?
                    .face
                    .face;
                return self.pack.aura_spell_ability_of_face(face);
            }
            return None;
        }
        self.rules_query().spell_ability(object)
    }

    pub(super) fn spell_program_with_choices(
        &self,
        object: ObjectId,
        choices: &crate::state::StackChoices,
    ) -> ProgramId {
        if self
            .card_definition(object)
            .is_some_and(|id| self.pack.split_halves(id).is_some())
            && let Some(face) = self.selected_spell_face(object)
            && let Some(ability) = self.pack.spell_ability_definition_for_face(face)
        {
            return ability.primary_program().unwrap_or(CORE_SPELL_PROGRAM);
        }
        if choices.modes.first() == Some(&crate::state::ModeId(2))
            && let Some(face) = self
                .card_definition(object)
                .and_then(|id| super::adventure_layout::spell_face(&self.pack, id))
            && let Some(ability) = self.pack.spell_ability_definition_for_face(face)
        {
            return ability.primary_program().unwrap_or(CORE_SPELL_PROGRAM);
        }
        self.rules_query()
            .spell_program_with_choices(object, choices)
    }
}

impl<'a> RulesQuery<'a> {
    pub(super) fn spell_ability(&self, object: ObjectId) -> Option<&'a AbilityDefinition> {
        let value = self.object(object)?;
        let crate::state::Representation::CardLike(card) = &value.representation else {
            return None;
        };
        if self
            .pack
            .catalog()
            .face(card.face.face)?
            .bestow_cost
            .is_some()
            && card.face.cast_method != Some(super::bestow::BESTOW_CAST)
        {
            return None;
        }
        self.pack.spell_ability_definition_for_face(card.face.face)
    }

    pub(super) fn aura_spell_ability(&self, object: ObjectId) -> Option<&'a AbilityDefinition> {
        let face = self.object(object)?.representation.card_like()?.face.face;
        if self.pack.catalog().face(face)?.bestow_cost.is_some()
            && self
                .object(object)?
                .representation
                .card_like()?
                .face
                .cast_method
                != Some(super::bestow::BESTOW_CAST)
        {
            return None;
        }
        self.pack.aura_spell_ability_of_face(face)
    }

    pub(super) fn spell_program_with_choices(
        &self,
        object: ObjectId,
        choices: &crate::state::StackChoices,
    ) -> ProgramId {
        program_for_ability(self.pack, self.spell_ability(object), choices)
    }
}

impl MagicEngine {
    pub(super) fn spell_program_for_cast_subject(
        &self,
        subject: super::in_flight::InFlightSubject,
        choices: &crate::state::StackChoices,
    ) -> ProgramId {
        program_for_ability(&self.pack, self.ability_for_subject(subject), choices)
    }
}

pub(super) fn program_for_ability(
    pack: &crate::CardPack,
    ability: Option<&AbilityDefinition>,
    choices: &crate::state::StackChoices,
) -> ProgramId {
    let Some(ability) = ability else {
        return CORE_SPELL_PROGRAM;
    };
    if let Some(primary) = ability.primary_program()
        && pack.verified_program(primary).is_some_and(|(program, _)| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::Query {
                        kind: vizier_rules::QueryKind::GiftWasPromised,
                        ..
                    }
                )
            })
        })
    {
        return primary;
    }
    ability
        .mode_choice
        .as_ref()
        .zip(choices.modes.first())
        .and_then(|(choice, selected)| {
            choice
                .modes
                .iter()
                .find(|mode| mode.ordinal == selected.0)
                .map(|mode| mode.program)
        })
        .or_else(|| ability.primary_program())
        .unwrap_or(CORE_SPELL_PROGRAM)
}
