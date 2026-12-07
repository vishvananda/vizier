//! One Oracle Grammar face supplies both characteristic choices for Prototype.

use oracle_ir_grammar::model::ir;

use crate::{CardCoverage, Layout, NormalizedCard, compiler_prototype};

pub(super) fn declared(card: &ir::Card) -> bool {
    card.abilities
        .iter()
        .any(|ability| matches!(semantic(ability), ir::Ability::Prototype { .. }))
}

pub(super) fn bind(
    card: &mut NormalizedCard,
    coverage: &mut CardCoverage,
    parsed: &ir::Card,
) -> Option<usize> {
    let [face] = card.faces.as_slice() else {
        return None;
    };
    if !matches!(card.layout, Layout::Normal | Layout::Prototype)
        || !face
            .type_line
            .card_types
            .iter()
            .any(|kind| kind == "Creature")
    {
        return None;
    }
    let mut insets = parsed
        .abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| {
            let ir::Ability::Prototype {
                mana,
                power,
                toughness,
            } = semantic(ability)
            else {
                return None;
            };
            Some((index, mana, *power, *toughness))
        });
    let (index, mana, power, toughness) = insets.next()?;
    if insets.next().is_some() || mana.is_empty() || power < 0 || toughness < 0 {
        return None;
    }
    let mana = super::casting::parsed_mana_symbols(mana)?;
    let printed = format!(
        "Prototype {} — {power}/{toughness}",
        super::casting::printed_mana(&mana)
    );
    let stripped = crate::compiler_reminder::strip(&face.oracle_text).ok()?;
    let mut abilities = Vec::new();
    let mut seen = false;
    for line in stripped.lines().map(str::trim) {
        if line.starts_with("Prototype ") {
            if seen || line != printed {
                return None;
            }
            seen = true;
        } else {
            abilities.push(line);
        }
    }
    if !seen {
        return None;
    }
    compiler_prototype::materialize(
        card,
        coverage,
        (
            super::casting::source_mana_symbols(&mana),
            power.to_string(),
            toughness.to_string(),
        ),
        abilities.join("\n"),
    );
    Some(index)
}

fn semantic(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    ability
}
