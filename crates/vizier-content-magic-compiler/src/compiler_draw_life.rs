//! Oracle count bindings for ordered draws followed by equal life loss.
use crate::semantic_tag::players::{
    BOUND_DRAW_LIFE_CHOSEN_X, BOUND_DRAW_LIFE_DEVOTION, BOUND_DRAW_LIFE_MANA_COLORS,
    BOUND_DRAW_LIFE_PERMANENTS, EFFECT_BOUND_DRAW_LIFE,
};
use crate::{AbilityAst, AbilityKind, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_content_magic::draw_life_program::{self, Count};
use vizier_rules::{Program, ProgramKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawLifeCount {
    ChosenX,
    CommanderManaValue,
    Devotion(crate::ManaColor),
    Creatures(Option<String>),
    ManaColorsSpent,
}

pub(super) fn draw_then_loss(count: DrawLifeCount) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::BoundDrawAndLifeLoss {
        count,
        recipient: EffectRecipient::AbilityController,
    })
}

pub(super) fn chosen_x() -> (AbilityAst, &'static str, &'static str) {
    bound_spell(DrawLifeCount::ChosenX)
}

pub(super) fn targeted_chosen_x() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)],
            vec![EffectSpec::Primitive(
                EffectPrimitive::BoundDrawAndLifeLoss {
                    count: DrawLifeCount::ChosenX,
                    recipient: EffectRecipient::Target,
                },
            )],
            None,
        ),
        "card_flow.bound_draw_life",
        "card_flow.bound_draw_life",
    )
}

pub(crate) fn bound_spell(count: DrawLifeCount) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(vec![], vec![draw_then_loss(count)], None),
        "card_flow.bound_draw_life",
        "card_flow.bound_draw_life",
    )
}

fn count(spec: &crate::AbilitySpec) -> Option<&DrawLifeCount> {
    match spec.effects.as_slice() {
        [
            EffectSpec::Primitive(EffectPrimitive::BoundDrawAndLifeLoss {
                count,
                recipient: EffectRecipient::AbilityController,
            }),
        ] => Some(count),
        _ => None,
    }
}

pub(super) fn subtype(spec: &crate::AbilitySpec) -> Option<&str> {
    match count(spec)? {
        DrawLifeCount::Creatures(Some(subtype)) => Some(subtype),
        _ => None,
    }
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if !spec.targets.is_empty() {
        return (spec.kind == AbilityKind::Spell
            && spec.targets == [crate::ability_spec::one(crate::TargetSpecPredicate::Player)]
            && matches!(
                spec.effects.as_slice(),
                [EffectSpec::Primitive(
                    EffectPrimitive::BoundDrawAndLifeLoss {
                        count: DrawLifeCount::ChosenX,
                        recipient: EffectRecipient::Target,
                    }
                )]
            ))
        .then(draw_life_program::targeted_chosen_x);
    }
    let count = match count(spec)? {
        DrawLifeCount::ChosenX => Count::ChosenX,
        DrawLifeCount::CommanderManaValue => Count::CommanderManaValue,
        DrawLifeCount::Devotion(color) => Count::Devotion(*color),
        DrawLifeCount::Creatures(subtype) => {
            Count::Creatures(subtype.as_ref().map(|_| crate::SubtypeId::from_index(0)))
        }
        DrawLifeCount::ManaColorsSpent => Count::ManaColorsSpent,
    };
    let kind = match spec.kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    Some(draw_life_program::program(count, kind))
}

pub(super) fn registered_program(
    ability: &crate::CompiledAbility,
    registries: &crate::SemanticRegistries,
) -> Result<Program, crate::CatalogError> {
    let Some(subtype) = subtype(&ability.spec) else {
        return Ok(ability.program.clone());
    };
    let id = registries
        .subtypes
        .id_for(subtype)
        .ok_or(crate::CatalogError::MissingSemantic)?;
    Ok(draw_life_program::program(
        Count::Creatures(Some(id)),
        ability.program.kind,
    ))
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::BoundDrawAndLifeLoss { count, recipient }) = effect
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(hash, EFFECT_BOUND_DRAW_LIFE);
    match count {
        DrawLifeCount::ChosenX => hash.tag(BOUND_DRAW_LIFE_CHOSEN_X),
        DrawLifeCount::CommanderManaValue => {
            hash.tag(crate::semantic_tag::players::BOUND_DRAW_LIFE_COMMANDER);
        }
        DrawLifeCount::Devotion(color) => {
            hash.tag(BOUND_DRAW_LIFE_DEVOTION);
            hash.tag(color.runtime_bit());
        }
        DrawLifeCount::Creatures(subtype) => {
            hash.tag(BOUND_DRAW_LIFE_PERMANENTS);
            if let Some(subtype) = subtype {
                hash.bytes(subtype.as_bytes());
            }
        }
        DrawLifeCount::ManaColorsSpent => hash.tag(BOUND_DRAW_LIFE_MANA_COLORS),
    }
    crate::hash::hash_effect_recipient(hash, *recipient);
    true
}

pub(super) fn registered_ability<'a>(
    ability: &'a crate::CompiledAbility,
    registries: &crate::SemanticRegistries,
) -> Result<std::borrow::Cow<'a, crate::CompiledAbility>, crate::CatalogError> {
    if subtype(&ability.spec).is_none() {
        return Ok(std::borrow::Cow::Borrowed(ability));
    }
    let mut bound = ability.clone();
    bound.program = registered_program(ability, registries)?;
    Ok(std::borrow::Cow::Owned(bound))
}

#[cfg(test)]
#[path = "compiler_draw_life_tests.rs"]
pub(crate) mod tests;
