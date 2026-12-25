//! Rules-defined artifact token contracts (rule 111.10).
//!
//! Characteristics select the rules recipe. Its activation is independently
//! lowered by the cost owner and its resolution operands checked against that
//! recipe before using the shared catalog definition.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use super::super::{activation, context::Lowering, mana, targets, vocabulary};
use crate::{
    ActivationSourceDisposition, ActivationTiming, AdditionalCostExtension, AdditionalCostSpec,
    ManaCostExpr, ManaKind, ManaSymbol, PermanentType, SourceDisplay, SourceToken, TokenSpec,
};
use vizier_content_magic::RulesTextToken;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recipe {
    Map,
    Clue,
    Food,
    Blood,
    Gold,
    Vibranium,
    Treasure,
    Powerstone,
    Lander,
    Mutagen,
    Shard,
    Junk,
    Heartwood,
}

/// The activation cost that rule 111.10 gives each recipe: its generic mana,
/// whether it taps and sacrifices the token, and its number of parts.
fn activation_shape(recipe: Recipe) -> (Option<u32>, bool, bool, usize) {
    match recipe {
        Recipe::Map | Recipe::Mutagen => (Some(1), true, true, 3),
        Recipe::Clue | Recipe::Shard => (Some(2), false, true, 2),
        Recipe::Food | Recipe::Lander => (Some(2), true, true, 3),
        Recipe::Blood => (Some(1), true, true, 4),
        Recipe::Gold => (None, false, true, 1),
        Recipe::Treasure | Recipe::Junk => (None, true, true, 2),
        Recipe::Powerstone | Recipe::Vibranium | Recipe::Heartwood => (None, true, false, 1),
    }
}

/// Whether the ability activates for exactly the cost and at exactly the time
/// that rule 111.10 gives the recipe.
fn activation_is(
    recipe: Recipe,
    origin: &ir::ActivationOrigin,
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> bool {
    if !matches!(origin, ir::ActivationOrigin::Ordinary) {
        return false;
    }
    let mut lowering = Lowering::default();
    let Ok(actual) = activation::lower_activation(&mut lowering, origin, cost, limits) else {
        return false;
    };
    let mut expected = activation::empty();
    let (mana, tap, sacrifice, parts) = activation_shape(recipe);
    expected.mana_cost = mana.map(|n| ManaCostExpr {
        symbols: vec![ManaSymbol::Generic(n)],
    });
    expected.taps_source = tap;
    if sacrifice {
        expected.source_disposition = ActivationSourceDisposition::Sacrifice;
    }
    if matches!(recipe, Recipe::Map | Recipe::Mutagen | Recipe::Junk) {
        expected.timing = ActivationTiming::Sorcery;
    }
    if matches!(recipe, Recipe::Blood) {
        expected
            .additional_costs
            .push(AdditionalCostSpec::Extension(
                AdditionalCostExtension::DiscardChosenCard,
            ));
    }
    // Lowering normalizes symbols; the recipe must also retain every printed
    // mana operand, including a zero that normalization could otherwise erase.
    actual == expected
        && cost.parts.len() == parts
        && mana.is_none_or(|n| {
            cost.parts.iter().any(|part| {
                matches!(part, ir::CostPart::Mana(symbols)
                    if matches!(symbols.as_slice(), [ir::ManaSymbol::Generic(value)] if *value == n))
            })
        })
}

/// The text of the ability that rule 111.10 gives a predefined token, for a
/// creating instruction that names the token without quoting the ability.
/// The subtype and the card type name the recipe, and the ability must be
/// the ability of that recipe. `None` is another token or another ability.
pub(super) fn predefined_text(
    card_types: &[CardType],
    subtypes: &[SubType],
    ability: &ir::Ability,
) -> Option<SourceDisplay> {
    let recipe = recipe_of(subtypes)?;
    let kind_matches = if recipe == Recipe::Shard {
        matches!(card_types, [CardType::Enchantment])
    } else {
        matches!(card_types, [CardType::Artifact])
    };
    if !kind_matches {
        return None;
    }
    let ir::Ability::Activated {
        origin,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !activation_is(recipe, origin, cost, limits)
        || !body_is(recipe, announcement, &body.instructions)
    {
        return None;
    }
    let effect = match recipe {
        Recipe::Treasure | Recipe::Gold => "Add one mana of any color.",
        Recipe::Food => "You gain 3 life.",
        Recipe::Clue | Recipe::Blood => "Draw a card.",
        Recipe::Shard => "Scry 1, then draw a card.",
        Recipe::Map => "Target creature you control explores. Activate only as a sorcery.",
        Recipe::Junk => {
            "Exile the top card of your library. You may play that card this turn. Activate only as a sorcery."
        }
        Recipe::Lander => {
            "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle."
        }
        Recipe::Mutagen => "Put a +1/+1 counter on target creature. Activate only as a sorcery.",
        Recipe::Powerstone | Recipe::Vibranium => {
            "This mana can't be spent to cast a nonartifact spell."
        }
        Recipe::Heartwood => "Add {R} or {G}.",
    };
    Some(rules_text(recipe, effect))
}

/// The operations of a body that has only plain effects.
fn operations(instructions: &[ir::Instruction]) -> Vec<&ir::Operation> {
    instructions
        .iter()
        .map(|instruction| match instruction {
            ir::Instruction::Effect { operation, .. } => Some(operation),
            ir::Instruction::Group(_)
            | ir::Instruction::If { .. }
            | ir::Instruction::Optional { .. }
            | ir::Instruction::Repeatable(_)
            | ir::Instruction::ForEachPlayer { .. }
            | ir::Instruction::ChooseOne { .. }
            | ir::Instruction::RepeatableWithLimit { .. }
            | ir::Instruction::ForEachObject { .. }
            | ir::Instruction::ForEachPlayerInTurnOrder { .. }
            | ir::Instruction::ForEachPlayerInChosenOrder { .. } => None,
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// Whether the targets and the instructions are those of the recipe (rule
/// 111.10). Another ability of a token with the same cost does not take the
/// words.
fn body_is(
    recipe: Recipe,
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
) -> bool {
    match recipe {
        Recipe::Shard => matches!(
            operations(instructions).as_slice(),
            [
                ir::Operation::Scry {
                    amount: ir::Expr::Constant(1),
                    ..
                },
                ir::Operation::Draw {
                    amount: ir::Expr::Constant(1),
                    ..
                },
            ]
        ),
        Recipe::Junk => matches!(
            operations(instructions).as_slice(),
            [
                ir::Operation::Move { .. },
                ir::Operation::CreateContinuousEffect { .. },
            ]
        ),
        Recipe::Mutagen => is_mutagen_counter(announcement, instructions),
        Recipe::Lander => {
            announcement.modes.is_none()
                && announcement.targets.is_empty()
                && super::super::search::is_lander_search(instructions)
        }
        Recipe::Map
        | Recipe::Clue
        | Recipe::Food
        | Recipe::Blood
        | Recipe::Gold
        | Recipe::Treasure
        | Recipe::Powerstone
        | Recipe::Vibranium
        | Recipe::Heartwood => matches!(
            instructions,
            [ir::Instruction::Effect { operation, .. }]
                if resolution(recipe, announcement, operation)
        ),
    }
}

/// The cost of the recipe as the rules print it, then its effect.
fn rules_text(recipe: Recipe, effect: &str) -> SourceDisplay {
    let text = |value: String| SourceToken::Fixed(RulesTextToken::Text(value));
    let (mana, tap, sacrifice, _) = activation_shape(recipe);
    let mut costs = Vec::new();
    if let Some(generic) = mana {
        costs.push(SourceToken::Fixed(RulesTextToken::ManaSymbol(
            ManaSymbol::Generic(generic),
        )));
    }
    if tap {
        costs.push(SourceToken::Fixed(RulesTextToken::TapSymbol));
    }
    if recipe == Recipe::Blood {
        costs.push(text("Discard a card".into()));
    }
    if sacrifice {
        costs.push(text("Sacrifice this token".into()));
    }
    let mut tokens = Vec::new();
    for (index, cost) in costs.into_iter().enumerate() {
        if index > 0 {
            tokens.push(text(", ".into()));
        }
        tokens.push(cost);
    }
    if matches!(recipe, Recipe::Powerstone | Recipe::Vibranium) {
        tokens.push(text(": Add ".into()));
        tokens.push(SourceToken::Fixed(RulesTextToken::ManaSymbol(
            ManaSymbol::Kind(ManaKind::Colorless),
        )));
        tokens.push(text(format!(". {effect}")));
    } else {
        tokens.push(text(format!(": {effect}")));
    }
    SourceDisplay { tokens }
}

fn recipe_of(subtypes: &[SubType]) -> Option<Recipe> {
    match subtypes {
        [SubType::Lander] => Some(Recipe::Lander),
        [SubType::Mutagen] => Some(Recipe::Mutagen),
        [SubType::Map] => Some(Recipe::Map),
        [SubType::Clue] => Some(Recipe::Clue),
        [SubType::Food] => Some(Recipe::Food),
        [SubType::Blood] => Some(Recipe::Blood),
        [SubType::Gold] => Some(Recipe::Gold),
        [SubType::Vibranium] => Some(Recipe::Vibranium),
        [SubType::Treasure] => Some(Recipe::Treasure),
        [SubType::Powerstone] => Some(Recipe::Powerstone),
        [SubType::Shard] => Some(Recipe::Shard),
        [SubType::Junk] => Some(Recipe::Junk),
        [SubType::Heartwood] => Some(Recipe::Heartwood),
        _ => None,
    }
}

fn characteristic(definition: &ir::TokenDefinition) -> Option<Recipe> {
    let ir::TokenDefinition {
        name: ir::TokenName::FromSubtypes,
        colors,
        chosen_color: false,
        chosen_creature_type: false,
        supertypes,
        card_types,
        subtypes,
        power_toughness: None,
        abilities: _,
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
    // Junk and Shard have no shared catalog definition: the general token
    // owner lowers their ability with the text of rule 111.10.
    recipe_of(subtypes)
        .filter(|recipe| !matches!(recipe, Recipe::Shard | Recipe::Junk | Recipe::Heartwood))
}

pub(super) fn lower(parent: &mut Lowering, definition: &ir::TokenDefinition) -> Option<TokenSpec> {
    let recipe = characteristic(definition)?;
    let abilities = match (recipe, definition.abilities.as_slice()) {
        (Recipe::Vibranium, [ir::Ability::Keyword(ir::Keyword::Indestructible), rest @ ..]) => rest,
        (Recipe::Vibranium, _) => return None,
        (_, abilities) => abilities,
    };
    let [
        ir::Ability::Activated {
            origin,
            cost,
            limits,
            announcement,
            body,
        },
    ] = abilities
    else {
        return None;
    };
    if !activation_is(recipe, origin, cost, limits) {
        return None;
    }
    let mana = activation_shape(recipe).0;
    // Link rules-defined activated abilities to the same typed programs as
    // printed activations. The token supplies its own source and rules text.
    if matches!(recipe, Recipe::Lander | Recipe::Mutagen) {
        let (name, effect) = match recipe {
            Recipe::Lander
                if announcement.modes.is_none()
                    && announcement.targets.is_empty()
                    && super::super::search::is_lander_search(&body.instructions) =>
            {
                (
                    "Lander",
                    "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
                )
            }
            Recipe::Mutagen if is_mutagen_counter(announcement, &body.instructions) => (
                "Mutagen",
                "Put a +1/+1 counter on target creature. Activate only as a sorcery.",
            ),
            Recipe::Map
            | Recipe::Clue
            | Recipe::Food
            | Recipe::Blood
            | Recipe::Gold
            | Recipe::Vibranium
            | Recipe::Treasure
            | Recipe::Powerstone
            | Recipe::Shard
            | Recipe::Junk
            | Recipe::Heartwood
            | Recipe::Lander
            | Recipe::Mutagen => return None,
        };
        let (compiled, link) = super::token_links::artifact_activation(
            &definition.abilities[0],
            mana?,
            effect,
            parent.ruleset?,
        )
        .ok()?;
        let identity = compiled.evidence_hash();
        let mut token = crate::compiler_token::artifact_token(name, compiled.ast);
        token.ability_identities.insert(0, identity);
        parent.token_links.insert(&token, 0, link).ok()?;
        return Some(token);
    }
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    if !resolution(recipe, announcement, operation) {
        return None;
    }
    Some(match recipe {
        Recipe::Mutagen | Recipe::Lander | Recipe::Shard | Recipe::Junk | Recipe::Heartwood => {
            return None;
        }
        Recipe::Map => {
            let mut activation = crate::ability_spec::ordinary_activation(
                ManaCostExpr {
                    symbols: vec![ManaSymbol::Generic(1)],
                },
                true,
            );
            activation.source_disposition = ActivationSourceDisposition::Sacrifice;
            activation.timing = ActivationTiming::Sorcery;
            crate::compiler_token::treasure::map(activation)
        }
        Recipe::Clue => crate::compiler_investigate::clue(),
        Recipe::Food => crate::compiler_food::token(),
        Recipe::Blood => crate::compiler_token::blood(),
        Recipe::Gold => crate::compiler_token::treasure::gold(),
        Recipe::Vibranium => crate::compiler_token::treasure::vibranium(),
        Recipe::Treasure => crate::compiler_token::treasure::token(),
        Recipe::Powerstone => crate::compiler_token::treasure::powerstone(),
    })
}

fn is_mutagen_counter(announcement: &ir::Announcement, instructions: &[ir::Instruction]) -> bool {
    let Some(target) = targets::single_target(announcement) else {
        return false;
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = instructions
    else {
        return false;
    };
    targets::target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && matches!(
        target.filter,
        ir::ObjectFilter::CardType(CardType::Creature)
    ) && matches!(
        placements.as_slice(),
        [ir::CounterPlacement {
            amount: ir::Expr::Constant(1),
            kind: oracle_ir::counter::CounterKind::PowerToughness(1, 1),
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            })),
            selection: None,
        }]
    )
}

fn resolution(recipe: Recipe, announcement: &ir::Announcement, operation: &ir::Operation) -> bool {
    if matches!(recipe, Recipe::Map) {
        let Some(target) = targets::single_target(announcement) else {
            return false;
        };
        return targets::target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ) && vocabulary::controlled_creatures(&target.filter)
            && matches!(
                operation,
                ir::Operation::Keyword {
                    action: ir::KeywordAction::Explore {
                        object: ir::ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0
                        },
                        times: None
                    },
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                }
            );
    }
    if !announcement.targets.is_empty() || announcement.modes.is_some() {
        return false;
    }
    match recipe {
        Recipe::Clue | Recipe::Blood => matches!(
            operation,
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            }
        ),
        Recipe::Food => matches!(
            operation,
            ir::Operation::GainLife {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(3),
            }
        ),
        Recipe::Treasure | Recipe::Gold => matches!(operation, ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana: ir::ManaProduction::ChooseOne(choices), restriction: None,
        } if adds_one_of(choices, &ANY_COLOR)),
        Recipe::Powerstone | Recipe::Vibranium => matches!(operation, ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana: ir::ManaProduction::Amount { color: ir::ManaColor::Colorless, amount: ir::Expr::Constant(1) },
            restriction: Some(restriction),
        } if mana::spend_restriction(restriction) == Some(crate::ManaSpendRestrictionSpec::cast_card_type_or_non_spell_costs(crate::RegionCardType::Permanent(PermanentType::Artifact)))),
        Recipe::Heartwood => matches!(operation, ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana: ir::ManaProduction::ChooseOne(choices), restriction: None,
        } if adds_one_of(choices, &[ir::ManaColor::Red, ir::ManaColor::Green])),
        Recipe::Map | Recipe::Mutagen | Recipe::Lander | Recipe::Shard | Recipe::Junk => false,
    }
}

const ANY_COLOR: [ir::ManaColor; 5] = [
    ir::ManaColor::White,
    ir::ManaColor::Blue,
    ir::ManaColor::Black,
    ir::ManaColor::Red,
    ir::ManaColor::Green,
];

fn adds_one_of(choices: &[ir::ManaProduction], colors: &[ir::ManaColor]) -> bool {
    choices.len() == colors.len() && choices.iter().zip(colors).all(|(choice, expected)| {
        matches!(choice, ir::ManaProduction::Amount { color, amount: ir::Expr::Constant(1) } if color == expected)
    })
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
