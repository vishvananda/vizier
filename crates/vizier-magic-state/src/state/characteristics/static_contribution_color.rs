use super::super::{CharacteristicEffectApplication, layer_order};
use super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, MatchingStaticContribution,
    Phase, apply_one,
};
use crate::state::perpetual::{self, ColorChange};
use crate::state::{ContinuousLayer, EffectId, MagicState, Timestamp};
use vizier_content_magic::{AbilityTrait, ColorSet, ManaColor, StaticOperation};
use vizier_core::ObjectId;

#[derive(Clone, Copy)]
enum ColorContribution<'a, 'catalog, 'state> {
    Static(&'a MatchingStaticContribution<'catalog>),
    Resolved(&'a layer_order::ApplicableEffectPart<'state>),
    Record(Timestamp, ColorChange),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum TimestampTie {
    Static(ObjectId, (u32, usize, usize)),
    Resolved(EffectId, usize),
    Record,
}

impl ColorContribution<'_, '_, '_> {
    fn timestamp_order(&self) -> (Timestamp, TimestampTie) {
        match self {
            Self::Static(contribution) => (
                contribution.timestamp,
                TimestampTie::Static(contribution.source, contribution.source_position),
            ),
            Self::Resolved(effect) => (
                effect.timestamp,
                TimestampTie::Resolved(effect.effect, effect.part),
            ),
            Self::Record(timestamp, _) => (*timestamp, TimestampTie::Record),
        }
    }
}

/// Static and resolved color changes share layer 5.
pub(super) fn apply_layer(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
    land_animators: &[MatchingStaticContribution<'_>],
    effects: &[layer_order::ApplicableEffectPart<'_>],
) -> Result<bool, CharacteristicError> {
    let before = current.colors;
    let application = CharacteristicEffectApplication {
        state: query.state,
        catalog: query.catalog,
        rules: query.rules,
        object,
    };
    let mut statics = contributions
        .iter()
        .filter(|contribution| {
            matches!(
                contribution.operation,
                StaticOperation::SetColorSet(_)
                    | StaticOperation::AddColorSet(_)
                    | StaticOperation::SetToSourceChosenColor
                    | StaticOperation::AddSourceChosenColor
            )
        })
        .chain(land_animators)
        .peekable();
    let resolved = effects
        .iter()
        .filter(|effect| effect.layer == ContinuousLayer::Color);
    let record = query
        .state
        .objects()
        .get(object)
        .map_or_else(Vec::new, |object| {
            perpetual::color_changes(&object.designations)
        });
    if statics.peek().is_none() && record.is_empty() {
        for effect in resolved {
            application.apply_one(effect, current, None)?;
        }
        return Ok(current.colors != before);
    }
    let combined = statics
        .map(ColorContribution::Static)
        .chain(resolved.map(ColorContribution::Resolved))
        .chain(
            record
                .into_iter()
                .map(|(timestamp, change)| ColorContribution::Record(timestamp, change)),
        )
        .collect();
    let ordered = vizier_engine::effect_order::order_with_cycle_fallback(
        combined,
        |entry| match entry {
            ColorContribution::Static(contribution) => !query
                .catalog
                .ability(contribution.source_ability)
                .is_some_and(|ability| {
                    ability
                        .traits
                        .contains(&AbilityTrait::CharacteristicDefining)
                }),
            ColorContribution::Resolved(_) | ColorContribution::Record(..) => true,
        },
        ColorContribution::timestamp_order,
        |entry, other| match (entry, other) {
            (ColorContribution::Resolved(effect), ColorContribution::Resolved(other)) => {
                layer_order::depends_on(effect, other)
            }
            _ => false,
        },
    );
    for entry in ordered {
        match entry {
            ColorContribution::Static(contribution) => {
                apply_one(query, object, current, Phase::Color, contribution)?;
            }
            ColorContribution::Resolved(effect) => application.apply_one(effect, current, None)?,
            ColorContribution::Record(_, change) => {
                super::super::perpetual_layers::apply_colors(change, current);
            }
        }
    }
    Ok(current.colors != before)
}

pub(in crate::state::characteristics) fn apply(
    current: &mut CurrentCharacteristics,
    mask: u8,
    additive: bool,
) -> Result<bool, CharacteristicError> {
    let colors = color_set(mask)?;
    if additive {
        return Ok(add_colors(&mut current.colors, colors));
    }
    if current.colors == colors {
        return Ok(false);
    }
    current.colors = colors;
    Ok(true)
}

pub(super) fn add_source_chosen_color(
    state: &MagicState,
    source: ObjectId,
    current: &mut CurrentCharacteristics,
) -> bool {
    let Some(color) = crate::state::chosen_color(state, source, 0) else {
        return false;
    };
    add_color(&mut current.colors, color)
}

fn add_colors(current: &mut ColorSet, added: ColorSet) -> bool {
    let mut changed = false;
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ] {
        if added.contains(color) {
            changed |= add_color(current, color);
        }
    }
    changed
}

fn add_color(colors: &mut ColorSet, color: ManaColor) -> bool {
    if colors.contains(color) {
        return false;
    }
    colors.insert(color);
    true
}

fn color_set(mask: u8) -> Result<ColorSet, CharacteristicError> {
    if mask & !0b1_1111 != 0 {
        return Err(CharacteristicError::InvalidEffectCapture);
    }
    ColorSet::from_bits(mask).map_err(|_| CharacteristicError::InvalidEffectCapture)
}

#[cfg(any(test, feature = "test-support"))]
pub(super) mod tests {
    use super::add_colors;
    use vizier_content_magic::{ColorSet, ManaColor};

    #[cfg_attr(test, test)]
    pub fn additive_color_preserves_existing_colors_and_reports_changes() {
        let mut colors = ColorSet::from_bits(ManaColor::Green.runtime_bit()).unwrap();
        let added = ColorSet::from_bits(ManaColor::Blue.runtime_bit()).unwrap();

        assert!(add_colors(&mut colors, added));
        assert_eq!(
            colors.bits(),
            ManaColor::Green.runtime_bit() | ManaColor::Blue.runtime_bit()
        );
        assert!(!add_colors(&mut colors, added));
    }
}
