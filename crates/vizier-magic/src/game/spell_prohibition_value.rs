//! Check bounded prohibitions against the spell's chosen face and printed value.
use crate::game::{EngineFault, MagicEngine};
use crate::state::{ObjectRole, VariableId, ZoneChangeRequest, ZoneDestination};
use vizier_content_magic::{CardDefId, ManaSymbol, StaticRestriction};
use vizier_core::PlayerId;

impl MagicEngine {
    pub(in crate::game) fn bounded_opponent_spell_allowed(
        &self,
        caster: PlayerId,
        definition: CardDefId,
    ) -> Result<bool, EngineFault> {
        let catalog = self.pack.catalog();
        let card = catalog
            .card(definition)
            .ok_or(EngineFault::Characteristics)?;
        // Face and X selection precede the definitive permission check. A
        // variable spell can have a legal value even when X=0 would be refused.
        for face in &card.faces {
            let face = catalog.face(*face).ok_or(EngineFault::Characteristics)?;
            let cost = catalog
                .cost(face.mana_cost)
                .ok_or(EngineFault::Characteristics)?;
            if cost.symbols.contains(&ManaSymbol::Variable)
                || self.bounded_spell_value_allowed(
                    caster,
                    catalog
                        .cost_mana_value(face.mana_cost, 0)
                        .ok_or(EngineFault::Characteristics)?,
                )?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(in crate::game) fn bounded_cast_choice_allowed(
        &self,
        caster: PlayerId,
        subject: crate::game::in_flight::InFlightSubject,
        choices: &crate::state::StackChoices,
    ) -> Result<bool, EngineFault> {
        use crate::game::in_flight::InFlightSubject;
        let card = self
            .card_definition(subject.object())
            .ok_or(EngineFault::SpellDefinition)?;
        let face = if matches!(subject, InFlightSubject::CastBack(_)) {
            self.pack.cast_back_face(card)
        } else if self.chose_adventure_face(subject.object()) {
            crate::game::adventure_layout::spell_face(&self.pack, card)
        } else {
            self.selected_spell_face(subject.object())
        }
        .ok_or(EngineFault::SpellDefinition)?;
        let x = choices
            .variables
            .get(&VariableId(0))
            .map_or(0, |value| value.get());
        let value = self
            .pack
            .catalog()
            .face_mana_value(face, x)
            .ok_or(EngineFault::Characteristics)?;
        Ok(self.bounded_spell_value_allowed(caster, value)?
            && self.described_face_allowed(caster, face, x, subject.object())?)
    }

    pub(in crate::game) fn bounded_spell_request_allowed(
        &self,
        caster: PlayerId,
        request: &ZoneChangeRequest,
    ) -> Result<bool, EngineFault> {
        let ZoneDestination::Move {
            role, face, copy, ..
        } = &request.destination
        else {
            return Err(EngineFault::SpellDefinition);
        };
        let ObjectRole::Spell(spell) = role.as_ref() else {
            return Err(EngineFault::SpellDefinition);
        };
        let x = spell
            .cost
            .chosen_variables
            .get(&VariableId(0))
            .map_or(0, |value| value.get());
        let catalog = self.pack.catalog();
        let (value, described) = if request.face_down.is_some_and(|value| value.is_some()) {
            (
                0,
                self.described_face_down_allowed(caster, Some(request.object))?,
            )
        } else if let Some(copy) = copy {
            let value = copy
                .copiable
                .mana_cost
                .map_or(Some(0), |cost| catalog.cost_mana_value(cost, x))
                .ok_or(EngineFault::Characteristics)?;
            (
                value,
                self.described_copy_allowed(caster, &copy.copiable, value, request.object)?,
            )
        } else {
            let face = request
                .chosen_split_face
                .or(request.face)
                .or(*face)
                .or_else(|| {
                    self.card_definition(request.object)
                        .and_then(|card| catalog.card(card).map(|card| card.default_face))
                })
                .ok_or(EngineFault::SpellDefinition)?;
            let value = catalog
                .face_mana_value(face, x)
                .ok_or(EngineFault::Characteristics)?;
            (
                value,
                self.described_face_allowed(caster, face, x, request.object)?,
            )
        };
        Ok(described && self.bounded_spell_value_allowed(caster, value)?)
    }

    pub(in crate::game) fn bounded_spell_value_allowed(
        &self,
        caster: PlayerId,
        value: i64,
    ) -> Result<bool, EngineFault> {
        let query = self.rules_query();
        Ok(!self.live_static_restrictions()?.iter().any(|live| {
            matches!(live.restriction, StaticRestriction::OpponentsCantCastSpellsWithManaValueAtMost { maximum } if value <= i64::from(maximum))
                && live.you(query).is_some_and(|you| query.players_are_opponents(you, caster))
        }))
    }
}

impl MagicEngine {
    pub(in crate::game) fn bounded_spell_request_refusal(
        &self,
        caster: PlayerId,
        request: &ZoneChangeRequest,
    ) -> Option<crate::game::MagicOutcome> {
        match self.bounded_spell_request_allowed(caster, request) {
            Ok(true) => None,
            Ok(false) => Some(crate::game::command::rejected(
                crate::game::CommandRejection::CastTimingRestriction,
            )),
            Err(error) => Some(crate::game::command::faulted(error)),
        }
    }
}
