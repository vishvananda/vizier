//! Exact activated shapes shared by class coverage and rendering.
//!
//! `{cost}: this creature gets +P/+T until end of turn`, `{cost}: Regenerate
//! this creature`, `{cost}, {T}: Tap target creature` and `{T}: Add {M}` are
//! among the commonest non-keyword sentences on compiling cards. The class compiler proves a card prints exactly such a shape by
//! decoding its one compiled ability here, never by reading Oracle text; the
//! class generator then compares these typed parameters with the ones its
//! text pattern bound.

use std::collections::BTreeSet;

use vizier_rules::DurationKind;

use crate::ability_contract::unstaged_metadata_except_activation;
use crate::rules_text::{
    DecodedPump, decode_added_mana, decode_pump, decode_regenerate, decode_set_tapped,
};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone,
    ActivationAuthority, ActivationDefinition, ActivationSourceDisposition, ActivationTiming,
    ActivationTracking, DefinitionCatalog, ManaKind, ManaSymbol, NumberExpr, TargetChooser,
    TargetGroupDefinition, TargetPredicate,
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

/// A plain paid activation whose only effect regenerates its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedRegenerate {
    pub cost: Vec<ManaSymbol>,
    pub once_each_turn: bool,
}

/// A paid activation, tapping its source or not, whose only effect taps its
/// one target creature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedTapTarget {
    pub cost: Vec<ManaSymbol>,
    pub taps_source: bool,
    pub once_each_turn: bool,
}

/// A mana ability whose only cost is tapping its source and whose only effect
/// adds one mana of one fixed kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivatedTapMana {
    pub kind: ManaKind,
}

struct PlainActivation {
    cost: Vec<ManaSymbol>,
    taps_source: bool,
    once_each_turn: bool,
}

/// An activated ability on the battlefield that pays a generic or single-color
/// mana cost, taps its source or not, and otherwise pays, chooses and
/// restricts nothing beyond once-each-turn tracking. Its targets and effect
/// are the caller's to decode.
fn plain_activation(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<PlainActivation> {
    if ability.kind != AbilityKind::Activated
        || !unstaged_metadata_except_activation(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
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
    // Exhaustively account for the activation: a mana cost, the tap and at
    // most the once-each-turn tracking, nothing else paid, chosen or restricted.
    let plain = ActivationDefinition {
        loyalty_cost: None,
        mana_cost: activation.mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: activation.taps_source,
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
    if *activation != Box::new(plain) {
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
    Some(PlainActivation {
        cost,
        taps_source: activation.taps_source,
        once_each_turn,
    })
}

/// Decode the pump shape from typed definitions. Any other cost, restriction,
/// recipient, duration or extra behavior returns `None`.
#[must_use]
pub fn decode_activated_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedPump> {
    let plain = plain_activation(catalog, ability)?;
    if plain.taps_source
        || !ability.targets.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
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
        cost: plain.cost,
        power,
        toughness,
        once_each_turn: plain.once_each_turn,
    })
}

/// Decode the regenerate shape from typed definitions: the ability's one
/// program regenerates its source and it does nothing else.
#[must_use]
pub fn decode_activated_regenerate(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedRegenerate> {
    let plain = plain_activation(catalog, ability)?;
    if plain.taps_source || !ability.targets.is_empty() || !resolution_only(ability) {
        return None;
    }
    decode_regenerate(catalog, ability).ok()?;
    Some(ActivatedRegenerate {
        cost: plain.cost,
        once_each_turn: plain.once_each_turn,
    })
}

/// Decode the tap-target shape from typed definitions: one target creature,
/// chosen by the controller, that the ability's one program taps.
#[must_use]
pub fn decode_activated_tap_target(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedTapTarget> {
    let plain = plain_activation(catalog, ability)?;
    let creature = TargetGroupDefinition {
        maximum_source_counter: None,
        minimum: 1,
        maximum: 1,
        predicate: TargetPredicate::PermanentTypes(vec![
            catalog.registries.card_types.id_for("Creature")?,
        ]),
        distinct: true,
        chooser: TargetChooser::AbilityController,
    };
    if ability.targets.as_slice() != [creature]
        || !resolution_only(ability)
        || !decode_set_tapped(catalog, ability).ok()?
    {
        return None;
    }
    Some(ActivatedTapTarget {
        cost: plain.cost,
        taps_source: plain.taps_source,
        once_each_turn: plain.once_each_turn,
    })
}

/// Decode the tap-mana shape from typed definitions: a mana ability paid by
/// the tap alone, restricted by nothing, whose one program adds one mana of a
/// fixed kind. A paid, chosen-kind, multiple or restricted addition returns
/// `None`.
#[must_use]
pub fn decode_activated_tap_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ActivatedTapMana> {
    plain_tap_mana(catalog, ability, false)?;
    match decode_added_mana(catalog, ability).ok()? {
        (Some(kind), 1) => Some(ActivatedTapMana { kind }),
        _ => None,
    }
}

/// A tap-only ability adding one mana of either of two distinct kinds.
#[must_use]
pub fn decode_activated_tap_mana_choice(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<Vec<ManaKind>> {
    plain_tap_mana(catalog, ability, true)?;
    let choices = crate::rules_text::decode_mana_choices(catalog, ability).ok()?;
    let [first, second] = choices.as_slice() else {
        return None;
    };
    let ([first], [second]) = (first.as_slice(), second.as_slice()) else {
        return None;
    };
    (*first != *second).then(|| vec![*first, *second])
}

/// A tap-only ability adding exactly one mana chosen from the five colors.
#[must_use]
pub fn decode_activated_tap_mana_any_color(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<()> {
    plain_tap_mana(catalog, ability, true)?;
    let choices = crate::rules_text::decode_mana_choices(catalog, ability).ok()?;
    let colors = [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
    ];
    (choices.len() == colors.len()
        && colors.iter().all(|color| {
            choices
                .iter()
                .filter(|choice| choice.as_slice() == [*color])
                .count()
                == 1
        }))
    .then_some(())
}

/// A tap-only, one-mana color choice followed by positive controller damage.
#[must_use]
pub fn decode_activated_tap_mana_damage(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<(Vec<ManaKind>, i64)> {
    plain_tap_mana(catalog, ability, true)?;
    let amount = crate::rules_text::decode_mana_controller_damage(catalog, ability)?;
    if decode_added_mana(catalog, ability).ok()? != (None, 1) {
        return None;
    }
    let choices = &ability.activation.as_ref()?.mana_kind_choices;
    if !matches!(choices.len(), 2 | 5)
        || choices.iter().collect::<BTreeSet<_>>().len() != choices.len()
        || choices.contains(&ManaKind::Colorless)
    {
        return None;
    }
    Some((choices.clone(), amount))
}

fn plain_tap_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    choice: bool,
) -> Option<()> {
    if ability.kind != AbilityKind::Activated
        || !unstaged_metadata_except_activation(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::ManaAbility])
        || !ability.targets.is_empty()
        || !resolution_only(ability)
    {
        return None;
    }
    let activation = ability.activation.as_ref()?;
    let tap = ActivationDefinition {
        loyalty_cost: None,
        mana_cost: activation.mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: true,
        untaps_source: false,
        source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None,
        is_mana_ability: true,
        notes_mana_kind_slot: None,
        mana_kind_choices: if choice {
            activation.mana_kind_choices.clone()
        } else {
            Vec::new()
        },
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        tracking: ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        cost_adjustment: None,
        mana_colors_among: None,
    };
    if *activation != Box::new(tap)
        || activation.mana_cost.is_some_and(|cost| {
            catalog
                .cost(cost)
                .is_none_or(|cost| !cost.symbols.is_empty())
        })
    {
        return None;
    }
    Some(())
}

/// The ability's only program is its resolution.
fn resolution_only(ability: &AbilityDefinition) -> bool {
    ability.programs.resolution.is_some()
        && ability.programs
            == AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            }
}
