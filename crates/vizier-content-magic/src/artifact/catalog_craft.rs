//! Stable, bounded encoding of craft material requirements.
use crate::artifact::{
    ArtifactError,
    codec::{Decoder, Encoder},
};
use crate::craft::{CraftMaterial, CraftRecipe};

pub(super) fn encode(encoder: &mut Encoder, recipe: &CraftRecipe) -> Result<(), ArtifactError> {
    if !recipe.valid() {
        return Err(ArtifactError::InvalidReference);
    }
    encoder.len(recipe.materials.len())?;
    encoder.bool(recipe.repeat_last);
    encoder.bool(recipe.distinct_creature_types);
    for material in &recipe.materials {
        match material {
            CraftMaterial::Any => encoder.u8(0),
            CraftMaterial::PermanentType(kind) => {
                encoder.u8(1);
                encoder.u8(kind.runtime_bit());
            }
            CraftMaterial::NonlandWithActivatedAbility => encoder.u8(3),
            CraftMaterial::Subtype(subtype) => {
                encoder.u8(2);
                super::values::encode_id(encoder, *subtype);
            }
        }
    }
    Ok(())
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<CraftRecipe, ArtifactError> {
    let count = decoder.length(32)?;
    if count == 0 || count > 32 {
        return Err(ArtifactError::InvalidReference);
    }
    let repeat_last = decoder.bool()?;
    let distinct_creature_types = decoder.bool()?;
    let materials = (0..count)
        .map(|_| {
            Ok(match decoder.u8()? {
                0 => CraftMaterial::Any,
                1 => CraftMaterial::PermanentType({
                    let tag = decoder.u8()?;
                    crate::PermanentType::ALL
                        .into_iter()
                        .find(|kind| kind.runtime_bit() == tag)
                        .ok_or(ArtifactError::InvalidReference)?
                }),
                2 => CraftMaterial::Subtype(super::values::decode_id(decoder)?),
                3 => CraftMaterial::NonlandWithActivatedAbility,
                _ => return Err(ArtifactError::InvalidReference),
            })
        })
        .collect::<Result<_, ArtifactError>>()?;
    let recipe = CraftRecipe {
        materials,
        repeat_last,
        distinct_creature_types,
    };
    recipe
        .valid()
        .then_some(recipe)
        .ok_or(ArtifactError::InvalidReference)
}
