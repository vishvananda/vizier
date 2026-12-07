//! Bind prospective count operands to the shared verified counter program.

use crate::{
    CatalogError, CompiledAbility, CounterKind, EffectSpec, NumberExpr, SemanticRegistries,
    SubtypeId,
};
use vizier_content_magic::entry_counter_quantity::{self, EntryCounterQuantity, EntryCounterQuery};
use vizier_rules::Program;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryCounterAmount {
    Expression(NumberExpr),
    Counted {
        count: EntryCounterCountSpec,
        offset: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryCounterCountSpec {
    Creatures,
    Subtype(String),
    CreaturesWithCounter(CounterKind),
    CreaturesDiedThisTurn,
}

pub(super) fn lower(counter: CounterKind, count: &EntryCounterCountSpec, offset: u32) -> Program {
    let query = match count {
        EntryCounterCountSpec::Creatures => EntryCounterQuery::Creatures,
        EntryCounterCountSpec::Subtype(_) => EntryCounterQuery::Subtype(SubtypeId::from_index(0)),
        EntryCounterCountSpec::CreaturesWithCounter(counter) => {
            EntryCounterQuery::CreaturesWithCounter(*counter)
        }
        EntryCounterCountSpec::CreaturesDiedThisTurn => EntryCounterQuery::CreaturesDiedThisTurn,
    };
    entry_counter_quantity::program(EntryCounterQuantity {
        counter,
        query,
        offset,
    })
}

pub(super) fn registered_ability<'a>(
    ability: &'a CompiledAbility,
    registries: &SemanticRegistries,
) -> Result<std::borrow::Cow<'a, CompiledAbility>, CatalogError> {
    let [
        EffectSpec::EntersWithCounters {
            counter,
            count:
                EntryCounterAmount::Counted {
                    count: EntryCounterCountSpec::Subtype(subtype),
                    offset,
                },
        },
    ] = ability.spec.effects.as_slice()
    else {
        return Ok(std::borrow::Cow::Borrowed(ability));
    };
    let subtype = registries
        .subtypes
        .id_for(subtype)
        .ok_or(CatalogError::MissingSemantic)?;
    let mut bound = ability.clone();
    bound.program = entry_counter_quantity::program(EntryCounterQuantity {
        counter: *counter,
        query: EntryCounterQuery::Subtype(subtype),
        offset: *offset,
    });
    Ok(std::borrow::Cow::Owned(bound))
}
