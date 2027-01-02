//! Owner of the player rules that a resolving spell or ability applies
//! (rules 601.3, 608.2c, 611.2a and 611.2c). The reader of static rules states
//! each rule; this owner fixes the player whom the rule names "you" and the
//! duration. A relation such as "your opponents" stays a relation to that
//! player. The engine creates one continuous effect for each rule, and its one
//! reader of restrictions returns it beside the rules of permanents.
//!
//! Work: one pass over the changes of the effect.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::DIRECTION_CAPTURE;
use vizier_rules::{
    CaptureKind, CaptureSpec, DurationKind, IterationAuthority, LiveRule, MAXIMUM_BOUNDED_ITEMS,
    Operation, Register, ValueType,
};

use super::live::Stated;
use super::{AFFECTED, Effect, check_effect_source, create_effect, creation, lower_duration};
use crate::gather::Gather as _;
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::{objects, players, rule_change};

fn refuse(lowering: &mut Lowering, rule: &ir::PlayerRule, gap: &'static str) -> Refused {
    lowering.refuse("PlayerRule", rule, NodeCapability::Engine(gap))
}

/// Apply the rules of an effect on players whose every change is one. `None`
/// is another effect.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Option<Lowered<()>> {
    if let Some(rule) = ignored_creature_hexproof(effect) {
        // The player who targets holds this rule, though the printed
        // sentence names the creatures. It changes no characteristic, so it
        // also reaches a creature that an opponent gets later (rule 611.2c).
        let players = ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
        let program = rule_change::ignored_creature_hexproof_program();
        return Some(create(
            lowering,
            scope,
            operation,
            effect,
            (&players, Some(program)),
            &[&rule],
        ));
    }
    let ir::EffectSubjects::Players(affected) = effect.affected else {
        return None;
    };
    let rules = effect
        .changes
        .iter()
        .map(|change| {
            if let ir::Change::PlayerRule(rule) = change {
                Some(rule)
            } else {
                None
            }
        })
        .gather::<Option<Vec<_>>>()?;
    if rules.is_empty() {
        return None;
    }
    // "You can't attack that player": a rule of the creatures of the
    // players, which captures the one that they can't attack.
    let (bans, rules): (Vec<_>, Vec<_>) = rules.into_iter().partition(|rule| {
        barred_defender(rule).is_some() && creatures_of(affected, None).is_some()
    });
    // "You can't sacrifice those creatures": a rule of the creatures that
    // the effect fixes, which captures the player.
    let barred = match affected {
        ir::PlayerSet::One(player) => Some(player),
        ir::PlayerSet::All
        | ir::PlayerSet::OpponentsOf(..)
        | ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => None,
    };
    let (kept, rules): (Vec<_>, Vec<_>) = rules
        .into_iter()
        .partition(|rule| barred.is_some() && kept_permanents(rule).is_some());
    // A rule about the creatures of the players is a rule of those creatures.
    // The other rules of the effect stay rules of the players.
    let (of_creatures, of_players): (Vec<_>, Vec<_>) = rules.into_iter().partition(|rule| {
        attack_rule(rule).is_some_and(|(attackers, _)| creatures_of(affected, attackers).is_some())
    });
    let stated = sentence_attack_rule(&of_creatures).map_or_else(
        || {
            of_creatures
                .iter()
                .filter_map(|rule| attack_rule(rule))
                .collect()
        },
        |rule| vec![rule],
    );
    for (attackers, stated) in stated {
        let subjects = ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: creatures_of(affected, attackers)?,
        });
        let effect = Effect {
            source: effect.source,
            affected: &subjects,
            changes: effect.changes,
            duration: effect.duration,
            evaluation: effect.evaluation,
        };
        if let Err(refused) =
            super::live::create(lowering, scope, operation, &effect, Stated::Rule(stated))
        {
            return Some(Err(refused));
        }
    }
    for player in bans.iter().filter_map(|rule| barred_defender(rule)) {
        let subjects = ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: creatures_of(affected, None)?,
        });
        let effect = Effect {
            source: effect.source,
            affected: &subjects,
            changes: effect.changes,
            duration: effect.duration,
            evaluation: effect.evaluation,
        };
        if let Err(refused) =
            super::live::create_attack_ban(lowering, scope, operation, &effect, player)
        {
            return Some(Err(refused));
        }
    }
    if let Some(player) = barred {
        for set in kept.iter().filter_map(|rule| kept_permanents(rule)) {
            let subjects = ir::EffectSubjects::Objects(set.clone());
            let effect = Effect {
                source: effect.source,
                affected: &subjects,
                changes: effect.changes,
                duration: effect.duration,
                evaluation: effect.evaluation,
            };
            if let Err(refused) =
                super::live::create_sacrifice_ban(lowering, scope, operation, &effect, set, player)
            {
                return Some(Err(refused));
            }
        }
    }
    if of_players.is_empty() {
        return Some(Ok(()));
    }
    Some(create(
        lowering,
        scope,
        operation,
        effect,
        (affected, None),
        &of_players,
    ))
}

/// The one player, other than "you", whom a rule says not to attack.
fn barred_defender(rule: &ir::PlayerRule) -> Option<&ir::PlayerRef> {
    let ir::PlayerRule::Prohibit(
        ir::PlayerAction::AttackInto(ir::Recipients::Players(defenders))
        | ir::PlayerAction::AttackDefender(ir::AttackDefenders::Players(defenders)),
    ) = rule
    else {
        return None;
    };
    let ir::PlayerSet::One(player) = defenders else {
        return None;
    };
    (!matches!(player, ir::PlayerRef::AbilityController)).then_some(player)
}

/// The permanents, fixed by the resolution, that a rule says a player can't
/// sacrifice.
fn kept_permanents(rule: &ir::PlayerRule) -> Option<&ir::ObjectSet> {
    let ir::PlayerRule::Prohibit(ir::PlayerAction::Sacrifice {
        objects: ir::ObjectFilter::InSet(set),
        paying: None,
        ..
    }) = rule
    else {
        return None;
    };
    Some(set)
}

/// "Creatures your opponents control with hexproof can be the targets of
/// spells and abilities you control as though they didn't have hexproof", as
/// the player rule that states the same thing for errors and players.
fn ignored_creature_hexproof(effect: &Effect<'_>) -> Option<ir::PlayerRule> {
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    }) = effect.affected
    else {
        return None;
    };
    let [
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(opponents_of)),
    ] = parts.as_slice()
    else {
        return None;
    };
    let [
        ir::Change::Rule(ir::RuleChange::TargetableDespite {
            sources: sources @ ir::ObjectFilter::ControlledBy(by),
            keyword: keyword @ ir::TargetingKeyword::Hexproof,
        }),
    ] = effect.changes
    else {
        return None;
    };
    let yours = matches!(opponents_of, ir::PlayerRef::AbilityController)
        && matches!(by, ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    yours.then(|| ir::PlayerRule::TargetableDespite {
        sources: sources.clone(),
        keyword: *keyword,
    })
}

/// The one live rule of the rules of a sentence. "Can't attack you or
/// permanents you control" states the players and the permanents apart.
fn sentence_attack_rule<'a>(
    rules: &[&'a ir::PlayerRule],
) -> Option<(Option<&'a ir::ObjectFilter>, LiveRule)> {
    match rules {
        [rule] => attack_rule(rule),
        [first, second] => match (attack_rule(first)?, attack_rule(second)?) {
            (
                (None, LiveRule::CantAttackController),
                (None, stated @ LiveRule::CantAttackControllerOrPermanents),
            )
            | (
                (None, stated @ LiveRule::CantAttackControllerOrPermanents),
                (None, LiveRule::CantAttackController),
            ) => Some((None, stated)),
            _ => None,
        },
        _ => None,
    }
}

/// "That player can't attack you" and "each creature that the player controls
/// attacks if able" are rules of the creatures that the players control,
/// because creatures are declared by their controller (rules 508.1c and
/// 508.1d). The second value is the filter of the attackers that the rule
/// names.
fn attack_rule(rule: &ir::PlayerRule) -> Option<(Option<&ir::ObjectFilter>, LiveRule)> {
    let you = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    if let ir::PlayerRule::Prohibit(ir::PlayerAction::AttackWith(attackers)) = rule {
        return Some((Some(attackers), LiveRule::CantAttack));
    }
    if let ir::PlayerRule::Prohibit(
        ir::PlayerAction::AttackInto(ir::Recipients::Players(defenders))
        | ir::PlayerAction::AttackDefender(ir::AttackDefenders::Players(defenders)),
    ) = rule
    {
        return you(defenders).then_some((None, LiveRule::CantAttackController));
    }
    if let ir::PlayerRule::Prohibit(ir::PlayerAction::AttackDefender(
        ir::AttackDefenders::PlayersAndPlaneswalkers(defenders),
    )) = rule
    {
        return you(defenders).then_some((None, LiveRule::CantAttackControllerOrPlaneswalkers));
    }
    if let ir::PlayerRule::Prohibit(ir::PlayerAction::AttackInto(ir::Recipients::Objects(
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::ControlledBy(defenders),
        },
    ))) = rule
    {
        return you(defenders).then_some((None, LiveRule::CantAttackControllerOrPermanents));
    }
    let ir::PlayerRule::MustAttack {
        attackers,
        defenders,
        count: None,
    } = rule
    else {
        return None;
    };
    let stated = match defenders {
        ir::AttackDefenders::Any => LiveRule::AttacksIfAble,
        ir::AttackDefenders::Players(defenders) if you(defenders) => {
            LiveRule::AttacksControllerIfAble
        }
        ir::AttackDefenders::Players(ir::PlayerSet::OthersThan(
            ir::PlayerRef::AbilityController,
        )) => LiveRule::AttacksOtherThanControllerIfAble,
        ir::AttackDefenders::Players(..)
        | ir::AttackDefenders::PlayersAttackedAlone(..)
        | ir::AttackDefenders::PlayersAndPlaneswalkers(..)
        | ir::AttackDefenders::DefendingPlayers(..)
        | ir::AttackDefenders::Objects(..) => return None,
    };
    Some((Some(attackers), stated))
}

/// The filter of the creatures that these players control and that the rule
/// names. `None` is a set of players that the filter cannot name.
fn creatures_of(
    players: &ir::PlayerSet,
    attackers: Option<&ir::ObjectFilter>,
) -> Option<ir::ObjectFilter> {
    let mut parts = vec![ir::ObjectFilter::CardType(CardType::Creature)];
    match players {
        ir::PlayerSet::All => {}
        ir::PlayerSet::One(..) | ir::PlayerSet::OpponentsOf(..) => {
            parts.push(ir::ObjectFilter::ControlledBy(players.clone()));
        }
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => return None,
    }
    if let Some(attackers) = attackers
        && !matches!(attackers, ir::ObjectFilter::Any)
    {
        parts.push(attackers.clone());
    }
    Some(ir::ObjectFilter::AllOf(parts))
}

/// The capture of the card name that the rules of an effect are about.
const NAME_CAPTURE: u16 = 65_454;
const COLOR_CAPTURE: u16 = 65_230;

/// "You gain protection from the color of your choice."
fn of_chosen_color(rule: &ir::PlayerRule) -> bool {
    if let ir::PlayerRule::GrantKeyword(ir::PlayerKeyword::Protection(protection)) = rule
        && let ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: ir::ObjectFilter::Chosen(ir::ValueKind::Color),
        } = protection.as_ref()
    {
        return true;
    }
    false
}

/// The same prohibition about every card, for a rule about the chosen card
/// name: "spells with the chosen name can't be cast".
fn of_chosen_name(rule: &ir::PlayerRule) -> Option<ir::PlayerRule> {
    let chosen = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::Chosen(ir::ValueKind::CardName))
    };
    let ir::PlayerRule::Prohibit(action) = rule else {
        return None;
    };
    let any = ir::ObjectFilter::Any;
    if let ir::PlayerAction::CastSpell { from: None, filter } = action
        && chosen(filter)
    {
        let action = ir::PlayerAction::CastSpell {
            from: None,
            filter: any,
        };
        return Some(ir::PlayerRule::Prohibit(action));
    }
    if let ir::PlayerAction::PlayLand { from: None, filter } = action
        && chosen(filter)
    {
        let action = ir::PlayerAction::PlayLand {
            from: None,
            filter: any,
        };
        return Some(ir::PlayerRule::Prohibit(action));
    }
    None
}

fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    (affected, stated): (&ir::PlayerSet, Option<vizier_rules::Program>),
    rules: &[&ir::PlayerRule],
) -> Lowered<()> {
    check_effect_source(lowering, effect)?;
    if !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects) {
        return Err(refuse(
            lowering,
            rules[0],
            "no timed player rule with this evaluation",
        ));
    }
    // "During that player's next turn" takes its player from a capture, so
    // its duration follows the capture tag of the rules.
    let next_turn = if let ir::Duration::DuringNextTurn(player) = effect.duration {
        Some(player)
    } else {
        None
    };
    let lasting = if next_turn.is_some() {
        None
    } else {
        Some(lowering.field("duration", |lowering| {
            lower_duration(lowering, effect.duration, Some(scope.resolution))
        })?)
    };
    // The ability parameter precedes the values, as in every effect the
    // engine creates for an ability.
    let ability = scope.ability();
    // "Players dealt damage this way": one effect for each of them, whom
    // the relation calls "you" (rule 608.2c).
    let damaged = if matches!(affected, ir::PlayerSet::DamagedBy(..)) {
        Some(lowering.field("affected", |lowering| {
            players::affected(lowering, scope, affected)
        })?)
    } else {
        None
    };
    let (named, player) = if damaged.is_some() {
        let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
        (you, scope.emitter.register(ValueType::Player))
    } else {
        lowering.field("affected", |lowering| {
            relative(lowering, scope, affected, rules[0])
        })?
    };
    // `None` is protection from the color that the resolution chose.
    let mut programs = Vec::with_capacity(rules.len());
    if let Some(program) = stated {
        programs.push(Some((program, false)));
    } else {
        let this_turn = matches!(effect.duration, ir::Duration::EndOfTurn);
        for rule in rules {
            if of_chosen_color(rule) {
                programs.push(None);
                continue;
            }
            let of_name = of_chosen_name(rule);
            let stated = of_name.as_ref().unwrap_or(rule);
            let program = rule_change::resolved(lowering, &named, stated, this_turn)?;
            programs.push(Some((program, of_name.is_some())));
        }
    }
    // The name that the resolution chose, which the effect keeps.
    let card_name = if programs
        .iter()
        .any(|program| matches!(program, Some((_, true))))
    {
        let chosen = super::super::chosen_filter::card_name(scope)
            .ok_or_else(|| refuse(lowering, rules[0], "card name chosen for a filter"))?;
        Some(chosen)
    } else {
        None
    };
    // The color, likewise.
    let color = if programs.iter().any(Option::is_none) {
        if scope.chosen_color.is_none()
            && !matches!(
                scope.choice,
                Some(crate::oracle_node::chosen::Choice::Color)
            )
        {
            return Err(refuse(lowering, rules[0], "color chosen for a player rule"));
        }
        Some(super::super::chosen_filter::color(scope))
    } else {
        None
    };
    let tag = if scope.continuous.is_empty() {
        AFFECTED.tag
    } else {
        creation::next(lowering, scope, operation, &[])?.tag
    };
    let mut direction = None;
    let mut contributions = Vec::with_capacity(rules.len());
    for (rule, program) in rules.iter().zip(programs) {
        let contribution = if let Some((program, of_name)) = program {
            stated_contribution(
                lowering,
                scope,
                (affected, rule, effect, rules.len()),
                (&program, of_name, tag),
                &mut direction,
            )?
        } else {
            vizier_content_magic::chosen_color_protection_contribution(tag, COLOR_CAPTURE)
                .ok_or_else(|| refuse(lowering, rule, "protection from a chosen color"))?
        };
        contributions.push(contribution);
    }
    // One player is read here. One of each player is read in the loop.
    let one = damaged.is_none().then(|| objects::as_target(scope, player));
    scope.continuous_repeatable = false;
    scope.continuous.extend(contributions);
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Target,
    });
    if matches!(scope.resolution, Resolution::Activated)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    if damaged.is_some() {
        scope.emitter.open_block();
    }
    let item = player;
    let player = one.unwrap_or_else(|| objects::as_target(scope, item));
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: player,
    });
    if let Some(value) = direction {
        scope.emitter.capture(DIRECTION_CAPTURE);
        scope.emitter.push(Operation::Capture {
            capture_tag: DIRECTION_CAPTURE.tag,
            value,
        });
    }
    if let Some(value) = color {
        scope.emitter.capture(CaptureSpec {
            tag: COLOR_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Color,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: COLOR_CAPTURE,
            value,
        });
    }
    if let Some(value) = card_name {
        scope.emitter.capture(CaptureSpec {
            tag: NAME_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::CardName,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: NAME_CAPTURE,
            value,
        });
    }
    let duration = if let Some(duration) = lasting {
        duration
    } else if let Some(player) = next_turn {
        let player = lowering.field("duration", |lowering| {
            players::lower_player(lowering, scope, player)
        })?;
        let player = objects::as_target(scope, player);
        let capture = tag + 1;
        scope.emitter.capture(CaptureSpec {
            tag: capture,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: capture,
            value: player,
        });
        DurationKind::DuringNextTurn { capture }
    } else {
        return Err(refuse(lowering, rules[0], "player rule duration"));
    };
    create_effect(scope, ability, duration, None);
    if let Some(collection) = damaged {
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        });
    }
    Ok(())
}

/// The contribution of a rule that a static program states.
fn stated_contribution(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (affected, rule, effect, count): (&ir::PlayerSet, &ir::PlayerRule, &Effect<'_>, usize),
    (program, of_name, tag): (&vizier_rules::Program, bool, u16),
    direction: &mut Option<Register>,
) -> Lowered<vizier_rules::Program> {
    let contribution = if rule_change::directional_attack(affected, rule) {
        if !matches!(
            effect.duration,
            ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
        ) || count != 1
            || !scope.emitter.capture_available(DIRECTION_CAPTURE.tag)
        {
            return Err(refuse(
                lowering,
                rule,
                "duration or scope of the chosen direction",
            ));
        }
        let value = scope
            .chosen_direction
            .take()
            .ok_or_else(|| refuse(lowering, rule, "direction chosen by this resolution"))?;
        super::super::listed_choice::read(scope, value);
        *direction = Some(value);
        vizier_content_magic::directional_player_rule_contribution(tag)
    } else if of_name {
        vizier_content_magic::named_player_rule_contribution(program, tag, NAME_CAPTURE)
    } else {
        vizier_content_magic::player_rule_contribution(program, tag)
    };
    contribution.ok_or_else(|| {
        refuse(
            lowering,
            rule,
            "no timed effect states a rule that is read only from its permanent",
        )
    })
}

/// The affected players as a relation to one player, whom the effect fixes.
fn relative(
    lowering: &mut Lowering,
    scope: &mut Scope,
    affected: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Lowered<(ir::PlayerSet, Register)> {
    let you = || ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    match affected {
        ir::PlayerSet::All => Ok((ir::PlayerSet::All, scope.controller())),
        ir::PlayerSet::One(player) => Ok((you(), players::lower_player(lowering, scope, player)?)),
        ir::PlayerSet::OpponentsOf(player) => Ok((
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            players::lower_player(lowering, scope, player)?,
        )),
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => Err(refuse(
            lowering,
            rule,
            "no timed player rule for this set of players",
        )),
    }
}

/// "You can't attack with creatures": creatures are declared by their
/// controller, so the rule is one of the creatures that the players control
/// (rule 508.1c).
pub(in crate::oracle_node) fn attack_ban_of_players(ability: &ir::Ability) -> Option<ir::Ability> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(players),
        changes,
    } = ability
    else {
        return None;
    };
    let [ir::Change::PlayerRule(ir::PlayerRule::Prohibit(ir::PlayerAction::AttackWith(attackers)))] =
        changes.as_slice()
    else {
        return None;
    };
    Some(ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: creatures_of(players, Some(attackers))?,
        }),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Attack(ir::AttackDefenders::Any),
        ))],
    })
}
