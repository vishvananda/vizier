//! What the static operations grant a permanent in combat: protection
//! from a source quality, being blockable only by walls, having to be blocked by
//! every able creature, and attacking as though it had haste or no
//! defender. Each reads the permanent without static abilities and the
//! static contributions that match it.

use vizier_content_magic::{
    DefinitionCatalog, ManaColor, ManaKind, StaticOperation, decode_static_operation,
};
use vizier_core::ObjectId;

use super::{
    CharacteristicError, CharacteristicRules, MagicState, derive_without_static,
    matching_static_contributions, substitute_static_operation,
};

/// The source quality named by protection; artifact is independent of color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProtectionQuality {
    Color(ManaColor),
    Multicolored,
    Artifacts,
    Instants,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProtectionGrant {
    pub quality: ProtectionQuality,
    pub source: Option<ObjectId>,
    pub source_attachment_exempt: bool,
}

pub(crate) fn protection_grants(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<ProtectionGrant>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let mut grants = Vec::new();
    for ability_id in &current.abilities {
        let ability = catalog
            .ability(*ability_id)
            .ok_or(CharacteristicError::UnknownAbility)?;
        for restriction in ability
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .filter_map(|program| vizier_content_magic::decode_static_restriction(program).ok())
        {
            let quality = match restriction {
                vizier_content_magic::StaticRestriction::ProtectionFromArtifacts => {
                    ProtectionQuality::Artifacts
                }
                vizier_content_magic::StaticRestriction::ProtectionFromInstants => {
                    ProtectionQuality::Instants
                }
                _ => continue,
            };
            grants.push(ProtectionGrant {
                quality,
                source: None,
                source_attachment_exempt: false,
            });
        }
        if !ability.static_contributions.is_empty() {
            continue;
        }
        for program in ability
            .programs
            .continuous
            .iter()
            .filter_map(|program| catalog.program(*program))
        {
            if let Ok(operation) = decode_static_operation(program).map(|operation| {
                substitute_static_operation(operation, &current.text_substitutions)
            }) {
                let (color, source_attachment_exempt) = match operation {
                    StaticOperation::ProtectionFromColor {
                        color,
                        source_attachment_exempt,
                    } => (Some(color), source_attachment_exempt),
                    StaticOperation::ProtectionFromChosenColor {
                        source_attachment_exempt,
                    } => (
                        super::chosen_color(state, object, 0),
                        source_attachment_exempt,
                    ),
                    _ => (None, false),
                };
                if let Some(color) = color {
                    grants.push(ProtectionGrant {
                        quality: ProtectionQuality::Color(color),
                        source: None,
                        source_attachment_exempt,
                    });
                }
            }
            if let Ok(StaticOperation::ProtectionFromMulticolored { .. }) =
                decode_static_operation(program)
            {
                grants.push(ProtectionGrant {
                    quality: ProtectionQuality::Multicolored,
                    source: None,
                    source_attachment_exempt: false,
                });
            }
        }
    }
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let (color, source_attachment_exempt) = match contribution.operation {
            StaticOperation::ProtectionFromColor {
                color,
                source_attachment_exempt,
            } => (Some(color), source_attachment_exempt),
            StaticOperation::ProtectionFromChosenColor {
                source_attachment_exempt,
            } => (
                super::chosen_color(state, contribution.source, 0),
                source_attachment_exempt,
            ),
            _ => (None, false),
        };
        if let Some(color) = color {
            grants.push(ProtectionGrant {
                quality: ProtectionQuality::Color(color),
                source: Some(contribution.source),
                source_attachment_exempt,
            });
        }
        if let StaticOperation::ProtectionFromMulticolored {
            source_attachment_exempt,
        } = contribution.operation
        {
            grants.push(ProtectionGrant {
                quality: ProtectionQuality::Multicolored,
                source: Some(contribution.source),
                source_attachment_exempt,
            });
        }
    }
    for (_, effect) in state.effects().iter() {
        let crate::state::EffectKind::Query(query) = &effect.kind else {
            continue;
        };
        if query.kind != crate::state::RuleQueryKind::Permission
            || query.query != crate::state::CAPTURED_COLOR_PROTECTION
            || effect.game
                != state
                    .objects()
                    .get(object)
                    .ok_or(CharacteristicError::UnknownObject)?
                    .game
            || !super::duration_active(state, &effect.duration)
        {
            continue;
        }
        let [
            crate::state::TypedValue::Object(crate::state::ObjectReference::Live(target)),
            crate::state::TypedValue::Integer(mask),
        ] = effect.captured.as_slice()
        else {
            continue;
        };
        if *target != object
            || !super::ability_grant::survives(
                &mut super::CharacteristicQuery::reference(state, catalog, rules),
                object,
                &current,
                effect.created_at,
            )?
        {
            continue;
        }
        for color in ManaColor::ALL {
            if mask.get() & (1 << (color as u8)) != 0 {
                grants.push(ProtectionGrant {
                    quality: ProtectionQuality::Color(color),
                    source: None,
                    source_attachment_exempt: false,
                });
            }
        }
    }
    Ok(grants)
}

pub(crate) fn can_block_any_number(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| contribution.operation == StaticOperation::CanBlockAnyNumber),
    )
}

pub(crate) fn blockable_only_by_walls(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| contribution.operation == StaticOperation::BlockableOnlyByWalls),
    )
}

pub(crate) fn blockable_only_by_permanent_types_or_color(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<(Vec<vizier_content_magic::PermanentType>, ManaColor)>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .filter_map(|contribution| match contribution.operation {
                StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                    permanent_types,
                    color,
                } => Some((permanent_types, color)),
                _ => None,
            })
            .collect(),
    )
}

pub(crate) fn land_mana_productions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<ManaKind>, CharacteristicError> {
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    if state
        .static_contribution_source_candidates(
            game,
            catalog,
            rules,
            crate::state::StaticContributionSourceScope::LandManaProduction,
        )?
        .is_empty()
    {
        return Ok(Vec::new());
    }
    let current = derive_without_static(state, catalog, rules, object)?;
    let mut kinds = Vec::new();
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let StaticOperation::LandManaProduction(kind) = contribution.operation else {
            continue;
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    Ok(kinds)
}

pub(crate) fn must_be_blocked_by_all_able(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| contribution.operation == StaticOperation::MustBeBlockedByAllAble),
    )
}

pub(crate) fn must_be_blocked_by_all_flying(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.operation == StaticOperation::MustBeBlockedByAllFlying
            }),
    )
}

pub(crate) fn can_attack_as_though_no_defender(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| {
                contribution.operation == StaticOperation::CanAttackAsThoughNoDefender
            }),
    )
}

pub(crate) fn can_attack_as_though_haste(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let entered_this_turn = state
        .active_flow_context()
        .ok()
        .and_then(|context| {
            state
                .objects()
                .get(object)
                .map(|value| value.entered_location_at >= context.flow().turn.started_at)
        })
        .unwrap_or(false);
    Ok(
        matching_static_contributions(state, catalog, rules, object, &current)?
            .into_iter()
            .any(|contribution| match contribution.operation {
                StaticOperation::CanAttackAsThoughHaste => true,
                StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn => !entered_this_turn,
                _ => false,
            }),
    )
}
