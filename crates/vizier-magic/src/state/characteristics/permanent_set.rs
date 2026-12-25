use std::sync::Arc;

use vizier_content_magic::{AbilityDefId, CardNameId, ColorSet, DefinitionCatalog, TypeLine};
use vizier_core::{ObjectId, PlayerId};

use super::{
    CharacteristicEffectApplication, CharacteristicError, CharacteristicRules,
    CurrentCharacteristics, MagicState, base_characteristics, layer_order, static_contribution,
};
use crate::state::{ContinuousLayer, PowerToughnessLayer};

/// Earlier-layer facts available to permanent-set predicates.
///
/// Deliberately excludes power/toughness and other derived numeric values so a
/// predicate cannot accidentally consume a partially derived result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PermanentSetCharacteristics {
    pub name: CardNameId,
    pub colors: ColorSet,
    pub type_line: TypeLine,
    pub abilities: vizier_content_magic::TypeList<AbilityDefId>,
    pub controller: Option<PlayerId>,
    /// Layer 6 is complete only from [`derive_before_power_toughness`].
    pub keywords: vizier_content_magic::TypeList<vizier_content_magic::KeywordAbilityId>,
}

/// Reads characteristics used by permanent-set predicates before layer 7.
///
/// This includes current control, text, type, and color effects, and static
/// contributions through the ability phase. It never evaluates a conditional
/// power/toughness contribution while asking for that contribution's inputs.
pub(crate) fn derive_before_power_toughness(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<PermanentSetCharacteristics, CharacteristicError> {
    super::memo::derived_before_power_toughness(state, object_id, || {
        derive_before_power_toughness_fresh(state, catalog, rules, object_id)
    })
}

fn derive_before_power_toughness_fresh(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<PermanentSetCharacteristics, CharacteristicError> {
    let current = derive_early_characteristics(
        state,
        catalog,
        rules,
        object_id,
        StaticBoundary::BeforePowerToughness,
    )?;
    Ok(PermanentSetCharacteristics {
        name: current.name,
        colors: current.colors,
        type_line: current.type_line,
        abilities: current.abilities,
        controller: current.controller,
        keywords: current.keywords,
    })
}

/// Permanent-set conditions observe layers 1–5. Evaluating conditional layer-6
/// grants while counting their own inputs would recursively evaluate the condition.
pub(crate) fn derive_before_abilities(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<PermanentSetCharacteristics, CharacteristicError> {
    let current = derive_early_characteristics(
        state,
        catalog,
        rules,
        object_id,
        StaticBoundary::BeforeAbilities,
    )?;
    Ok(PermanentSetCharacteristics {
        name: current.name,
        colors: current.colors,
        type_line: current.type_line,
        abilities: current.abilities,
        controller: current.controller,
        keywords: current.keywords,
    })
}

/// What a static ability's guard program can read of an object: layers 1 to 5
/// (rule 613.1). The keywords, abilities, power and toughness that later
/// layers set are cleared, so the program cannot read a partial result.
pub(crate) fn derive_for_guard(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<Arc<CurrentCharacteristics>, CharacteristicError> {
    super::memo::before_abilities(state, object_id, || {
        let mut current = derive_early_characteristics(
            state,
            catalog,
            rules,
            object_id,
            StaticBoundary::BeforeAbilities,
        )?;
        current.keywords.clear();
        current.abilities.clear();
        current.power = None;
        current.toughness = None;
        Ok(current)
    })
}

pub(crate) fn derive_before_power_toughness_without_static(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<Arc<CurrentCharacteristics>, CharacteristicError> {
    super::memo::early_without_static(state, object_id, || {
        derive_early_characteristics(
            state,
            catalog,
            rules,
            object_id,
            StaticBoundary::WithoutStatic,
        )
    })
}

#[derive(Clone, Copy)]
enum StaticBoundary {
    WithoutStatic,
    BeforeAbilities,
    BeforePowerToughness,
    Lent,
}

/// What `object_id` lends to a borrower of its abilities or keywords: what
/// layers 1 to 6 leave of it, without what it borrows itself. The borrower
/// follows each borrowed collection itself, so no derivation returns to the
/// one that asks.
pub(super) fn derive_lent(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    derive_early_characteristics(state, catalog, rules, object_id, StaticBoundary::Lent)
}

fn derive_early_characteristics(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object_id: ObjectId,
    static_boundary: StaticBoundary,
) -> Result<CurrentCharacteristics, CharacteristicError> {
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_characteristic_derivation();
    let object = state
        .objects()
        .get(object_id)
        .ok_or(CharacteristicError::UnknownObject)?;
    // The source of an emblem's static ability has only its abilities, and no
    // effect changes them (rules 114.3 and 114.5).
    if let Some(metadata) = crate::state::emblem::retained_metadata(catalog, object) {
        return Ok(metadata);
    }
    let mut current = base_characteristics(object, catalog, rules)?;
    super::defined_choices::apply(state, object_id, catalog, rules, &mut current)?;
    super::bestow::apply(state, object_id, catalog, &mut current);
    super::impending::apply(state, object_id, catalog, &mut current);
    super::reconfigure::apply(state, object_id, catalog, &mut current);
    let effects = layer_order::ordered_applicable_effects(state, object_id)?;
    let application = CharacteristicEffectApplication {
        state,
        catalog,
        rules,
        object: object_id,
    };
    let boundary = ContinuousLayer::PowerToughness(PowerToughnessLayer::CharacteristicDefining);
    match static_boundary {
        StaticBoundary::WithoutStatic => {
            application.apply_before_layer(&effects, &mut current, boundary)?;
        }
        StaticBoundary::BeforeAbilities
        | StaticBoundary::BeforePowerToughness
        | StaticBoundary::Lent => {
            application.apply_before_layer_with_statics_deferred(
                &effects,
                &mut current,
                boundary,
            )?;
            let query = &mut super::CharacteristicQuery::reference(state, catalog, rules);
            query.lending = matches!(static_boundary, StaticBoundary::Lent);
            if matches!(static_boundary, StaticBoundary::BeforeAbilities) {
                static_contribution::apply_before_abilities(
                    query,
                    object_id,
                    &mut current,
                    &effects,
                )?;
            } else {
                static_contribution::apply_earlier(query, object_id, &mut current, &effects, true)?;
            }
        }
    }
    Ok(current)
}
