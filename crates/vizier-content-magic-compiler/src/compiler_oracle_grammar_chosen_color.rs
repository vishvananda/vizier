//! Color protection and prevention with fixed or recorded colors.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::ir;

use crate::{
    EffectSpec, ManaColor, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource,
};

use super::{
    Lowered, Source, activation, aura, entry_values::has_unique_color, first_target,
    single_operation, single_target, spell_program, target_domain, target_move,
};

pub(super) fn all_permanents_colorless(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered> {
    (matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::Any,
        }
    ) && matches!(
        changes,
        [ir::Change::Colors { mode: ir::ChangeMode::Set, colors }] if colors.is_empty()
    ))
    .then(crate::compiler_static_color_effects::all_permanents_colorless)
}

pub(in crate::compiler) fn global(
    abilities: &[ir::Ability],
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventZone, ObjectFilter, ObjectKind, ObjectSet, ZoneScope};
    // A single printed subject list groups the three typed zone modifiers.
    let (subjects, _) = source.clause?.split_once(" are ")?;
    let mut subjects = subjects.split(", ");
    if !has_unique_color(source.entry_choices)
        || subjects.nth(2).is_none_or(|last| !last.starts_with("and "))
        || subjects.next().is_some()
    {
        return None;
    }
    let [outside, stack, field, ..] = abilities else {
        return None;
    };
    (matches!(color_add_subject(outside)?, ObjectSet::AnyZone(ObjectFilter::Not(filter))
        if matches!(filter.as_ref(), ObjectFilter::InZone(ZoneScope::Shared(EventZone::Battlefield))))
        && matches!(color_add_subject(stack)?, ObjectSet::Zone { scope: ZoneScope::Shared(EventZone::Stack), kind: ObjectKind::Spell, filter: ObjectFilter::Any })
        && matches!(color_add_subject(field)?, ObjectSet::Zone { scope: ZoneScope::Shared(EventZone::Battlefield), kind: ObjectKind::Permanent, filter: ObjectFilter::Any }))
        .then(crate::compiler_static_color_effects::chosen_color_all_objects)
}

fn color_add_subject(ability: &ir::Ability) -> Option<&ir::ObjectSet> {
    match ability {
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(objects),
            changes,
        } if matches!(
            changes.as_slice(),
            [ir::Change::ChosenColor {
                mode: ir::ChangeMode::Add
            }]
        ) =>
        {
            Some(objects)
        }
        _ => None,
    }
}

pub(super) fn controls(
    condition: &ir::Condition,
    choices: &[crate::EntryValueKind],
) -> Option<crate::EffectCondition> {
    let Some((player, filter, 1)) = control_count(condition) else {
        return None;
    };
    let filters = match filter {
        ir::ObjectFilter::AllOf(filters) => filters.as_slice(),
        other => std::slice::from_ref(other),
    };
    presence(player, filters.iter(), choices)
}

pub(super) fn state_presence(
    filters: &[ir::ObjectFilter],
    choices: &[crate::EntryValueKind],
) -> Option<crate::EffectCondition> {
    let mut controllers = filters.iter().filter_map(|filter| match filter {
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player)) => Some(player),
        _ => None,
    });
    let player = controllers.next()?;
    if controllers.next().is_some() {
        return None;
    }
    presence(
        player,
        filters.iter().filter(|filter| {
            !matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(_))
            )
        }),
        choices,
    )
}

pub(super) fn unique_most_common(
    condition: &ir::Condition,
    choices: &[crate::EntryValueKind],
) -> Option<crate::EffectCondition> {
    use ir::{
        Condition, EventZone, ObjectFilter, ObjectKind, ObjectSet, Operand, PlayerRef, PlayerSet,
        ZoneScope,
    };
    if !has_unique_color(choices) || !has_unique_opponent(choices) {
        return None;
    }
    let Condition::MostCommonColor {
        color,
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter: ObjectFilter::AllOf(filters),
            },
        tied: false,
    } = condition
    else {
        return None;
    };
    let ([
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::Chosen)),
        ObjectFilter::Not(other),
    ]
    | [
        ObjectFilter::Not(other),
        ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::Chosen)),
    ]) = filters.as_slice()
    else {
        return None;
    };
    (matches!(other.as_ref(), ObjectFilter::Token)
        && matches!(color.as_ref(), Operand::Vocabulary { family, form }
            if family == "Color" && form == "TheChosenColor"))
    .then_some(crate::EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor)
}

fn has_unique_opponent(choices: &[crate::EntryValueKind]) -> bool {
    choices
        .iter()
        .filter(|kind| **kind == crate::EntryValueKind::Opponent)
        .count()
        == 1
}

fn presence<'a>(
    player: &ir::PlayerRef,
    filters: impl Iterator<Item = &'a ir::ObjectFilter>,
    choices: &[crate::EntryValueKind],
) -> Option<crate::EffectCondition> {
    if !has_unique_color(choices) {
        return None;
    }
    let controller = match player {
        ir::PlayerRef::AbilityController => crate::EffectRecipient::AbilityController,
        ir::PlayerRef::Chosen if has_unique_opponent(choices) => {
            crate::EffectRecipient::ChosenPlayer { slot: 0 }
        }
        _ => return None,
    };
    let mut color_seen = false;
    let mut nontoken = false;
    for filter in filters {
        match filter {
            ir::ObjectFilter::Chosen(ir::ValueKind::Color) if !color_seen => color_seen = true,
            ir::ObjectFilter::Not(filter)
                if !nontoken && matches!(filter.as_ref(), ir::ObjectFilter::Token) =>
            {
                nontoken = true;
            }
            _ => return None,
        }
    }
    color_seen.then(|| {
        crate::EffectCondition::ObjectSetNonEmpty(Box::new(
            crate::compiler_permanent_condition::battlefield_selector(
                Some(controller),
                Some(vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: 0 }),
                nontoken,
            ),
        ))
    })
}

pub(super) fn attached_protection(
    host: aura::Host,
    changes: &[ir::Change],
    source: Source<'_>,
) -> Option<Lowered> {
    use vizier_content_magic::PermanentSetColor;

    if !host.creature() {
        return None;
    }
    let [ir::Change::GrantAbility(ability)] = changes else {
        return None;
    };
    let ir::Ability::ProtectionExcept {
        from,
        keeps: ir::ObjectSet::One(ir::ObjectRef::Source),
    } = ability.as_ref()
    else {
        return None;
    };
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = from.as_ref()
    else {
        return None;
    };
    if family != "Protectable" || form != "FromColor" {
        return None;
    }
    let [
        ir::Operand::Term {
            family,
            form,
            operands,
        },
    ] = operands.as_slice()
    else {
        return None;
    };
    if family != "ProtectableColor" {
        return None;
    }
    let color = match (form.as_str(), operands.as_slice()) {
        ("TheChosenColor", []) if has_unique_color(source.entry_choices) => {
            PermanentSetColor::SourceChosenColor { slot: 0 }
        }
        ("Colors", [ir::Operand::Vocabulary { family, form }]) if family == "Color" => {
            PermanentSetColor::Constant(match form.as_str() {
                "White" => ManaColor::White,
                "Blue" => ManaColor::Blue,
                "Black" => ManaColor::Black,
                "Red" => ManaColor::Red,
                "Green" => ManaColor::Green,
                _ => return None,
            })
        }
        _ => return None,
    };
    Some(crate::compiler_keywords::attached_color_protection(
        color,
        crate::compiler_static::attached_creature_selector(Vec::new()),
    ))
}

pub(super) fn temporary_protection(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    let ir::Operation::CreateContinuousEffect {
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
        source: ir::ObjectRef::Source,
    } = single_operation(body)?
    else {
        return None;
    };
    let [ir::Change::GrantKeyword(ir::Keyword::Protection(quality))] = changes.as_slice() else {
        return None;
    };
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter,
    } = quality.as_ref()
    else {
        return None;
    };
    let target = single_target(announcement)?;
    if !first_target(objects)
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let activation = activation::fixed_activation(cost, limits)?;
    match (filter, &target.filter) {
        (ir::ObjectFilter::Color(color), ir::ObjectFilter::Subtype(subtype))
            if *color != ir::ManaColor::Colorless =>
        {
            Some(crate::compiler_activated::target_color_protection(
                activation,
                target_move::permanent_subtype(subtype)?,
                super::color(color)?,
            ))
        }
        (ir::ObjectFilter::Chosen(ir::ValueKind::Color), _)
            if has_unique_color(source.entry_choices) =>
        {
            Some(crate::compiler_activated_aura_protection::grant(
                activation,
                spell_program::creature_filter(target)?,
            ))
        }
        _ => None,
    }
}

pub(super) fn prevent_damage(
    host: aura::Host,
    event: &ir::DamageEvent,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !host.creature()
        || !has_unique_color(source.entry_choices)
        || !matches!(event, ir::DamageEvent {
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Chosen(ir::ValueKind::Color),
        recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(ir::ObjectRef::AttachedTo(aura))),
        kind: ir::DamageKind::Any, grouping: ir::DamageGrouping::SourceRecipient, subject: ir::DamageSubject::Recipient,
    } if matches!(aura.as_ref(), ir::ObjectRef::Source))
        || !matches!(
            single_operation(body),
            Some(ir::Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
            })
        )
    {
        return None;
    }
    // The native query reads the most recent recorded color in both forms.
    // Use the printed qualifier to retain the rendering of the restriction.
    let color = if source
        .clause?
        .ends_with(" by sources of the last chosen color.")
    {
        StaticDamageSource::LastChosenColor
    } else {
        StaticDamageSource::ChosenColor
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticDamageInterception {
            source: color,
            recipient: StaticDamageRecipient::AttachedObject,
            condition: StaticDamageCondition::Always,
            outcome: StaticDamageOutcome::Prevent,
        }),
        "static.damage_interception",
        "damage.static_interception",
    ))
}

/// Prismatic Lace's printed target-permanent, nonempty color-set choice.
pub(super) fn set_target_colors(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use crate::ability_spec::{self, ChosenValueUse, ValueChoiceSpec};
    use crate::{EffectRecipient, EffectSpec, TargetSpecPredicate};
    let target = single_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(target.filter, ir::ObjectFilter::Any)
    {
        return None;
    }
    if !matches!(
        color_set_subject(body)?,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) {
        return None;
    }
    Some((
        ability_spec::spell_effects(
            vec![ability_spec::one(TargetSpecPredicate::Permanent)],
            vec![EffectSpec::ScalarValueChoice(ValueChoiceSpec {
                domain: vizier_rules::ScalarChoiceKind::Color,
                chooser: EffectRecipient::AbilityController,
                use_value: ChosenValueUse::RecordAndSetTargetColors,
                optional: false,
            })],
            None,
        ),
        "spell.target_colors_of_choice",
        "continuous.target_colors_of_choice",
    ))
}

pub(super) fn set_host_colors(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    use crate::ability_spec::{self, ChosenValueUse, ValueChoiceSpec};
    use crate::{EffectRecipient, EffectSpec};
    if !host.is_some_and(aura::Host::creature) || !super::unannounced(announcement) {
        return None;
    }

    if !super::attached_effects::resolution_host(color_set_subject(body)?) {
        return None;
    }
    Some((
        ability_spec::activated_effects(
            super::activation::fixed_activation(cost, limits)?,
            Vec::new(),
            vec![EffectSpec::ScalarValueChoice(ValueChoiceSpec {
                domain: vizier_rules::ScalarChoiceKind::Color,
                chooser: EffectRecipient::AbilityController,
                use_value: ChosenValueUse::RecordAndSetAttachedObjectColors,
                optional: false,
            })],
            None,
        ),
        "activated.attached_object_colors_of_choice",
        "continuous.attached_object_colors_of_choice",
    ))
}

fn color_set_subject(body: &ir::Program) -> Option<&ir::ObjectRef> {
    use ir::{
        Change, ChangeMode, ChoiceCount, ChoiceTerms, Duration, EffectEvaluation, EffectSubjects,
        Expr, Instruction::Effect, ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController,
        PlayerSet::One, ValueKind,
    };
    let [
        Effect {
            operation:
                Operation::ChooseValue {
                    choosers: One(AbilityController),
                    kind: ValueKind::Color,
                    terms:
                        ChoiceTerms {
                            options,
                            except,
                            count: ChoiceCount::AtLeast(Expr::Constant(1)),
                            ordered: false,
                            random: false,
                            secret: false,
                            unchosen: false,
                        },
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    affected: EffectSubjects::Objects(ObjectSet::One(object)),
                    changes,
                    duration: Duration::Indefinite,
                    evaluation: EffectEvaluation::Snapshot,
                    source: ObjectRef::Source,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (options.is_empty()
        && except.is_empty()
        && matches!(
            changes.as_slice(),
            [Change::ChosenColor {
                mode: ChangeMode::Set
            }]
        ))
    .then_some(object)
}

pub(super) fn recolor_with_counter(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{
        Change, CostPart, Expr, Instruction::Effect, NumberTest, ObjectRef, ObjectSet, Operation,
        Recipients,
    };
    if !has_unique_color(source.entry_choices)
        || !super::unannounced(announcement)
        || !super::base_activation_limits(limits, false)
        || !matches!(cost.parts.as_slice(), [CostPart::Mana(symbols)] if matches!(symbols.as_slice(), [ir::ManaSymbol::X]))
    {
        return None;
    }
    let [
        Change::ActivationRule(ir::ActivationRule::XIs(NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value:
                Expr::CountCounters {
                    recipients,
                    kind: Some(counter),
                    information: ir::Information::CurrentOrLastKnown,
                },
        })),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        Recipients::Objects(ObjectSet::One(ObjectRef::Source))
    ) {
        return None;
    }
    let [
        Effect {
            operation: Operation::PutCounters { placements },
            ..
        },
        Effect {
            operation: pick, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
            kind,
            amount: Expr::Constant(1),
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    let counter = super::permanents::counter(counter)?;
    if super::permanents::counter(kind)? != counter
        || !super::entry_values::unrestricted_color_choice(pick)
    {
        return None;
    }
    Some(crate::compiler_source_counters::counter_color_activation(
        crate::ability_spec::ordinary_activation(
            crate::ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Variable],
            },
            false,
        ),
        counter,
    ))
}

pub(super) fn attached_land_color(
    host: aura::Host,
    changes: &[ir::Change],
    source: Source<'_>,
) -> Option<Lowered> {
    if !matches!(host, aura::Host::Land)
        || !has_unique_color(source.entry_choices)
        || !matches!(
            changes,
            [ir::Change::ChosenColor {
                mode: ir::ChangeMode::Set
            }]
        )
    {
        return None;
    }
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: crate::compiler_static::attached_selector(crate::PermanentType::Land),
            effects: vec![crate::StaticPermanentEffect::SetSourceChosenColor],
        }),
        "static.attached_chosen_color",
        "continuous.attached_chosen_color",
    ))
}

pub(super) fn attached_land_mana(
    host: aura::Host,
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    if !host.land()
        || !has_unique_color(source.entry_choices)
        || !matches!(event, EventSpec::Object {
        event: ObjectEvent::TappedForMana, objects: ObjectFilter::SameObject(ObjectRef::AttachedTo(object)),
    } if matches!(object.as_ref(), ObjectRef::Source))
    {
        return None;
    }
    match operation {
        ir::Operation::AddMana {
            players: PlayerSet::One(PlayerRef::ControllerOf(object)),
            mana:
                ir::ManaProduction::Amount {
                    color: ir::ManaColor::Chosen,
                    amount: ir::Expr::Constant(1),
                },
            restriction: None,
        } if matches!(object.as_ref(), ObjectRef::EventSubject) => Some((
            crate::ability_spec::attached_land_add_source_chosen_color_mana(1),
            "trigger.attached_land_tapped_for_chosen_color_mana_add",
            "trigger.attached_land_mana_ability",
        )),
        _ => None,
    }
}

#[cfg(test)]
mod prismatic_lace_tests {
    use crate::{
        CoverageStatus, ReminderPolicy, RulesTextRenderer, TargetSpecPredicate, build_catalog,
        compile_json_line, default_ruleset, ruleset_for_cards,
    };

    const SOURCE: &str = r#"{"oracle_id":"d4a3c9a5-3c91-4135-a19d-98eb5bcf5e00","name":"Prismatic Lace","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Target permanent becomes the color or colors of your choice. (This effect lasts indefinitely.)"}"#;

    #[test]
    fn printed_source_compiles_to_locked_target_color_set_and_renders() {
        let ruleset = default_ruleset().unwrap();
        let card = compile_json_line(SOURCE, &ruleset).unwrap();
        assert_eq!(card.coverage.status, CoverageStatus::Parsed);
        let [ability] = card.abilities.as_slice() else {
            panic!("one printed spell ability")
        };
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::Permanent
        );
        assert_eq!(
            ability.program,
            vizier_content_magic::chosen_colors::resolution()
        );
        assert_eq!(
            ability.continuous_programs,
            vec![vizier_content_magic::chosen_colors::contribution()]
        );
        let card_ruleset = ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card], &card_ruleset).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Target permanent becomes the color or colors of your choice."
        );
    }
}
