//! Typed definitions for abilities belonging to a created token.
//!
//! A link is keyed by the complete token definition and its ability ordinal,
//! not by the legacy declaration alone. The declaration is only the catalog
//! bridge; the node and its attributed quotation own the behavior and text.

use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::Ruleset;

use super::super::NodeAbility;
use super::super::context::Lowering;
use crate::token_key::TokenKey;
use crate::{CompiledAbility, SourceDisplay, SourceToken, TokenSpec};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TokenAbility {
    pub node: NodeAbility,
    pub display: SourceDisplay,
    /// The ordinal of the node's first definition on the token.
    pub first: usize,
    /// Which definition of the node this ordinal holds. An ability that
    /// waits for two events compiles to two definitions.
    pub index: usize,
}

/// Rule 111.10 supplies this activation even when the creating effect
/// omits the reminder text. It never inherits a creature source.
pub(super) fn artifact_activation(
    ability: &ir::Ability,
    generic: u32,
    effect: &str,
    ruleset: &Ruleset,
) -> Result<(CompiledAbility, TokenAbility), &'static str> {
    use vizier_content_magic::RulesTextToken;
    let display = SourceDisplay {
        tokens: vec![
            SourceToken::Fixed(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
                generic,
            ))),
            SourceToken::Fixed(RulesTextToken::Text(", ".into())),
            SourceToken::Fixed(RulesTextToken::TapSymbol),
            SourceToken::Fixed(RulesTextToken::Text(format!(
                ", Sacrifice this token: {effect}"
            ))),
        ],
    };
    let mut lowering = Lowering::default();
    let node = super::super::frame::lower_ability(&mut lowering, ability)
        .map_err(|_| "unsupported token ability")?;
    if !lowering.into_refusals().is_empty() {
        return Err("unsupported token ability");
    }
    let compiled = compile_node(&node, &display, 0, 0, ruleset)?;
    let [compiled] = <[CompiledAbility; 1]>::try_from(compiled)
        .map_err(|_| "token ability must have one compiled definition")?;
    let link = TokenAbility {
        node,
        display,
        first: 0,
        index: 0,
    };
    Ok((compiled, link))
}

/// The definitions of one token ability, from the token's ordinal `first`.
pub(super) fn compile_node(
    node: &NodeAbility,
    display: &SourceDisplay,
    face: usize,
    first: usize,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledAbility>, &'static str> {
    let group = u32::try_from(first).map_err(|_| "token ability ordinal")?;
    let mut compiled = super::super::compiled::compiled_ability(
        face,
        first,
        group,
        String::new(),
        display.clone(),
        node.clone(),
        ruleset,
    )
    .map_err(|_| "invalid typed token ability program")?;
    for ability in &mut compiled {
        // The token's creation text prints this keyword from the typed
        // ability, which a display template would replace.
        if ability.mechanic_id == "keyword.prowess" {
            ability.display = None;
        }
    }
    Ok(compiled)
}

#[derive(Clone, Default)]
pub(crate) struct TokenLinks(BTreeMap<(TokenKey, usize), (TokenSpec, TokenAbility)>);

impl TokenLinks {
    /// Merge successful face/ability lowerings without overwriting a different
    /// node for the same token and ordinal.
    pub(crate) fn merge(&mut self, other: Self) -> Result<(), &'static str> {
        for ((_, ordinal), (definition, ability)) in other.0 {
            self.insert(&definition, ordinal, ability)?;
        }
        Ok(())
    }

    pub(crate) fn insert(
        &mut self,
        token: &TokenSpec,
        ordinal: usize,
        ability: TokenAbility,
    ) -> Result<(), &'static str> {
        if ordinal >= token.abilities.len() {
            return Err("token ability ordinal is out of range");
        }
        let definition = crate::token_key::definition_spec(token);
        let key = (TokenKey::new(&definition), ordinal);
        if let Some((prior_definition, prior)) = self.0.get(&key) {
            if prior_definition != &definition || prior != &ability {
                return Err("conflicting token definition semantics");
            }
            return Ok(());
        }
        self.0.insert(key, (definition, ability));
        Ok(())
    }

    pub(crate) fn compile(
        &self,
        token: &TokenSpec,
        ordinal: usize,
        face: usize,
        ruleset: &Ruleset,
    ) -> Result<Option<CompiledAbility>, &'static str> {
        let definition = crate::token_key::definition_spec(token);
        let Some((stored, link)) = self.0.get(&(TokenKey::new(&definition), ordinal)) else {
            return Ok(None);
        };
        if stored != &definition {
            return Err("conflicting token definition semantics");
        }
        let compiled = compile_node(&link.node, &link.display, face, link.first, ruleset)?
            .into_iter()
            .nth(link.index)
            .ok_or("missing token ability definition")?;
        if token.abilities.get(ordinal) != Some(&compiled.ast) {
            return Err("conflicting token ability declaration");
        }
        Ok(Some(compiled))
    }
}
