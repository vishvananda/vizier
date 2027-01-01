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
    let mut output = TokenBuilder::default();
    let (actual, allowed_as) = match permission {
        crate::StaticManaPermission::SpendAs { actual, allowed_as } => (actual, allowed_as),
        crate::StaticManaPermission::OwnAbilities {
            actual, any_type, ..
        } => {
            output.text("You may spend ");
            if let Some(actual) = actual {
                output.token(RulesTextToken::Color(
                    mana_kind_color(actual),
                    TermCase::Lowercase,
                ));
                output.text(" ");
            }
            output.text(if any_type {
                "mana as though it were mana of any type on this creature's abilities."
            } else {
                "mana as though it were mana of any color on this creature's abilities."
            });
            return output.finish();
        }
        crate::StaticManaPermission::Any { everyone, types } => {
            output.text(if everyone {
                "Players may spend mana as though it were mana of any "
            } else {
                "You may spend mana as though it were mana of any "
            });
            output.text(if types { "type." } else { "color." });
            return output.finish();
        }
    };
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

pub(super) fn filtered_spell_reduction(
    catalog: &crate::DefinitionCatalog,
    card_types: u8,
    colors: Option<crate::ColorSet>,
    generic: u32,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    if let Some(colors) = colors {
        if colors.bits() == 0 {
            output.text("Colorless");
        }
        for (index, color) in crate::ManaColor::ALL
            .into_iter()
            .filter(|color| colors.contains(*color))
            .enumerate()
        {
            let case = if index == 0 {
                TermCase::Capitalized
            } else {
                output.text(" or ");
                TermCase::Lowercase
            };
            output.token(RulesTextToken::Color(color, case));
        }
        output.text(" ");
    }
    append_spell_types(&mut output, catalog, card_types, colors.is_none());
    output.text("spells you cast cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" less to cast.");
    output.finish()
}

fn append_spell_types(
    output: &mut TokenBuilder,
    catalog: &crate::DefinitionCatalog,
    card_types: u8,
    capitalize: bool,
) {
    for (index, kind) in crate::RegionCardType::ALL
        .into_iter()
        .filter(|kind| kind.runtime_bit() & card_types != 0)
        .enumerate()
    {
        if index > 0 {
            output.text("or ");
        }
        let name = kind.oracle_name();
        let capitalized = index == 0 && capitalize;
        if let Some(id) = catalog.registries.card_types.id_for(name) {
            output.token(RulesTextToken::CardType(
                id,
                if capitalized {
                    TermCase::Capitalized
                } else {
                    TermCase::Lowercase
                },
            ));
        } else if capitalized {
            output.text(name);
        } else {
            output.text(name.to_ascii_lowercase());
        }
        output.text(" ");
    }
}

pub(super) fn filtered_spell_increase(
    catalog: &crate::DefinitionCatalog,
    payer: crate::SpellCostPayer,
    card_types: u8,
    exclude: bool,
    generic: u32,
) -> Vec<RulesTextToken> {
    use crate::SpellCostPayer;
    let mut output = TokenBuilder::default();
    if card_types == 0 || exclude {
        output.text("Spells");
    } else {
        append_spell_types(&mut output, catalog, card_types, true);
        output.text("spells");
    }
    match payer {
        SpellCostPayer::Any => {}
        SpellCostPayer::SourceController => output.text(" you cast"),
        SpellCostPayer::Opponent => output.text(" your opponents cast"),
        SpellCostPayer::Nonactive => output.text(" cast on other players' turns"),
        SpellCostPayer::SourceAttachedPlayer => output.text(" enchanted player casts"),
    }
    if exclude {
        output.text(" that aren't ");
        append_spell_types(&mut output, catalog, card_types, false);
        output.text("spells");
    }
    output.text(" cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        generic,
    )));
    output.text(" more to cast.");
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

pub(super) fn conditional_self_reduction(
    generic: u32,
    colored: Option<crate::ColoredCostReduction>,
    suffix: &'static str,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("This spell costs ");
    if generic > 0 || colored.is_none() {
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
            generic,
        )));
    }
    if let Some(colored) = colored {
        let kinds = [
            crate::ManaKind::White,
            crate::ManaKind::Blue,
            crate::ManaKind::Black,
            crate::ManaKind::Red,
            crate::ManaKind::Green,
        ];
        for (kind, units) in kinds.into_iter().zip(colored.units) {
            for _ in 0..units {
                output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
            }
        }
    }
    output.text(suffix);
    output.finish()
}

pub(super) fn drought_text(modifier: crate::StaticCostModifier<'_>) -> &'static str {
    match modifier {
        crate::StaticCostModifier::MorphCostIncrease { .. }
        | crate::StaticCostModifier::Spell { .. }
        | crate::StaticCostModifier::SpellColored { .. }
        | crate::StaticCostModifier::InstantSorcerySpellReduction { .. }
        | crate::StaticCostModifier::FilteredSpellIncrease { .. }
        | crate::StaticCostModifier::FilteredSpellReduction { .. }
        | crate::StaticCostModifier::SpellSubtypeReduction { .. }
        | crate::StaticCostModifier::SpellReduction { .. }
        | crate::StaticCostModifier::SpellGraveyardNameReduction { .. }
        | crate::StaticCostModifier::SpellChosenCardTypeReduction { .. }
        | crate::StaticCostModifier::SpellChosenColorReduction { .. }
        | crate::StaticCostModifier::FilteredSpellAdjustment { .. }
        | crate::StaticCostModifier::SelfSpellReductionByCount { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfBargained { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfControlsSubtype { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfCondition { .. }
        | crate::StaticCostModifier::SelfSpellReductionIfTargetMatches { .. }
        | crate::StaticCostModifier::SelfSpellIncreaseIfTargetMatches { .. }
        | crate::StaticCostModifier::SpellTargetReduction { .. }
        | crate::StaticCostModifier::ControllerNonmanaActivationReduction { .. }
        | crate::StaticCostModifier::ActivatedAbility { .. }
        | crate::StaticCostModifier::ActivationAdjustment { .. } => {
            unreachable!("generic cost modifiers render in the caller")
        }
        crate::StaticCostModifier::CommanderSpellReductionPerCast => {
            "Your commander costs {1} less to cast for each time it's been cast from the command zone this game."
        }
        crate::StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol => {
            "Spells cost an additional \"Sacrifice a Swamp\" to cast for each black mana symbol in their mana costs."
        }
        crate::StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => {
            "Activated abilities cost an additional \"Sacrifice a Swamp\" to activate for each black mana symbol in their activation costs."
        }
    }
}
