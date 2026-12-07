//! Lower Oracle token batches through Vizier's linked token definitions.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType, SuperType},
};

use crate::ability_spec::{activated_effects, spell_effects};
use crate::{
    AdditionalCostExtension, AdditionalCostSpec, EffectSpec, PermanentType,
    ResolutionNumberExpression, TokenEntryMode, TokenSpec,
};

use super::{
    Lowered, color, is_source_attack, is_source_entry, is_source_entry_or_attack, single_operation,
    unannounced, unrestricted_activation, zone_triggers::is_source_death,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Recipe {
    Creature,
    DrawArtifact,
    Blood,
    Food,
    Map,
    Treasure,
    Powerstone,
}

pub(super) fn creation_mechanic(recipe: Recipe, single: bool, reminder: bool) -> &'static str {
    if recipe == Recipe::Blood && single && reminder {
        return "object.create_token.blood_reminder";
    }
    // The existing reminder renderer spells out a singular Treasure.
    if recipe == Recipe::Treasure && single && reminder {
        "object.create_token.treasure_reminder"
    } else {
        "object.create_token"
    }
}

pub(super) fn spell(
    operation: &ir::Operation,
    reminder: bool,
    clause: Option<&str>,
) -> Option<Lowered> {
    if let Some(token) = announced_spell_x(operation, clause) {
        return Some((
            spell_effects(
                Vec::new(),
                vec![EffectSpec::CreateToken {
                    count: ResolutionNumberExpression::AnnouncedSpellX,
                    token,
                }],
                None,
            ),
            "spell.create_announced_tokens",
            "object.create_token",
        ));
    }
    let (effect, recipe, count) = creation_effect(operation, clause)?;
    let single = count == Some(1);
    let (syntax, mechanic) = match recipe {
        Recipe::Creature => (
            "spell.create_defined_tokens",
            creation_mechanic(recipe, single, reminder),
        ),
        Recipe::Food if count.is_some() => ("spell.create_food_token", "object.create_food"),
        Recipe::Map | Recipe::Treasure if single => (
            "spell.create_treasure_token",
            creation_mechanic(recipe, single, reminder),
        ),
        Recipe::Map
        | Recipe::Treasure
        | Recipe::Powerstone
        | Recipe::Food
        | Recipe::DrawArtifact
        | Recipe::Blood => (
            "spell.create_predefined_tokens",
            creation_mechanic(recipe, single, reminder),
        ),
    };
    Some((
        spell_effects(Vec::new(), vec![effect], None),
        syntax,
        mechanic,
    ))
}

fn announced_spell_x(operation: &ir::Operation, clause: Option<&str>) -> Option<TokenSpec> {
    let (
        ir::TokenSpec {
            amount: ir::Expr::AnnouncedX,
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    creature(definition, clause)
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    operation: &ir::Operation,
    reminder: bool,
    clause: Option<&str>,
) -> Option<Lowered> {
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    let Some(additional) = additional else {
        return activated_effect(activation, operation, reminder, clause);
    };
    let (effect, syntax, mechanic) = match &additional {
        AdditionalCostSpec::Extension(
            AdditionalCostExtension::DiscardChosenCard
            | AdditionalCostExtension::DiscardPermanentsOfType { .. },
        ) if activation.authority == crate::ActivationAuthority::Controller => {
            let (effect, recipe, count) = creation_effect(operation, clause)?;
            let mechanic = if recipe == Recipe::Food && count.is_some() {
                "object.create_food"
            } else {
                creation_mechanic(recipe, count == Some(1), reminder)
            };
            (effect, "activated.discard_create_defined_tokens", mechanic)
        }
        AdditionalCostSpec::Sacrifice(_)
        | AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificePermanents { .. }) => {
            let creation = creation_effect(operation, clause)
                .and_then(|(effect, recipe, _)| (recipe == Recipe::Creature).then_some(effect));
            let effect = creation.or_else(|| {
                matches!(additional, AdditionalCostSpec::Sacrifice(_))
                    .then(|| sacrificed_mana_value(cost, operation, clause))
                    .flatten()
            })?;
            (
                effect,
                "activated.additional_sacrifice_create_tokens",
                "object.create_token",
            )
        }
        AdditionalCostSpec::Extension(AdditionalCostExtension::ExileCardsFromSingleGraveyard {
            ..
        }) => {
            let (effect, Recipe::Creature, 1) = creation(operation, clause)? else {
                return None;
            };
            (
                effect,
                "activated.exile_graveyard_creatures_create_token",
                "object.create_token",
            )
        }
        cost if tapped_creature_cost(&activation, cost) => {
            let (
                effect @ EffectSpec::CreateToken {
                    token:
                        TokenSpec {
                            entry_mode: TokenEntryMode::Tapped,
                            ..
                        },
                    ..
                },
                Recipe::Creature,
                1,
            ) = creation(operation, clause)?
            else {
                return None;
            };
            (
                effect,
                "activated.create_defined_token",
                "object.create_token",
            )
        }
        AdditionalCostSpec::PayLife(_)
        | AdditionalCostSpec::Extension(AdditionalCostExtension::ExertSource) => {
            let (effect, recipe, 1) = creation(operation, clause)? else {
                return None;
            };
            if recipe == Recipe::Food {
                return None;
            }
            (
                effect,
                "activated.create_defined_token",
                creation_mechanic(recipe, true, reminder),
            )
        }
        _ => return None,
    };
    Some((
        crate::AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![additional],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        syntax,
        mechanic,
    ))
}

fn tapped_creature_cost(activation: &crate::ActivationSpec, cost: &AdditionalCostSpec) -> bool {
    use crate::{
        AbilityZone, ActivationAuthority, TargetSpecControllerRelation, TargetSpecPredicate,
    };

    if activation.authority != ActivationAuthority::Controller {
        return false;
    }
    match cost {
        AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerZoneCards {
            zone: AbilityZone::Graveyard,
            card_types,
        }) => card_types == &[PermanentType::Creature],
        AdditionalCostSpec::Exhaust(TargetSpecPredicate::PermanentCharacteristics {
            controller: TargetSpecControllerRelation::SourceController,
            required_subtypes,
            ..
        }) => activation.taps_source && required_subtypes == &["Ally"],
        _ => false,
    }
}

fn sacrificed_mana_value(
    cost: &ir::Cost,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<EffectSpec> {
    use ir::{
        CostObjectView, Expr, Information, ObjectPhase, ObjectRef, ObjectSet, PaymentRef, Property,
    };
    let (
        ir::TokenSpec {
            amount:
                Expr::ObjectProperty {
                    property: Property::ManaValue,
                    information: Information::CurrentOrLastKnown,
                    object: ObjectRef::Query { objects, index: 0 },
                },
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
        false,
    ) = token_batch(operation)?
    else {
        return None;
    };
    let ObjectSet::CostObjects {
        payment: PaymentRef::Activation,
        component,
        view: CostObjectView::Inputs,
        phase: ObjectPhase::Before,
    } = objects.as_ref()
    else {
        return None;
    };
    let position = u32::try_from(cost.parts.len().checked_sub(1)?).ok()?;
    if component.as_slice() != [position] {
        return None;
    }
    Some(EffectSpec::CreateToken {
        count: ResolutionNumberExpression::ObjectManaValue { object_index: 0 },
        token: creature(definition, clause)?,
    })
}

pub(super) fn activated_effect(
    activation: crate::ActivationSpec,
    operation: &ir::Operation,
    reminder: bool,
    clause: Option<&str>,
) -> Option<Lowered> {
    let (effect, recipe, count) = creation_effect(operation, clause)?;
    Some((
        activated_effects(activation, Vec::new(), vec![effect], None),
        "activated.create_defined_token",
        if recipe == Recipe::Food && count.is_some() {
            "object.create_food"
        } else {
            creation_mechanic(recipe, count == Some(1), reminder)
        },
    ))
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    reminder: bool,
    source_type: Option<PermanentType>,
    clause: Option<&str>,
) -> Option<Lowered> {
    let entry = is_source_entry(event);
    let death = is_source_death(event);
    let combat_player = super::damage::source_combat_player(event);
    let entry_or_attack = is_source_entry_or_attack(event);
    if !entry && !death && !combat_player && !entry_or_attack {
        return None;
    }
    let (effect, recipe, count) = creation_effect(operation, clause)?;
    let single = count == Some(1);
    if entry_or_attack {
        return Some((
            crate::compiler_triggers::source_entry_or_attack_trigger_ast(effect),
            "trigger.source_enters_or_attacks_token",
            creation_mechanic(recipe, single, reminder),
        ));
    }
    if combat_player {
        return Some((
            crate::compiler_triggers::damage_trigger_ast(
                crate::TriggerSubject::SourceCombatDamage,
                Some(crate::TargetSpecPredicate::Player),
                effect,
            ),
            "trigger.source_combat_damage_player_token",
            if recipe == Recipe::Food && count.is_some() {
                "object.create_food_trigger"
            } else {
                "object.create_token"
            },
        ));
    }
    if recipe == Recipe::Food && count.is_some() {
        return Some(crate::compiler_food::zone_trigger(entry, effect));
    }
    Some(if death {
        (
            crate::compiler_triggers::source_death_trigger_ast(effect),
            "trigger.source_dies_defined_token",
            creation_mechanic(recipe, single, reminder),
        )
    } else {
        (
            crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]),
            if source_type == Some(PermanentType::Creature) {
                "trigger.source_enters_defined_token"
            } else {
                "trigger.aura_enters_defined_token"
            },
            creation_mechanic(recipe, single, reminder),
        )
    })
}

pub(super) fn turn_step(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    clause: Option<&str>,
    reminder: bool,
) -> Option<Lowered> {
    use crate::{TriggerControllerScope as Scope, TriggerStep};
    let trigger = super::step_player_events::boundary_trigger(event)?;
    let step = trigger.step?;
    let syntax = match (step, trigger.controller_scope) {
        (TriggerStep::Upkeep, Scope::Any) => "trigger.each_upkeep_create_token",
        (TriggerStep::Upkeep, Scope::SourceController) => "trigger.upkeep_create_defined_token",
        (TriggerStep::End, Scope::SourceController) => "trigger.end_step_create_defined_token",
        (TriggerStep::BeginningOfCombat, Scope::SourceController) => {
            "trigger.combat_step_create_fixed_token"
        }
        _ => return None,
    };
    let (effect, recipe, count) = creation_effect(operation, clause)?;
    let mechanic = if step == TriggerStep::BeginningOfCombat {
        creation_mechanic(recipe, count == Some(1), reminder)
    } else {
        "object.create_token"
    };
    Some((
        crate::ability_spec::trigger_ast(trigger, vec![effect]),
        syntax,
        mechanic,
    ))
}

pub(super) fn optional_controller(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: super::Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let accepted = super::optional_triggers::controller_optional(body)?;
    let operation @ ir::Operation::CreateTokens { .. } = single_operation(accepted)? else {
        return None;
    };
    let (mut ability, syntax, mechanic) =
        super::cast_observers::lower(event, announcement, accepted, false, source)
            .or_else(|| turn_step(event, operation, source.clause, reminder))
            .or_else(|| super::token_events::ordinary(event, operation, source))?;
    let crate::AbilityAst::TriggeredEffects { effects, .. } = &mut ability else {
        return None;
    };
    let [EffectSpec::CreateToken { token, .. }] = effects.as_mut_slice() else {
        return None;
    };
    *token = crate::compiler_token::normalize_token(token).ok()?;
    let accepted_effect = Box::new(effects.pop()?);
    effects.push(EffectSpec::Primitive(crate::EffectPrimitive::Optional {
        chooser: None,
        effects: vec![accepted_effect],
    }));
    Some((ability, syntax, mechanic))
}

pub(super) fn granted_step(ability: &ir::Ability, clause: Option<&str>) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point,
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let step = match point {
        ir::TurnPoint::UpkeepBegins => crate::TriggerStep::Upkeep,
        ir::TurnPoint::EndStepBegins => crate::TriggerStep::End,
        _ => return None,
    };
    let (effect, Recipe::Creature, _) = creation(single_operation(body)?, clause)? else {
        return None;
    };
    Some(crate::compiler_triggers::attached_token::step_token(
        step, false, effect,
    ))
}

pub(super) fn attacks(
    event: &ir::EventSpec,
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !is_source_attack(event) {
        return None;
    }
    let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        tokens,
        entry,
    } = operation
    else {
        return None;
    };
    if !entry.tapped
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !matches!(
            entry.states.as_slice(),
            [ir::BattlefieldState::Attacking {
                player: None,
                or_planeswalker: false
            }]
        )
    {
        return None;
    }
    let [
        ir::TokenSpec {
            amount: ir::Expr::Constant(count),
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count) {
        return None;
    }
    crate::compiler_triggers::source_entry_return::attack_tokens::create(
        *count,
        creature(definition, clause)?,
    )
}

pub(super) fn source_attack(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    clause: Option<&str>,
) -> Option<Lowered> {
    if !is_source_attack(event) || !unannounced(announcement) {
        return None;
    }
    let (effect, recipe, count) = creation_effect(single_operation(body)?, clause)?;
    let syntax = match recipe {
        Recipe::Food | Recipe::Treasure => "trigger.source_attacks_create_artifact_token",
        _ => "trigger.source_attacks_create_defined_token",
    };
    let mechanic = if recipe == Recipe::Food && count.is_some() {
        "object.create_food_trigger"
    } else {
        creation_mechanic(recipe, count == Some(1), reminder)
    };
    Some((
        crate::ability_spec::trigger_ast(
            crate::compiler_triggers::source_attack_draw::source_attack_trigger(),
            vec![effect],
        ),
        syntax,
        mechanic,
    ))
}

pub(super) fn creation(
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<(EffectSpec, Recipe, i64)> {
    let (effect, recipe, count) = creation_effect(operation, clause)?;
    Some((effect, recipe, count?))
}

pub(super) fn creation_effect(
    operation: &ir::Operation,
    clause: Option<&str>,
) -> Option<(EffectSpec, Recipe, Option<i64>)> {
    let (batch, tapped) = token_batch(operation)?;
    let ir::TokenSpec {
        amount,
        words,
        recipe: ir::TokenRecipe::Defined(definition),
    } = batch
    else {
        return None;
    };
    let (mut token, recipe) = match words {
        ir::TokenWords::CreatingEffect => (creature(definition, clause)?, Recipe::Creature),
        ir::TokenWords::Rules => predefined(definition)?,
    };
    if tapped {
        match recipe {
            Recipe::Creature | Recipe::Powerstone | Recipe::Treasure => {}
            _ => return None,
        }
        token.entry_mode = TokenEntryMode::Tapped;
    }
    if let ir::Expr::Constant(count) = amount {
        return (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            .contains(count)
            .then_some((
                EffectSpec::CreateToken {
                    count: ResolutionNumberExpression::Constant(*count),
                    token,
                },
                recipe,
                Some(*count),
            ));
    }
    let token = Box::new(crate::compiler_token::normalize_token(&token).ok()?);
    let effect = super::object_count::count_effect(
        amount,
        crate::ability_spec::ObjectCountConsumer::CreateTokens { token },
    )?;
    Some((effect, recipe, None))
}

pub(super) fn token_batch(operation: &ir::Operation) -> Option<(&ir::TokenSpec, bool)> {
    let (players, batch, tapped) = batch(operation)?;
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
    .then_some((batch, tapped))
}

pub(super) fn batch(operation: &ir::Operation) -> Option<(&ir::PlayerSet, &ir::TokenSpec, bool)> {
    let ir::Operation::CreateTokens {
        players,
        tokens,
        entry,
    } = operation
    else {
        return None;
    };
    if entry.controller.is_some() || !entry.counters.is_empty() || !entry.states.is_empty() {
        return None;
    }
    let [batch] = tokens.as_slice() else {
        return None;
    };
    Some((players, batch, entry.tapped))
}

pub(super) fn one_defined_creature(operation: &ir::Operation) -> Option<EffectSpec> {
    let (effect, Recipe::Creature, 1) = creation(operation, None)? else {
        return None;
    };
    Some(effect)
}

pub(super) fn emerge_entry(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let [
        ir::Instruction::If {
            condition:
                ir::Condition::ObjectMatches {
                    object: ir::ObjectRef::Source,
                    filter: ir::ObjectFilter::State(ir::ObjectState::CostPaid(ir::CastCost::Emerge)),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (EffectSpec::CreateToken { token, .. }, Recipe::Creature, normal_count) =
        creation(single_operation(otherwise)?, None)?
    else {
        return None;
    };
    if token.entry_mode == TokenEntryMode::Tapped {
        return None;
    }
    let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        tokens,
        entry:
            ir::BattlefieldArrival {
                controller: None,
                tapped: false,
                counters,
                states,
            },
    } = single_operation(then)?
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            // In the Emerge-paid branch this is the source spell's sacrifice,
            // with no local instruction result.
            amount:
                ir::Expr::Earlier {
                    what: ir::EarlierObjects::Sacrificed,
                    measure: ir::ObjectMeasure::Of(ir::Property::Toughness),
                    result: None,
                    filter: None,
                    by: None,
                },
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    (counters.is_empty() && states.is_empty() && creature(definition, None)? == token)
        .then(|| crate::compiler_emerge_tokens::source_entry(normal_count, token))
}

pub(super) fn creature(
    definition: &ir::TokenDefinition,
    clause: Option<&str>,
) -> Option<TokenSpec> {
    if definition.chosen_color
        || definition.chosen_creature_type
        || definition.abilities_of.is_some()
    {
        return None;
    }
    let permanent_types = match definition.card_types.as_slice() {
        [CardType::Creature] => vec![PermanentType::Creature],
        [CardType::Artifact, CardType::Creature] => {
            vec![PermanentType::Artifact, PermanentType::Creature]
        }
        [CardType::Enchantment, CardType::Creature] => {
            vec![PermanentType::Enchantment, PermanentType::Creature]
        }
        _ => return None,
    };
    let supertypes = match definition.supertypes.as_slice() {
        [] => Vec::new(),
        [SuperType::Legendary] => vec!["Legendary".to_owned()],
        _ => return None,
    };
    let (ir::Expr::Constant(power), ir::Expr::Constant(toughness)) =
        definition.power_toughness.as_ref()?
    else {
        return None;
    };
    let colors = definition
        .colors
        .iter()
        .map(|kind| {
            (!matches!(kind, ir::ManaColor::Colorless))
                .then(|| color(kind))
                .flatten()
        })
        .collect::<Option<Vec<_>>>()?;
    let subtypes = definition
        .subtypes
        .iter()
        .map(|kind| creature_subtype(kind).map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    if subtypes.is_empty() {
        return None;
    }
    let name = match &definition.name {
        ir::TokenName::FromSubtypes => format!("{} Token", subtypes.join(" ")),
        ir::TokenName::Explicit(name) => name.clone(),
    };
    let mut keywords = Vec::new();
    let mut abilities = Vec::new();
    for ability in &definition.abilities {
        if let Some(parts) = super::decayed::lower(ability) {
            abilities.extend(parts.map(|(ast, _, _)| ast));
            continue;
        }
        match ability {
            ir::Ability::Keyword(keyword) => {
                keywords.push(super::super::keywords::granted_flag(keyword)?);
            }
            ability if super::super::keywords::printed_name(ability) == Some("Changeling") => {
                keywords.push(crate::GrantedKeyword::Changeling);
            }
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Banding,
                cost: None,
                amount: None,
                filter: None,
            } => keywords.push(crate::GrantedKeyword::Banding),
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::Training,
                cost: None,
                amount: None,
                filter: None,
            } => {
                abilities.push(crate::compiler_triggers::training::training_keyword());
            }
            ir::Ability::Static {
                kind: ir::StaticKind::Ordinary,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes,
            } if matches!(
                changes.as_slice(),
                [ir::Change::Rule(ir::RuleChange::Prohibit(
                    ir::ObjectAction::Block(ir::ObjectFilter::Any)
                ))]
            ) =>
            {
                abilities.push(
                    super::permanents::source_static(changes, Some(PermanentType::Creature))?.0,
                );
            }
            ir::Ability::Static {
                kind: ir::StaticKind::Ordinary,
                affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                changes,
            } if matches!(
                changes.as_slice(),
                [ir::Change::Rule(ir::RuleChange::Prohibit(
                    ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any)
                        | ir::ObjectAction::BeAttachedBy {
                            attachments: ir::ObjectFilter::Subtype(SubType::Aura),
                            keep_existing: false,
                        }
                ))]
            ) =>
            {
                abilities.push(super::static_rules::source(changes)?.0);
            }
            ability => abilities.push(
                sacrifice_mana(ability)
                    .or_else(|| tap_mana(ability))
                    .or_else(|| source_tap_pump(ability))
                    .or_else(|| super::counters::token_source_activation(ability))
                    .or_else(|| token_target_pump(ability))
                    .or_else(|| {
                        super::static_rules::named_banding(ability, &name).map(|form| form.0)
                    })
                    .or_else(|| source_regeneration(ability))
                    .or_else(|| source_death_damage(ability))
                    .or_else(|| source_triggered_counter(ability))?,
            ),
        }
    }
    let abilities_as_sentence = !abilities.is_empty()
        && clause.is_some_and(|clause| {
            clause.contains(". It has \"") || clause.contains(". They each have ")
        });
    let self_reference_is_creature = abilities_as_sentence
        && clause.is_some_and(|clause| clause.contains("\"Sacrifice this creature:"));
    Some(TokenSpec {
        mana_cost: None,
        entry_mode: TokenEntryMode::Standard,
        transform_into: None,
        name,
        copy_target: false,
        colors,
        supertypes,
        permanent_types,
        subtypes,
        power: *power,
        toughness: *toughness,
        keywords,
        abilities,
        abilities_as_sentence,
        self_reference_is_creature,
    })
}

/// A token may carry the same ordinary targeted pump as a printed permanent.
fn token_target_pump(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let (ast, _, _) = super::activation::ordinary(
        cost,
        limits,
        announcement,
        super::single_operation(body)?,
        None,
    )?;
    match &ast {
        crate::AbilityAst::ActivatedEffects {
            targets,
            effects,
            additional_costs,
            mode_choice: None,
            duration,
            ..
        } if targets.len() == 1
            && additional_costs.is_empty()
            && matches!(
                effects.as_slice(),
                [crate::EffectSpec::Pump {
                    recipient: crate::EffectRecipient::Target,
                    ..
                }]
            )
            && matches!(duration, Some(crate::EffectDuration::UntilEndOfTurn)) =>
        {
            Some(ast)
        }
        _ => None,
    }
}

fn source_tap_pump(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits:
            limits @ ir::ActivationLimits {
                activators: None,
                condition: None,
                keyword: None,
                modifiers,
                once: false,
                once_each_turn: false,
                sorcery: true,
            },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !modifiers.is_empty() || !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol]) {
        return None;
    }
    let target = super::single_target(announcement)?;
    if !super::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !super::activation::controlled_creatures(&target.filter)
    {
        return None;
    }
    let operation @ ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(body)?
    else {
        return None;
    };
    if !super::first_target(objects)
        || !matches!(
            changes.as_slice(),
            [ir::Change::Pump {
                power: ir::Expr::Constant(1),
                toughness: ir::Expr::Constant(0),
            }]
        )
    {
        return None;
    }
    let activation = super::activation::fixed_activation(cost, limits)?;
    super::activation::ordinary_effect(activation, None, announcement, operation, None)
        .map(|(ast, _, _)| ast)
}

fn source_regeneration(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    let operation @ ir::Operation::CreateRegenerationShields {
        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
    } = single_operation(body)?
    else {
        return None;
    };
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    super::activation::ordinary_effect(activation, additional, announcement, operation, None)
        .map(|(ast, _, _)| ast)
}

fn source_death_damage(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !is_source_death(event) {
        return None;
    }
    let (ast, _, _) = super::damage::trigger(event, announcement, single_operation(body)?, None)?;
    Some(ast)
}

fn source_triggered_counter(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    Some(super::counter_observers::lower(event, announcement, single_operation(body)?, None)?.0)
}

fn sacrifice_mana(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement)
        || !unrestricted_activation(limits)
        || !matches!(
            cost.parts.as_slice(),
            [ir::CostPart::Sacrifice {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            }]
        )
        || !matches!(
            single_operation(body)?,
            ir::Operation::AddMana {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                mana: ir::ManaProduction::Amount {
                    color: _,
                    amount: ir::Expr::Constant(_),
                },
                restriction: None,
            }
        )
    {
        return None;
    }
    Some(super::mana::activated(cost, limits, body, None)?.0)
}

pub(super) fn predefined(definition: &ir::TokenDefinition) -> Option<(TokenSpec, Recipe)> {
    use ir::CostPart::{Mana, Sacrifice, TapSymbol};

    let ir::TokenDefinition {
        name: ir::TokenName::FromSubtypes,
        colors,
        chosen_color: false,
        chosen_creature_type: false,
        supertypes,
        card_types,
        subtypes,
        power_toughness: None,
        abilities,
        abilities_of: None,
    } = definition
    else {
        return None;
    };
    if !colors.is_empty()
        || !supertypes.is_empty()
        || !matches!(card_types.as_slice(), [CardType::Artifact])
    {
        return None;
    }
    let [
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        },
    ] = abilities.as_slice()
    else {
        return None;
    };
    let operation = single_operation(body)?;
    if matches!(subtypes.as_slice(), [SubType::Map]) {
        let [
            Mana(symbols),
            TapSymbol,
            Sacrifice {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            },
        ] = cost.parts.as_slice()
        else {
            return None;
        };
        let ir::Operation::Keyword {
            action:
                ir::KeywordAction::Explore {
                    object:
                        ir::ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    times: None,
                },
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } = operation
        else {
            return None;
        };
        let target = super::single_target(announcement)?;
        let ir::ActivationLimits {
            activators: None,
            condition: None,
            keyword: None,
            modifiers,
            once: false,
            once_each_turn: false,
            sorcery: true,
        } = limits
        else {
            return None;
        };
        if !modifiers.is_empty()
            || !matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)])
            || !super::target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            )
            || !super::activation::controlled_creatures(&target.filter)
        {
            return None;
        }
        let activation = super::activation::fixed_activation(cost, limits)?;
        return Some((
            crate::compiler_token::treasure::map(activation),
            Recipe::Map,
        ));
    }
    if !unrestricted_activation(limits) || !unannounced(announcement) {
        return None;
    }
    match (subtypes.as_slice(), cost.parts.as_slice(), operation) {
        (
            [SubType::Clue],
            [
                Mana(symbols),
                Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
            ],
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            },
        ) if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(2)]) => {
            Some((crate::compiler_investigate::clue(), Recipe::DrawArtifact))
        }
        (
            [SubType::Blood],
            [
                Mana(symbols),
                TapSymbol,
                ir::CostPart::Discard {
                    count: ir::Expr::Constant(1),
                    filter: ir::ObjectFilter::Any,
                    random: false,
                },
                Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
            ],
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            },
        ) if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(1)]) => {
            Some((crate::compiler_token::blood(), Recipe::Blood))
        }
        (
            [SubType::Food],
            [
                Mana(symbols),
                TapSymbol,
                Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
            ],
            ir::Operation::GainLife {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(3),
            },
        ) if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(2)]) => {
            Some((crate::compiler_food::token(), Recipe::Food))
        }
        (
            [SubType::Treasure],
            [
                TapSymbol,
                Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                },
            ],
            ir::Operation::AddMana {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                mana: ir::ManaProduction::ChooseOne(choices),
                restriction: None,
            },
        ) if one_of_each_color(choices) => {
            Some((crate::compiler_token::treasure::token(), Recipe::Treasure))
        }
        (
            [SubType::Powerstone],
            [TapSymbol],
            ir::Operation::AddMana {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                mana:
                    ir::ManaProduction::Amount {
                        amount: ir::Expr::Constant(1),
                        color: ir::ManaColor::Colorless,
                    },
                restriction: Some(ir::ManaUse::Not(use_)),
            },
        ) if matches!(use_.as_ref(), ir::ManaUse::CastSpell(ir::ObjectFilter::Not(excluded))
            if matches!(excluded.as_ref(), ir::ObjectFilter::CardType(CardType::Artifact))) =>
        {
            Some((
                crate::compiler_token::treasure::powerstone(),
                Recipe::Powerstone,
            ))
        }
        _ => None,
    }
}

fn tap_mana(ability: &ir::Ability) -> Option<crate::AbilityAst> {
    let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !matches!(cost.parts.as_slice(), [ir::CostPart::TapSymbol])
        || !unannounced(announcement)
        || !unrestricted_activation(limits)
        || !matches!(single_operation(body)?, ir::Operation::AddMana { .. })
    {
        return None;
    }
    Some(super::mana::activated(cost, limits, body, None)?.0)
}

fn one_of_each_color(choices: &[ir::ManaProduction]) -> bool {
    use ir::ManaColor::{Black, Blue, Green, Red, White};
    let colors = [White, Blue, Black, Red, Green];
    choices.len() == colors.len() && choices.iter().zip(colors).all(|(choice, expected)| {
        matches!(choice, ir::ManaProduction::Amount { color, amount: ir::Expr::Constant(1) } if *color == expected)
    })
}

// The bound AST encodes built-in subtype names as strings.
pub(super) fn creature_subtype(kind: &SubType) -> Option<&'static str> {
    let encoded = serde_json::to_value(kind).ok()?;
    let label = match encoded.as_str()? {
        "AssemblyWorker" => "Assembly-Worker",
        "TimeLord" => "Time Lord",
        name => name,
    };
    vizier_content_magic::CREATURE_SUBTYPES
        .lines()
        .find(|registered| *registered == label)
}

/// Recognize a variable alternative-cost spell whose two complete branches
/// create the same tokens and gain the same number of life, in that order.
/// This only returns a typed description; it does not admit the card.
pub(in crate::compiler::oracle_grammar) fn madness_equal_token_life_branch(
    ability: &ir::Ability,
    clause: Option<&str>,
) -> Option<(crate::ManaCostExpr, u16, crate::TokenSpec)> {
    fn branch(ability: &ir::Ability) -> Option<(&ir::TokenSpec, bool, &ir::Expr)> {
        let ir::Ability::Spell { announcement, body } = super::without_presentation(ability) else {
            return None;
        };
        if !unannounced(announcement) {
            return None;
        }
        let [
            ir::Instruction::Effect {
                operation: create, ..
            },
            ir::Instruction::Effect {
                operation: ir::Operation::GainLife { players, amount },
                ..
            },
        ] = body.instructions.as_slice()
        else {
            return None;
        };
        if !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) {
            return None;
        }
        let (batch, tapped) = token_batch(create)?;
        Some((batch, tapped, amount))
    }

    let ir::Ability::CostBranch {
        keyword,
        cost,
        paid,
        unpaid,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    if keyword != "Madness" {
        return None;
    }
    let cost = super::super::casting::parsed_mana_cost(cost)?;
    if cost
        .symbols
        .iter()
        .filter(|symbol| **symbol == crate::ManaSymbol::Variable)
        .count()
        != 1
    {
        return None;
    }
    let (paid_token, paid_tapped, paid_life) = branch(paid)?;
    let (normal_token, normal_tapped, normal_life) = branch(unpaid)?;
    let (
        ir::Expr::AnnouncedX,
        ir::Expr::AnnouncedX,
        ir::Expr::Constant(count),
        ir::Expr::Constant(life),
    ) = (
        &paid_token.amount,
        paid_life,
        &normal_token.amount,
        normal_life,
    )
    else {
        return None;
    };
    let count = u16::try_from(*count).ok()?;
    if count == 0
        || count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || i64::from(count) != *life
        || paid_tapped != normal_tapped
    {
        return None;
    }
    let (ir::TokenWords::CreatingEffect, ir::TokenRecipe::Defined(definition)) =
        (&normal_token.words, &normal_token.recipe)
    else {
        return None;
    };
    let (ir::TokenWords::CreatingEffect, ir::TokenRecipe::Defined(paid_definition)) =
        (&paid_token.words, &paid_token.recipe)
    else {
        return None;
    };
    let mut token = creature(definition, clause)?;
    if creature(paid_definition, clause)? != token {
        return None;
    }
    if normal_tapped {
        token.entry_mode = TokenEntryMode::Tapped;
    }
    Some((cost, count, token))
}

#[cfg(test)]
mod madness_equal_token_life_tests {
    use super::*;
    #[test]
    fn complete_floorboards_printing_compiles_and_renders_both_clauses() {
        let source = crate::published_test_sources::SUPPORTED
            .lines()
            .find(|line| line.contains("\"a1fc4269-f3e4-4a59-849d-aa1727eef23a\""))
            .expect("published From Under the Floorboards source");
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let card = grammar
            .compile_json_line(source, &rules)
            .expect("complete printed Floorboards");
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = grammar
            .compile_cardpack_artifact(source, &evidence)
            .unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).unwrap(),
            "Madness {X}{B}{B}\nCreate three tapped 2/2 black Zombie creature tokens and you gain 3 life. If this spell's madness cost was paid, instead create X of those tokens and you gain X life."
        );
    }

    #[test]
    fn pinned_printing_binds_equal_branches_and_rejects_differences() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/floorboards-s236-face.json")).unwrap();
        let mut ability = face["readings"][0]["card"]["abilities"][0].clone();
        let parsed: ir::Ability = serde_json::from_value(ability.clone()).unwrap();
        let (cost, count, token) =
            madness_equal_token_life_branch(&parsed, None).expect("printed cost branch");
        assert_eq!(
            cost.symbols,
            vec![
                crate::ManaSymbol::Variable,
                crate::ManaSymbol::Kind(crate::ManaKind::Black),
                crate::ManaSymbol::Kind(crate::ManaKind::Black)
            ]
        );
        assert_eq!(count, 3);
        assert_eq!(token.entry_mode, TokenEntryMode::Tapped);
        ability["args"]["ability"]["args"]["paid"]["args"]["body"]["instructions"][1]["args"]["operation"]
            ["args"]["amount"] = serde_json::json!({"kind":"Constant","args":2});
        let parsed: ir::Ability = serde_json::from_value(ability).unwrap();
        assert!(madness_equal_token_life_branch(&parsed, None).is_none());
    }
}
