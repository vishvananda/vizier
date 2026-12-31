use std::borrow::Cow;
use vizier_content_magic::{AbilityDefinition, ProgramId};
use vizier_core::ObjectId;

use super::MagicEngine;
use super::query::RulesQuery;

pub(super) const CORE_SPELL_PROGRAM: ProgramId = ProgramId::from_index(u32::MAX);

impl MagicEngine {
    pub(super) fn spell_ability(&self, object: ObjectId) -> Option<&AbilityDefinition> {
        let value = self.state.objects().get(object)?;
        let crate::state::Representation::CardLike(card) = &value.representation else {
            return None;
        };
        let info = self.pack.face_spell_info(card.face.face)?;
        let same_card_or_none = card.copy.is_none()
            && match card.card_definition() {
                Some(def) => def == info.card,
                None => true,
            };
        if same_card_or_none && !info.is_split && !info.has_adventure && !info.has_bestow {
            return info
                .spell_ability
                .and_then(|id| self.pack.catalog().ability(id));
        }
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
        if info.has_bestow && super::bestow::cost_id(self, object).is_some() {
            if super::bestow::selected(self, object) || super::bestow::bestowed(&self.state, object)
            {
                return self.pack.aura_spell_ability_of_face(card.face.face);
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
    /// The ability as which a spell on the stack resolves. A form of a casting
    /// branch that chooses an object as it resolves has its own choice.
    pub(super) fn resolving_spell_ability(
        &self,
        object: ObjectId,
    ) -> Option<Cow<'a, AbilityDefinition>> {
        let ability = self.spell_ability(object)?;
        let form =
            self.stack_spell(object)
                .and_then(|spell| match spell.choices.modes.as_slice() {
                    [mode] => vizier_content_magic::casting_form_ability(
                        self.pack.catalog(),
                        ability,
                        mode.0,
                    ),
                    _ => None,
                });
        Some(form.map_or(Cow::Borrowed(ability), Cow::Owned))
    }

    pub(super) fn spell_ability(&self, object: ObjectId) -> Option<&'a AbilityDefinition> {
        let value = self.object(object)?;
        let crate::state::Representation::CardLike(card) = &value.representation else {
            return None;
        };
        let info = self.pack.face_spell_info(card.face.face)?;
        if info.has_bestow && card.face.cast_method != Some(super::bestow::BESTOW_CAST) {
            return None;
        }
        info.spell_ability
            .and_then(|id| self.pack.catalog().ability(id))
    }

    /// The enchant ability of an Aura. A copy and a token have the abilities
    /// that they copy or were created with, not those of a printed face.
    pub(super) fn aura_spell_ability(&self, object: ObjectId) -> Option<&'a AbilityDefinition> {
        let card = self.object(object)?.representation.card_like()?;
        let catalog = self.pack.catalog();
        if let Some(copy) = &card.copy {
            return self.enchant_ability_among(&copy.copiable.abilities);
        }
        if let crate::state::CardSubstrate::Token { definition, .. } = &card.substrate {
            return self.enchant_ability_among(&catalog.token(*definition)?.abilities);
        }
        let face = catalog.face(card.face.face)?;
        if face.bestow_cost.is_some() && card.face.cast_method != Some(super::bestow::BESTOW_CAST) {
            return None;
        }
        self.enchant_ability_among(&face.abilities)
    }

    pub(super) fn enchant_ability_among(
        &self,
        abilities: &[vizier_content_magic::AbilityDefId],
    ) -> Option<&'a AbilityDefinition> {
        abilities
            .iter()
            .filter_map(|id| self.pack.catalog().ability(*id))
            .find(|ability| {
                ability.kind == vizier_content_magic::AbilityKind::Spell
                    && ability
                        .traits
                        .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
                    && ability.targets.len() == 1
            })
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
