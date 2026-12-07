//! Draw triggers and effects triggered by damage received by the source.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::compiler_triggers::{
    attached_combat_draw, attached_counter_draw, attached_damage_draw, attached_draw,
    damage_trigger_ast, enchanted_player_draw, spell_cast_trigger_ast,
};
use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    TargetSpecPredicate, TriggerControllerScope, TriggerPlayer, TriggerSubject,
};

use super::{
    Lowered, Source, aura, controller_spell, damage, observed_pump, permanents,
    qualified_aura_host::QualifiedHost, single_operation, spell_program, tokens,
};

pub(super) fn mandatory_controller_draw(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(count),
    } = operation
    else {
        return None;
    };
    Some(EffectSpec::TriggerPlayerDraw {
        player: TriggerPlayer::AbilityController,
        count: u32::try_from(*count).ok().filter(|count| *count > 0)?,
    })
}

pub(super) fn source_entry_discard(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::is_source_entry(event) {
        return None;
    }
    let (draw, discard) = super::activation::draw_discard_counts(announcement, body)?;
    Some((
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            EffectSpec::Primitive(EffectPrimitive::draw_then_discard_chosen(
                draw,
                discard,
                EffectRecipient::AbilityController,
            )),
        ),
        "trigger.source_entry_draw_then_discard_chosen",
        "card_flow.draw_then_discard_chosen",
    ))
}

pub(super) fn lower(
    event: &ir::EventSpec,
    body: &ir::Program,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    if let Some(lowered) = each_player_draw(event, body) {
        return Some(lowered);
    }
    if source_receives_damage(event)
        && let [
            ir::Instruction::Effect {
                operation: life, ..
            },
            ir::Instruction::Effect {
                operation: token, ..
            },
        ] = body.instructions.as_slice()
        && let Some(life) = observed_pump::controller_life(life)
        && let Some((token, _, _)) = tokens::creation(token, source.clause)
    {
        let mut ast = damage_trigger_ast(TriggerSubject::DamageRecipientSource, None, life);
        let AbilityAst::TriggeredEffects { effects, .. } = &mut ast else {
            return None;
        };
        effects.push(token);
        return Some((
            ast,
            "trigger.source_is_dealt_damage",
            "trigger.damage_recipient_effects",
        ));
    }
    if aura_host.is_some_and(aura::Host::creature)
        && let Some(lowered) = attached_draw_program(event, body)
    {
        return Some(lowered);
    }
    let (operation, optional) = match body.instructions.as_slice() {
        [
            ir::Instruction::Optional {
                body,
                decider: ir::PlayerRef::AbilityController,
            },
        ] => (single_operation(body)?, true),
        _ => (single_operation(body)?, false),
    };
    if !optional && source_receives_damage(event) {
        return received_damage_effect(operation, source);
    }
    let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount,
    } = operation
    else {
        return None;
    };

    if !optional
        && super::is_source_entry(event)
        && let Some(effect) = super::object_count::draw(operation)
    {
        return Some((
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
            "trigger.source_entry_counted_draw",
            "trigger.source_enters_draw",
        ));
    }

    if aura_host.is_some_and(aura::Host::creature) {
        if optional
            && matches!(amount, ir::Expr::Constant(1))
            && let Some(lowered) = attached_damage(event)
        {
            return Some(lowered);
        }
        if !optional && attached_death(event) {
            return attached_death_draw(amount, source);
        }
    }
    let ir::Expr::Constant(count) = amount else {
        return None;
    };
    if !optional
        && *count == 2
        && matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Sacrifices,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: Some(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
            }
        )
    {
        return Some(
            crate::compiler_triggers::attached_aura_sacrifice::draw_after_sacrificing_source(),
        );
    }
    if !optional
        && *count == 1
        && matches!(
            event,
            ir::EventSpec::Player {
                event: ir::PlayerEvent::DayNightChanges,
                players: ir::PlayerSet::All,
                objects: None,
            }
        )
    {
        return Some(crate::compiler_day_entry::draw_on_day_night_change());
    }
    if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells,
    } = event
        && *count == 1
    {
        return cast_draw(spells, optional, source);
    }
    if optional {
        return (*count == 1
            && matches!(
                aura_host,
                Some(aura::Host::Qualified(QualifiedHost::Opponent))
            )
            && enchanted_player_draw_event(event))
        .then(enchanted_player_draw::opponent_draws);
    }
    if *count == 1
        && let Some(subtype) = controlled_subtype_combat_player(event)
    {
        let mut ast = damage_trigger_ast(
            TriggerSubject::Any,
            Some(TargetSpecPredicate::Player),
            EffectSpec::TriggerPlayerDraw {
                player: TriggerPlayer::AbilityController,
                count: 1,
            },
        );
        let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
            return None;
        };
        trigger.controller_scope = TriggerControllerScope::SourceController;
        trigger.observation_condition = Some(
            crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(
                subtype.to_owned(),
            ),
        );
        return Some((
            ast,
            "trigger.controlled_subtype_combat_damage_player_draw",
            "trigger.source_combat_damage_controller_draw",
        ));
    }
    if *count == 1 && damage::source_combat_player(event) {
        return Some((
            damage_trigger_ast(
                TriggerSubject::SourceCombatDamage,
                Some(TargetSpecPredicate::Player),
                EffectSpec::TriggerPlayerDraw {
                    player: TriggerPlayer::AbilityController,
                    count: 1,
                },
            ),
            "trigger.source_combat_damage_player_draw",
            "trigger.source_combat_damage_controller_draw",
        ));
    }
    None
}

/// A separate source/recipient observation for each controlled subtype's hit.
fn controlled_subtype_combat_player(event: &ir::EventSpec) -> Option<&'static str> {
    use ir::{
        DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, EventSpec,
        ObjectFilter, ObjectKind, PlayerRef, PlayerSet,
    };
    let EventSpec::Damage(DamageEvent {
        source_kind: ObjectKind::Permanent,
        sources: ObjectFilter::AllOf(filters),
        recipients: DamageRecipients::Players(PlayerSet::All),
        kind: DamageKind::Combat,
        grouping: DamageGrouping::SourceRecipient,
        subject: DamageSubject::Source,
    }) = event
    else {
        return None;
    };
    let ([
        ObjectFilter::Subtype(subtype),
        ObjectFilter::ControlledBy(players),
    ]
    | [
        ObjectFilter::ControlledBy(players),
        ObjectFilter::Subtype(subtype),
    ]) = filters.as_slice()
    else {
        return None;
    };
    matches!(players, PlayerSet::One(PlayerRef::AbilityController))
        .then(|| tokens::creature_subtype(subtype))?
}

fn each_player_draw(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use crate::{AbilityZone, SourceTapCondition, TriggerStep, ability_spec, compiler_triggers};
    let ir::Operation::Draw {
        players: ir::PlayerSet::All,
        amount: ir::Expr::Constant(count),
    } = single_operation(body)?
    else {
        return None;
    };
    let effect = crate::compiler_draw_each_player::effect(NumberExpr::Constant(i64::from(
        spell_program::bounded_count(*count)?,
    )));
    let ast = match event {
        event if super::is_source_entry(event) => compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(AbilityZone::Battlefield),
            effect,
        ),
        event if super::zone_triggers::is_source_death(event) => {
            compiler_triggers::source_death_trigger_ast(effect)
        }
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => ability_spec::step_trigger_ast(
            TriggerStep::Upkeep,
            TriggerControllerScope::SourceController,
            SourceTapCondition::Any,
            effect,
        ),
        _ => return None,
    };
    Some((ast, "trigger.each_player_draw", "draw.each_player_numeric"))
}

fn enchanted_player_draw_event(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Player {
            event: ir::PlayerEvent::Draws,
            players: ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(aura)),
            objects: None,
        } if matches!(aura.as_ref(), ir::ObjectRef::Source)
    )
}

fn source_receives_damage(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Any,
            sources: ir::ObjectFilter::Any,
            recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(
                ir::ObjectRef::Source
            )),
            kind: ir::DamageKind::Any,
            grouping: ir::DamageGrouping::Recipient,
            subject: ir::DamageSubject::Recipient,
        })
    )
}

fn received_damage_effect(operation: &ir::Operation, source: Source<'_>) -> Option<Lowered> {
    let (ast, _, _) = match operation {
        ir::Operation::Draw {
            amount: ir::Expr::Constant(count),
            ..
        } => {
            spell_program::bounded_count(*count)?;
            controller_spell(operation)?
        }
        ir::Operation::GainLife { .. } => controller_spell(operation)?,
        ir::Operation::Keyword {
            action: ir::KeywordAction::Proliferate { times: None },
            ..
        } => spell_program::unannounced_spell(operation)?,
        _ => return None,
    };
    let AbilityAst::SpellEffects(spell) = ast else {
        return None;
    };
    let [effect] = spell.effects.try_into().ok()?;
    Some((
        damage_trigger_ast(TriggerSubject::DamageRecipientSource, None, effect),
        "trigger.source_is_dealt_damage",
        if source
            .clause
            .is_some_and(|clause| clause.starts_with("Enrage — "))
        {
            "trigger.damage_recipient_ability_word"
        } else {
            "trigger.damage_recipient_effects"
        },
    ))
}

fn attached_draw_program(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::{Expr, Instruction, ObjectRef, Operation, PlayerRef, PlayerSet};
    if matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: PlayerSet::One(PlayerRef::ControllerOf(object)),
        } if matches!(object.as_ref(), ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ObjectRef::Source))
    ) && matches!(
        single_operation(body),
        Some(Operation::Draw {
            players: PlayerSet::One(PlayerRef::EventSubject),
            amount: Expr::Constant(1),
        }),
    ) {
        return Some(attached_draw::controller_upkeep_draw());
    }
    if !attached_death(event) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: life,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: cards,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let host_toughness = |amount: &Expr| {
        matches!(
            amount,
            Expr::ObjectProperty {
                object: ObjectRef::EventSubject,
                property: ir::Property::Toughness,
                information: ir::Information::CurrentOrLastKnown,
            }
        )
    };
    (host_toughness(life) && host_toughness(cards)).then(attached_draw::death_toughness_life_draw)
}

fn attached_damage(event: &ir::EventSpec) -> Option<Lowered> {
    let ir::EventSpec::Damage(ir::DamageEvent {
        source_kind: ir::ObjectKind::Permanent,
        sources: ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(source)),
        recipients:
            ir::DamageRecipients::Players(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
        kind,
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Source,
    }) = event
    else {
        return None;
    };
    if !matches!(source.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    match kind {
        ir::DamageKind::Any => Some(attached_damage_draw::optional_draw()),
        ir::DamageKind::Combat => Some(attached_combat_draw::optional_draw()),
        _ => None,
    }
}

fn attached_death(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::ZoneChange {
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(source)),
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
        } if matches!(source.as_ref(), ir::ObjectRef::Source)
    )
}

fn attached_death_draw(amount: &ir::Expr, source: Source<'_>) -> Option<Lowered> {
    match amount {
        ir::Expr::Constant(count) => Some(attached_draw::fixed_death_draw(
            u32::from(spell_program::bounded_count(*count)?),
            source
                .clause
                .is_some_and(|clause| clause.contains(" dies, you draw ")),
        )),
        ir::Expr::CountCounters {
            recipients,
            kind: Some(kind),
            information: ir::Information::CurrentOrLastKnown,
        } if matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        ) =>
        {
            Some(attached_counter_draw::death_draw(permanents::counter(
                kind,
            )?))
        }
        _ => None,
    }
}

fn cast_draw(spells: &ir::ObjectFilter, optional: bool, source: Source<'_>) -> Option<Lowered> {
    let (filter, effect, syntax, mechanic) = match spells {
        ir::ObjectFilter::CardType(CardType::Enchantment) if optional => (
            TargetSpecPredicate::SpellType(PermanentType::Enchantment),
            EffectSpec::OptionalDraw {
                recipient: EffectRecipient::AbilityController,
                count: 1,
            },
            "trigger.spell_cast_may_draw",
            "trigger.resolution_optional_draw",
        ),
        ir::ObjectFilter::TargetsAny(targets)
            if !optional
                && matches!(
                    targets.as_ref(),
                    ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
                ) =>
        {
            (
                TargetSpecPredicate::SpellTargetingSource,
                fixed_draw(1),
                "trigger.cast_targeting_source",
                if source
                    .clause
                    .is_some_and(|clause| clause.starts_with("Heroic — "))
                {
                    "trigger.heroic"
                } else {
                    "trigger.cast_targeting_source"
                },
            )
        }
        _ => return None,
    };
    Some((
        spell_cast_trigger_ast(
            filter,
            TriggerControllerScope::SourceController,
            None,
            effect,
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn fixed_draw(count: i64) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::Draw {
        count: NumberExpr::Constant(count),
        recipient: EffectRecipient::AbilityController,
    })
}

pub(super) fn controller_second_draw(event: &ir::EventSpec) -> bool {
    matches!(
        event,
        ir::EventSpec::NthEachTurn {
            event,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(2),
            },
        } if matches!(
            event.as_ref(),
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Draws,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: None,
            }
        )
    )
}
