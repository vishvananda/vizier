//! Static player abilities, including coalesced rules and play permissions.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::{EffectSpec, PermanentType, StaticRuleEffect, ability_spec::static_effect_ast};

use super::{
    Lowered, aura, damage, permanents, player_rules, single_operation, target_move, unannounced,
};

pub(in crate::compiler) fn lower(
    mut ability: &ir::Ability,
    clauses: &[(usize, &str)],
    aura_host: Option<aura::Host>,
) -> Option<Vec<Lowered>> {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(players),
        changes,
    } = ability
    else {
        return None;
    };
    let controller = match players {
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => true,
        ir::PlayerSet::All => false,
        _ => return None,
    };
    if changes.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    let mut remaining = changes.as_slice();
    while let Some((change, rest)) = remaining.split_first() {
        let ir::Change::PlayerRule(rule) = change else {
            return None;
        };
        // The AST may coalesce neighboring printed abilities. Use source
        // boundaries only to preserve the grouping of their catalog programs.
        let clause = clauses.get(parts.len()).map_or("", |(_, text)| *text);
        if controller && let Some((part, count)) = combined_library_types(remaining, clause) {
            parts.push(part);
            remaining = &remaining[count..];
        } else {
            let part = match rule {
                ir::PlayerRule::Visibility { objects, audience } => {
                    visibility(objects, audience, controller)?
                }
                ir::PlayerRule::AdditionalLandPlays(count) if controller => land_allowance(count)?,
                ir::PlayerRule::PlayPermission { .. } if controller => play(rule)?,
                ir::PlayerRule::HandSize(_) if controller => {
                    permanents::controller_rules(std::slice::from_ref(change))?
                }
                _ => player_rules::lower(rule, controller, aura_host)?,
            };
            parts.push(part);
            remaining = rest;
        }
    }
    Some(parts)
}

fn affected_zone<'a>(
    objects: &'a ir::ObjectSet,
    zone: &ir::EventZone,
) -> Option<&'a ir::ObjectFilter> {
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::Affected),
                zone: actual,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    else {
        return None;
    };
    (actual == zone).then_some(filter)
}

fn library_top(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } if matches!(affected_zone(objects, &ir::EventZone::Library), Some(ir::ObjectFilter::Any)))
}

fn visibility(
    objects: &ir::ObjectSet,
    audience: &ir::VisibilityAudience,
    controller: bool,
) -> Option<Lowered> {
    use ir::VisibilityAudience::{AffectedPlayer, Everyone};
    if controller && library_top(objects) {
        return Some(match audience {
            AffectedPlayer => static_rule(
                StaticRuleEffect::LookAtLibraryTop,
                "static.look_at_library_top",
                "visibility.library_top",
            ),
            Everyone => static_rule(
                StaticRuleEffect::RevealLibraryTop,
                "static.reveal_library_top",
                "visibility.reveal_library_top",
            ),
        });
    }
    if matches!(audience, Everyone)
        && matches!(
            affected_zone(objects, &ir::EventZone::Hand),
            Some(ir::ObjectFilter::Any)
        )
    {
        return Some(if controller {
            static_rule(
                StaticRuleEffect::PlayWithHandRevealed,
                "static.play_with_hand_revealed",
                "visibility.reveal_hand",
            )
        } else {
            static_rule(
                StaticRuleEffect::PlayersPlayWithHandsRevealed,
                "static.players_hands_revealed",
                "visibility.players_hands_revealed",
            )
        });
    }
    None
}

fn land_allowance(count: &ir::Count) -> Option<Lowered> {
    match count {
        ir::Count::Exactly(ir::Expr::Constant(count)) => {
            let additional = u32::try_from(*count).ok().filter(|count| *count > 0)?;
            Some((
                static_effect_ast(EffectSpec::LandPlayAllowance { additional }),
                "static.additional_land_plays",
                "land.play_additional_permission",
            ))
        }
        ir::Count::AnyNumber => Some((
            static_effect_ast(EffectSpec::StaticUnlimitedLandPlays),
            "static.unlimited_land_plays",
            "land.play_unlimited_permission",
        )),
        _ => None,
    }
}

pub(in crate::compiler::oracle_grammar) fn plain_play_cost(
    terms: &ir::PlayTerms,
) -> Option<&ir::PlayCost> {
    let ir::PlayTerms {
        limit: None,
        during: None,
        cost,
        spend_as: None,
        into_exile: false,
        condition: None,
        effects,
        flash: false,
        may_look: false,
        then: None,
        face_down: None,
        cast_filter: None,
    } = terms
    else {
        return None;
    };
    effects.is_empty().then_some(cost)
}

fn play(rule: &ir::PlayerRule) -> Option<Lowered> {
    use ir::{CardPlayAction, EventZone, ObjectFilter, PlayerRule};

    if let Some(permission) = super::graveyard_spell_permission::classify_rule(rule) {
        return Some(static_rule(
            StaticRuleEffect::OwnTurnLimitedGraveyardPermanentCast(permission.maximum_mana_value),
            "static.own_turn_limited_graveyard_permanent_cast",
            "casting.own_turn_limited_graveyard_permanent_cast",
        ));
    }

    let PlayerRule::PlayPermission {
        cards,
        origins,
        action,
        filter,
        terms: None,
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    if matches!(action, CardPlayAction::PlayLand)
        && origins.0 == [EventZone::Graveyard]
        && land_or_any(filter)
        && affected_zone(cards, &EventZone::Graveyard).is_some_and(land_or_any)
    {
        return Some(static_rule(
            StaticRuleEffect::PlayLandsFromGraveyard,
            "static.play_lands_from_graveyard",
            "land.play_graveyard_permission",
        ));
    }
    if origins.0 == [EventZone::Library]
        && library_top(cards)
        && let (CardPlayAction::CastSpell, ObjectFilter::Subtype(subtype)) = (action, filter)
    {
        let subtype = match subtype {
            SubType::Adventure => "Adventure",
            SubType::Arcane => "Arcane",
            SubType::Chorus => "Chorus",
            SubType::Lesson => "Lesson",
            SubType::Omen => "Omen",
            SubType::Trap => "Trap",
            subtype => target_move::permanent_subtype_label(subtype)?,
        };
        return Some(static_rule(
            StaticRuleEffect::CastLibraryTopSubtype(subtype.to_owned()),
            "static.cast_library_top_subtype",
            "casting.library_top_subtype",
        ));
    }
    Some(top_types(false, play_top_types(rule)?))
}

fn land_or_any(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::Any | ir::ObjectFilter::CardType(CardType::Land)
    )
}

fn play_top_types(rule: &ir::PlayerRule) -> Option<Vec<PermanentType>> {
    let ir::PlayerRule::PlayPermission {
        cards,
        origins,
        action,
        filter,
        terms: None,
        cast_effects: None,
        counter_payment: None,
    } = rule
    else {
        return None;
    };
    (origins.0 == [ir::EventZone::Library] && library_top(cards)).then_some(())?;
    match action {
        ir::CardPlayAction::PlayLand if land_or_any(filter) => Some(vec![PermanentType::Land]),
        ir::CardPlayAction::CastSpell => {
            let types = target_move::permanent_type_alternatives(filter)?;
            (!types.contains(&PermanentType::Land)).then_some(types)
        }
        _ => None,
    }
}

fn combined_library_types(changes: &[ir::Change], clause: &str) -> Option<(Lowered, usize)> {
    use ir::{Change::PlayerRule, PlayerRule::Visibility, VisibilityAudience::AffectedPlayer};

    let look =
        clause.starts_with("You may look at the top card of your library any time, and you may ");
    let mut remainder = changes;
    if look {
        let (
            PlayerRule(Visibility {
                objects,
                audience: AffectedPlayer,
            }),
            rest,
        ) = remainder.split_first()?
        else {
            return None;
        };
        library_top(objects).then_some(())?;
        remainder = rest;
    }
    let includes_both_actions = clause.contains("play lands and cast ");
    if !look && !includes_both_actions {
        return None;
    }
    let (PlayerRule(rule), rest) = remainder.split_first()? else {
        return None;
    };
    let mut types = play_top_types(rule)?;
    if includes_both_actions {
        let [PlayerRule(cast), ..] = rest else {
            return None;
        };
        if types != [PermanentType::Land] {
            return None;
        }
        let mut cast_types = play_top_types(cast)?;
        if cast_types.contains(&PermanentType::Land) {
            return None;
        }
        cast_types.append(&mut types);
        types = cast_types;
    }
    Some((
        top_types(look, types),
        usize::from(look) + usize::from(includes_both_actions) + 1,
    ))
}

fn top_types(look: bool, types: Vec<PermanentType>) -> Lowered {
    static_rule(
        StaticRuleEffect::LibraryTopTypes { look, types },
        "static.library_top_types",
        "casting.library_top_types",
    )
}

fn static_rule(rule: StaticRuleEffect, syntax: &'static str, mechanic: &'static str) -> Lowered {
    (
        static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(rule)),
        syntax,
        mechanic,
    )
}

pub(super) fn later_land_damage(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef::AbilityController, PlayerSet};
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::PlaysLand,
                players: PlayerSet::One(AbilityController),
                objects: Some(ObjectFilter::CardType(CardType::Land)),
            }
        )
        || !matches!(condition, ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter: ObjectFilter::Not(inner),
        } if matches!(inner.as_ref(), ObjectFilter::State(ir::ObjectState::FirstLandPlayedThisTurn)))
    {
        return None;
    }
    let (ir::Recipients::Players(PlayerSet::One(AbilityController)), ir::Expr::Constant(amount)) =
        damage::from_source(single_operation(body)?)?
    else {
        return None;
    };
    (*amount > 0).then(|| {
        (
            crate::compiler_triggers::land_play_trigger_ast(*amount),
            "trigger.land_played_after_first_damage_controller",
            "trigger.later_land_play_controller_damage",
        )
    })
}
