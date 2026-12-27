use vizier_content_magic::{
    AbilityKind, ColorSet, ManaColor, PermanentType, StaticTargetingOrigin,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::LiveRule;

use super::EngineFault;
use super::evaluator::{PredicateInput, predicate_holds};
use super::live_rules;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{
    BLOCKED_THIS_TURN_DESIGNATION, CharacteristicRules, CurrentCharacteristics, MagicState,
    ObjectReference, ObjectRole, Representation,
};

pub(super) fn prevents_targeting(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    source: &ObjectReference,
    ability_kind: AbilityKind,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::StackAbility(_)))
    {
        return Ok(false);
    }
    if ability_kind == AbilityKind::Spell
        && crate::state::targeting_requires_combat_history(state, pack.catalog(), rules, target)
            .map_err(|_| EngineFault::Characteristics)?
        && !target_attacked_or_blocked_this_turn(state, target)?
    {
        return Ok(true);
    }
    let restrictions = crate::state::targeting_restrictions(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    for (origin, restriction) in restrictions {
        if origin_matches(origin, ability_kind) {
            let prevents = match restriction {
                crate::state::TargetingRestriction::PermanentTypes(permanent_types) => {
                    reference_has_permanent_types(state, pack, rules, source, &permanent_types)?
                }
                crate::state::TargetingRestriction::SourceColor(color) => {
                    reference_has_color(state, pack, rules, source, color)?
                }
            };
            if prevents {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether a rule with a described source keeps this spell or ability from
/// targeting `target` (rules 115.4 and 702.11b). `controller` controls the
/// spell or ability, and `lifts_hexproof` says whether they can target through
/// hexproof. A predicate that cannot be read forbids. Work: one test for each
/// such rule of the target.
pub(super) fn described_prevents(
    query: &RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    source: &ObjectReference,
    ability_kind: AbilityKind,
    controller: Option<PlayerId>,
    lifts_hexproof: impl Fn() -> bool,
) -> Result<bool, EngineFault> {
    // An ability on the stack has no characteristics, and no rule of a source
    // protects it (rule 113.1c).
    if state
        .objects()
        .get(target)
        .is_some_and(|object| matches!(object.role, ObjectRole::StackAbility(_)))
    {
        return Ok(false);
    }
    let found = crate::state::described_targeting_restrictions(
        state,
        query.pack.catalog(),
        query.characteristic_rules,
        target,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    // An ability has the qualities of its source (rule 113.7a).
    let object = match source {
        ObjectReference::Live(object) => match state
            .objects()
            .get(*object)
            .map(|state| &state.representation)
        {
            Some(Representation::Ability { source, .. }) => source,
            Some(_) | None => source,
        },
        ObjectReference::LastKnown(_) => source,
    };
    for rule in found {
        let of_kind = match ability_kind {
            AbilityKind::Spell => rule.by.spells,
            AbilityKind::Activated | AbilityKind::Triggered => rule.by.abilities,
            AbilityKind::Static => false,
        };
        if !of_kind
            || (rule.by.opponents
                && !controller.is_some_and(|player| query.players_are_opponents(player, rule.you)))
            || (rule.hexproof && lifts_hexproof())
        {
            continue;
        }
        let Some(predicate) = &rule.predicate else {
            return Ok(true);
        };
        let inputs = rule
            .operands
            .iter()
            .map(|operand| match operand {
                vizier_content_magic::RuleOperand::Word(word) => {
                    Ok(PredicateInput::SubtypeName(word))
                }
                vizier_content_magic::RuleOperand::You => Ok(PredicateInput::Player(rule.you)),
                vizier_content_magic::RuleOperand::Source
                | vizier_content_magic::RuleOperand::ChosenPlayer
                | vizier_content_magic::RuleOperand::SourcePower
                | vizier_content_magic::RuleOperand::SourceToughness
                | vizier_content_magic::RuleOperand::HostPower
                | vizier_content_magic::RuleOperand::HostToughness
                | vizier_content_magic::RuleOperand::Number(_)
                | vizier_content_magic::RuleOperand::Counted { .. } => {
                    Err(EngineFault::Characteristics)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        if predicate_holds(query, object, predicate, &inputs, &[]).unwrap_or(true) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a rule that lasts keeps this opponent's spells and abilities from
/// targeting `target`. It names no kind of them, so it also holds as targets
/// are checked again on resolution (rule 608.2b). One test for each such rule
/// of the target.
pub(super) fn kept_out(query: &RulesQuery<'_>, target: ObjectId, player: PlayerId) -> bool {
    live_rules::requirements(*query, target, |rule| {
        rule == LiveRule::CantBeTargetedByOpponents
    })
    .any(|(_, you)| you.is_some_and(|you| query.players_are_opponents(player, you)))
}

/// Whether a rule that lasts keeps this spell from targeting `target` because
/// of a color of the spell (rule 115.4). An ability is no spell. One test for
/// each such rule of the target, and for each of the five colors.
pub(super) fn colored_spell_kept_out(
    query: &RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    source: &ObjectReference,
    player: Option<PlayerId>,
) -> Result<bool, EngineFault> {
    for (colors, opponents, you) in live_rules::colored_spell_bans(*query, target) {
        if opponents
            && !you
                .zip(player)
                .is_some_and(|(you, player)| query.players_are_opponents(player, you))
        {
            continue;
        }
        for color in [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ] {
            let mut named = ColorSet::default();
            named.insert(color);
            if colors & named.bits() != 0
                && reference_has_color(
                    state,
                    query.pack,
                    query.characteristic_rules,
                    source,
                    color,
                )?
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn target_attacked_or_blocked_this_turn(
    state: &MagicState,
    target: ObjectId,
) -> Result<bool, EngineFault> {
    let object = state
        .objects()
        .get(target)
        .ok_or(EngineFault::Characteristics)?;
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Ok(false);
    };
    let active_turn = state
        .active_flow_context()
        .map_err(|_| EngineFault::Characteristics)?
        .flow()
        .turn
        .turn;
    if permanent.last_declared_attacker_turn == Some(active_turn) {
        return Ok(true);
    }
    Ok(object.designations.iter().any(|designation| {
        designation.kind == BLOCKED_THIS_TURN_DESIGNATION
            && crate::state::duration_active(state, &designation.duration)
    }))
}

fn reference_has_color(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
    color: ManaColor,
) -> Result<bool, EngineFault> {
    match source {
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|known| known.characteristics.colors.contains(color))
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(object) => {
            let object_state = state
                .objects()
                .get(*object)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object_state.representation {
                return reference_has_color(state, pack, rules, source, color);
            }
            // An emblem has no types and no colors (rule 114.3).
            if matches!(object_state.representation, Representation::Emblem { .. }) {
                return Ok(false);
            }
            let characteristics =
                crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
                    .map_err(|_| EngineFault::Characteristics)?;
            Ok(characteristics.colors.contains(color))
        }
    }
}

const fn origin_matches(origin: StaticTargetingOrigin, ability_kind: AbilityKind) -> bool {
    match origin {
        StaticTargetingOrigin::Spell => matches!(ability_kind, AbilityKind::Spell),
        StaticTargetingOrigin::Ability => {
            matches!(
                ability_kind,
                AbilityKind::Activated | AbilityKind::Triggered
            )
        }
        StaticTargetingOrigin::SpellOrAbility => matches!(
            ability_kind,
            AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered
        ),
    }
}

pub(super) fn reference_has_permanent_types(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
    permanent_types: &[PermanentType],
) -> Result<bool, EngineFault> {
    match source {
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|known| {
                characteristics_have_permanent_types(pack, &known.characteristics, permanent_types)
            })
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(object) => {
            let object_state = state
                .objects()
                .get(*object)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object_state.representation {
                return reference_has_permanent_types(state, pack, rules, source, permanent_types);
            }
            if matches!(object_state.representation, Representation::Emblem { .. }) {
                return Ok(false);
            }
            let characteristics =
                crate::state::derive_characteristics(state, pack.catalog(), rules, *object)
                    .map_err(|_| EngineFault::Characteristics)?;
            Ok(characteristics_have_permanent_types(
                pack,
                &characteristics,
                permanent_types,
            ))
        }
    }
}

fn characteristics_have_permanent_types(
    pack: &CardPack,
    characteristics: &CurrentCharacteristics,
    permanent_types: &[PermanentType],
) -> bool {
    permanent_types.iter().all(|permanent_type| {
        pack.catalog()
            .registries
            .card_types
            .id_for(permanent_type.oracle_name())
            .is_some_and(|card_type| characteristics.type_line.card_types.contains(&card_type))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targeting_origins_keep_spells_and_abilities_independent() {
        assert!(origin_matches(
            StaticTargetingOrigin::Spell,
            AbilityKind::Spell
        ));
        assert!(!origin_matches(
            StaticTargetingOrigin::Ability,
            AbilityKind::Spell
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::Ability,
            AbilityKind::Activated
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::Ability,
            AbilityKind::Triggered
        ));
        assert!(!origin_matches(
            StaticTargetingOrigin::Spell,
            AbilityKind::Activated
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Spell
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Activated
        ));
        assert!(origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Triggered
        ));
        assert!(!origin_matches(
            StaticTargetingOrigin::SpellOrAbility,
            AbilityKind::Static
        ));
    }
}
