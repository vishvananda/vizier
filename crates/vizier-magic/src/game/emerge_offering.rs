//! CR 702.48: offering shares emerge's election and sacrifice. It differs in
//! three ways. The spell keeps its printed mana cost, the sacrificed
//! permanent's whole mana cost comes off the total cost (702.48c), and the
//! election permits casting at instant speed (702.48a).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{ManaKind, ManaSymbol};
use vizier_core::{ObjectId, PlayerId};

use crate::MagicEngine;
use crate::state::{Color, GameInt, ManaRequirement, ModeId, StackChoices};

pub(in crate::game) fn is_offering(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(mechanic) = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for("offering")
    else {
        return false;
    };
    super::ability(engine, object).is_some_and(|ability| ability.mechanic == mechanic)
}

/// Whether these choices cast the card with its offering.
pub(in crate::game) fn elected(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> bool {
    choices.emerged.is_paid() && is_offering(engine, object)
}

/// Whether the player can begin this cast at instant speed with an offering.
pub(in crate::game) fn permits_instant_speed(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> bool {
    is_offering(engine, object)
        && super::has_payable_election(
            engine,
            player,
            crate::game::in_flight::InFlightSubject::Cast(object),
        )
}

/// The elections of this announcement. An offering alone permits a cast at
/// instant speed, so the ordinary cast is no election then (rule 702.48a).
pub(in crate::game) fn cast_options(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Vec<ModeId> {
    let ordinary = !is_offering(engine, object)
        || engine.sorcery_timing(player)
        || engine.flash_permitted(player, object, None)
        || engine
            .card_definition(object)
            .is_some_and(|definition| engine.selected_cast_is_instant(object, definition, None))
        || crate::game::additional_cost::behold::can_offer_flash(engine, player, object)
        || crate::game::paid_flash::available(engine, object, false);
    let [decline, offer] = super::CAST_OPTIONS;
    if ordinary {
        vec![decline, offer]
    } else {
        vec![offer]
    }
}

/// The colored requirement that a symbol of this kind reduces.
const fn color(kind: ManaKind) -> Option<Color> {
    match kind {
        ManaKind::White => Some(Color::White),
        ManaKind::Blue => Some(Color::Blue),
        ManaKind::Black => Some(Color::Black),
        ManaKind::Red => Some(Color::Red),
        ManaKind::Green => Some(Color::Green),
        ManaKind::Colorless => None,
    }
}

/// Take one mana of the kind off the requirements, when they hold one.
fn take(requirements: &mut Vec<ManaRequirement>, kind: ManaKind) -> bool {
    let wanted = color(kind);
    for index in 0..requirements.len() {
        let amount = match &mut requirements[index] {
            ManaRequirement::Colored(held, amount) if Some(*held) == wanted => amount,
            ManaRequirement::Colorless(amount) if wanted.is_none() => amount,
            ManaRequirement::Generic(_)
            | ManaRequirement::Colored(..)
            | ManaRequirement::Hybrid(..)
            | ManaRequirement::Colorless(_)
            | ManaRequirement::Snow(_) => continue,
        };
        if amount.get() <= 0 {
            continue;
        }
        *amount = GameInt::new(amount.get() - 1);
        if amount.get() == 0 {
            requirements.remove(index);
        }
        return true;
    }
    false
}

/// One mana of either color stays.
fn keep_either(requirements: &mut Vec<ManaRequirement>, left: Color, right: Color) -> Option<()> {
    for requirement in requirements.iter_mut() {
        if let ManaRequirement::Hybrid(first, second, amount) = requirement
            && ((*first, *second) == (left, right) || (*first, *second) == (right, left))
        {
            *amount = GameInt::new(amount.get().checked_add(1)?);
            return Some(());
        }
    }
    requirements.push(ManaRequirement::Hybrid(left, right, GameInt::new(1)));
    Some(())
}

/// Takes one mana of either color that an earlier symbol left to choose.
fn take_either(requirements: &mut Vec<ManaRequirement>, left: Color, right: Color) -> bool {
    let Some(index) = requirements.iter().position(|requirement| {
        matches!(requirement, ManaRequirement::Hybrid(first, second, amount)
            if ((*first, *second) == (left, right) || (*first, *second) == (right, left))
                && amount.get() > 0)
    }) else {
        return false;
    };
    if let ManaRequirement::Hybrid(_, _, amount) = &mut requirements[index] {
        *amount = GameInt::new(amount.get() - 1);
        if amount.get() == 0 {
            requirements.remove(index);
        }
    }
    true
}

/// Whether the requirements hold a mana of the kind.
fn holds(requirements: &[ManaRequirement], kind: ManaKind) -> bool {
    take(&mut requirements.to_vec(), kind)
}

/// Subtract a mana cost from the total cost (rules 702.48c and 118.7): mana of
/// a type reduces that type, and any excess reduces generic mana. A Phyrexian
/// symbol reduces its color (118.7f) and a snow symbol reduces generic mana
/// (118.7g).
///
/// The payer chooses one half of each hybrid symbol (118.7e). One half that
/// takes a mana of a type is never worse than one mana of generic, so a half
/// that alone is useful is taken here. Where the cost holds both, one of the
/// two leaves and the other stays as the same hybrid: the payer chooses the
/// half with the mana that pays it. `None` where that cannot be stated: two
/// such symbols of different pairs, or a useful half beside generic mana.
pub(in crate::game) fn reduce_by_mana_cost(
    requirements: &mut Vec<ManaRequirement>,
    symbols: &[ManaSymbol],
) -> Option<GameInt> {
    let mut generic = 0_u32;
    let mut removed = 0_i64;
    let mut hybrids = Vec::new();
    let mut either = Vec::new();
    // Symbols of one type come first, so that a hybrid sees what is left.
    for symbol in symbols {
        match *symbol {
            ManaSymbol::Generic(value) => generic = generic.checked_add(value)?,
            // X is zero on the battlefield.
            ManaSymbol::Variable => {}
            ManaSymbol::Kind(kind) | ManaSymbol::Phyrexian(kind) => {
                if take(requirements, kind) {
                    removed += 1;
                } else {
                    generic = generic.checked_add(1)?;
                }
            }
            ManaSymbol::Snow => generic = generic.checked_add(1)?,
            ManaSymbol::Hybrid(..)
            | ManaSymbol::GenericHybrid(..)
            | ManaSymbol::PhyrexianHybrid(..) => hybrids.push(symbol.clone()),
        }
    }
    for symbol in hybrids {
        match symbol {
            ManaSymbol::Hybrid(left, right) | ManaSymbol::PhyrexianHybrid(left, right) => {
                let kind = match (holds(requirements, left), holds(requirements, right)) {
                    (true, true) => {
                        either.push((left, right));
                        continue;
                    }
                    (true, false) => left,
                    (false, true) => right,
                    // The cost can hold the same choice of two colors.
                    (false, false) => {
                        if let (Some(left), Some(right)) = (color(left), color(right))
                            && take_either(requirements, left, right)
                        {
                            removed += 1;
                        } else {
                            generic = generic.checked_add(1)?;
                        }
                        continue;
                    }
                };
                take(requirements, kind);
                removed += 1;
            }
            ManaSymbol::GenericHybrid(value, kind) => {
                if holds(requirements, kind) {
                    return None;
                }
                generic = generic.checked_add(u32::from(value))?;
            }
            ManaSymbol::Generic(_)
            | ManaSymbol::Kind(_)
            | ManaSymbol::Variable
            | ManaSymbol::Snow
            | ManaSymbol::Phyrexian(_) => return None,
        }
    }
    if either
        .windows(2)
        .any(|pair| pair[0] != pair[1] && pair[0] != (pair[1].1, pair[1].0))
    {
        return None;
    }
    for (left, right) in either {
        match (holds(requirements, left), holds(requirements, right)) {
            (true, true) => {
                take(requirements, left);
                take(requirements, right);
                keep_either(requirements, color(left)?, color(right)?)?;
            }
            (true, false) => {
                take(requirements, left);
            }
            (false, true) => {
                take(requirements, right);
            }
            (false, false) => {
                if !take_either(requirements, color(left)?, color(right)?) {
                    generic = generic.checked_add(1)?;
                    continue;
                }
            }
        }
        removed += 1;
    }
    let from_generic = crate::game::cost_increase::reduce_generic_cost(requirements, generic, 0)?;
    Some(GameInt::new(from_generic.get().checked_add(removed)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_reduces_its_color_and_the_excess_reduces_generic_mana() {
        // {5}{B}{B} less {B}{G}{1}: one {B}, then one generic for {G} and one
        // for {1}.
        let mut requirements = vec![
            ManaRequirement::Generic(GameInt::new(5)),
            ManaRequirement::Colored(Color::Black, GameInt::new(2)),
        ];
        let removed = reduce_by_mana_cost(
            &mut requirements,
            &[
                ManaSymbol::Generic(1),
                ManaSymbol::Kind(ManaKind::Black),
                ManaSymbol::Kind(ManaKind::Green),
            ],
        );
        assert_eq!(removed, Some(GameInt::new(3)));
        assert_eq!(
            requirements,
            vec![
                ManaRequirement::Generic(GameInt::new(3)),
                ManaRequirement::Colored(Color::Black, GameInt::new(1)),
            ]
        );
    }

    #[test]
    fn a_hybrid_takes_its_one_useful_half_and_a_phyrexian_takes_its_color() {
        // {4}{R}{R} less {R/G}{R/G}{R/G}: two {R}, then one generic.
        let requirements = vec![
            ManaRequirement::Generic(GameInt::new(4)),
            ManaRequirement::Colored(Color::Red, GameInt::new(2)),
        ];
        let mut hybrid = requirements.clone();
        let symbol = ManaSymbol::Hybrid(ManaKind::Red, ManaKind::Green);
        assert_eq!(
            reduce_by_mana_cost(&mut hybrid, &[symbol.clone(), symbol.clone(), symbol]),
            Some(GameInt::new(3))
        );
        assert_eq!(hybrid, vec![ManaRequirement::Generic(GameInt::new(3))]);
        let mut phyrexian = requirements.clone();
        assert_eq!(
            reduce_by_mana_cost(
                &mut phyrexian,
                &[ManaSymbol::Phyrexian(ManaKind::Red), ManaSymbol::Snow]
            ),
            Some(GameInt::new(2))
        );
        assert_eq!(
            phyrexian,
            vec![
                ManaRequirement::Generic(GameInt::new(3)),
                ManaRequirement::Colored(Color::Red, GameInt::new(1)),
            ]
        );
        // {2/R} can reduce {R} or two generic mana, which the payer chooses.
        let mut twobrid = requirements;
        let symbol = ManaSymbol::GenericHybrid(2, ManaKind::Red);
        assert_eq!(reduce_by_mana_cost(&mut twobrid, &[symbol]), None);
    }

    #[test]
    fn a_hybrid_with_both_colors_leaves_one_of_either() {
        // {2}{R}{G} less {R/G}: the payer chooses which color leaves.
        let mut requirements = vec![
            ManaRequirement::Generic(GameInt::new(2)),
            ManaRequirement::Colored(Color::Red, GameInt::new(1)),
            ManaRequirement::Colored(Color::Green, GameInt::new(1)),
        ];
        let symbol = ManaSymbol::Hybrid(ManaKind::Red, ManaKind::Green);
        let removed = reduce_by_mana_cost(&mut requirements, std::slice::from_ref(&symbol));
        assert_eq!(removed, Some(GameInt::new(1)));
        assert_eq!(
            requirements,
            vec![
                ManaRequirement::Generic(GameInt::new(2)),
                ManaRequirement::Hybrid(Color::Red, Color::Green, GameInt::new(1)),
            ]
        );
        // A second one takes what the first left to choose.
        let removed = reduce_by_mana_cost(&mut requirements, std::slice::from_ref(&symbol));
        assert_eq!(removed, Some(GameInt::new(1)));
        assert_eq!(
            requirements,
            vec![ManaRequirement::Generic(GameInt::new(2))]
        );
    }
}
