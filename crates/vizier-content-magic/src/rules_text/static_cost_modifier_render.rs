use super::fragments::TokenBuilder;
use super::{RulesTextToken, TermCase};

pub(super) fn render_morph_cost_increase(output: &mut TokenBuilder, generic: u32) {
    output.text("All morph costs cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" more. (This doesn't affect the cost to cast creature spells face down.)");
}

pub(super) fn mana_permission(permission: crate::StaticManaPermission) -> Vec<RulesTextToken> {
    let crate::StaticManaPermission::SpendAs { actual, allowed_as } = permission;
    let mut output = TokenBuilder::default();
    output.text("You may spend ");
    output.token(RulesTextToken::Color(
        mana_kind_color(actual),
        TermCase::Lowercase,
    ));
    output.text(" mana as though it were ");
    output.token(RulesTextToken::Color(
        mana_kind_color(allowed_as),
        TermCase::Lowercase,
    ));
    output.text(" mana.");
    output.finish()
}

pub(super) fn instant_sorcery_spell_reduction(generic: u32) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Instant and sorcery spells you cast cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" less to cast.");
    output.finish()
}

pub(super) fn spell_reduction(generic: u32) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Spells you cast cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" less to cast.");
    output.finish()
}

pub(super) fn nonmana_activation_reduction(generic: u32) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Abilities you activate that aren't mana abilities cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(
        " less to activate. This effect can't reduce the mana in that cost to less than one mana.",
    );
    output.finish()
}

pub(super) fn spell_chosen_card_type_reduction(generic: u32) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Spells you cast of the chosen type cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" less to cast.");
    output.finish()
}

pub(super) fn spell_target_reduction(generic: u32) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Spells that target this creature cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" less to cast.");
    output.finish()
}

pub(super) fn spell_colored_cost_increase(
    spell_color: crate::ManaColor,
    color: crate::ManaColor,
    amount: u32,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.token(RulesTextToken::Color(spell_color, TermCase::Capitalized));
    output.text(" spells you cast cost ");
    for _ in 0..amount {
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(
            mana_color_kind(color),
        )));
    }
    output.text(" more to cast.");
    output.finish()
}

const fn mana_color_kind(color: crate::ManaColor) -> crate::ManaKind {
    match color {
        crate::ManaColor::White => crate::ManaKind::White,
        crate::ManaColor::Blue => crate::ManaKind::Blue,
        crate::ManaColor::Black => crate::ManaKind::Black,
        crate::ManaColor::Red => crate::ManaKind::Red,
        crate::ManaColor::Green => crate::ManaKind::Green,
        crate::ManaColor::Colorless => crate::ManaKind::Colorless,
    }
}

const fn mana_kind_color(kind: crate::ManaKind) -> crate::ManaColor {
    match kind {
        crate::ManaKind::White => crate::ManaColor::White,
        crate::ManaKind::Blue => crate::ManaColor::Blue,
        crate::ManaKind::Black => crate::ManaColor::Black,
        crate::ManaKind::Red => crate::ManaColor::Red,
        crate::ManaKind::Green => crate::ManaColor::Green,
        crate::ManaKind::Colorless => crate::ManaColor::Colorless,
    }
}

pub(super) fn drought_text(modifier: crate::StaticCostModifier) -> &'static str {
    match modifier {
        crate::StaticCostModifier::MorphCostIncrease { .. }
        | crate::StaticCostModifier::Spell { .. }
        | crate::StaticCostModifier::SpellColored { .. }
        | crate::StaticCostModifier::InstantSorcerySpellReduction { .. }
        | crate::StaticCostModifier::SpellReduction { .. }
        | crate::StaticCostModifier::SpellChosenCardTypeReduction { .. }
        | crate::StaticCostModifier::SelfSpellReductionPerControlledColor { .. }
        | crate::StaticCostModifier::SelfSpellReductionPerGraveyardCreature { .. }
        | crate::StaticCostModifier::SelfSpellReductionPerPartyCreature { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfBargained { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
        | crate::StaticCostModifier::SpellTargetReduction { .. }
        | crate::StaticCostModifier::ControllerNonmanaActivationReduction { .. }
        | crate::StaticCostModifier::ActivatedAbility { .. } => {
            unreachable!("generic cost modifiers render in the caller")
        }
        crate::StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol => {
            "Spells cost an additional \"Sacrifice a Swamp\" to cast for each black mana symbol in their mana costs."
        }
        crate::StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
            "Activated abilities cost an additional \"Sacrifice a Swamp\" to activate for each black mana symbol in their activation costs."
        }
    }
}
