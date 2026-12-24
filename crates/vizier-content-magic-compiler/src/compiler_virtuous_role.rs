//! Virtuous composes the ordinary attached-token action and live count scaling.
use crate::AbilityAst;
use crate::CharacteristicCount;
use vizier_content_text::effect::CountBasis;

pub(crate) fn body() -> AbilityAst {
    crate::compiler_count_scaled::power_toughness_ast(
        crate::compiler_static::attached_creature_selector(vec![]),
        CountBasis::Measure(CharacteristicCount::SourceControllerEnchantments),
        1,
        1,
    )
}

#[cfg(test)]
pub(crate) mod tests;
