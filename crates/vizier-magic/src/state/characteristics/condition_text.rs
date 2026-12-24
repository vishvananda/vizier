use std::borrow::Cow;

use vizier_content_magic::{
    DefinitionCatalog, PermanentSetColor, PermanentSetCondition, StaticSelectorDefinition,
    SubtypeId,
};

use super::{CharacteristicError, TextWordSubstitution, runtime_color_to_mana};

// Most matched contributions borrow immutable catalog data. Keep the rare
// rewritten predicate out of the inline record used by every static effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum StaticCondition<'a> {
    Borrowed(&'a PermanentSetCondition),
    Substituted(Box<PermanentSetCondition>),
}

impl<'a> From<Cow<'a, PermanentSetCondition>> for StaticCondition<'a> {
    fn from(value: Cow<'a, PermanentSetCondition>) -> Self {
        match value {
            Cow::Borrowed(value) => Self::Borrowed(value),
            Cow::Owned(value) => Self::Substituted(Box::new(value)),
        }
    }
}

impl AsRef<PermanentSetCondition> for StaticCondition<'_> {
    fn as_ref(&self) -> &PermanentSetCondition {
        match self {
            Self::Borrowed(value) => value,
            Self::Substituted(value) => value,
        }
    }
}

pub(crate) fn substitute_permanent_condition<'a>(
    catalog: &DefinitionCatalog,
    condition: &'a PermanentSetCondition,
    substitutions: &[TextWordSubstitution],
) -> Result<Cow<'a, PermanentSetCondition>, CharacteristicError> {
    let mut result = Cow::Borrowed(condition);
    for substitution in substitutions {
        match *substitution {
            TextWordSubstitution::Color { from, to } => {
                let from = runtime_color_to_mana(from);
                let to = runtime_color_to_mana(to);
                let replace = |color| if color == from { to } else { color };
                let color = match result.predicate.color {
                    Some(PermanentSetColor::Constant(color)) => {
                        Some(PermanentSetColor::Constant(replace(color)))
                    }
                    Some(PermanentSetColor::AnyOfTwo(first, second)) => {
                        let (first, second) = (replace(first), replace(second));
                        Some(if first == second {
                            PermanentSetColor::Constant(first)
                        } else {
                            PermanentSetColor::AnyOfTwo(first, second)
                        })
                    }
                    Some(PermanentSetColor::SourceChosenColor { slot }) => {
                        Some(PermanentSetColor::SourceChosenColor { slot })
                    }
                    None => None,
                };
                if color != result.predicate.color {
                    result.to_mut().predicate.color = color;
                }
            }
            TextWordSubstitution::BasicLandType { from, to } => {
                let Some(from) = catalog.registries.subtypes.id_for(from.oracle_name()) else {
                    continue;
                };
                if result.predicate.required_subtypes.contains(&from)
                    || result.predicate.excluded_subtypes.contains(&from)
                {
                    let to = catalog
                        .registries
                        .subtypes
                        .id_for(to.oracle_name())
                        .ok_or(CharacteristicError::UnknownEffectSelector)?;
                    let predicate = &mut result.to_mut().predicate;
                    replace_subtype(&mut predicate.required_subtypes, from, to);
                    replace_subtype(&mut predicate.excluded_subtypes, from, to);
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn substitute_static_selector<'a>(
    catalog: &DefinitionCatalog,
    selector: &'a StaticSelectorDefinition,
    substitutions: &[TextWordSubstitution],
) -> Result<Cow<'a, StaticSelectorDefinition>, CharacteristicError> {
    let mut result = Cow::Borrowed(selector);
    for substitution in substitutions {
        match *substitution {
            TextWordSubstitution::Color { from, to } => {
                if result.color == Some(runtime_color_to_mana(from)) {
                    result.to_mut().color = Some(runtime_color_to_mana(to));
                }
                if result.predicate.is_some()
                    && let Some(predicate) = result.to_mut().predicate.as_mut()
                {
                    crate::game::static_predicate::respell_colors(
                        &mut predicate.predicate,
                        std::slice::from_ref(substitution),
                    );
                }
            }
            TextWordSubstitution::BasicLandType { from, to } => {
                let Some(from) = catalog.registries.subtypes.id_for(from.oracle_name()) else {
                    continue;
                };
                let words = |result: &StaticSelectorDefinition| {
                    result.predicate.as_deref().is_some_and(|predicate| {
                        predicate
                            .inputs
                            .contains(&vizier_content_magic::TargetPredicateInput::Subtype(from))
                    })
                };
                if words(&result) {
                    let to = catalog
                        .registries
                        .subtypes
                        .id_for(to.oracle_name())
                        .ok_or(CharacteristicError::UnknownEffectSelector)?;
                    let inputs = result
                        .to_mut()
                        .predicate
                        .iter_mut()
                        .flat_map(|p| &mut p.inputs);
                    for input in inputs {
                        if *input == vizier_content_magic::TargetPredicateInput::Subtype(from) {
                            *input = vizier_content_magic::TargetPredicateInput::Subtype(to);
                        }
                    }
                }
                if result.subtypes.contains(&from) {
                    let to = catalog
                        .registries
                        .subtypes
                        .id_for(to.oracle_name())
                        .ok_or(CharacteristicError::UnknownEffectSelector)?;
                    replace_subtype(&mut result.to_mut().subtypes, from, to);
                }
            }
        }
    }
    Ok(result)
}

fn replace_subtype(subtypes: &mut Vec<SubtypeId>, from: SubtypeId, to: SubtypeId) {
    for subtype in subtypes.iter_mut() {
        if *subtype == from {
            *subtype = to;
        }
    }
    subtypes.sort_unstable();
    subtypes.dedup();
}

#[cfg(test)]
pub(super) fn assert_color_alternative_substitution(catalog: &DefinitionCatalog) {
    use crate::state::Color;
    let condition = PermanentSetCondition {
        predicate: vizier_content_magic::PermanentSetPredicate {
            color: Some(PermanentSetColor::AnyOfTwo(
                vizier_content_magic::ManaColor::White,
                vizier_content_magic::ManaColor::Black,
            )),
            ..vizier_content_magic::PermanentSetPredicate::default()
        },
        negated: false,
        quantifier: vizier_content_magic::PermanentSetQuantifier::AnyPermanent,
    };
    let changed = substitute_permanent_condition(
        catalog,
        &condition,
        &[TextWordSubstitution::Color {
            from: Color::White,
            to: Color::Blue,
        }],
    )
    .unwrap();
    assert_eq!(
        changed.predicate.color,
        Some(PermanentSetColor::AnyOfTwo(
            vizier_content_magic::ManaColor::Blue,
            vizier_content_magic::ManaColor::Black
        ))
    );
    let collapsed = substitute_permanent_condition(
        catalog,
        &changed,
        &[TextWordSubstitution::Color {
            from: Color::Blue,
            to: Color::Black,
        }],
    )
    .unwrap();
    assert_eq!(
        collapsed.predicate.color,
        Some(PermanentSetColor::Constant(
            vizier_content_magic::ManaColor::Black
        ))
    );
    assert_eq!(
        condition.predicate.color,
        Some(PermanentSetColor::AnyOfTwo(
            vizier_content_magic::ManaColor::White,
            vizier_content_magic::ManaColor::Black
        ))
    );
}
