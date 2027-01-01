//! "Has all activated abilities of" a described set (rule 613.1f).
//!
//! The contribution's program selects the objects, from what layers 1 to 5
//! leave. Each gives the activated abilities that layer 6 leaves it, so a
//! card that lost its abilities gives none. An object that borrows in the
//! same way gives that and what it borrows itself. Each object is read once,
//! so the work is one derivation for each object of the collections.

use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityDefId, AbilityKind, DefinitionCatalog, LentAbilities, StaticContributionValue,
    StaticOperation,
};
use vizier_core::ObjectId;

use super::permanent_set::derive_lent;
use super::static_matching::{LayersRead, MatchingScope};
use super::{
    CharacteristicError, CharacteristicQuery, CharacteristicRules, CurrentCharacteristics,
    MagicState, matching_static_contributions_for_scope,
};
use crate::state::{ObjectReference, StaticContributionSourceScope};

pub(super) fn apply(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    value: Option<StaticContributionValue>,
    limit: (bool, LentAbilities),
) -> Result<bool, CharacteristicError> {
    let value = value.ok_or(CharacteristicError::UnknownEffectOperation)?;
    let mut gained = Vec::new();
    lenders(
        query,
        object,
        (source, value, limit),
        |(except_mana, kinds), theirs| {
            let StaticOperation::GrantActivatedAbilitiesFromSet {
                lent: their_kinds,
                except_mana: theirs,
                ..
            } = theirs
            else {
                return None;
            };
            // What one borrower leaves out does not come through it.
            Some((except_mana || *theirs, kinds.through(*their_kinds)))
        },
        |limit, _, lender| lendable(query.catalog, &lender.abilities, limit, &mut gained),
    )?;
    let changed = !gained.is_empty();
    current.abilities.extend(gained);
    current.abilities.sort_unstable();
    Ok(changed)
}

/// Reads each object of a borrowed collection once. `onward` takes a
/// lender's own borrowing contribution of the same kind, so that the lender
/// gives what it borrows too: two borrowers that read each other end (rule
/// 613.8b). `take` reads what a lender has without that.
pub(super) fn lenders<T: Copy>(
    query: &CharacteristicQuery<'_>,
    borrower: ObjectId,
    first: (ObjectId, StaticContributionValue, T),
    onward: impl Fn(T, &StaticOperation) -> Option<T>,
    mut take: impl FnMut(T, ObjectId, &CurrentCharacteristics) -> Result<(), CharacteristicError>,
) -> Result<(), CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    let mut read = BTreeSet::from([borrower]);
    let mut pending = vec![first];
    while let Some((source, value, limit)) = pending.pop() {
        let donors = rules
            .rule_host()
            .ok_or(CharacteristicError::ConditionProgram)?
            .guard_objects(state, rules, source, value.program, value.register, false)?;
        for donor in donors {
            let ObjectReference::Live(donor) = donor else {
                continue;
            };
            if !read.insert(donor) {
                continue;
            }
            let lent = derive_lent(state, catalog, rules, donor)?;
            take(limit, donor, &lent)?;
            let theirs = matching_static_contributions_for_scope(
                state,
                catalog,
                rules,
                donor,
                &lent,
                MatchingScope {
                    sources: StaticContributionSourceScope::BeforePowerToughness,
                    include_retained: true,
                    granted: true,
                    defer_keywords: false,
                    layers: LayersRead::Any,
                },
            )?;
            pending.extend(theirs.iter().filter_map(|other| {
                // A borrower that lost its ability borrows nothing.
                if other.source == donor && !lent.abilities.contains(&other.source_ability) {
                    return None;
                }
                let limit = onward(limit, &other.operation)?;
                Some((other.source, other.value?, limit))
            }));
        }
    }
    Ok(())
}

/// The abilities that the once-each-turn collections of `source` give, each
/// with the object that lends it: each use is of one lent ability (rule
/// 602.5b).
pub fn lent_once(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<Vec<(AbilityDefId, ObjectReference)>, CharacteristicError> {
    let query = CharacteristicQuery::reference(state, catalog, rules);
    let own = derive_lent(state, catalog, rules, source)?;
    let contributions = matching_static_contributions_for_scope(
        state,
        catalog,
        rules,
        source,
        &own,
        MatchingScope {
            sources: StaticContributionSourceScope::BeforePowerToughness,
            include_retained: true,
            granted: true,
            defer_keywords: false,
            layers: LayersRead::Any,
        },
    )?;
    let mut lent = Vec::new();
    for contribution in contributions {
        let StaticOperation::GrantActivatedAbilitiesFromSet {
            once_each_turn: true,
            except_mana,
            ..
        } = contribution.operation
        else {
            continue;
        };
        let Some(value) = contribution.value else {
            return Err(CharacteristicError::UnknownEffectOperation);
        };
        let mut gained = Vec::new();
        lenders(
            &query,
            source,
            (contribution.source, value, except_mana),
            |_, _| None,
            |except_mana, donor, theirs| {
                gained.clear();
                let limit = (except_mana, LentAbilities::Activated);
                lendable(catalog, &theirs.abilities, limit, &mut gained)?;
                lent.extend(gained.iter().map(|id| (*id, ObjectReference::Live(donor))));
                Ok(())
            },
        )?;
    }
    lent.sort_unstable();
    Ok(lent)
}

/// Snapshot every instance, including mana abilities, from the donor’s
/// current characteristics. Subsequent changes to it do not change a grant.
///
/// # Errors
/// Fails if a current ability has no definition in this catalog.
pub fn snapshot_activated_abilities(
    catalog: &DefinitionCatalog,
    donor: &CurrentCharacteristics,
) -> Result<Vec<AbilityDefId>, CharacteristicError> {
    let mut abilities = Vec::new();
    lendable(
        catalog,
        &donor.abilities,
        (false, LentAbilities::Activated),
        &mut abilities,
    )?;
    Ok(abilities)
}

fn lendable(
    catalog: &DefinitionCatalog,
    abilities: &[AbilityDefId],
    (except_mana, kinds): (bool, LentAbilities),
    gained: &mut Vec<AbilityDefId>,
) -> Result<(), CharacteristicError> {
    for id in abilities {
        let ability = catalog
            .ability(*id)
            .ok_or(CharacteristicError::UnknownAbility)?;
        let activation = ability.activation.as_ref();
        let lent = match ability.kind {
            AbilityKind::Activated => {
                let mana = activation.is_some_and(|activation| activation.is_mana_ability);
                let loyalty =
                    activation.is_some_and(|activation| activation.loyalty_cost.is_some());
                (kinds != LentAbilities::Loyalty || loyalty) && !(except_mana && mana)
            }
            AbilityKind::Triggered => kinds == LentAbilities::ActivatedAndTriggered,
            AbilityKind::Spell | AbilityKind::Static => false,
        };
        if lent {
            gained.push(*id);
        }
    }
    Ok(())
}
