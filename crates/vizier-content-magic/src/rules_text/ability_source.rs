//! Borrowed presentation inputs from either kind of ability-template owner.

use crate::{AbilityDefId, AbilityOwner, CardNameId, DefinitionCatalog, TypeLine};

#[derive(Clone, Copy)]
pub(crate) struct AbilitySource<'a> {
    pub id: AbilityOwner,
    pub name: CardNameId,
    pub card_name: CardNameId,
    pub type_line: &'a TypeLine,
    pub abilities: &'a [AbilityDefId],
    pub render_budget: Option<&'a std::cell::Cell<usize>>,
    pub token_depth: u8,
}

impl<'a> AbilitySource<'a> {
    pub fn new(catalog: &'a DefinitionCatalog, owner: AbilityOwner) -> Option<Self> {
        match owner {
            AbilityOwner::Face(id) => {
                let face = catalog.face(id)?;
                let card = catalog.card(face.card)?;
                Some(Self {
                    id: owner,
                    name: face.name,
                    card_name: card.name,
                    type_line: &face.type_line,
                    abilities: &face.abilities,
                    render_budget: None,
                    token_depth: 0,
                })
            }
            AbilityOwner::Token(id) => {
                let token = catalog.token(id)?;
                Some(Self {
                    id: owner,
                    name: token.name,
                    card_name: token.name,
                    type_line: &token.type_line,
                    abilities: &token.abilities,
                    render_budget: None,
                    token_depth: 0,
                })
            }
        }
    }
}
