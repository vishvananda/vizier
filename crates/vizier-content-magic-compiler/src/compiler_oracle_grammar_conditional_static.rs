//! Compile typed static modifiers under a condition.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::ability_spec::static_effect_ast;
use crate::{
    AbilityAst, BasicLandType, EffectCondition, EffectRecipient, EffectSpec, GrantedKeyword,
    PermanentSetColor, PermanentType, StaticObjectRelation, StaticPermanentEffect,
    StaticPermanentSelector,
};

use super::super::keywords::granted_flag;
use super::{Lowered, Source, aura, color, conditions, permanents, static_rules, target_move};

#[path = "compiler_oracle_grammar_attached_conditions.rs"]
mod attached_conditions;
#[path = "compiler_oracle_grammar_conditional_characteristics.rs"]
mod conditional_characteristics;
pub(in crate::compiler) use conditional_characteristics::paired_forest_count;

pub(in crate::compiler) fn face(
    ability: &ir::Ability,
    source_type: Option<PermanentType>,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    let mut ability = ability;
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Conditional {
        condition,
        then,
        otherwise,
    } = ability
    else {
        return None;
    };
    if let Some(parts) = attached_conditions::lower(condition, then, otherwise, aura_host, source) {
        return Some(parts);
    }
    if let Some(part) =
        conditional_characteristics::lower(condition, then, otherwise, aura_host, source)
    {
        return Some(vec![part]);
    }
    otherwise.is_empty().then_some(())?;
    lower(condition, then, source_type, aura_host, source)
}

pub(super) fn lower(
    condition: &ir::Condition,
    abilities: &[ir::Ability],
    source_type: Option<PermanentType>,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    if let Some(lowered) = super::prevention::conditional_interception(condition, abilities) {
        return Some(vec![lowered]);
    }
    if let Some(lowered) = graveyard_abilities(condition, abilities) {
        return Some(vec![lowered]);
    }
    if let Some(lowered) =
        static_rules::conditional(condition, abilities, source_type, source.clause)
    {
        return Some(vec![lowered]);
    }
    if matches!(
        conditions::lower(condition),
        Some(EffectCondition::SourceControllerControlsOwnCommander)
    ) {
        return Some(vec![commander_modifiers(
            abilities,
            source_type,
            source.clause?,
        )?]);
    }
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    // Preserve one condition on the complete pump-and-blocker-limit group.
    if let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
        ir::Change::Rule(ir::RuleChange::CombatGroup {
            role: ir::CombatRole::BlockedAttacker,
            participants: ir::ObjectFilter::Any,
            others_only: false,
            comparison: ir::Comparison::LessOrEqual,
            amount: ir::Expr::Constant(1),
        }),
    ] = changes.as_slice()
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        && let Some(guard @ EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(_)) =
            conditions::lower(condition)
        && source.clause.is_some_and(|clause| {
            clause.starts_with("Descend ") && clause.contains(" gets an additional ")
        })
    {
        let selector = subject(objects, source_type, aura_host)?;
        let effect = EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![
                StaticPermanentEffect::ModifyPowerToughness {
                    power: *power,
                    toughness: *toughness,
                },
                StaticPermanentEffect::RestrictToAtMostOneBlocker,
            ],
        };
        return Some(vec![(
            static_effect_ast(conditional(guard, effect)),
            descend_source_syntax(
                source.name,
                source.clause?,
                "static.descend_additional_blocker_limit",
            ),
            "continuous.descend_additional_blocker_limit",
        )]);
    }
    let mut selector = subject(objects, source_type, aura_host)?;
    if source_untapped(condition)
        && let Some(effects) = untapped_controller_protection(&selector, changes)
    {
        selector.source_tapped = Some(false);
        return Some(vec![crate::compiler_static_selected::selected_effects(
            selector, effects,
        )]);
    }
    let clause = source.clause?;
    let modifier = modifier(changes)?;
    if source_untapped(condition)
        && selector.object_relation != StaticObjectRelation::Source
        && modifier.pump.is_some()
        && modifier.keywords.is_empty()
    {
        selector.source_tapped = Some(false);
        return Some(vec![(
            static_effect_ast(modifier.effect(selector, false)?),
            "static.modify_power_toughness",
            "continuous.static_power_toughness",
        )]);
    }
    if selector.object_relation == StaticObjectRelation::Source
        && modifier.pump.is_some()
        && modifier.keywords.is_empty()
        && source_untapped(condition)
    {
        selector.tapped = Some(false);
        return Some(vec![(
            static_effect_ast(modifier.effect(selector, false)?),
            "static.modify_power_toughness_source_untapped",
            "continuous.static_power_toughness",
        )]);
    }
    let attached = selector.object_relation == StaticObjectRelation::AttachedToSource;
    if attached
        && modifier.pump.is_none()
        && let ir::Condition::ObjectMatches {
            object,
            filter: ir::ObjectFilter::Subtype(subtype),
        } = condition
        && attached_to_source(object)
        && aura_host.is_some_and(aura::Host::creature)
    {
        selector
            .subtypes
            .push(super::tokens::creature_subtype(subtype)?.to_owned());
        return Some(vec![(
            static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector,
                effects: modifier
                    .keywords
                    .iter()
                    .copied()
                    .map(StaticPermanentEffect::GrantKeyword)
                    .collect(),
            }),
            "static.attached_creature_keywords",
            "continuous.attached_keywords",
        )]);
    }
    let mut guard = if attached {
        if let Some(remaining) = blocking_condition(condition) {
            selector.blocking = true;
            conditions::lower(remaining)?
        } else {
            attached_condition(condition).or_else(|| conditions::lower(condition))?
        }
    } else if aura_host.is_some() {
        attached_condition(condition).or_else(|| conditions::lower(condition))?
    } else {
        conditions::lower(condition)
            .or_else(|| super::chosen_color::unique_most_common(condition, source.entry_choices))
            .or_else(|| super::chosen_color::controls(condition, source.entry_choices))?
    };
    let mut static_guard = &guard;
    while let EffectCondition::Not(inner) = static_guard {
        static_guard = inner;
    }
    // A source count has a spell-resolution representation. The static
    // permanent set cannot express this filtered graveyard count.
    if matches!(static_guard, EffectCondition::SourceCountAtLeast { .. }) {
        return None;
    }
    if attached
        && selector.permanent_types.is_empty()
        && !matches!(
            guard,
            EffectCondition::AttachedObjectHasPermanentType(PermanentType::Creature)
        )
    {
        return None;
    }
    restore_color_order(&mut guard, clause);
    let (syntax, mechanic) = presentation(&guard, &selector, &modifier, clause, source);
    if matches!(guard, EffectCondition::AttachedObjectHasOtherAura) && modifier.pump.is_none() {
        return Some(
            modifier
                .keywords
                .iter()
                .map(|&keyword| {
                    (
                        static_effect_ast(conditional(
                            guard.clone(),
                            attached_keyword(selector.clone(), keyword),
                        )),
                        "static.selected_permanent_effects",
                        "continuous.selected_permanent_effects",
                    )
                })
                .collect(),
        );
    }
    if matches!(guard, EffectCondition::OpponentCountersAtLeast(_)) && modifier.pump.is_none() {
        let mut ast = static_effect_ast(conditional(
            guard.clone(),
            modifier.first_keyword(selector.clone())?,
        ));
        if let AbilityAst::StaticEffects { effects, .. } = &mut ast {
            effects.extend(modifier.keywords.iter().skip(1).map(|&keyword| {
                conditional(guard.clone(), fixed(selector.clone(), None, Some(keyword)))
            }));
        }
        return Some(vec![(ast, syntax, mechanic)]);
    }
    let selected = attached
        && !selector.blocking
        && !matches!(
            &guard,
            EffectCondition::SourceControllerGraveyardCardCountAtLeast(_)
                | EffectCondition::AttachedObjectControllerControlsAnother(_)
                | EffectCondition::Not(_)
        );
    Some(vec![(
        static_effect_ast(conditional(guard, modifier.effect(selector, selected)?)),
        syntax,
        mechanic,
    )])
}

fn graveyard_abilities(condition: &ir::Condition, abilities: &[ir::Ability]) -> Option<Lowered> {
    use ir::{EventZone, ObjectFilter as Filter, ObjectRef::Source, ObjectSet, ZoneScope};
    if !matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: Source,
            filter: Filter::InZone(ZoneScope::Shared(EventZone::Battlefield)),
        }
    ) {
        return None;
    }
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ObjectSet::One(Source)),
            changes,
        },
    ] = abilities
    else {
        return None;
    };
    let [
        ir::Change::GainAbilitiesOf {
            objects,
            kinds,
            once_each_turn: false,
            spend_as: None,
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    let ir::Operand::List(kinds) = kinds.as_ref() else {
        return None;
    };
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = kinds.as_slice()
    else {
        return None;
    };
    if family != "CheckHasable" || form != "ActivatedAbility" || !operands.is_empty() {
        return None;
    }
    let ObjectSet::Zone {
        scope:
            ZoneScope::Players {
                players: ir::PlayerSet::All,
                zone: EventZone::Graveyard,
            },
        kind: ir::ObjectKind::Card,
        filter: Filter::CardType(card_type),
    } = objects
    else {
        return None;
    };
    match card_type {
        CardType::Creature => {
            Some(crate::compiler_granted_ability::all_graveyard_creature_abilities())
        }
        CardType::Land => {
            Some(crate::compiler_static_graveyard_abilities::all_graveyard_land_abilities())
        }
        _ => None,
    }
}

fn commander_modifiers(
    abilities: &[ir::Ability],
    source_type: Option<PermanentType>,
    clause: &str,
) -> Option<Lowered> {
    let mut effects = Vec::new();
    for ability in abilities {
        let ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
        } = ability
        else {
            return None;
        };
        let guard = EffectCondition::SourceControllerControlsOwnCommander;
        if matches!(objects, ir::ObjectSet::Zone { .. }) {
            let (AbilityAst::StaticEffects { effects: group, .. }, _, _) =
                permanents::continuous(objects, changes, None)?
            else {
                return None;
            };
            effects.extend(
                group
                    .into_iter()
                    .map(|effect| conditional(guard.clone(), effect)),
            );
        } else {
            let selector = subject(objects, source_type, None)?;
            effects.push(conditional(
                guard,
                modifier(changes)?.effect(selector, false)?,
            ));
        }
    }
    (!effects.is_empty()).then_some((
        AbilityAst::StaticEffects {
            active_zones: vec![crate::AbilityZone::Battlefield],
            effects,
            duration: Some(crate::EffectDuration::WhileSource),
        },
        "static.commander_control",
        if clause.starts_with("Lieutenant — ") {
            "continuous.lieutenant"
        } else {
            "continuous.commander_control"
        },
    ))
}

fn subject(
    objects: &ir::ObjectSet,
    source_type: Option<PermanentType>,
    aura_host: Option<aura::Host>,
) -> Option<StaticPermanentSelector> {
    match objects {
        ir::ObjectSet::One(ir::ObjectRef::Source)
            if source_type == Some(PermanentType::Creature) =>
        {
            let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
            selector.object_relation = StaticObjectRelation::Source;
            Some(selector)
        }
        ir::ObjectSet::One(reference)
            if attached_to_source(reference) && aura_host.is_some_and(aura::Host::creature) =>
        {
            Some(crate::compiler_static::attached_selector(
                PermanentType::Creature,
            ))
        }
        ir::ObjectSet::One(reference)
            if attached_to_source(reference)
                && matches!(aura_host, Some(aura::Host::ArtifactOrCreature)) =>
        {
            let mut selector = crate::compiler_static::attached_selector(PermanentType::Creature);
            selector.permanent_types.clear();
            Some(selector)
        }
        ir::ObjectSet::Zone { .. } => permanents::battlefield_selector(objects),
        _ => None,
    }
}

struct Modifier {
    pump: Option<(i64, i64)>,
    keywords: Vec<GrantedKeyword>,
}

impl Modifier {
    fn effect(&self, selector: StaticPermanentSelector, selected: bool) -> Option<EffectSpec> {
        match self.keywords.as_slice() {
            [] => Some(fixed(selector, Some(self.pump?), None)),
            [keyword] if selected && self.pump.is_none() => {
                Some(attached_keyword(selector, *keyword))
            }
            [keyword] => Some(fixed(selector, self.pump, Some(*keyword))),
            _ => None,
        }
    }

    fn first_keyword(&self, selector: StaticPermanentSelector) -> Option<EffectSpec> {
        Some(fixed(selector, None, Some(*self.keywords.first()?)))
    }
}

fn modifier(changes: &[ir::Change]) -> Option<Modifier> {
    let (pump, rest) = match changes {
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
            rest @ ..,
        ] => (Some((*power, *toughness)), rest),
        _ => (None, changes),
    };
    let keywords = rest
        .iter()
        .map(|change| match change {
            ir::Change::GrantKeyword(keyword) => granted_flag(keyword),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    (pump.is_some() || !keywords.is_empty()).then_some(Modifier { pump, keywords })
}

fn fixed(
    selector: StaticPermanentSelector,
    pump: Option<(i64, i64)>,
    keyword: Option<GrantedKeyword>,
) -> EffectSpec {
    let (power, toughness) = pump.unwrap_or_default();
    EffectSpec::StaticPowerToughness {
        power,
        toughness,
        selector,
        keyword,
    }
}

fn attached_keyword(selector: StaticPermanentSelector, keyword: GrantedKeyword) -> EffectSpec {
    EffectSpec::StaticSelectedPermanentEffects {
        selector,
        effects: vec![StaticPermanentEffect::GrantKeyword(keyword)],
    }
}

fn conditional(condition: EffectCondition, effect: EffectSpec) -> EffectSpec {
    crate::compiler_permanent_condition::wrap_static_effect(effect, Some(condition))
}

fn presentation(
    guard: &EffectCondition,
    selector: &StaticPermanentSelector,
    modifier: &Modifier,
    clause: &str,
    source: Source<'_>,
) -> (&'static str, &'static str) {
    let name = source.name;
    let body = clause.split_once(" — ").map_or(clause, |(_, body)| body);
    let leading = body.starts_with("As long as ");
    let subject = if leading {
        body.split_once(", ").map_or(body, |(_, modifier)| modifier)
    } else {
        body
    };
    let all_color = selector.color.is_some()
        && selector.object_relation == StaticObjectRelation::Any
        && subject
            .get(..4)
            .is_some_and(|word| word.eq_ignore_ascii_case("All "));

    match guard {
        EffectCondition::AttachedObjectHasPermanentType(PermanentType::Creature)
            if selector.object_relation == StaticObjectRelation::AttachedToSource
                && selector.permanent_types.is_empty() =>
        {
            (
                "static.attached_creature_characteristics",
                "continuous.attached_characteristics",
            )
        }
        EffectCondition::SourceControllerGraveyardCardCountAtLeast(7)
            if clause.starts_with("Threshold — ") =>
        {
            (
                "static.threshold",
                match (leading, all_color) {
                    (true, true) => "continuous.threshold_static_modifier_leading_all_color",
                    (true, false) => "continuous.threshold_static_modifier_leading",
                    _ => "continuous.threshold_static_modifier",
                },
            )
        }
        EffectCondition::SourceControllerGraveyardCardTypesAtLeast(_)
            if clause.starts_with("Delirium — ") =>
        {
            ("static.delirium", "continuous.delirium")
        }
        EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(_)
            if clause.starts_with("Descend ") =>
        {
            (
                descend_source_syntax(name, clause, "static.descend"),
                "continuous.descend_static_modifier",
            )
        }
        EffectCondition::ObjectSetCountAtLeast { .. } if clause.starts_with("Metalcraft — ") => (
            "static.metalcraft",
            if leading {
                "continuous.metalcraft"
            } else {
                "continuous.metalcraft_trailing"
            },
        ),
        EffectCondition::ObjectSetCountAtLeast { .. }
            if modifier.pump.is_some()
                && !leading
                && !all_color
                && body.split_once(" as long as ").is_some_and(|(effect, _)| {
                    effect.contains(" also get ") || effect.contains(" also gets ")
                }) =>
        {
            (
                "static.conditional_permanent_set",
                "continuous.conditional_static_modifier_also",
            )
        }
        EffectCondition::SourceControllerHandEmpty if clause.starts_with("Hellbent — ") => {
            ("static.hellbent", "continuous.hellbent")
        }
        EffectCondition::SourceControllerLifeAtMost(_) if leading => (
            "condition.controller_life",
            if clause.starts_with("Fateful hour — ") {
                "continuous.fateful_hour"
            } else {
                "continuous.controller_life_leading"
            },
        ),
        EffectCondition::SourceControllerCelebration if clause.starts_with("Celebration — ") => {
            ("static.celebration", "continuous.celebration")
        }
        EffectCondition::SourceControllerGainedLifeThisTurn
            if clause.starts_with("Infusion — ") =>
        {
            ("static.infusion", "infusion.static")
        }
        EffectCondition::OpponentCountersAtLeast(_) => ("static.corrupted", "continuous.corrupted"),
        EffectCondition::SourceControllerMaxSpeed if modifier.pump.is_some() => (
            "static.modify_power_toughness_source",
            "continuous.static_power_toughness",
        ),
        EffectCondition::SourceControllerMaxSpeed => {
            ("static.grant_keyword_source", "continuous.static_keyword")
        }
        EffectCondition::SourceControllerIsActivePlayer if modifier.pump.is_none() => {
            turn_keyword(source)
        }
        EffectCondition::SourceControllerIsActivePlayer => (
            "static.modify_power_toughness_during_your_turn",
            "continuous.turn_scoped_static_power_toughness",
        ),
        EffectCondition::Not(condition)
            if matches!(
                condition.as_ref(),
                EffectCondition::SourceControllerIsActivePlayer
            ) =>
        {
            (
                "static.modify_power_toughness_during_other_turns",
                "continuous.turn_scoped_static_power_toughness",
            )
        }
        _ => {
            let named_source = if clause.starts_with("As long as ")
                && selector.object_relation == StaticObjectRelation::Source
                && modifier.pump.is_some()
            {
                subject.split_once(" gets ").and_then(|(subject, _)| {
                    crate::compiler_conditional_named_modifier::source_syntax(name, subject)
                })
            } else {
                None
            };
            (
                if all_color {
                    "static.conditional_permanent_set_all_color"
                } else {
                    named_source.unwrap_or("static.conditional_permanent_set")
                },
                match (leading, all_color) {
                    (true, true) => "continuous.conditional_static_modifier_leading_all_color",
                    (true, false) => "continuous.conditional_static_modifier_leading",
                    (false, true) => "continuous.conditional_static_modifier_all_color",
                    (false, false) => "continuous.conditional_static_modifier",
                },
            )
        }
    }
}

fn turn_keyword(source: Source<'_>) -> (&'static str, &'static str) {
    let labelled = source.label == Some("Jump");
    let name = source.name;
    let subject = source
        .body_for("Jump")
        .and_then(|body| body.split_once(", "))
        .filter(|(when, _)| *when == "During your turn")
        .and_then(|(_, body)| body.split_once(" has "))
        .map(|(subject, _)| subject);
    let syntax = match subject {
        Some(subject) if !labelled && subject.eq_ignore_ascii_case("this creature") => {
            "static.grant_keyword_source_during_your_turn"
        }
        Some(subject) if subject == name => "static.turn_scoped_source_keyword_named",
        Some(subject) if name.split_once(',').map(|(short, _)| short) == Some(subject) => {
            "static.turn_scoped_source_keyword_short_named"
        }
        _ => "static.turn_scoped_source_keyword",
    };
    (
        syntax,
        if labelled {
            "continuous.turn_scoped_source_keyword_labelled"
        } else {
            "continuous.turn_scoped_static_keyword"
        },
    )
}

fn restore_color_order(condition: &mut EffectCondition, clause: &str) {
    let EffectCondition::ObjectSetNonEmpty(selector) = condition else {
        return;
    };
    let Some(PermanentSetColor::AnyOfTwo(first, second)) = selector.color else {
        return;
    };
    let phrase = format!("{second:?} or {first:?}").to_ascii_lowercase();
    if clause.contains(&phrase) {
        selector.color = Some(PermanentSetColor::AnyOfTwo(second, first));
    }
}

fn source_untapped(condition: &ir::Condition) -> bool {
    matches!(condition, ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source, filter: ir::ObjectFilter::Not(tapped)
    } if matches!(tapped.as_ref(), ir::ObjectFilter::Tapped))
}

fn untapped_controller_protection(
    selector: &StaticPermanentSelector,
    changes: &[ir::Change],
) -> Option<Vec<StaticPermanentEffect>> {
    use ir::{Change, ObjectAction, ObjectFilter, PlayerRef, PlayerSet, RuleChange};
    if selector.controller != crate::StaticControllerScope::SourceController {
        return None;
    }
    let [
        Change::Rule(RuleChange::Prohibit(ObjectAction::BeAttachedBy {
            attachments: ObjectFilter::Subtype(SubType::Aura),
            keep_existing,
        })),
        Change::Rule(RuleChange::CantGainControl(PlayerSet::OthersThan(
            PlayerRef::AbilityController,
        ))),
        Change::GrantKeyword(keyword),
    ] = changes
    else {
        return None;
    };
    Some(vec![
        StaticPermanentEffect::RestrictAuraAttachment {
            source_attachment_exempt: false,
            preserve_existing: *keep_existing,
        },
        StaticPermanentEffect::GrantKeyword(granted_flag(keyword)?),
        StaticPermanentEffect::RestrictControllerChangeToOtherPlayers,
    ])
}

fn attached_to_source(reference: &ir::ObjectRef) -> bool {
    matches!(reference, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn blocking_condition(condition: &ir::Condition) -> Option<&ir::Condition> {
    let ir::Condition::AllOf(conditions) = condition else {
        return None;
    };
    let ([
        ir::Condition::ObjectMatches {
            object,
            filter: ir::ObjectFilter::Blocking,
        },
        other,
    ]
    | [
        other,
        ir::Condition::ObjectMatches {
            object,
            filter: ir::ObjectFilter::Blocking,
        },
    ]) = conditions.as_slice()
    else {
        return None;
    };
    attached_to_source(object).then_some(other)
}

fn attached_condition(condition: &ir::Condition) -> Option<EffectCondition> {
    use ir::{Condition, ObjectFilter};
    match condition {
        Condition::ObjectMatches { object, filter } if attached_to_source(object) => match filter {
            ObjectFilter::CardType(kind) => Some(EffectCondition::AttachedObjectHasPermanentType(
                target_move::permanent_type(kind)?,
            )),
            ObjectFilter::Color(value) => {
                Some(EffectCondition::AttachedObjectHasColor(color(value)?))
            }
            ObjectFilter::AllOf(filters) => {
                use oracle_ir_grammar::model::mtg_types::SuperType;
                let ([
                    ObjectFilter::Supertype(SuperType::Basic),
                    ObjectFilter::Subtype(kind),
                ]
                | [
                    ObjectFilter::Subtype(kind),
                    ObjectFilter::Supertype(SuperType::Basic),
                ]) = filters.as_slice()
                else {
                    return None;
                };
                let name = super::mechanics::land_label(kind)?;
                BasicLandType::ALL
                    .into_iter()
                    .find(|kind| kind.oracle_name() == name)
                    .map(EffectCondition::AttachedObjectIsBasicLand)
            }
            _ => None,
        },
        _ if no_other_controlled_creatures(condition) => Some(
            EffectCondition::AttachedObjectControllerControlsAnother(PermanentType::Creature),
        ),
        Condition::Not(inner) if no_other_controlled_creatures(inner) => {
            let mut selector = crate::compiler_permanent_condition::battlefield_selector(
                Some(EffectRecipient::AttachedObject),
                None,
                false,
            );
            selector.permanent_types.push(PermanentType::Creature);
            Some(EffectCondition::Not(Box::new(
                EffectCondition::ObjectSetCountAtLeast {
                    selector: Box::new(selector),
                    count: 2,
                },
            )))
        }
        _ if another_aura(condition) => Some(EffectCondition::AttachedObjectHasOtherAura),
        _ => None,
    }
}

fn no_other_controlled_creatures(condition: &ir::Condition) -> bool {
    use ir::{ObjectFilter, PlayerRef};
    matches!(control_count(condition), Some((PlayerRef::ControllerOf(object), ObjectFilter::AllOf(filters), 1)) if attached_to_source(object) && matches!(filters.as_slice(),
        [ObjectFilter::CardType(CardType::Creature), ObjectFilter::Not(other)]
            | [ObjectFilter::Not(other), ObjectFilter::CardType(CardType::Creature)]
        if matches!(other.as_ref(), ObjectFilter::SameObject(object) if attached_to_source(object))))
}

fn another_aura(condition: &ir::Condition) -> bool {
    use ir::{Comparison, Condition, Expr, NumberTest, ObjectFilter, ObjectRef, ObjectSet};
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = condition
    else {
        return false;
    };
    let ObjectSet::Matching {
        objects,
        filter: ObjectFilter::AttachedTo(host),
    } = objects.as_ref()
    else {
        return false;
    };
    if !matches!(host.as_ref(), ObjectFilter::SameObject(object) if attached_to_source(object)) {
        return false;
    }
    matches!(objects.as_ref(), ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ObjectFilter::AllOf(filters),
    } if matches!(filters.as_slice(),
        [ObjectFilter::Subtype(SubType::Aura), ObjectFilter::Not(other)]
            | [ObjectFilter::Not(other), ObjectFilter::Subtype(SubType::Aura)]
        if matches!(other.as_ref(), ObjectFilter::SameObject(ObjectRef::Source))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtered_graveyard_count_requires_a_static_condition() {
        let count = |filter| ir::Condition::Compare {
            left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Card,
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                },
                filter,
            })),
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(2),
            },
        };
        let then = [ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes: vec![ir::Change::Pump {
                power: ir::Expr::Constant(1),
                toughness: ir::Expr::Constant(0),
            }],
        }];
        let clause =
            "As long as there are two or more cards in your graveyard, this creature gets +1/+0.";
        let source = Source {
            text: clause,
            name: "Threshold Creature",
            clause: Some(clause),
            entry_choices: &[],
            label: None,
            has_unique_entry_number: false,
        };
        let spell_cards = count(ir::ObjectFilter::AnyOf(vec![
            ir::ObjectFilter::CardType(CardType::Instant),
            ir::ObjectFilter::CardType(CardType::Sorcery),
        ]));
        for (condition, supported) in [
            (count(ir::ObjectFilter::Any), true),
            (spell_cards.clone(), false),
            (ir::Condition::Not(Box::new(spell_cards)), false),
        ] {
            assert_eq!(
                lower(
                    &condition,
                    &then,
                    Some(PermanentType::Creature),
                    None,
                    source
                )
                .is_some(),
                supported,
            );
        }
    }
}

// Retain printed full or shortened self names without using source text at render time.
fn descend_source_syntax(name: &str, clause: &str, default: &'static str) -> &'static str {
    let subject = clause
        .split_once(" — ")
        .and_then(|(_, body)| body.split_once(", "))
        .and_then(|(_, effect)| effect.split_once(" gets "))
        .map(|(subject, _)| subject);
    match subject.and_then(|subject| {
        crate::compiler_conditional_named_modifier::source_syntax(name, subject)
    }) {
        Some("static.conditional_permanent_set_named") => "static.descend_named",
        Some("static.conditional_permanent_set_short_named") => "static.descend_short_named",
        _ => default,
    }
}

#[cfg(test)]
mod descend_source_name_tests {
    #[test]
    fn retains_only_exact_full_or_short_name() {
        let name = "Akawalli, the Seething Tower";
        let prefix =
            "Descend 8 — As long as there are eight or more permanent cards in your graveyard, ";
        for (subject, expected) in [
            (name, "static.descend_named"),
            ("Akawalli", "static.descend_short_named"),
            ("this creature", "static.descend"),
            ("Akawalli's ally", "static.descend"),
        ] {
            let clause = format!("{prefix}{subject} gets +2/+2.");
            assert_eq!(
                super::descend_source_syntax(name, &clause, "static.descend"),
                expected
            );
        }
    }
}
