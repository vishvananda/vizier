//! Magic's mana-cost and zone qualification over the shared checked reducer.
use super::{
    CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState, ObjectId, card_owner,
    derive_controller,
};
use crate::state::{ObjectRole, ObjectState, RegionScope, ZoneKind};
use vizier_content_magic::{CharacteristicCount, ManaColor, ManaKind};
use vizier_core::CheckedI64;
use vizier_engine::query_aggregate::{self, Error, Reduction};

fn kind_of(color: ManaColor) -> ManaKind {
    match color {
        ManaColor::White => ManaKind::White,
        ManaColor::Blue => ManaKind::Blue,
        ManaColor::Black => ManaKind::Black,
        ManaColor::Red => ManaKind::Red,
        ManaColor::Green => ManaKind::Green,
        ManaColor::Colorless => ManaKind::Colorless,
    }
}

/// The symbols of one color in the mana cost of an object state, which can be
/// one that an object had before it left its zone (rule 608.2h).
pub fn own_mana_symbols(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    color: ManaColor,
) -> Result<CheckedI64, CharacteristicError> {
    let values = super::copiable_values_for_object(object, catalog, rules)?;
    let Some(cost) = values.mana_cost else {
        return Ok(CheckedI64::new(0));
    };
    let cost = catalog
        .cost(cost)
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    vizier_content_magic::mana_symbol_count::count(&cost.symbols, kind_of(color))
        .map(CheckedI64::new)
        .ok_or(CharacteristicError::NumericOverflow)
}

pub(super) fn count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    selector: CharacteristicCount,
) -> Result<CheckedI64, CharacteristicError> {
    let (color, own, graveyard) = match selector {
        CharacteristicCount::OwnManaSymbols(color) => (color, true, false),
        CharacteristicCount::ControllerGraveyardManaSymbols(color) => (color, false, true),
        CharacteristicCount::ControllerPermanentManaSymbols(color) => (color, false, false),
        _ => return Err(CharacteristicError::UnknownEffectSelector),
    };
    let kind = kind_of(color);
    let source_state = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let game = state
        .instances
        .get(source_state.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    // Only the colored controller-permanent count represents devotion.
    // Own and graveyard counts measure actual symbols. Control is already
    // settled before any type changes that depend on devotion (rule 700.5a).
    let permanents = !own && !graveyard;
    let devotion = permanents && color != ManaColor::Colorless;
    let controller = derive_controller(state, catalog, rules, source)?
        .or_else(|| card_owner(state, source))
        .ok_or(CharacteristicError::UnknownObject)?;
    let candidates: Vec<_> = if own {
        vec![source]
    } else {
        state.objects().iter().filter_map(|(id, candidate)| {
            if candidate.game != source_state.game { return None; }
            let region = game.regions.get(candidate.location.region)?;
            let eligible = if graveyard {
                matches!(candidate.role, ObjectRole::ZoneCard) && !candidate.is_token()
                    && region.kind == ZoneKind::Graveyard
                    && region.scope == RegionScope::Player(controller)
            } else {
                matches!(&candidate.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                    && region.kind == ZoneKind::Battlefield
            };
            eligible.then_some(id)
        }).collect()
    };
    query_aggregate::integer(&candidates, None, Reduction::Sum, |id| {
        if permanents && derive_controller(state, catalog, rules, *id)? != Some(controller) {
            return Ok(None);
        }
        let object = state
            .objects()
            .get(*id)
            .ok_or(CharacteristicError::UnknownObject)?;
        let values = super::copiable_values_for_object(object, catalog, rules)?;
        let bonus = if devotion {
            vizier_content_magic::mana_symbol_count::devotion_bonus(catalog, &values.abilities)
                .ok_or(CharacteristicError::NumericOverflow)?
        } else {
            0
        };
        let Some(cost) = values.mana_cost else {
            return Ok(Some(bonus));
        };
        let cost = catalog
            .cost(cost)
            .ok_or(CharacteristicError::UnknownEffectSelector)?;
        vizier_content_magic::mana_symbol_count::count(&cost.symbols, kind)
            .and_then(|symbols| symbols.checked_add(bonus))
            .map(Some)
            .ok_or(CharacteristicError::NumericOverflow)
    })
    .map(CheckedI64::new)
    .map_err(|error| match error {
        Error::Query(error) => error,
        Error::CollectionBound | Error::Overflow => CharacteristicError::NumericOverflow,
    })
}
