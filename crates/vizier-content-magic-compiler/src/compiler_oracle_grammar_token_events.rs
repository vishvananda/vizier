//! Token creation tied to source, attachment, cast, or damage event identity.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{EffectSpec, ResolutionNumberExpression};

#[path = "compiler_oracle_grammar_nontoken_death.rs"]
mod nontoken_death;

use super::{
    Lowered, Source, aura, color, is_source_entry, single_operation,
    tokens::{Recipe, batch, creation, creature, token_batch},
};

pub(super) fn ordinary(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    use crate::{AbilityZone, TriggerEventKind, TriggerObservationCondition};
    use ir::{EventSpec, ObjectEvent, ObjectFilter, ObjectRef};

    let (syntax, make): (&str, fn(EffectSpec) -> crate::AbilityAst) = match event {
        EventSpec::Object {
            event: ObjectEvent::LeavesBattlefield,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => ("trigger.source_leaves_fixed_token", |effect| {
            crate::compiler_triggers::source_zone_change_effect_ast(
                Some(AbilityZone::Battlefield),
                None,
                effect,
            )
        }),
        EventSpec::Object {
            event: ObjectEvent::BecomesTapped,
            objects: ObjectFilter::SameObject(ObjectRef::Source),
        } => (
            "trigger.source_tapped_fixed_token",
            crate::ability_spec::source_tapped_effect,
        ),
        event if super::draw_triggers::controller_second_draw(event) => {
            ("trigger.second_draw_fixed_token", |effect| {
                super::counters::observation_trigger(
                    TriggerEventKind::DrawCard,
                    Some(TriggerObservationCondition::DrawOrdinal(2)),
                    effect,
                )
            })
        }
        _ => {
            return controlled_entry(event, operation, source)
                .or_else(|| nontoken_death::lower(event, operation, source));
        }
    };
    if source.label.is_some() {
        return None;
    }
    let (effect, recipe, _) = creation(operation, source.clause)?;
    let mechanic = if recipe == Recipe::Food
        && matches!(
            event,
            EventSpec::Object {
                event: ObjectEvent::LeavesBattlefield,
                ..
            }
        ) {
        "object.create_food_trigger"
    } else {
        "object.create_token"
    };
    Some((make(effect), syntax, mechanic))
}

fn controlled_entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    use crate::{
        AbilityAst, PermanentType, TargetSpecPredicate, TriggerControllerScope, TriggerSubject,
    };

    let (exclude_source, qualifiers) = super::entry_matching::controlled_entry_qualifiers(event)?;
    let filter = super::counters::controlled_entry_filter(qualifiers)?;
    let mechanic = match source.label {
        Some("Landfall")
            if !exclude_source
                && matches!(
                    &filter, TargetSpecPredicate::PermanentTypes(types) if types == &[PermanentType::Land]
                ) =>
        {
            "object.create_token.landfall"
        }
        Some("Constellation")
            if !exclude_source
                && matches!(
                    &filter, TargetSpecPredicate::PermanentTypes(types) if types == &[PermanentType::Enchantment]
                ) =>
        {
            "object.create_token.constellation"
        }
        None => "object.create_token",
        _ => return None,
    };
    let (effect, _, _) = creation(operation, source.clause)?;
    let mut ability =
        crate::compiler_triggers::source_entry_trigger_ast(None, Some(filter), vec![effect]);
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ability else {
        return None;
    };
    trigger.subject = TriggerSubject::Any;
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.exclude_source = exclude_source;
    Some((ability, "trigger.controlled_entry_fixed_token", mechanic))
}

pub(super) fn unannounced_trigger(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<aura::Host>,
    clause: Option<&str>,
) -> Option<Lowered> {
    attached_departure(event, operation, host, clause)
        .or_else(|| attached_artifact_death(event, operation, host, clause))
        .or_else(|| attached_copy_upkeep(event, operation, host))
        .or_else(|| attached_damage(event, operation, host))
        .or_else(|| chroma_entry(event, operation, clause))
        .or_else(|| cast_outside_hand(event, operation, clause))
        .or_else(|| cleanup_created_tokens(event, operation))
}

fn attached_departure(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<super::aura::Host>,
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{EventSpec, ObjectFilter, ObjectRef};
    if !host?.creature() {
        return None;
    }
    let (dies, object) = match super::zone_triggers::death_subject(event) {
        Some(object) => (true, object),
        None => match event {
            EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ObjectFilter::SameObject(object),
            } => (false, object),
            _ => return None,
        },
    };
    if !attached_to_source(object) {
        return None;
    }
    if dies
        && let Some((effect, recipe, _)) = creation(operation, clause)
        && recipe != Recipe::Creature
    {
        return Some(
            crate::compiler_triggers::attached_token::attached_creature_death_token(effect),
        );
    }
    let (
        ir::TokenSpec {
            amount,
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    let count = match amount {
        ir::Expr::Constant(count) => ResolutionNumberExpression::Constant(i64::from(
            super::spell_program::bounded_count(*count)?,
        )),
        ir::Expr::ObjectProperty {
            object: ObjectRef::EventSubject,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        } => ResolutionNumberExpression::SourcePower,
        _ => return None,
    };
    Some(
        crate::compiler_triggers::attached_zone_change_token::create(
            dies,
            count,
            creature(definition, clause)?,
        ),
    )
}

fn attached_artifact_death(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<aura::Host>,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !matches!(host, Some(aura::Host::Artifact))
        || !attached_to_source(super::zone_triggers::death_subject(event)?)
    {
        return None;
    }
    let (effect, Recipe::Creature, _) = creation(operation, clause)? else {
        return None;
    };
    Some(crate::compiler_triggers::attached_death_token::create(
        vec![effect],
        "object.create_token",
    ))
}

fn attached_to_source(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(host) if matches!(host.as_ref(), ir::ObjectRef::Source))
}

fn chroma_entry(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{
        Expr, ObjectFilter, ObjectKind, ObjectSet, PlayerRef::AbilityController, PlayerSet::One,
    };
    if !is_source_entry(event) {
        return None;
    }
    let (
        ir::TokenSpec {
            amount: Expr::CountManaSymbols { objects, colors },
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    let ObjectSet::Zone {
        filter: ObjectFilter::ControlledBy(One(AbilityController)),
        kind: ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    } = objects.as_ref()
    else {
        return None;
    };
    let [kind] = colors.as_slice() else {
        return None;
    };
    let color = color(kind).filter(|color| *color != crate::ManaColor::Colorless)?;
    let token = creature(definition, clause)?;
    Some((
        crate::compiler_triggers::source_entry_trigger_ast(
            None,
            None,
            vec![EffectSpec::CreateToken {
                count: ResolutionNumberExpression::ControllerDevotion { color },
                token,
            }],
        ),
        "trigger.chroma_tokens",
        if clause.is_some_and(|clause| clause.starts_with("Chroma — ")) {
            "chroma.tokens"
        } else {
            "mana_symbols.tokens"
        },
    ))
}

fn cast_outside_hand(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    use super::cast_observers;
    cast_observers::outside_controller_hand(event).then_some(())?;
    let (effect, _, _) = creation(operation, clause)?;
    Some((
        cast_observers::outside_hand_trigger(effect),
        "trigger.cast_outside_hand",
        if cast_observers::labelled_paradox(clause) {
            "paradox.effect"
        } else {
            "cast_origin.effect"
        },
    ))
}

pub(super) fn copy_entered_this_turn_at_end_step(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{ObjectRef, PlayerSet, TurnPoint};
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: TurnPoint::EndStepBegins,
            players: PlayerSet::All
        }
    ) {
        return None;
    }
    let (
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe:
                ir::TokenRecipe::Copy {
                    object:
                        ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    exceptions,
                },
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    if !exceptions.is_empty() {
        return None;
    }
    let target = super::single_target(announcement)?;
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let predicate = super::conditions::entered_this_turn_target(&target.filter)?;
    if predicate
        != (crate::TargetSpecPredicate::PermanentEnteredThisTurn {
            types: vec![crate::PermanentType::Creature],
            tokens_only: true,
        })
    {
        return None;
    }
    let trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::End,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    Some((
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            vec![crate::ability_spec::one(predicate)],
            vec![EffectSpec::CreateToken {
                count: ResolutionNumberExpression::Constant(1),
                token: crate::compiler_token_copy::creature_copy_token(),
            }],
        ),
        "trigger.step_copy_entered_this_turn",
        "object.create_copy_token",
    ))
}

pub(super) fn copy_nontoken_entry(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, ObjectRef};
    if !is_source_entry(event)
        || !clause.is_some_and(|printed| printed.starts_with("When this enchantment enters,"))
    {
        return None;
    }
    let (
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe:
                ir::TokenRecipe::Copy {
                    object:
                        ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    exceptions,
                },
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    let target = super::single_target(announcement)?;
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    (exceptions.is_empty()
        && super::target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        && matches!(filters.as_slice(),
            [Filter::CardType(CardType::Creature), Filter::Not(excluded)]
            | [Filter::Not(excluded), Filter::CardType(CardType::Creature)]
            if matches!(excluded.as_ref(), Filter::Token)))
    .then(crate::compiler_token::source_entry_nontoken_copy)
}

fn cleanup_created_tokens(event: &ir::EventSpec, operation: &ir::Operation) -> Option<Lowered> {
    use crate::compiler_triggers::token_lifecycle;
    use ir::{
        EventSpec, ObjectFilter as Filter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet,
    };
    let EventSpec::Object {
        event: ir::ObjectEvent::LeavesBattlefield,
        objects,
    } = event
    else {
        return None;
    };
    match (objects, operation) {
        (
            Filter::SameObject(ObjectRef::Source),
            Operation::Move {
                objects:
                    ObjectSet::Zone {
                        filter,
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    },
                destination:
                    ir::MovementDestination::Exile {
                        arrival,
                        visibility: ir::ExileVisibility::FaceUp,
                    },
                qualifiers,
            },
        ) if created_source_tokens(filter)
            && arrival.counters.is_empty()
            && arrival.states.is_empty()
            && qualifiers.is_empty() =>
        {
            Some(token_lifecycle::exile_on_source_departure())
        }
        (
            filter,
            Operation::Sacrifice {
                players: PlayerSet::One(PlayerRef::AbilityController),
                objects: ObjectSet::One(ObjectRef::Source),
                choose: None,
            },
        ) if created_source_tokens(filter) => Some(token_lifecycle::sacrifice_on_token_departure()),
        _ => None,
    }
}

pub(super) fn created_source_tokens(filter: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter as Filter, ObjectRef::Source};
    matches!(filter, Filter::AllOf(parts) if matches!(parts.as_slice(),
        [Filter::CreatedWith(source), Filter::Token] | [Filter::Token, Filter::CreatedWith(source)]
        if matches!(source, Source)))
}

fn attached_copy_upkeep(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<super::aura::Host>,
) -> Option<Lowered> {
    use ir::{
        CopyException, EventSpec, Expr::Constant, PlayerRef::AbilityController, PlayerSet::One,
    };
    if !host?.creature()
        || !matches!(
            event,
            EventSpec::Turn {
                point: ir::TurnPoint::UpkeepBegins,
                players: One(AbilityController),
            }
        )
    {
        return None;
    }
    let (
        ir::TokenSpec {
            amount: Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Copy { object, exceptions },
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    if !super::attached_effects::resolution_host(object) {
        return None;
    }
    match exceptions.as_slice() {
        [] => Some(crate::compiler_triggers::attached_token::step_token(
            crate::TriggerStep::Upkeep,
            true,
            EffectSpec::CreateToken {
                count: ResolutionNumberExpression::Constant(1),
                token: crate::compiler_token_copy::creature_copy_token(),
            },
        )),
        [
            CopyException::SetPowerToughness {
                power: Constant(power),
                toughness: Constant(toughness),
            },
        ] if *power > 0 && *toughness > 0 => Some(
            crate::compiler_triggers::attached_copy_upkeep::copy_with_base_stats(
                *power, *toughness,
            ),
        ),
        _ => None,
    }
}

fn attached_damage(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    host: Option<super::aura::Host>,
) -> Option<Lowered> {
    use ir::{
        DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject, EventSpec,
        ObjectFilter, ObjectKind, ObjectRef, PlayerRef, PlayerSet,
    };
    if !host?.creature() {
        return None;
    }
    let (
        players,
        ir::TokenSpec {
            amount: ir::Expr::EventAmount,
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
        false,
    ) = batch(operation)?
    else {
        return None;
    };
    let combat_to_player = match (event, players) {
        (
            EventSpec::Damage(DamageEvent {
                source_kind: ObjectKind::Permanent,
                sources: ObjectFilter::SameObject(source),
                recipients: DamageRecipients::Players(PlayerSet::All),
                kind: DamageKind::Combat,
                grouping: DamageGrouping::SourceRecipient,
                subject: DamageSubject::Source,
            }),
            PlayerSet::One(PlayerRef::AbilityController),
        ) if attached_to_source(source) => true,
        (
            EventSpec::Damage(DamageEvent {
                source_kind: ObjectKind::Any,
                sources: ObjectFilter::Any,
                recipients: DamageRecipients::Objects(ObjectFilter::SameObject(recipient)),
                kind: DamageKind::Any,
                grouping: DamageGrouping::Recipient,
                subject: DamageSubject::Recipient,
            }),
            PlayerSet::One(PlayerRef::ControllerOf(subject)),
        ) if attached_to_source(recipient)
            && matches!(subject.as_ref(), ObjectRef::EventSubject) =>
        {
            false
        }
        _ => return None,
    };
    Some(crate::compiler_triggers::attached_damage_tokens::create(
        combat_to_player,
        creature(definition, None)?,
    ))
}

pub(in crate::compiler) fn entry_and_death(
    ability: &ir::Ability,
    clause: Option<&str>,
) -> Option<Vec<Lowered>> {
    let body = super::zone_triggers::source_entry_or_death_body(ability)?;
    let (effect, recipe, count) = creation(single_operation(body)?, clause)?;
    if recipe == Recipe::Food {
        return Some(vec![
            crate::compiler_food::zone_trigger(true, effect.clone()),
            crate::compiler_food::zone_trigger(false, effect),
        ]);
    }
    let reminder = matches!(
        ability,
        ir::Ability::WithPresentation { reminder: true, .. }
    );
    let mechanic = super::tokens::creation_mechanic(recipe, count == 1, reminder);
    Some(vec![
        (
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect.clone()]),
            "trigger.source_enters_defined_token",
            mechanic,
        ),
        (
            crate::compiler_triggers::source_death_trigger_ast(effect),
            "trigger.source_dies_defined_token",
            mechanic,
        ),
    ])
}

#[cfg(test)]
mod entry_history_copy_tests {
    use super::*;

    #[test]
    fn pinned_end_step_copy_requires_exact_event_target_and_operation() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/octomancer-v240-face.json")).unwrap();
        let args = &face["readings"][0]["card"]["abilities"][1]["args"];
        let event: ir::EventSpec = serde_json::from_value(args["event"].clone()).unwrap();
        let announcement: ir::Announcement =
            serde_json::from_value(args["announcement"].clone()).unwrap();
        let operation: ir::Operation =
            serde_json::from_value(args["body"]["instructions"][0]["args"]["operation"].clone())
                .unwrap();
        let (ability, _, _) = copy_entered_this_turn_at_end_step(&event, &announcement, &operation)
            .expect("printed trigger");
        let crate::AbilityAst::TriggeredEffects {
            trigger,
            targets,
            effects,
            ..
        } = ability
        else {
            panic!("triggered ability")
        };
        assert_eq!(trigger.step, Some(crate::TriggerStep::End));
        assert_eq!(trigger.controller_scope, crate::TriggerControllerScope::Any);
        assert_eq!(targets.len(), 1);
        assert_eq!(effects.len(), 1);
        let mut wrong_event = args["event"].clone();
        wrong_event["Turn"]["point"] = serde_json::json!("UpkeepBegins");
        let wrong_event = serde_json::from_value(wrong_event).unwrap();
        assert!(
            copy_entered_this_turn_at_end_step(&wrong_event, &announcement, &operation).is_none()
        );
        let mut wrong_target = args["announcement"].clone();
        wrong_target["targets"][0]["count"] =
            serde_json::json!({"Exactly": {"kind":"Constant", "args": 2}});
        let wrong_target = serde_json::from_value(wrong_target).unwrap();
        assert!(copy_entered_this_turn_at_end_step(&event, &wrong_target, &operation).is_none());
        let mut wrong_operation = args["body"]["instructions"][0]["args"]["operation"].clone();
        wrong_operation["args"]["tokens"][0]["amount"]["args"] = serde_json::json!(2);
        let wrong_operation = serde_json::from_value(wrong_operation).unwrap();
        assert!(
            copy_entered_this_turn_at_end_step(&event, &announcement, &wrong_operation).is_none()
        );
    }
    #[test]
    fn exact_printing_compiles_renders_and_rejects_mutated_scope() {
        let source = include_str!("testdata/octomancer-v240-source.jsonl").trim();
        let rules = crate::default_ruleset().unwrap();
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let card = grammar
            .compile_json_line(source, &rules)
            .expect("exact printed card");
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let artifact = grammar
            .compile_cardpack_artifact(source, &evidence)
            .unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        let render = |catalog: &crate::DefinitionCatalog| {
            crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
        };
        let report = render(&pack.catalog);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            "Gift an Octopus\n\nAt the beginning of each end step, create a token that's a copy of target creature token that entered the battlefield this turn."
        );
        let mut wrong = pack.catalog.clone();
        let trigger = wrong
            .abilities
            .iter_mut()
            .find(|ability| {
                ability.targets.iter().any(|target| {
                    matches!(
                        target.predicate,
                        crate::TargetPredicate::PermanentEnteredThisTurn { .. }
                    )
                })
            })
            .expect("entry-history target")
            .trigger
            .as_mut()
            .unwrap();
        trigger.controller_scope = crate::TriggerControllerScope::SourceController;
        assert!(!render(&wrong).is_complete());
        let mut wrong = pack.catalog.clone();
        let target = wrong
            .abilities
            .iter_mut()
            .flat_map(|ability| &mut ability.targets)
            .find(|target| {
                matches!(
                    target.predicate,
                    crate::TargetPredicate::PermanentEnteredThisTurn { .. }
                )
            })
            .unwrap();
        let crate::TargetPredicate::PermanentEnteredThisTurn { tokens_only, .. } =
            &mut target.predicate
        else {
            unreachable!()
        };
        *tokens_only = false;
        assert!(!render(&wrong).is_complete());
    }
}
