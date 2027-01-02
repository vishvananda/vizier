//! Typed text-recipe codecs, separate from containing-view admission.
use super::super::{decode_basic_land_type, encode_basic_land_type};
use super::{CodecResult, PlayerViewCodecError};
use vizier_content_magic::{
    AbilityDefId, CardNameId, FaceDefId, KeywordAbilityId, ManaColor, RulesTextSubstitution,
};
use vizier_magic::{
    CardPack, VisibleAbilityText, VisibleKeywordText, VisibleRulesTextProvenance, VisibleTextRecipe,
};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as mtg, recipient::v1 as wire};

pub(super) fn encode_recipe(
    handle: u64,
    recipe: &VisibleTextRecipe,
) -> CodecResult<wire::VisibleTextRecipe> {
    Ok(wire::VisibleTextRecipe {
        object: Some(core::ViewHandle { value: handle }),
        text: Some(encode_recipe_body(recipe)?),
    })
}

pub(super) fn encode_recipe_body(recipe: &VisibleTextRecipe) -> CodecResult<wire::TextRecipeBody> {
    Ok(wire::TextRecipeBody {
        face: recipe.face.index(),
        effective_name: recipe.effective_name.index(),
        abilities: recipe
            .abilities
            .iter()
            .map(|item| wire::VisibleAbilityText {
                ability: item.ability.index(),
                provenance: encode_provenance(item.provenance),
            })
            .collect(),
        keywords: recipe
            .keywords
            .iter()
            .map(|item| wire::VisibleKeywordText {
                keyword: item.keyword.index(),
                provenance: encode_provenance(item.provenance),
            })
            .collect(),
        substitutions: recipe
            .substitutions
            .iter()
            .copied()
            .map(encode_substitution)
            .collect::<CodecResult<Vec<_>>>()?,
    })
}

pub(super) fn decode_recipe_body(
    value: wire::TextRecipeBody,
    pack: &CardPack,
) -> CodecResult<VisibleTextRecipe> {
    use PlayerViewCodecError as Error;
    let catalog = pack.catalog();
    let face = FaceDefId::from_index(value.face);
    let effective_name = CardNameId::from_index(value.effective_name);
    // A token has no face row; the view that holds the recipe checks it.
    if (catalog.face(face).is_none() && !VisibleTextRecipe::is_token_face(face))
        || catalog.registries.card_names.get(effective_name).is_none()
    {
        return Err(Error::Content);
    }
    let abilities = value
        .abilities
        .into_iter()
        .map(|item| {
            let ability = AbilityDefId::from_index(item.ability);
            if catalog.ability(ability).is_none() {
                return Err(Error::Content);
            }
            Ok(VisibleAbilityText {
                ability,
                provenance: decode_provenance(item.provenance)?,
            })
        })
        .collect::<CodecResult<Vec<_>>>()?;
    let keywords = value
        .keywords
        .into_iter()
        .map(|item| {
            let keyword = KeywordAbilityId::from_index(item.keyword);
            if catalog.registries.keywords.get(keyword).is_none() {
                return Err(Error::Content);
            }
            Ok(VisibleKeywordText {
                keyword,
                provenance: decode_provenance(item.provenance)?,
            })
        })
        .collect::<CodecResult<Vec<_>>>()?;
    let substitutions = value
        .substitutions
        .into_iter()
        .map(decode_substitution)
        .collect::<CodecResult<Vec<_>>>()?;
    Ok(VisibleTextRecipe {
        face,
        effective_name,
        abilities,
        keywords,
        substitutions,
    })
}

const fn encode_provenance(value: VisibleRulesTextProvenance) -> i32 {
    match value {
        VisibleRulesTextProvenance::Printed => wire::TextProvenance::Printed as i32,
        VisibleRulesTextProvenance::Copied => wire::TextProvenance::Copied as i32,
        VisibleRulesTextProvenance::Granted => wire::TextProvenance::Granted as i32,
    }
}

fn decode_provenance(value: i32) -> CodecResult<VisibleRulesTextProvenance> {
    use PlayerViewCodecError as Error;
    match wire::TextProvenance::try_from(value) {
        Ok(wire::TextProvenance::Printed) => Ok(VisibleRulesTextProvenance::Printed),
        Ok(wire::TextProvenance::Copied) => Ok(VisibleRulesTextProvenance::Copied),
        Ok(wire::TextProvenance::Granted) => Ok(VisibleRulesTextProvenance::Granted),
        _ => Err(Error::InvalidField("text_recipes.provenance")),
    }
}

fn encode_substitution(value: RulesTextSubstitution) -> CodecResult<mtg::TextWordSubstitution> {
    use mtg::text_word_substitution::Kind;
    Ok(mtg::TextWordSubstitution {
        kind: Some(match value {
            RulesTextSubstitution::BasicLandType { from, to } => {
                Kind::BasicLandType(mtg::BasicLandTypeSubstitution {
                    from: encode_basic_land_type(from),
                    to: encode_basic_land_type(to),
                })
            }
            RulesTextSubstitution::Color { from, to } => Kind::Color(mtg::ColorSubstitution {
                from: encode_mana_color(from)?,
                to: encode_mana_color(to)?,
            }),
        }),
    })
}

fn decode_substitution(value: mtg::TextWordSubstitution) -> CodecResult<RulesTextSubstitution> {
    use PlayerViewCodecError as Error;
    use mtg::text_word_substitution::Kind;
    let value = match value
        .kind
        .ok_or(Error::MissingField("text_recipes.substitution"))?
    {
        Kind::BasicLandType(value) => RulesTextSubstitution::BasicLandType {
            from: decode_basic_land_type(value.from, "text_recipes.substitution.from")
                .map_err(Error::Client)?,
            to: decode_basic_land_type(value.to, "text_recipes.substitution.to")
                .map_err(Error::Client)?,
        },
        Kind::Color(value) => RulesTextSubstitution::Color {
            from: decode_mana_color(value.from)?,
            to: decode_mana_color(value.to)?,
        },
    };
    match value {
        RulesTextSubstitution::BasicLandType { from, to } if from == to => {
            Err(Error::InvalidField("text_recipes.substitution"))
        }
        RulesTextSubstitution::Color { from, to } if from == to => {
            Err(Error::InvalidField("text_recipes.substitution"))
        }
        _ => Ok(value),
    }
}

fn encode_mana_color(value: ManaColor) -> CodecResult<i32> {
    use PlayerViewCodecError as Error;
    Ok(match value {
        ManaColor::White => mtg::Color::White as i32,
        ManaColor::Blue => mtg::Color::Blue as i32,
        ManaColor::Black => mtg::Color::Black as i32,
        ManaColor::Red => mtg::Color::Red as i32,
        ManaColor::Green => mtg::Color::Green as i32,
        ManaColor::Colorless => return Err(Error::InvalidField("text_recipes.substitution")),
    })
}

fn decode_mana_color(value: i32) -> CodecResult<ManaColor> {
    use PlayerViewCodecError as Error;
    match mtg::Color::try_from(value) {
        Ok(mtg::Color::White) => Ok(ManaColor::White),
        Ok(mtg::Color::Blue) => Ok(ManaColor::Blue),
        Ok(mtg::Color::Black) => Ok(ManaColor::Black),
        Ok(mtg::Color::Red) => Ok(ManaColor::Red),
        Ok(mtg::Color::Green) => Ok(ManaColor::Green),
        _ => Err(Error::InvalidField("text_recipes.substitution")),
    }
}
