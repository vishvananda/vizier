//! What a pack can say about a token definition.
//!
//! A token is a permanent the rules read like any other, but it has no
//! [`CardDefId`](vizier_content_magic::CardDefId), so anything that reached a
//! card's characteristics through one could not reach a token's at all. The
//! combat analysis did exactly that and rejected an observation for holding
//! a token; these are the way in it needed.

use crate::CardPack;

impl CardPack {
    /// A card definition's printed mana value, with `X` read as zero.
    ///
    /// The mana value a cast computes depends on the choices made for it;
    /// this is the printed one, which is what a decklist has to be read by
    /// because a decklist is not a cast.
    #[must_use]
    pub fn definition_mana_value(&self, id: vizier_content_magic::CardDefId) -> Option<i64> {
        let face = self.default_face(id)?;
        self.catalog().face_mana_value(face.id, 0)
    }

    /// Whether a token definition is a creature.
    ///
    /// A token is a permanent the rules read like any other, and an analysis
    /// that has to answer "can this block" needs the same two facts from it
    /// as from a printed card. It has no [`CardDefId`], so it needs its own
    /// way in rather than being turned away at the door.
    #[must_use]
    pub fn token_is_creature(&self, id: vizier_content_magic::TokenDefId) -> bool {
        self.catalog()
            .token(id)
            .zip(self.creature_type())
            .is_some_and(|(token, creature)| token.type_line.card_types.contains(&creature))
    }

    /// Whether a token definition carries a keyword.
    #[must_use]
    pub fn token_has_keyword_id(
        &self,
        id: vizier_content_magic::TokenDefId,
        keyword: vizier_content_magic::KeywordAbilityId,
    ) -> bool {
        self.catalog()
            .token(id)
            .is_some_and(|token| token.keywords.contains(&keyword))
    }

    /// The pack's identifier for a keyword by name, for a caller that has to
    /// ask the same keyword of several definitions.
    #[must_use]
    pub fn keyword_id(&self, keyword: &str) -> Option<vizier_content_magic::KeywordAbilityId> {
        self.catalog().registries.keywords.id_for(keyword)
    }

    /// Whether the pack defines this token at all, which is the token's half
    /// of the check an observation makes on a card.
    #[must_use]
    pub fn has_token(&self, id: vizier_content_magic::TokenDefId) -> bool {
        self.catalog().token(id).is_some()
    }
}
