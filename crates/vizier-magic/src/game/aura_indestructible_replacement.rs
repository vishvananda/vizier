use super::EngineFault;
use super::query::RulesQuery;
use crate::state::EffectId;
use crate::state::{MagicEventKind, ObjectReference, ObjectRole};
use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::ObjectId;

pub(super) fn protecting_auras(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> Result<Vec<(ObjectId, ProgramId)>, EngineFault> {
    if !matches!(query.object(target).map(|object| &object.role),
        Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
    {
        return Ok(Vec::new());
    }
    let attachments = query.attachments(target);
    if attachments.is_empty() {
        return Ok(Vec::new());
    }
    let Some(land) = query.pack.catalog().registries.card_types.id_for("Land") else {
        return Ok(Vec::new());
    };
    if !query
        .current_characteristics_shared(target)
        .map_err(|_| EngineFault::Characteristics)?
        .type_line
        .card_types
        .contains(&land)
    {
        return Ok(Vec::new());
    }
    let mut auras = Vec::new();
    for source in attachments {
        if !matches!(query.object(source).map(|object| &object.role),
            Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
        {
            continue;
        }
        let characteristics = query
            .current_characteristics_shared(source)
            .map_err(|_| EngineFault::Characteristics)?;
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
        {
            for (program, restriction) in query.pack.ability_static_restrictions(ability) {
                if *restriction == StaticRestriction::AuraSacrificeForIndestructible {
                    auras.push((source, program));
                }
            }
        }
    }
    auras.sort_unstable();
    auras.dedup();
    Ok(auras)
}

pub(super) fn grant(
    query: RulesQuery<'_>,
    effect: EffectId,
    aura: ObjectId,
    target: ObjectId,
    program: ProgramId,
) -> Result<MagicEventKind, EngineFault> {
    let controller = query
        .current_controller(aura)
        .map_err(|_| EngineFault::Characteristics)?
        .ok_or(EngineFault::Characteristics)?;
    let keyword = query
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Indestructible")
        .ok_or(EngineFault::Characteristics)?;
    Ok(query.keyword_effect(
        effect,
        &ObjectReference::Live(aura),
        controller,
        program,
        target,
        keyword,
    ))
}
