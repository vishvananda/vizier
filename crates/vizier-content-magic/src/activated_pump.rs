//! Exact activated self-pump behavior shared by class coverage and rendering.
//!
//! `{cost}: this creature gets +P/+T until end of turn` is the commonest
//! non-keyword sentence among compiling cards. The class compiler proves a
//! card prints exactly that shape by decoding its one compiled ability here,
//! never by reading Oracle text; the class generator then compares these
//! typed parameters with the ones its text pattern bound.

use vizier_rules::DurationKind;

use crate::ability_contract::unstaged_metadata_except_activation;
use crate::rules_text::{DecodedPump, decode_pump};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, ActivationAuthority, ActivationDefinition,
    ActivationSourceDisposition, ActivationTiming, ActivationTracking, DefinitionCatalog,
    ManaSymbol, NumberExpr,
};

/// A plain paid activation whose only effect pumps its source until end of
/// turn. `once_each_turn` is the sole activation restriction it may carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedPump {
    pub cost: Vec<ManaSymbol>,
    pub power: i64,
    pub toughness: i64,
    pub once_each_turn: bool,
}

/// Decode the shape from typed definitions. Any other cost, restriction,
/// recipient, duration or extra behavior returns `None`.
#[must_use]
pub fn decode_activated_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedPump> {
    if ability.kind != AbilityKind::Activated
        || !unstaged_metadata_except_activation(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
        || !ability.traits.is_empty()
    {
        return None;
    }
    let activation = ability.activation.as_ref()?;
    let once_each_turn = match activation.tracking {
        ActivationTracking::None => false,
        ActivationTracking::OnceEachTurn => true,
        ActivationTracking::PowerUp
        | ActivationTracking::Exhaust
        | ActivationTracking::OncePerObject
        | ActivationTracking::ThisAbilityThisTurn
        | ActivationTracking::AtMostEachTurn(_)
        | ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(_) => return None,
    };
    // Exhaustively account for the activation: a mana cost and at most the
    // once-each-turn tracking, nothing else paid, chosen or restricted.
    let plain = ActivationDefinition {
        loyalty_cost: None,
        mana_cost: activation.mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: false,
        untaps_source: false,
        source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None,
        is_mana_ability: false,
        notes_mana_kind_slot: None,
        mana_kind_choices: Vec::new(),
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        tracking: activation.tracking,
        authority: ActivationAuthority::Controller,
        cost_adjustment: None,
        mana_colors_among: None,
    };
    if *activation != plain {
        return None;
    }
    let cost = catalog.cost(activation.mana_cost?)?.symbols.clone();
    if cost.is_empty()
        || cost
            .iter()
            .any(|symbol| !matches!(symbol, ManaSymbol::Generic(_) | ManaSymbol::Kind(_)))
    {
        return None;
    }
    let DecodedPump {
        power: NumberExpr::Constant(power),
        toughness: NumberExpr::Constant(toughness),
        duration: DurationKind::UntilEndOfTurn,
    } = decode_pump(catalog, ability).ok()?
    else {
        return None;
    };
    Some(ActivatedPump {
        cost,
        power,
        toughness,
        once_each_turn,
    })
}
