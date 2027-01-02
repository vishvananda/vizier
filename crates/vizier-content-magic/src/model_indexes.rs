use super::{
    AbilityDefId, AbilityDefinition, AbilityLinkRole, AbilityOwner, CardDefId, CardNameId,
    DefinitionCatalog, FaceDefId,
};

impl DefinitionCatalog {
    pub(crate) fn validate_indexes(&self) -> Result<(), super::CatalogError> {
        self.indexes.validate(&self.cards, &self.abilities)?;
        if self.meld_pairs != crate::meld::index(self)?
            || self.specialize_families != crate::specialize::index(self)?
            || self.by_card_name_hash != crate::card_name_hash::index(&self.registries.card_names)
        {
            return Err(super::CatalogError::InvalidReference);
        }
        Ok(())
    }

    pub(crate) fn validate_ability_owners(&self) -> Result<(), super::CatalogError> {
        for ability in &self.abilities {
            if self.intrinsic_abilities(ability.owner).is_none() {
                return Err(super::CatalogError::InvalidReference);
            }
        }
        for (owner, abilities) in self
            .faces
            .iter()
            .map(|face| (AbilityOwner::Face(face.id), &face.abilities))
            .chain(
                self.tokens
                    .iter()
                    .map(|token| (AbilityOwner::Token(token.id), &token.abilities)),
            )
        {
            let mut seen = std::collections::BTreeSet::new();
            for id in abilities {
                if !seen.insert(*id)
                    || self
                        .ability(*id)
                        .is_none_or(|ability| ability.owner != owner)
                {
                    return Err(super::CatalogError::InvalidReference);
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn can_conjure_named(&self, definition: CardDefId) -> bool {
        self.indexes.can_conjure_named(definition)
    }

    #[must_use]
    pub fn id_for_name(&self, name: &str) -> Option<CardDefId> {
        let name = self.registries.card_names.id_for(name)?;
        self.indexes.definition_for_name(name)
    }

    #[must_use]
    pub fn definition_for_name(&self, name: CardNameId) -> Option<CardDefId> {
        self.indexes.definition_for_name(name)
    }

    #[must_use]
    pub fn ability_on_face(&self, face: FaceDefId, ordinal: u32) -> Option<AbilityDefId> {
        self.ability_on_owner(AbilityOwner::Face(face), ordinal)
    }

    #[must_use]
    pub fn ability_on_owner(&self, owner: AbilityOwner, ordinal: u32) -> Option<AbilityDefId> {
        self.indexes.ability_on_owner(owner, ordinal)
    }

    #[must_use]
    pub fn intrinsic_abilities(&self, owner: AbilityOwner) -> Option<&[AbilityDefId]> {
        match owner {
            AbilityOwner::Face(face) => self.face(face).map(|face| face.abilities.as_slice()),
            AbilityOwner::Token(token) => self.token(token).map(|token| token.abilities.as_slice()),
        }
    }

    /// The scheduled ability that `ability` arms. A created ability arms one
    /// of its own (rule 603.7).
    #[must_use]
    pub fn linked_ability_pair(&self, ability: AbilityDefId) -> Option<AbilityDefId> {
        let definition = self.ability(ability)?;
        let group = definition.link?.created_group()?;
        self.indexes.linked_pair(definition.owner, group)
    }

    /// Finds the member of `ability`'s link group carrying `role`.
    ///
    /// A group holds at most one [`AbilityLinkRole::Pair`] payload, so a payload
    /// that has to arm a further delayed ability names it by a distinct custom
    /// role instead of by a second link of its own. A created ability that
    /// creates abilities has a second group for them: it asks that group for
    /// what it creates, and a member of that group finds it as the reference.
    #[must_use]
    pub fn linked_ability_with_role(
        &self,
        ability: AbilityDefId,
        role: AbilityLinkRole,
    ) -> Option<AbilityDefId> {
        let definition = self.ability(ability)?;
        let link = definition.link?;
        let members = |group: u32| self.indexes.link_group(definition.owner, group);
        let find = |group: u32, wanted: &dyn Fn(super::AbilityLink) -> bool| {
            members(group).iter().copied().find(|id| {
                self.ability(*id)
                    .and_then(|candidate| candidate.link)
                    .is_some_and(wanted)
            })
        };
        if role == AbilityLinkRole::LinkedReference {
            // Most creators are printed or granted abilities, which share
            // the group of what they create.
            return find(link.group, &|candidate| candidate.role == role).or_else(|| {
                let (group, further) = link.created_creator()?;
                find(group, &|candidate| candidate.is_creator_at(further))
            });
        }
        let own = link
            .created_group()
            .filter(|group| role.is_created() && !members(*group).is_empty());
        find(own.unwrap_or(link.group), &|candidate| {
            candidate.role == role
        })
    }

    #[must_use]
    pub fn continuous_program_owner(&self, ability: AbilityDefId) -> Option<&AbilityDefinition> {
        let definition = self.ability(ability)?;
        if !definition.programs.continuous.is_empty()
            || definition.mode_choice.as_ref().is_some_and(|choice| {
                choice
                    .modes
                    .iter()
                    .any(|mode| !mode.continuous_programs.is_empty())
            })
        {
            return Some(definition);
        }
        definition
            .link
            .filter(|link| link.role == AbilityLinkRole::Pair)?;
        self.linked_ability_with_role(ability, AbilityLinkRole::LinkedReference)
            .and_then(|creator| self.ability(creator))
    }
}
