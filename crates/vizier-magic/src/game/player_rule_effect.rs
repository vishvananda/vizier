//! A rule about players that a resolving spell or ability creates (rules
//! 601.3, 611.2a and 611.2c). The effect keeps its contribution, which holds
//! the static rule, and the player whom the rule names "you". The one reader
//! of live restrictions returns it beside the rules of permanents.
//!
//! The player is fixed as the effect is created. A relation to that player,
//! such as "your opponents", names the same players for the whole game.
//!
//! Work: a read is one pass over the active effects, and each program of a
//! rule has a bounded number of operations.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::EngineFault;
use super::evaluator::{ProgramCapture, ProgramCaptureValue};
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use crate::state::{
    Color, Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TargetRef, TypedValue,
};
use vizier_content_magic::{
    PlayerProtectionQuality, PlayerRuleContribution, ProgramId, SeatDirection,
    StaticLandPlayPermission, StaticRestriction, card_name_semantic_hash,
    decode_player_rule_contribution,
};
use vizier_core::{Hash256, PlayerId};
use vizier_rules::ObjectPredicate;

/// The effect's program is the contribution that holds the rule.
pub(super) const PLAYER_STATIC_RULE: RuleTag = RuleTag(611_002);

pub(super) fn effect(
    engine: RulesQuery<'_>,
    id: EffectId,
    source: &ObjectReference,
    controller: PlayerId,
    contribution: ProgramId,
    (creation_capture, captures): (u16, &[ProgramCapture]),
) -> Result<MagicEventKind, EngineFault> {
    let player = captures
        .iter()
        .find(|capture| capture.tag == creation_capture)
        .and_then(|capture| {
            if let ProgramCaptureValue::Target(TargetRef::Player(player)) = capture.value {
                Some(player)
            } else {
                None
            }
        })
        .ok_or(EngineFault::Characteristics)?;
    let mut values = vec![TypedValue::Player(player)];
    let stated = engine
        .pack
        .catalog()
        .program(contribution)
        .and_then(decode_player_rule_contribution);
    if let Some((_, PlayerRuleContribution::AttackDirection(tag))) = &stated {
        let direction = captures
            .iter()
            .find(|capture| capture.tag == *tag)
            .and_then(|capture| {
                if let ProgramCaptureValue::Int(value) = capture.value {
                    SeatDirection::from_option(value)
                } else {
                    None
                }
            })
            .ok_or(EngineFault::Characteristics)?;
        values.push(TypedValue::Bool(direction == SeatDirection::Right));
    }
    if let Some((_, PlayerRuleContribution::NamedProhibition(name_capture, _))) = stated {
        let name = captures
            .iter()
            .find(|capture| capture.tag == name_capture)
            .and_then(|capture| {
                if let ProgramCaptureValue::CardName(name) = capture.value {
                    Some(name)
                } else {
                    None
                }
            })
            .ok_or(EngineFault::Characteristics)?;
        values.push(TypedValue::CardName(name));
    }
    // A cast names the ability of an offered cost: the one that states the
    // rule, whatever its source is then (rule 611.2a). The pack indexes it.
    if matches!(stated, Some((_, PlayerRuleContribution::CostOffer)))
        && engine.pack.runtime_index.offering(contribution).is_none()
    {
        return Err(EngineFault::AbilityDefinition);
    }
    if let Some((_, PlayerRuleContribution::ChosenColorProtection(color_capture))) = stated {
        let color = captures
            .iter()
            .find(|capture| capture.tag == color_capture)
            .and_then(|capture| {
                if let ProgramCaptureValue::Color(color) = capture.value {
                    Some(color)
                } else {
                    None
                }
            })
            .ok_or(EngineFault::Characteristics)?;
        values.push(TypedValue::Color(color));
    }
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::Permanent,
        program: contribution,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Restriction,
            query: PLAYER_STATIC_RULE,
            predicate: None,
            priority: 0,
        }),
        captured: values,
    })))
}

/// The extra public bit is only available to the contribution that
/// consumes a direction. Its duration belongs to the original controller.
pub(super) fn valid_direction(query: RulesQuery<'_>, effect: &EffectState) -> bool {
    let EffectKind::Query(rule) = &effect.kind else {
        return true;
    };
    if rule.query != PLAYER_STATIC_RULE {
        return true;
    }
    let directional = matches!(
        query
            .pack
            .catalog()
            .program(effect.program)
            .and_then(decode_player_rule_contribution),
        Some((_, PlayerRuleContribution::AttackDirection(_)))
    );
    if let [TypedValue::Player(controller), TypedValue::Bool(_)] = effect.captured.as_slice() {
        return directional
            && rule.kind == RuleQueryKind::Restriction
            && rule.predicate.is_none()
            && rule.priority == 0
            && effect.controller == Some(*controller)
            && matches!(effect.source, RulesSource::Object(_))
            && matches!(effect.duration, Duration::UntilNextTurn { game, flow, player, .. }
                if game == effect.game && Some(flow) == effect.flow && player == *controller);
    }
    !directional
}

/// The active rules of this family, each with its player.
fn active(
    query: RulesQuery<'_>,
) -> impl Iterator<
    Item = (
        &EffectState,
        PlayerId,
        Result<PlayerRuleContribution, EngineFault>,
    ),
> {
    query
        .rule_effects(PLAYER_STATIC_RULE)
        .filter_map(move |(_, effect)| {
            let EffectKind::Query(rule) = &effect.kind else {
                return None;
            };
            if rule.query != PLAYER_STATIC_RULE
                || rule.kind != RuleQueryKind::Restriction
                || effect.game != query.address().game
                || !query.duration_active(&effect.duration)
            {
                return None;
            }
            let [TypedValue::Player(player), kept @ ..] = effect.captured.as_slice() else {
                return None;
            };
            let direction = if let [TypedValue::Bool(right)] = kept {
                Some(if *right {
                    SeatDirection::Right
                } else {
                    SeatDirection::Left
                })
            } else {
                None
            };
            let color = if let [TypedValue::Color(color)] = kept {
                Some(*color)
            } else {
                None
            };
            let name = if let [TypedValue::CardName(name)] = kept {
                Some(*name)
            } else if kept.is_empty() || direction.is_some() || color.is_some() {
                None
            } else {
                return None;
            };
            let stated = query
                .pack
                .catalog()
                .program(effect.program)
                .and_then(decode_player_rule_contribution)
                .map(|(_, rule)| rule)
                .and_then(|rule| {
                    let name = match name {
                        Some(id) => Some(card_name_semantic_hash(query.pack.catalog(), id)?),
                        None => None,
                    };
                    if let PlayerRuleContribution::AttackDirection(_) = rule {
                        return Some(PlayerRuleContribution::Restriction(
                            StaticRestriction::AttackInChosenDirection(Some(direction?)),
                        ));
                    }
                    if let PlayerRuleContribution::ChosenColorProtection(_) = rule {
                        return color.map(protection_from);
                    }
                    if direction.is_some() || color.is_some() {
                        return None;
                    }
                    stating(rule, name)
                })
                .ok_or(EngineFault::Characteristics);
            Some((effect, *player, stated))
        })
}

/// Protection from the color that an effect keeps (rule 702.16a).
fn protection_from(color: Color) -> PlayerRuleContribution {
    PlayerRuleContribution::Restriction(StaticRestriction::ControllerHasProtection(Box::new(
        PlayerProtectionQuality::Objects {
            quality: ObjectPredicate::Colors(1 << (color as u8)),
            operands: Vec::new(),
        },
    )))
}

/// The qualities that an effect gives `player` protection from (rule 702.16).
pub(super) fn protections(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> Result<Vec<PlayerProtectionQuality>, EngineFault> {
    let mut qualities = Vec::new();
    if !query.has_effects() {
        return Ok(qualities);
    }
    for (_, named, stated) in active(query) {
        if named != player {
            continue;
        }
        let PlayerRuleContribution::Restriction(StaticRestriction::ControllerHasProtection(
            quality,
        )) = stated?
        else {
            continue;
        };
        qualities.push(*quality);
    }
    Ok(qualities)
}

/// The rule of an effect, with the card name that it keeps stated in the
/// predicate of its prohibition. A name without such a rule, and such a rule
/// without a name, is no rule.
fn stating(rule: PlayerRuleContribution, name: Option<Hash256>) -> Option<PlayerRuleContribution> {
    let PlayerRuleContribution::NamedProhibition(_, mut restriction) = rule else {
        return name.is_none().then_some(rule);
    };
    let StaticRestriction::Prohibition { predicate, .. } = &mut restriction else {
        return None;
    };
    *predicate = Some(ObjectPredicate::CardName(Box::new(name?)));
    Some(PlayerRuleContribution::Restriction(restriction))
}

/// Add the restrictions of this family to the rules of the permanents.
pub(super) fn restrictions(
    query: RulesQuery<'_>,
    live: &mut Vec<LiveStaticRestriction>,
) -> Result<(), EngineFault> {
    if query.magic_state().effects().is_empty() {
        return Ok(());
    }
    for (effect, player, stated) in active(query) {
        let restriction = match stated? {
            PlayerRuleContribution::Restriction(restriction) => restriction,
            // `stating` turns it into a restriction with its name.
            PlayerRuleContribution::NamedProhibition(..)
            | PlayerRuleContribution::ChosenColorProtection(_)
            | PlayerRuleContribution::AttackDirection(_)
            | PlayerRuleContribution::LandPlays(_)
            | PlayerRuleContribution::Play
            | PlayerRuleContribution::CostOffer
            | PlayerRuleContribution::LibraryLook => continue,
        };
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::Characteristics);
        };
        let source = query
            .reference_object(source)
            .ok_or(EngineFault::Characteristics)?
            .id;
        live.push(LiveStaticRestriction {
            source,
            fixed_player: Some(player),
            effect: Some(effect.id),
            program: effect.program,
            timestamp: effect.created_at,
            restriction,
        });
    }
    Ok(())
}

/// The land play permissions that these rules give `player`. A rule that
/// cannot be read permits nothing.
pub(super) fn land_plays(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> impl Iterator<Item = StaticLandPlayPermission> + '_ {
    (!query.magic_state().effects().is_empty())
        .then(move || active(query))
        .into_iter()
        .flatten()
        .filter_map(move |(_, named, stated)| {
            if named != player {
                return None;
            }
            match stated.ok()? {
                PlayerRuleContribution::LandPlays(permission) => Some(permission),
                PlayerRuleContribution::Restriction(_)
                | PlayerRuleContribution::NamedProhibition(..)
                | PlayerRuleContribution::ChosenColorProtection(_)
                | PlayerRuleContribution::AttackDirection(_)
                | PlayerRuleContribution::Play
                | PlayerRuleContribution::CostOffer
                | PlayerRuleContribution::LibraryLook => None,
            }
        })
}

/// The contributions of the permissions to play cards that a resolution gave
/// `player`.
pub(super) fn play_permissions(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> impl Iterator<Item = (crate::state::EffectId, &RulesSource, ProgramId)> + '_ {
    active(query).filter_map(move |(effect, named, stated)| {
        (named == player && matches!(stated, Ok(PlayerRuleContribution::Play))).then_some((
            effect.id,
            &effect.source,
            effect.program,
        ))
    })
}

/// The offered costs that a resolution gave `player`.
pub(super) fn cost_offers(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> impl Iterator<Item = (&RulesSource, ProgramId)> + '_ {
    active(query).filter_map(move |(effect, named, stated)| {
        (named == player && matches!(stated, Ok(PlayerRuleContribution::CostOffer)))
            .then_some((&effect.source, effect.program))
    })
}

/// Whether one of these rules gives `player` this restriction of their own.
pub(super) fn has_restriction(
    query: RulesQuery<'_>,
    player: PlayerId,
    expected: &StaticRestriction,
) -> Result<bool, EngineFault> {
    if query.magic_state().effects().is_empty() {
        return Ok(false);
    }
    for (_, named, stated) in active(query) {
        if named == player
            && matches!(stated?, PlayerRuleContribution::Restriction(found) if found == *expected)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether one of these rules lets `player` look at the top card of their
/// library (rule 401.5). A rule that cannot be read lets them see nothing.
pub(super) fn looks_at_library_top(query: RulesQuery<'_>, player: PlayerId) -> bool {
    !query.magic_state().effects().is_empty()
        && active(query).any(|(_, named, stated)| {
            named == player && matches!(stated, Ok(PlayerRuleContribution::LibraryLook))
        })
}
