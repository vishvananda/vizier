use vizier_content_magic::BasicLandType;
use vizier_core::PlayerId;

use super::{EngineFault, query::RulesQuery};
use crate::state::{DamageRecipient, MagicEventKind, ObjectRole, TargetRef, ZoneKind};

pub(super) fn push_damage<'a>(
    engine: impl Into<RulesQuery<'a>>,
    recipients: &mut Vec<DamageRecipient>,
    target: &TargetRef,
    amount: i64,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    if let Some(recipient) = engine.damage_recipient(target, amount)? {
        recipients.push(recipient);
    }
    Ok(())
}

pub(super) fn push_life_change<'a>(
    engine: impl Into<RulesQuery<'a>>,
    mutations: &mut Vec<MagicEventKind>,
    player: PlayerId,
    amount: i64,
) -> Result<(), EngineFault> {
    if let Some(mutation) =
        super::trigger_life::change_after(engine, mutations.iter(), player, amount)?
    {
        mutations.push(mutation);
    }
    Ok(())
}

pub(super) fn controlled_basic_land_count<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
    land_type: BasicLandType,
) -> Result<i64, EngineFault> {
    let engine = engine.into();
    let land = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Land")
        .ok_or(EngineFault::Characteristics)?;
    let subtype = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(EngineFault::Characteristics)?;
    let mut count = 0_i64;
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            engine.object(*object).map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player)
            && current.type_line.card_types.contains(&land)
            && current.type_line.subtypes.contains(&subtype)
        {
            count = count.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(count)
}

pub(super) fn controlled_snow_land_count<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    controlled_snow_land_count_for_type(engine, player, None)
}

pub(super) fn controlled_snow_mountain_count<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    controlled_snow_land_count_for_type(engine, player, Some(BasicLandType::Mountain))
}

fn controlled_snow_land_count_for_type<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
    land_type: Option<BasicLandType>,
) -> Result<i64, EngineFault> {
    let engine = engine.into();
    let Some(snow) = engine.pack.snow_type() else {
        return Ok(0);
    };
    let land = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Land")
        .ok_or(EngineFault::Characteristics)?;
    let subtype = land_type
        .map(|land_type| {
            engine
                .pack
                .catalog()
                .registries
                .subtypes
                .id_for(land_type.oracle_name())
                .ok_or(EngineFault::Characteristics)
        })
        .transpose()?;
    let mut count = 0_i64;
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            engine.object(*object).map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player)
            && current.type_line.card_types.contains(&land)
            && current.type_line.supertypes.contains(&snow)
            && subtype.is_none_or(|subtype| current.type_line.subtypes.contains(&subtype))
        {
            count = count.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(count)
}

pub(super) fn controlled_snow_swamp<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
) -> Result<bool, EngineFault> {
    let engine = engine.into();
    let Some(snow) = engine.pack.snow_type() else {
        return Ok(false);
    };
    let land = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Land")
        .ok_or(EngineFault::Characteristics)?;
    let swamp = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Swamp")
        .ok_or(EngineFault::Characteristics)?;
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            engine.object(*object).map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player)
            && current.type_line.card_types.contains(&land)
            && current.type_line.supertypes.contains(&snow)
            && current.type_line.subtypes.contains(&swamp)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn controlled_snow_basic_land_count<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    player: PlayerId,
    land_type: BasicLandType,
) -> Result<i64, EngineFault> {
    let engine = engine.into();
    let Some(snow) = engine.pack.snow_type() else {
        return Ok(0);
    };
    let land = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Land")
        .ok_or(EngineFault::Characteristics)?;
    let subtype = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for(land_type.oracle_name())
        .ok_or(EngineFault::Characteristics)?;
    let mut count = 0_i64;
    for object in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        let Some(ObjectRole::Permanent(permanent)) =
            engine.object(*object).map(|object| &object.role)
        else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let current = engine
            .current_characteristics(*object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player)
            && current.type_line.card_types.contains(&land)
            && current.type_line.subtypes.contains(&subtype)
            && current.type_line.supertypes.contains(&snow)
        {
            count = count.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(count)
}
