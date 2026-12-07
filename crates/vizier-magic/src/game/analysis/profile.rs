use vizier_content_magic::{CardDefId, KeywordAbilityId, Layout, NumberExpr, SupertypeId};

use crate::CardPack;

use super::CombatAnalysisError;

#[derive(Debug)]
pub(super) struct PrintedCombatProfile {
    basic: Option<SupertypeId>,
    pub flying: Option<KeywordAbilityId>,
    pub reach: Option<KeywordAbilityId>,
}

/// Only public immutable definitions determine this gate. Hidden runtime
/// records and the actual cards in either deck are never inspected.
pub(super) fn validate(pack: &CardPack) -> Result<PrintedCombatProfile, CombatAnalysisError> {
    super::rules_profile::validate(pack)?;
    let profile = vocabulary(pack);
    if pack.catalog().cards.is_empty()
        || !pack.catalog().tokens.is_empty()
        || !pack
            .catalog()
            .cards
            .iter()
            .all(|card| admitted(pack, card.id, &profile, false))
    {
        return Err(CombatAnalysisError::UnsupportedProfile);
    }
    Ok(profile)
}

pub(super) fn validate_declared(
    pack: &CardPack,
    definitions: &std::collections::BTreeSet<CardDefId>,
) -> Result<(), CombatAnalysisError> {
    let profile = vocabulary(pack);
    if definitions
        .iter()
        .all(|id| admitted(pack, *id, &profile, false))
    {
        super::rules_profile::validate_declared(pack, definitions)
    } else {
        Err(CombatAnalysisError::UnsupportedProfile)
    }
}

pub(super) fn validate_declared_damage(
    pack: &CardPack,
    definitions: &std::collections::BTreeSet<CardDefId>,
) -> Result<(), CombatAnalysisError> {
    let profile = vocabulary(pack);
    if definitions
        .iter()
        .all(|id| admitted(pack, *id, &profile, true))
    {
        super::rules_profile::validate_declared(pack, definitions)
    } else {
        Err(CombatAnalysisError::UnsupportedProfile)
    }
}

pub(super) fn validate_declared_targeted(
    pack: &CardPack,
    definitions: &std::collections::BTreeSet<CardDefId>,
) -> Result<(), CombatAnalysisError> {
    let profile = vocabulary(pack);
    if definitions.iter().all(|id| {
        (admitted(pack, *id, &profile, true) || super::targeted_spell_profile::admitted(pack, *id))
            && (pack.is_land(*id) || super::targeted_spell_profile::ordinary_cost(pack, *id))
    }) {
        super::rules_profile::validate_declared(pack, definitions)
    } else {
        Err(CombatAnalysisError::UnsupportedProfile)
    }
}

fn vocabulary(pack: &CardPack) -> PrintedCombatProfile {
    let registries = &pack.catalog().registries;
    PrintedCombatProfile {
        basic: registries.supertypes.id_for("Basic"),
        flying: registries.keywords.id_for("Flying"),
        reach: registries.keywords.id_for("Reach"),
    }
}

fn admitted(
    pack: &CardPack,
    id: CardDefId,
    profile: &PrintedCombatProfile,
    fixed_damage: bool,
) -> bool {
    let Some(card) = pack.get(id) else {
        return false;
    };
    let Some(face) = pack.default_face(id) else {
        return false;
    };
    if card.layout != Layout::Normal
        || card.faces.len() != 1
        || !card.deck_restrictions.is_empty()
        || !card.casting_restrictions.is_empty()
        || face.type_line.card_types.len() != 1
        || face.loyalty.is_some()
        || face.defense.is_some()
        || card
            .keywords
            .iter()
            .any(|keyword| Some(*keyword) != profile.flying && Some(*keyword) != profile.reach)
    {
        return false;
    }
    (pack.is_land(id)
        && card.keywords.is_empty()
        && profile
            .basic
            .is_some_and(|basic| face.type_line.supertypes.contains(&basic))
        && super::super::pool_mechanics::basic_mana_only(pack, id))
        || (pack.is_creature(id)
            && (face.abilities.is_empty()
                || (fixed_damage && super::fixed_damage_profile::admitted(pack, id)))
            && matches!(face.power, Some(NumberExpr::Constant(_)))
            && matches!(face.toughness, Some(NumberExpr::Constant(_))))
}

/// Simulation currently reconstructs residual pools by replaying independent
/// one-unit fixed basic sources. This is narrower than V2's query-only pool:
/// operands and amount are checked, not inferred from an `AddResource` opcode.
pub(super) fn unit_mana_only(pack: &CardPack, id: CardDefId) -> bool {
    use vizier_rules::{ActionKind, Operation, ValueType};
    let abilities = pack.abilities(id);
    let [ability] = abilities.as_slice() else {
        return false;
    };
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| pack.catalog().program(id))
    else {
        return false;
    };
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: resource,
            value,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    player.value_type == ValueType::Player
        && resource.value_type == ValueType::Int
        && amount.value_type == ValueType::Int
        && player != resource
        && player != amount
        && resource != amount
        && inputs.as_slice() == [*player, *resource, *amount]
        && program.captures.is_empty()
        && crate::game::evaluator::mana_kind(*value).is_ok()
}
