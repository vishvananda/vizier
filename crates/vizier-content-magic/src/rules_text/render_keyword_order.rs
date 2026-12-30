use crate::{AbilityDefId, AbilityKind, AbilityOwner, DefinitionCatalog, KeywordAbilityId};

#[path = "render_devour_order.rs"]
mod devour;

/// Daybound and nightbound close the printed ability text. Keep keyword-only
/// faces in their supplied order, including their ordinary combat keywords.
pub(super) fn split_bound_keywords(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    abilities: &[AbilityDefId],
) -> (Vec<KeywordAbilityId>, Vec<KeywordAbilityId>) {
    let ward_only = abilities.len() == 1
        && catalog.ability(abilities[0]).is_some_and(|ability| {
            catalog
                .registries
                .mechanics
                .get(ability.mechanic)
                .is_some_and(|entry| entry.external_id == "ward.counter_unless_paid")
        });
    keywords.iter().copied().partition(|id| {
        abilities.is_empty()
            || ward_only
            || !catalog.registries.keywords.get(*id).is_some_and(|entry| {
                matches!(entry.external_id.as_str(), "Daybound" | "Nightbound")
            })
    })
}

pub(super) fn is_intrinsic_keyword(catalog: &DefinitionCatalog, id: KeywordAbilityId) -> bool {
    catalog.registries.keywords.get(id).is_some_and(|entry| {
        let keyword = entry.external_id.as_str();
        !matches!(
            keyword,
            "Companion"
                | "Beam me up"
                | "Afflict"
                | "Afterlife"
                | "Battle cry"
                | "Battle Cry"
                | "Backup"
                | "Affinity"
                | "Annihilator"
                | "Amass"
                | "Bloodrush"
                | "Channel"
                | "Cohort"
                | "Ingest"
                | "Imprint"
                | "Bloodthirst"
                | "Bushido"
                | "Riot"
                | "Tribute"
                | "Renew"
                | "Renown"
                | "Cycling"
                | "Connive"
                | "Cumulative upkeep"
                | "Echo"
                | "Crew"
                | "Saddle"
                | "Teamwork"
                | "Buyback"
                | "Double"
                | "Amplify"
                | "Devour"
                | "Dredge"
                | "Disguise"
                | "Embalm"
                | "Enchant"
                | "Enlist"
                | "Equip"
                | "Evolve"
                | "Melee"
                | "Dethrone"
                | "Exalted"
                | "Extort"
                | "Exploit"
                | "Explore"
                | "Fading"
                | "Fabricate"
                | "Firebending"
                | "Vanishing"
                | "Forecast"
                | "Foretell"
                | "Flanking"
                | "For Mirrodin!"
                | "Heal"
                | "Hideaway"
                | "Increment"
                | "Incubate"
                | "Kicker"
                | "Multikicker"
                | "Landwalk"
                | "Living metal"
                | "Living weapon"
                | "Manifest"
                | "Manifest dread"
                | "Mill"
                | "Megamorph"
                | "Graft"
                | "Modular"
                | "Mentor"
                | "Training"
                | "Morph"
                | "Persist"
                | "Mobilize"
                | "Myriad"
                | "Power-up"
                | "Ninjutsu"
                | "Commander ninjutsu"
                | "Protection"
                | "Prowess"
                | "Provoke"
                | "Regenerate"
                | "Reinforce"
                | "Rampage"
                | "Scavenge"
                | "Ravenous"
                | "Scry"
                | "Role token"
                | "Ward"
                | "Sunburst"
                | "Storm"
                | "Champion"
                | "Haunt"
                | "Soulbond"
                | "Conspire"
                | "Replicate"
                | "Soulshift"
                | "Surveil"
                | "Transmute"
                | "Toxic"
                | "Corrupted"
                | "Lieutenant"
                | "Descend"
                | "Threshold"
                | "Coven"
                | "Formidable"
                | "Split second"
                | "Eternalize"
                | "Unearth"
                | "Unleash"
        ) && !keyword.ends_with("cycling")
            && (!keyword.ends_with("walk")
                || matches!(
                    keyword,
                    "Plainswalk" | "Islandwalk" | "Swampwalk" | "Mountainwalk" | "Forestwalk"
                ))
    })
}

pub(super) fn ability_precedes_intrinsic_keywords(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    abilities: &[AbilityDefId],
) -> bool {
    let Some(first_intrinsic) = keywords
        .iter()
        .position(|keyword| is_intrinsic_keyword(catalog, *keyword))
    else {
        return false;
    };
    // A protection clause can lower to several static abilities with one printed ordinal.
    // Its position in the ordered keyword registry locates the whole clause.
    if !abilities.is_empty()
        && abilities.iter().all(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                ability.ordinal == 0
                    && matches!(ability.owner, AbilityOwner::Face(_))
                    && ability.kind == AbilityKind::Static
                    && catalog
                        .registries
                        .mechanics
                        .get(ability.mechanic)
                        .is_some_and(|entry| {
                            matches!(
                                entry.external_id.as_str(),
                                "protection.from_color"
                                    | "protection.from_artifacts"
                                    | "protection.from_instants"
                                    | "protection.from_multicolored"
                                    | "protection.from_quality"
                            )
                        })
            })
        })
    {
        return keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Protection")
            })
            .is_some_and(|position| position < first_intrinsic);
    }
    if !abilities.is_empty()
        && abilities.iter().all(|id| {
            catalog
                .ability(*id)
                .is_some_and(|ability| crate::is_myriad_keyword(catalog, ability))
        })
    {
        return keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Myriad")
            })
            .is_some_and(|position| position < first_intrinsic);
    }
    if abilities.len() != 1 {
        return false;
    }
    let Some(ability) = catalog.ability(abilities[0]) else {
        return false;
    };
    if ability.ordinal != 0 || !matches!(ability.owner, AbilityOwner::Face(_)) {
        return false;
    }
    if ability
        .programs
        .continuous
        .iter()
        .filter_map(|id| catalog.program(*id))
        .any(|program| {
            matches!(
                crate::decode_static_restriction(program),
                Ok(crate::StaticRestriction::Dredge { .. })
            )
        })
    {
        return keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Dredge")
            })
            .is_some_and(|position| position < first_intrinsic);
    }
    if let Some(precedes) = devour::precedes_intrinsic(catalog, keywords, ability, first_intrinsic)
    {
        return precedes;
    }
    if crate::is_enlist_keyword(catalog, ability) {
        return true;
    }
    // Parameterized triggered keywords retain their printed clause ordinal,
    // just as parameterized static keywords do.
    if ability.kind == AbilityKind::Triggered
        && catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|entry| entry.external_id == "ward.counter_unless_paid")
    {
        return keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Ward")
            })
            .is_some_and(|position| position < first_intrinsic);
    }
    if super::render::persist_render::precedes_intrinsic(
        catalog,
        ability,
        keywords,
        first_intrinsic,
    ) {
        return true;
    }
    if !matches!(ability.kind, AbilityKind::Static | AbilityKind::Spell) {
        return false;
    }
    if ability
        .programs
        .replacement
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            matches!(
                crate::decode_static_operation(program),
                Ok(crate::StaticOperation::Bloodthirst { .. })
            )
        })
    {
        return keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Bloodthirst")
            })
            .is_some_and(|position| position < first_intrinsic);
    }
    if ability.programs.continuous.iter().any(|id| {
        catalog.program(*id).is_some_and(|program| {
            matches!(
                crate::decode_static_operation(program),
                Ok(crate::StaticOperation::ProtectionFromColor { .. }
                    | crate::StaticOperation::ProtectionFromMulticolored { .. }
                    | crate::StaticOperation::ProtectionFromObjects { .. }
                    | crate::StaticOperation::ProtectionFromSharedColors { .. })
            ) || matches!(
                crate::decode_static_restriction(program),
                Ok(crate::StaticRestriction::ProtectionFromArtifacts
                    | crate::StaticRestriction::ProtectionFromInstants)
            )
        })
    }) {
        return protection_keyword_precedes_intrinsic(catalog, keywords, first_intrinsic);
    }
    if ability.programs.continuous.iter().any(|id| {
        catalog.program(*id).is_some_and(|program| {
            matches!(
                crate::decode_static_operation(program),
                Ok(crate::StaticOperation::Toxic { .. })
            )
        })
    }) {
        return keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id.as_str() == "Toxic")
            })
            .is_some_and(|position| position < first_intrinsic);
    }
    // Face clause ordinals record printed positions for static and spell abilities,
    // including the Aura spell program representing bestow. Token ability
    // ordinals do not locate a printed keyword line. Parameterized affinity can
    // leave the catalog keyword list in its source registry order.
    first_intrinsic == 0
        || keywords[..first_intrinsic]
            .iter()
            .any(|keyword| !is_intrinsic_keyword(catalog, *keyword))
        || ability.programs.continuous.iter().any(|program| {
            catalog
                .program(*program)
                .and_then(crate::decode_affinity)
                .is_some()
        })
}

fn protection_keyword_precedes_intrinsic(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    first_intrinsic: usize,
) -> bool {
    keywords
        .iter()
        .position(|keyword| {
            catalog
                .registries
                .keywords
                .get(*keyword)
                .is_some_and(|entry| entry.external_id == "Protection")
        })
        .is_some_and(|protection| protection < first_intrinsic)
}

/// A missing Oracle clause ordinal between two abilities belongs to the
/// intrinsic keyword line represented by the card's keyword registry.
pub(super) fn intrinsic_keywords_between_abilities(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    abilities: &[AbilityDefId],
) -> bool {
    keywords
        .iter()
        .any(|keyword| is_intrinsic_keyword(catalog, *keyword))
        && abilities.len() == 2
        && catalog.ability(abilities[0]).is_some_and(|ability| {
            ability.ordinal == 0
                && matches!(ability.owner, AbilityOwner::Face(_))
                && catalog
                    .ability(abilities[1])
                    .is_some_and(|next| next.owner == ability.owner)
        })
        && catalog
            .ability(abilities[1])
            .is_some_and(|ability| ability.ordinal == 2)
}

/// Parameterized protection keeps its position in the supplied keyword order.
/// Only typed, face-owned protection programs may split the intrinsic block;
/// an unrelated static ability must use the ordinary clause-ordinal ordering.
pub(super) fn protection_keyword_split(
    catalog: &DefinitionCatalog,
    keywords: &[KeywordAbilityId],
    abilities: &[AbilityDefId],
) -> Option<usize> {
    let position = keywords.iter().position(|id| {
        catalog
            .registries
            .keywords
            .get(*id)
            .is_some_and(|entry| entry.external_id == "Protection")
    })?;
    let first = catalog.ability(*abilities.first()?)?;
    if !matches!(first.owner, AbilityOwner::Face(_))
        || !abilities.iter().all(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                ability.owner == first.owner
                    && ability.kind == AbilityKind::Static
                    && !ability.programs.continuous.is_empty()
                    && ability.programs.continuous.iter().all(|program| {
                        catalog.program(*program).is_some_and(|program| {
                            matches!(
                                crate::decode_static_operation(program),
                                Ok(crate::StaticOperation::ProtectionFromColor {
                                    source_attachment_exempt: false,
                                    ..
                                } | crate::StaticOperation::ProtectionFromMulticolored {
                                    source_attachment_exempt: false,
                                } | crate::StaticOperation::ProtectionFromObjects { .. }
                                    | crate::StaticOperation::ProtectionFromSharedColors { .. })
                            ) || matches!(
                                crate::decode_static_restriction(program),
                                Ok(crate::StaticRestriction::ProtectionFromArtifacts
                                    | crate::StaticRestriction::ProtectionFromInstants)
                            )
                        })
                    })
            })
        })
    {
        return None;
    }
    Some(position)
}
