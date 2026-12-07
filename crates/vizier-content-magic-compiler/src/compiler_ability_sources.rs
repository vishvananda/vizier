//! Source obligations retained by the compiler, independent of editable output.
use crate::{CompiledAbility, CompiledToken, Diagnostic, UnsupportedReason};
use std::{collections::BTreeMap, sync::Arc};
use vizier_content_text::evidence::{RecordError, verify_records};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Carrier {
    Card(usize),
    Token(usize),
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Definitions {
    abilities: Vec<CompiledAbility>,
    tokens: Vec<CompiledToken>,
}
#[derive(Debug, PartialEq, Eq)]
enum Definition<'a> {
    Ability(&'a CompiledAbility),
    Token(&'a CompiledToken),
}
impl Definition<'_> {
    fn claimed(&self) -> bool {
        let claimed = |ability: &CompiledAbility| {
            ability.syntax_origin.is_some() || !ability.context_syntax.is_empty()
        };
        match self {
            Self::Ability(ability) => claimed(ability),
            Self::Token(token) => token.abilities.iter().any(claimed),
        }
    }
    fn ability(&self) -> Option<&CompiledAbility> {
        match self {
            Self::Ability(ability) => Some(ability),
            Self::Token(token) => token.abilities.first(),
        }
    }
}

/// Oracle results retain complete bodies, including origin-free companions and
/// generated definitions. Structured results retain no printed-source claim.
/// This cold snapshot is shared by clones and is never part of runtime packs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbilitySources(Option<Arc<Definitions>>);
impl AbilitySources {
    pub(crate) fn capture(abilities: &[CompiledAbility], tokens: &[CompiledToken]) -> Self {
        Self(Some(Arc::new(Definitions {
            abilities: abilities.to_vec(),
            tokens: tokens.to_vec(),
        })))
    }

    pub(crate) const fn structured() -> Self {
        Self(None)
    }

    pub(crate) fn validate(
        &self,
        abilities: &[CompiledAbility],
        tokens: &[CompiledToken],
    ) -> Result<(), Diagnostic> {
        let mut actual = records(abilities, tokens);
        let expected = if let Some(source) = &self.0 {
            records(&source.abilities, &source.tokens)
        } else {
            actual.retain(|_, definition| definition.claimed());
            BTreeMap::new()
        };
        verify_records(&actual, &expected).map_err(|error| {
            let key = match &error {
                RecordError::Missing(key) | RecordError::Stale(key)
                | RecordError::Unexpected(key) | RecordError::Duplicate(key) => key,
            };
            let definition = expected.get(key).or_else(|| actual.get(key))
                .expect("reported definition exists");
            let ability = definition.ability();
            Diagnostic {
                reason: UnsupportedReason::InvalidSource,
                face: ability.and_then(|a| usize::try_from(a.face_index).ok()),
                ability: ability.and_then(|a| usize::try_from(a.ordinal).ok()),
                source_start: 0,
                source_end: ability.map_or(0, |a| a.source.len()),
                detail: format!("compiled ability output differs from its retained source obligations: {error:?}"),
            }
        })
    }
}

fn records<'a>(
    abilities: &'a [CompiledAbility],
    tokens: &'a [CompiledToken],
) -> BTreeMap<Carrier, Definition<'a>> {
    abilities
        .iter()
        .enumerate()
        .map(|(index, ability)| (Carrier::Card(index), Definition::Ability(ability)))
        .chain(
            tokens
                .iter()
                .enumerate()
                .map(|(index, token)| (Carrier::Token(index), Definition::Token(token))),
        )
        .collect()
}

#[cfg(test)]
#[path = "compiler_ability_sources_tests.rs"]
mod tests;
