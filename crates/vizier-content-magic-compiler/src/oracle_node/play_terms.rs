//! The one reader of the terms of a permission to play cards. A static
//! permission, a permission that a resolution grants and an offer as
//! something resolves all take their terms from here. Each caller refuses the
//! parts that it cannot apply, by the name of the engine gap.
//!
//! Work: one visit of each term and each cast effect.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CounterKind, EntryTerm, GrantMana, PlayTerms, SpellGraveyard};
use vizier_rules::{OfferedPart, OfferedParts};

use super::vocabulary;

pub(super) const FLASH: &str = "flash timing of a permission";
pub(super) const USE_LIMIT: &str = "use limit of a permission other than once each turn";
pub(super) const TURNS: &str = "permission on the turns of another player";
pub(super) const ADDED_COST: &str = "added cost of a cast that a resolution permits";
pub(super) const SECOND_FILTER: &str = "condition on the spell that a resolution permits";
pub(super) const ENTRY: &str = "entry change of a cast that a resolution permits";
pub(super) const ALTERNATE: &str = "alternative cost of a cast that a permission allows";
pub(super) const EFFECT: &str = "ability or other effect that a permitted spell gets";
const TWO_ENTRIES: &str = "two entry terms of one permission";
pub(super) const MANA: &str = "mana spending rule of this permission";
pub(super) const FREE: &str = "election to cast without paying the mana cost";
pub(super) const EXILED_WITH: &str = "record of the cards that a permanent's abilities exiled";

/// The engine gap of a set of cards that no permission reader takes.
pub(super) fn card_set_gap(cards: &ir::ObjectSet) -> &'static str {
    let filter = if let ir::ObjectSet::Zone { filter, .. }
    | ir::ObjectSet::Matching { filter, .. } = cards
    {
        Some(filter)
    } else {
        None
    };
    if filter.is_some_and(names_exiled_with) {
        EXILED_WITH
    } else {
        "permission for this set of cards"
    }
}

fn names_exiled_with(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(members) = filter {
        members.iter().any(names_exiled_with)
    } else {
        matches!(filter, ir::ObjectFilter::ExiledWith(_))
    }
}

/// The terms of one permission.
pub(super) struct Read<'a> {
    pub terms: PlayTerms,
    pub limit: Option<&'a ir::PlayLimit>,
    pub during: Option<&'a ir::PlayerSet>,
    /// A cost that the cast pays in addition to the others (rule 601.2f).
    pub added: Option<&'a ir::Operand>,
    /// A cost that the cast pays instead of the mana cost (rule 118.9).
    pub alternate: Option<&'a ir::Operand>,
    /// The spells that get the entry term.
    pub entry_spells: Option<&'a ir::ObjectFilter>,
    pub cast_filter: Option<&'a ir::ObjectFilter>,
    pub condition: Option<&'a ir::Condition>,
}

/// The error is the engine gap that the first unread term needs.
pub(super) fn read<'a>(
    terms: Option<&'a ir::PlayTerms>,
    cast_effects: Option<&'a [ir::PermissionCastEffect]>,
) -> Result<Read<'a>, &'static str> {
    let mut read = Read {
        terms: PlayTerms::NORMAL,
        limit: None,
        during: None,
        added: None,
        alternate: None,
        entry_spells: None,
        cast_filter: None,
        condition: None,
    };
    if let Some(ir::PlayTerms {
        limit,
        during,
        cost,
        spend_as,
        into_exile,
        condition,
        effects,
        flash,
        may_look,
        then,
        face_down,
        cast_filter,
    }) = terms
    {
        read.limit = limit.as_ref();
        read.during = during.as_ref();
        read.cast_filter = cast_filter.as_deref();
        match cost {
            ir::PlayCost::Normal => {}
            ir::PlayCost::Free => read.terms.free = true,
            ir::PlayCost::Additional(cost) => read.added = Some(cost),
            ir::PlayCost::Alternate(cost) => read.alternate = Some(cost),
            ir::PlayCost::Using(_) => {
                return Err("keyword cost that a permission gives to other cards");
            }
            ir::PlayCost::Reduced(_) => {
                return Err("cost reduction of a cast that a permission allows");
            }
        }
        read.terms.mana = match spend_as {
            None => GrantMana::Normal,
            Some(ir::SpendAs::AnyColor) => GrantMana::AnyColor,
            Some(ir::SpendAs::AnyType) => GrantMana::AnyType,
            Some(ir::SpendAs::ColorlessAsAnyColor) => GrantMana::ColorlessAsAnyColor,
            Some(ir::SpendAs::SnowAsAnyColor | ir::SpendAs::ColorAsAnyColor(_)) => {
                return Err("spending rule for one kind of mana");
            }
        };
        if *into_exile {
            read.terms.graveyard = SpellGraveyard::Exile;
        }
        read.condition = condition.as_ref();
        if !effects.is_empty() {
            let (entry, spells) = entry_effect(effects).ok_or(EFFECT)?;
            read.terms.entry = entry;
            read.entry_spells = spells;
        }
        if *flash {
            return Err(FLASH);
        }
        if *may_look {
            return Err("look at the cards of a permission");
        }
        if let Some(destination) = then {
            if *into_exile || !matches!(destination, ir::Destination::OwnersLibraryBottom) {
                return Err("destination of a card that a permission plays");
            }
            read.terms.graveyard = SpellGraveyard::OwnersLibraryBottom;
        }
        if face_down.is_some() {
            return Err("face-down cast that a permission allows");
        }
    }
    for effect in cast_effects.unwrap_or_default() {
        match effect {
            ir::PermissionCastEffect::ReplaceStackGraveyard { destination } => {
                let term = if matches!(destination, ir::Destination::Exile) {
                    SpellGraveyard::Exile
                } else if matches!(destination, ir::Destination::OwnersLibraryBottom) {
                    SpellGraveyard::OwnersLibraryBottom
                } else {
                    return Err("this destination of a permitted spell that leaves the stack");
                };
                if read.terms.graveyard != SpellGraveyard::Unchanged && read.terms.graveyard != term
                {
                    return Err("conflicting destinations of a permitted spell");
                }
                read.terms.graveyard = term;
            }
            ir::PermissionCastEffect::EnterBattlefieldWithCounters { spell, counters } => {
                if read.terms.entry != EntryTerm::None {
                    return Err(TWO_ENTRIES);
                }
                read.terms.entry = entry(counters)?;
                read.entry_spells = Some(spell);
            }
        }
    }
    Ok(read)
}

impl Read<'_> {
    /// Take "pay life equal to its mana value rather than pay its mana cost"
    /// as a term. A grant and an offer price a cast so; a static permission
    /// states its price in its own way.
    pub(super) fn price_in_life(&mut self) {
        if self.alternate.is_some_and(life_for_mana_value) {
            self.alternate = None;
            self.terms.life = true;
        }
    }
}

impl Read<'_> {
    /// Take "by discarding a card rather than paying its mana cost" (rule
    /// 118.9). Only an offer states this price.
    pub(super) fn price_in_parts(&mut self) -> OfferedParts {
        let mut parts = OfferedParts::default();
        if self.alternate.is_some_and(discard_a_card) {
            self.alternate = None;
            self.terms.free = true;
            parts = parts.with(OfferedPart::DiscardCard);
        } else if self.alternate.is_some_and(suspend_cost) {
            self.alternate = None;
            self.terms.free = true;
            parts = parts.with(OfferedPart::SuspendCost);
        } else if let Some(generic) = self.alternate.and_then(generic_mana) {
            self.alternate = None;
            self.terms.free = true;
            parts = parts.with_generic(generic);
        }
        parts
    }
}

fn discard_a_card(cost: &ir::Operand) -> bool {
    let ir::Operand::Cost(cost) = cost else {
        return false;
    };
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Discard {
            count: ir::Expr::Constant(1),
            filter: ir::ObjectFilter::Any,
            random: false,
        }]
    )
}

/// "... by paying {1}".
fn generic_mana(cost: &ir::Operand) -> Option<u8> {
    let ir::Operand::Cost(cost) = cost else {
        return None;
    };
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() else {
        return None;
    };
    // Only {1} is read. The grammar reads "exile up to one target card. If
    // you do" as a cost that may be declined, so the one card with another
    // price (Blue Mage's Cane) would ask a question that it does not print.
    u8::try_from(*amount).ok().filter(|&amount| amount == 1)
}

fn suspend_cost(cost: &ir::Operand) -> bool {
    let ir::Operand::Cost(cost) = cost else {
        return false;
    };
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Keyword {
            action: ir::CostKeyword::Suspend,
            amount: None,
        }]
    )
}

/// "... by paying life equal to its mana value": "it" is the spell that is
/// cast.
pub(super) fn life_for_mana_value(cost: &ir::Operand) -> bool {
    let ir::Operand::Cost(cost) = cost else {
        return false;
    };
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::LifeEqualToOwnManaValue
            | ir::CostPart::Life(ir::Expr::Earlier {
                what: ir::EarlierObjects::It,
                measure: ir::ObjectMeasure::Of(ir::Property::ManaValue),
                result: None,
                filter: None,
                by: None,
            })]
    )
}

fn entry(
    counters: &[(oracle_ir::counter::CounterKind, ir::Expr)],
) -> Result<EntryTerm, &'static str> {
    let [(kind, ir::Expr::Constant(count))] = counters else {
        return Err("these entry counters of a permitted spell");
    };
    match (vocabulary::resolved_counter(kind), count) {
        (Some(CounterKind::Finality), 1) => Ok(EntryTerm::Finality),
        (Some(CounterKind::PlusOnePlusOne), 1) => Ok(EntryTerm::PlusOne),
        (Some(CounterKind::PlusOnePlusOne), 2) => Ok(EntryTerm::TwoPlusOne),
        (Some(_) | None, _) => Err("these entry counters of a permitted spell"),
    }
}

/// The entry change that the effects of a permission state, and the spells
/// that they name: at most one description of spells, then one change.
fn entry_effect(effects: &[ir::Operand]) -> Option<(EntryTerm, Option<&ir::ObjectFilter>)> {
    let (spells, effect) = match effects {
        [ir::Operand::Filter(spells), effect] => (Some(spells), effect),
        [effect] => (None, effect),
        _ => return None,
    };
    let effect = if let ir::Operand::List(members) = effect {
        let [member] = members.as_slice() else {
            return None;
        };
        member
    } else {
        effect
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = effect
    else {
        return None;
    };
    if family != "SpellEffect" && family != "EnterFlag" {
        return None;
    }
    let entry = match (form.as_str(), operands.as_slice()) {
        ("EntersTapped", []) => EntryTerm::Tapped,
        ("EntersWithACounter", [kind]) if is_finality(kind) => EntryTerm::Finality,
        ("EntersWithACounter", [kind]) if is_plus_one(kind) => EntryTerm::PlusOne,
        ("EntersWithNumberCounters", [count, kind]) if is_plus_one(kind) && is_two(count) => {
            EntryTerm::TwoPlusOne
        }
        _ => return None,
    };
    Some((entry, spells))
}

fn is_finality(kind: &ir::Operand) -> bool {
    matches!(kind, ir::Operand::Vocabulary { family, form }
        if family == "CounterType" && form == "FinalityCounter")
}

fn is_plus_one(kind: &ir::Operand) -> bool {
    matches!(kind, ir::Operand::Term { family, form, operands }
        if family == "CounterType"
            && form == "PTCounter"
            && matches!(operands.as_slice(), [ir::Operand::Integer(1), ir::Operand::Integer(1)]))
}

fn is_two(count: &ir::Operand) -> bool {
    matches!(
        count,
        ir::Operand::Integer(2) | ir::Operand::Number(ir::Expr::Constant(2))
    )
}
