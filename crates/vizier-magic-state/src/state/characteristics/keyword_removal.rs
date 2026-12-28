//! Timestamp ordering for global static keyword removal in canonical derivation.
use crate::state::{
    CharacteristicRules, ContinuousLayer, CurrentCharacteristics, MagicState, ObjectRole,
    Timestamp, TypedValue, ZoneKind,
};
use std::collections::BTreeMap;
use vizier_content_magic::{
    AbilityKind, AbilityZone, DefinitionCatalog, GrantedKeyword, KeywordAbilityId,
    decode_static_global_keyword_removal,
};
use vizier_core::ObjectId;

#[path = "keyword_removal_selected.rs"]
mod selected;
/// Applies "all creatures lose <keyword>" in layer-6 timestamp order: the
/// keyword survives when a grant that started later than every active removal
/// still applies to this object.
pub(super) fn apply(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    effects: &[super::layer_order::ApplicableEffectPart<'_>],
) {
    if current.keywords.is_empty() {
        return;
    }
    let is_creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| current.type_line.card_types.contains(&creature));
    let mut removals = BTreeMap::<KeywordAbilityId, Timestamp>::new();
    let mut grants = BTreeMap::<KeywordAbilityId, Timestamp>::new();
    collect_global_keyword_changes(
        &super::CharacteristicQuery::reference(state, catalog, rules),
        object,
        current,
        is_creature,
        &mut removals,
        &mut grants,
    );
    if let Some(timestamp) = super::rules_grants::riot_timestamp(state, object)
        && let Some(haste) = catalog.registries.keywords.id_for("Haste")
    {
        grants
            .entry(haste)
            .and_modify(|old| *old = (*old).max(timestamp))
            .or_insert(timestamp);
    }
    if removals.is_empty() {
        return;
    }
    if let Some(stamps) = state
        .objects()
        .get(object)
        .and_then(|object| object.keyword_counter_stamps.as_deref())
    {
        for (&kind, &timestamp) in stamps {
            if let Some(keyword) = crate::state::keyword_counter_stamps::keyword(kind)
                .and_then(|kind| keyword_id(catalog, kind))
            {
                let entry = grants.entry(keyword).or_insert(timestamp);
                *entry = (*entry).max(timestamp);
            }
        }
    }
    let perpetual = state
        .objects()
        .get(object)
        .map(|object| crate::state::perpetual::keywords(&object.designations));
    for (keyword, timestamp) in effect_keyword_grants(rules, effects).into_iter().chain(
        perpetual
            .into_iter()
            .flatten()
            .map(|(time, keyword)| (keyword, time)),
    ) {
        let entry = grants.entry(keyword).or_insert(timestamp);
        *entry = (*entry).max(timestamp);
    }
    let landwalk_removal = catalog
        .registries
        .keywords
        .id_for(GrantedKeyword::Landwalk.oracle_name())
        .and_then(|landwalk| removals.get(&landwalk).copied());
    if let Some(removal) = landwalk_removal {
        for land_type in vizier_content_magic::BasicLandType::ALL {
            if let Some(id) = catalog
                .registries
                .keywords
                .id_for(land_type.landwalk_name())
            {
                removals
                    .entry(id)
                    .and_modify(|old| *old = (*old).max(removal))
                    .or_insert(removal);
            }
        }
        for quality in vizier_content_magic::LandwalkLandQuality::ALL {
            if let Some(id) = catalog.registries.keywords.id_for(quality.oracle_name()) {
                removals
                    .entry(id)
                    .and_modify(|old| *old = (*old).max(removal))
                    .or_insert(removal);
            }
        }
    }
    let flanking = catalog
        .registries
        .keywords
        .id_for(GrantedKeyword::Flanking.oracle_name());
    let had_flanking = flanking.is_some_and(|id| current.keywords.contains(&id));
    current.keywords.retain(|keyword| {
        removals
            .get(keyword)
            .is_none_or(|removal| grants.get(keyword).is_some_and(|grant| *grant > *removal))
    });
    if had_flanking && flanking.is_some_and(|id| !current.keywords.contains(&id)) {
        current.abilities.retain(|id| {
            catalog.ability(*id).is_none_or(|ability| {
                !vizier_content_magic::flanking::is_flanking(catalog, ability)
            })
        });
    }
    if landwalk_removal.is_some() {
        super::keyword_grant::remove_landwalk_abilities(catalog, current);
    }
}

/// Reads candidate battlefield sources' keyword grants and removals that
/// select this object, keeping the latest timestamp of each.
fn collect_global_keyword_changes(
    query: &super::CharacteristicQuery<'_>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    is_creature: bool,
    removals: &mut BTreeMap<KeywordAbilityId, Timestamp>,
    grants: &mut BTreeMap<KeywordAbilityId, Timestamp>,
) {
    let state = query.state;
    let catalog = query.catalog;
    let Some(target) = state.objects().get(object) else {
        return;
    };
    let ObjectRole::Permanent(_) = &target.role else {
        return;
    };
    let sources = state
        .keyword_change_sources(target.game, catalog, query.rules, object)
        .unwrap_or_else(|_| {
            state
                .objects_in_game(target.game)
                .map(|(id, _)| id)
                .collect()
        });
    if sources.is_empty() {
        return;
    }
    selected::collect_keywords(query, object, current, removals, grants);
    for source_id in sources {
        let Some(source) = state.objects().get(source_id) else {
            continue;
        };
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        crate::state::profile::record_keyword_change_source_visit();
        let ObjectRole::Permanent(source_permanent) = &source.role else {
            continue;
        };
        if source_permanent.phased_out
            || state
                .instances
                .get(source.game)
                .and_then(|game| game.regions.get(source.location.region))
                .is_none_or(|region| region.kind != ZoneKind::Battlefield)
        {
            continue;
        }
        let Some(card) = source.representation.card_like() else {
            continue;
        };
        let Some(face) = catalog.face(card.face.face) else {
            continue;
        };
        let timestamp = source_permanent.battlefield_timestamp;
        for ability in face
            .abilities
            .iter()
            .filter_map(|ability| catalog.ability(*ability))
            .filter(|ability| {
                ability.kind == AbilityKind::Static
                    && ability
                        .active_zones
                        .zones
                        .contains(&AbilityZone::Battlefield)
            })
        {
            for program in ability
                .programs
                .continuous
                .iter()
                .filter(|id| {
                    !ability
                        .static_contributions
                        .iter()
                        .any(|contribution| contribution.program == **id)
                })
                .filter_map(|program| catalog.program(*program))
            {
                if is_creature
                    && let Some(keyword) = decode_static_global_keyword_removal(program)
                        .and_then(|keyword| keyword_id(catalog, keyword))
                {
                    let entry = removals.entry(keyword).or_insert(timestamp);
                    *entry = (*entry).max(timestamp);
                }
            }
        }
    }
}

/// Reads the layer-6 keyword grants active continuous effects apply to this
/// object, keeping the latest timestamp of each.
fn effect_keyword_grants(
    rules: &CharacteristicRules,
    effects: &[super::layer_order::ApplicableEffectPart<'_>],
) -> Vec<(KeywordAbilityId, Timestamp)> {
    effects
        .iter()
        .filter_map(|part| {
            if part.layer != ContinuousLayer::Ability {
                return None;
            }
            let super::CharacteristicEffectOperation::GrantKeyword {
                keyword_capture, ..
            } = rules.effect_operation(part.operation)?
            else {
                return None;
            };
            match part.captures.get(keyword_capture) {
                Some(TypedValue::KeywordAbility(keyword)) => Some((*keyword, part.timestamp)),
                _ => None,
            }
        })
        .collect()
}

fn keyword_id(catalog: &DefinitionCatalog, keyword: GrantedKeyword) -> Option<KeywordAbilityId> {
    catalog.registries.keywords.id_for(keyword.oracle_name())
}
