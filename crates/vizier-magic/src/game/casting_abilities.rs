//! The casting abilities of a card: the ones that its face prints and that it
//! still has, with the ones that a rule or an effect gives to it (rules 113.6
//! and 613.1f). Every reader of a graveyard casting cost asks here, natively
//! and for a recipient.
//!
//! The characteristics of the card are `None` in a release that gives no
//! casting ability: the card then has what its face prints.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::sync::Arc;

use vizier_content_magic::{
    CostExprId, EscapeDefinition, FaceDefId, FaceDefinition, GrantedCasting, StaticRestriction,
};

use super::{MagicEngine, ObjectId};
use crate::CardPack;
use crate::state::CurrentCharacteristics;

/// The characteristics that this module reads of `object`.
pub(in crate::game) fn held(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<Arc<CurrentCharacteristics>> {
    engine
        .pack
        .rules_graveyard_cards()
        .then(|| engine.current_characteristics_shared(object).ok())
        .flatten()
}

/// The casting abilities that rules and effects give to a card.
pub(crate) fn granted<'a>(
    pack: &'a CardPack,
    current: Option<&'a CurrentCharacteristics>,
) -> impl Iterator<Item = GrantedCasting> + 'a {
    current
        .filter(|_| pack.rules_graveyard_cards())
        .into_iter()
        .flat_map(|current| &current.abilities)
        .filter_map(|ability| pack.catalog().ability(*ability))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|program| match pack.static_restriction(*program) {
            Some(StaticRestriction::CastingAbility(grant)) => Some(*grant),
            Some(_) | None => None,
        })
}

/// Whether the card still has the printed ability with this keyword. A face
/// that names no such keyword states the ability by its cost alone.
fn keeps(
    pack: &CardPack,
    face: &FaceDefinition,
    current: Option<&CurrentCharacteristics>,
    name: &str,
) -> bool {
    let Some(current) = current else {
        return true;
    };
    pack.catalog()
        .registries
        .keywords
        .id_for(name)
        .is_none_or(|keyword| {
            !face.keywords.contains(&keyword) || current.keywords.contains(&keyword)
        })
}

/// The mana cost of a card as the price that a granted ability asks. A card
/// with no mana cost has no such price: a cost that does not exist cannot be
/// paid (rule 118.6).
fn own_mana_cost(pack: &CardPack, face: &FaceDefinition) -> Option<CostExprId> {
    pack.catalog()
        .cost(face.mana_cost)
        .is_some_and(|cost| !cost.symbols.is_empty())
        .then_some(face.mana_cost)
}

/// The default flashback price. Each other grant remains independently
/// electable under rule 118.9a.
pub(crate) fn flashback(
    pack: &CardPack,
    face: &FaceDefinition,
    current: Option<&CurrentCharacteristics>,
) -> Option<CostExprId> {
    face.flashback_cost
        .filter(|_| keeps(pack, face, current, "Flashback"))
        .or_else(|| granted(pack, current).find_map(|grant| flashback_price(pack, face, grant)))
}

fn flashback_price(
    pack: &CardPack,
    face: &FaceDefinition,
    grant: GrantedCasting,
) -> Option<CostExprId> {
    match grant {
        GrantedCasting::Flashback => own_mana_cost(pack, face),
        GrantedCasting::FixedFlashback { .. } => grant.fixed_cost_id(pack.catalog()),
        GrantedCasting::Escape { .. }
        | GrantedCasting::FixedEscape { .. }
        | GrantedCasting::Retrace
        | GrantedCasting::JumpStart
        | GrantedCasting::Mayhem
        | GrantedCasting::Harmonize => None,
    }
}

/// A quoted casting ability, resolved by its own definition. A caller
/// authorizing a cast must also verify current membership on the recipient.
pub(super) fn named_flashback(
    pack: &CardPack,
    face: &FaceDefinition,
    id: vizier_content_magic::AbilityDefId,
) -> Option<CostExprId> {
    let ability = pack.catalog().ability(id)?;
    ability.programs.continuous.iter().find_map(|program| {
        if let Some(StaticRestriction::CastingAbility(grant)) = pack.static_restriction(*program) {
            flashback_price(pack, face, *grant)
        } else {
            None
        }
    })
}

/// The escape cost of the card (rule 702.138).
pub(crate) fn escape(
    pack: &CardPack,
    face: &FaceDefinition,
    current: Option<&CurrentCharacteristics>,
) -> Option<EscapeDefinition> {
    face.escape
        .clone()
        .filter(|_| keeps(pack, face, current, "Escape"))
        .or_else(|| granted(pack, current).find_map(|grant| escape_price(pack, face, grant)))
}

fn escape_price(
    pack: &CardPack,
    face: &FaceDefinition,
    grant: GrantedCasting,
) -> Option<EscapeDefinition> {
    match grant {
        GrantedCasting::Escape { exile_count } => {
            own_mana_cost(pack, face).map(|cost| EscapeDefinition { cost, exile_count })
        }
        GrantedCasting::FixedEscape { exile_count, .. } => grant
            .fixed_cost_id(pack.catalog())
            .map(|cost| EscapeDefinition { cost, exile_count }),
        GrantedCasting::Flashback
        | GrantedCasting::FixedFlashback { .. }
        | GrantedCasting::Retrace
        | GrantedCasting::JumpStart
        | GrantedCasting::Mayhem
        | GrantedCasting::Harmonize => None,
    }
}

/// A grant named by an election. The card loses the ability on leaving
/// its graveyard, so the spell reads the definition of the elected ability.
pub(super) fn named_escape(
    pack: &CardPack,
    face: &FaceDefinition,
    id: vizier_content_magic::AbilityDefId,
) -> Option<EscapeDefinition> {
    let ability = pack.catalog().ability(id)?;
    ability.programs.continuous.iter().find_map(|program| {
        if let Some(StaticRestriction::CastingAbility(grant)) = pack.static_restriction(*program) {
            escape_price(pack, face, *grant)
        } else {
            None
        }
    })
}

/// The mana that a mayhem cast of the card pays (rule 702.187).
pub(crate) fn mayhem(
    pack: &CardPack,
    face: &FaceDefinition,
    current: Option<&CurrentCharacteristics>,
) -> Option<CostExprId> {
    face.mayhem
        .as_ref()
        .filter(|_| keeps(pack, face, current, "Mayhem"))
        .map(|mayhem| mayhem.cost.unwrap_or(face.mana_cost))
        .or_else(|| {
            granted(pack, current)
                .any(|grant| grant == GrantedCasting::Mayhem)
                .then_some(face.mana_cost)
        })
}

/// The harmonize cost of the card (rule 702.180).
pub(crate) fn harmonize(
    pack: &CardPack,
    face: &FaceDefinition,
    current: Option<&CurrentCharacteristics>,
) -> Option<CostExprId> {
    face.harmonize_cost
        .filter(|_| keeps(pack, face, current, "Harmonize"))
        .or_else(|| {
            granted(pack, current)
                .any(|grant| grant == GrantedCasting::Harmonize)
                .then(|| own_mana_cost(pack, face))
                .flatten()
        })
}

/// Whether the card has retrace (rule 702.81).
pub(crate) fn retrace(
    pack: &CardPack,
    face: FaceDefId,
    current: Option<&CurrentCharacteristics>,
) -> bool {
    printed(pack, face, current, "Retrace", super::retrace::has)
        || granted(pack, current).any(|grant| grant == GrantedCasting::Retrace)
}

/// Whether the card has jump-start (rule 702.133).
pub(crate) fn jump_start(
    pack: &CardPack,
    face: FaceDefId,
    current: Option<&CurrentCharacteristics>,
) -> bool {
    printed(pack, face, current, "Jump-start", super::jump_start::has)
        || granted(pack, current).any(|grant| grant == GrantedCasting::JumpStart)
}

fn printed(
    pack: &CardPack,
    face: FaceDefId,
    current: Option<&CurrentCharacteristics>,
    name: &str,
    has: fn(&CardPack, FaceDefId) -> bool,
) -> bool {
    has(pack, face)
        && pack
            .catalog()
            .face(face)
            .is_some_and(|face| keeps(pack, face, current, name))
}

/// Whether the card has one of the abilities that casts it from its graveyard
/// and that a grant can give.
pub(crate) fn any_granted(pack: &CardPack, current: Option<&CurrentCharacteristics>) -> bool {
    granted(pack, current).next().is_some()
}
