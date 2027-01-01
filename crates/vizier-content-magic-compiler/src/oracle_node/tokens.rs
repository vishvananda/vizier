//! Owner of `ir::TokenSpec`: the tokens a creation instruction makes.

use crate::gather::Gather as _;
#[path = "tokens/token_links.rs"]
pub(crate) mod token_links;

#[path = "tokens/chosen.rs"]
pub(super) mod chosen;

#[path = "tokens/rules.rs"]
mod rules;

#[path = "tokens/copy.rs"]
pub(super) mod copy;

#[path = "tokens/created.rs"]
pub(super) mod created;

#[path = "tokens/abilities.rs"]
pub(super) mod abilities;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::SubType;
use vizier_rules::{
    Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::{players, values, vocabulary};
use crate::{PermanentType, TokenEntryMode, TokenSpec};

/// One player creates one batch of tokens: a token creation proposal. The
/// definition is a parameter the engine binds from the ability's token
/// definitions, in the order of `Scope::tokens`.
pub fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    tokens: &[ir::TokenSpec],
    entry: &ir::BattlefieldArrival,
) -> Lowered<()> {
    if super::role::to_attached(scope, operation).is_some() {
        return Ok(());
    }
    if let Some(attached) = super::role::to_object(lowering, scope, operation) {
        return attached;
    }
    if let Some(attached) = super::role::aura(lowering, scope, operation) {
        return attached;
    }
    let counters = entry.counters.first();
    let entry = lower_entry(lowering, operation, tokens, entry)?;
    // Each recipe is one proposal of the same program, so the tokens of one
    // instruction commit together (rule 608.2f).
    //
    // One instruction creates the tokens of all its players in one event
    // (rule 608.2f). The proposals of the whole program commit together, and
    // among other effects a batch holds them.
    // A group of player targets is several players too.
    let several = !matches!(players, ir::PlayerSet::One(_) | ir::PlayerSet::Targets(_))
        || super::targeted_players::is_group(scope, players);
    let among = !super::player_loop::alone(scope);
    if several && among && !super::player_loop::batches_among_effects(scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("tokens of several players within a sequence"),
        ));
    }
    // Attackers of one batch would each replace the same combat record. The
    // creations of one batch share it when each states its defender.
    let own_visit = matches!(
        (players, scope.loop_player),
        (ir::PlayerSet::One(ir::PlayerRef::Bound(binding)), Some((visit, _))) if binding.0 == visit
    );
    let batched_visit = among && scope.loop_player.is_some() && entry.attacked.is_none();
    if entry.attacking && (several || tokens.len() > 1 || own_visit || batched_visit) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("several creations of attacking tokens in one event"),
        ));
    }
    let outer = lowering.quotes;
    lowering.quotes = super::context::Quotes {
        next: 0,
        chapter: outer.chapter,
        total: Some(
            tokens
                .iter()
                .filter_map(ir::TokenSpec::definition)
                .flat_map(|definition| &definition.abilities)
                .filter(|ability| abilities::is_quoted(ability))
                .count(),
        ),
    };
    let several = several.then_some(if among {
        players::Timing::Simultaneous
    } else {
        players::Timing::TurnOrder
    });
    // The numbers are read before any token is created (rule 608.2h).
    let counters =
        counters.map(|(kind, amount)| entry_counters::read(lowering, scope, kind, amount));
    let first = scope.emitter.mark();
    let result = batches(lowering, scope, players, tokens, entry, several);
    lowering.quotes = outer;
    result?;
    if let Some(counters) = counters {
        entry_counters::attach(lowering, scope, operation, first, counters?)?;
    }
    if scope.granting_object_available
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && scope.resolution == super::bindings::Resolution::Triggered
        && matches!(token_amount(tokens), Some(1))
        && !entry.tapped
        && !entry.attacking
    {
        scope.attachment_token_receipt = scope.result;
    }
    Ok(())
}

#[path = "tokens/entry_counters.rs"]
mod entry_counters;

/// One creation of a definition that no printed instruction describes: a
/// number of untapped tokens for one player.
pub(super) fn propose_defined(
    scope: &mut Scope,
    definition: TokenSpec,
    player: vizier_rules::Register,
    count: vizier_rules::Register,
) {
    let parameter = scope.emitter.parameter(ValueType::Definition);
    scope.tokens.push(definition);
    scope.emitter.require(Capability::CreateTokenProposal);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::CreateToken,
        inputs: vec![parameter, player, count],
    });
}

/// How one instruction puts its tokens onto the battlefield. Each state is
/// independent of the recipes.
#[derive(Clone, Copy)]
struct Entry<'a> {
    tapped: bool,
    attacking: bool,
    /// The player that the tokens enter attacking, and whether that player's
    /// planeswalkers serve too. `None` leaves the choice to the controller.
    attacked: Option<(&'a ir::PlayerRef, bool)>,
    /// The attacking creature that the tokens enter blocking.
    blocked: Option<&'a ir::ObjectRef>,
    /// The instruction puts counters on the tokens as they enter.
    counted: bool,
}

fn lower_entry<'a>(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    tokens: &[ir::TokenSpec],
    entry: &'a ir::BattlefieldArrival,
) -> Lowered<Entry<'a>> {
    use ir::BattlefieldState as S;
    // A new token's controller is its owner, who created it (rule 111.2).
    if entry.controller.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("token controlled by a player who does not own it"),
        ));
    }
    // One kind of counter of the instruction, on the untapped tokens of one
    // creation. The other counters come from the copied values or the
    // token's own abilities.
    if entry.counters.len() > 1
        || !entry.counters.is_empty() && (entry.tapped || !entry.states.is_empty())
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("counters that an instruction puts on a token as it enters"),
        ));
    }
    let role = tokens
        .iter()
        .filter_map(ir::TokenSpec::definition)
        .any(|definition| {
            definition
                .subtypes
                .iter()
                .any(|kind| matches!(kind, SubType::Role))
        });
    let mut attacking = false;
    let mut attacked = None;
    let mut blocked = None;
    for state in &entry.states {
        let capability = match state {
            // The controller chooses a defender for each new attacker.
            S::Attacking {
                player: None,
                or_planeswalker: false,
            } => {
                attacking = true;
                continue;
            }
            S::Attacking {
                player: Some(player),
                or_planeswalker,
            } => {
                attacking = true;
                attacked = Some((player, *or_planeswalker));
                continue;
            }
            // Any planeswalker, with no player to whom it belongs.
            S::Attacking {
                player: None,
                or_planeswalker: true,
            } => NodeCapability::Engine("defender that an instruction gives a new attacker"),
            S::Blocking(object) => {
                blocked = Some(object);
                continue;
            }
            S::AttachedTo(_) | S::AttachedToChosen(_) | S::AttachedToPlayer(_) if role => {
                NodeCapability::Engine("a Role token attached to these objects")
            }
            S::AttachedTo(_) | S::AttachedToChosen(_) | S::AttachedToPlayer(_) => {
                NodeCapability::Engine("host of an Aura token")
            }
            S::CountersOfChoice { .. } | S::CountersOf { .. } | S::NotedCounters => {
                NodeCapability::Engine("counters that an instruction puts on a token as it enters")
            }
            S::LinkExiledCards(_) => {
                NodeCapability::Engine("exiled cards that a creation links to its token")
            }
            // A creation proposal has inputs for tapped and attacking only.
            S::Transformed
            | S::Prepared
            | S::CopyOf { .. }
            | S::Changes(_)
            | S::ChangesUntil { .. }
            | S::When { .. }
            | S::FaceDown
            | S::Flipped
            | S::ChooseChanges(_)
            | S::FaceDownAs(_)
            | S::FaceDownWith { .. }
            | S::FaceDownLand(_)
            | S::NotAnAura
            | S::Perpetual(_)
            | S::Optional { .. } => {
                NodeCapability::Engine("entry state that a token creation cannot carry")
            }
        };
        return Err(lowering.refuse("Operation", operation, capability));
    }
    Ok(Entry {
        tapped: entry.tapped,
        attacking,
        attacked,
        blocked,
        counted: !entry.counters.is_empty(),
    })
}

/// One recipe with its own number of tokens, ready for its proposal.
struct Batch {
    definition: vizier_rules::Register,
    /// `None` is the amount that the tally holds for each player.
    count: Option<vizier_rules::Register>,
    /// The given number, and the toughness where it is another one.
    size: Option<(vizier_rules::Register, Option<vizier_rules::Register>)>,
}

fn batches(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    tokens: &[ir::TokenSpec],
    entry: Entry,
    several: Option<players::Timing>,
) -> Lowered<()> {
    // A name alone is a definition too (rule 111.11).
    if tokens.iter().any(|token| {
        token.definition().is_none() && !matches!(token.recipe, ir::TokenRecipe::Named(_))
    }) {
        let [token] = tokens else {
            return Err(lowering.refuse(
                "TokenSpec",
                &tokens,
                NodeCapability::Slot("copy in a token batch"),
            ));
        };
        return lowering.field("tokens", |lowering| {
            lowering.at(PathStep::Index(0), |lowering| {
                other_recipe(lowering, scope, players, token, entry)
            })
        });
    }
    // The definition parameters precede the players in the program.
    let parameters = tokens
        .iter()
        .map(|_| scope.emitter.parameter(ValueType::Definition))
        .gather::<Vec<_>>();
    let player = lowering.field("players", |lowering| {
        if several.is_some() {
            players::visited_players(lowering, scope, players)
        } else {
            players::lower_single_player(lowering, scope, players).map(players::Visited::One)
        }
    });
    let blocked = entry.blocked.map(|object| {
        lowering.field("states", |lowering| {
            lowering.field("Blocking", |lowering| {
                super::object_refs::lower_object(lowering, scope, object)
            })
        })
    });
    let attacked = entry.attacked.map(|(attacked, side)| {
        lowering
            .field("states", |lowering| {
                lowering.field("Attacking", |lowering| {
                    super::players::lower_player(lowering, scope, attacked)
                })
            })
            .map(|register| (register, side))
    });
    // "For each 1 life they paid" is one number for each player.
    let tallied = scope
        .tallied_payment
        .filter(|_| several.is_some() && matches!(players, ir::PlayerSet::All));
    // Every number is read before any token is created (rule 608.2h).
    let mut parameters = parameters.into_iter();
    let lowered = lowering.each("tokens", tokens, |lowering, token| {
        let parameter = parameters.next().expect("one parameter for each recipe");
        let (mut definition, count) = if tallied.is_some_and(
            |result| matches!(&token.amount, ir::Expr::Performed(named) if named.0 == result),
        ) {
            (tallied_recipe(lowering, token, entry.tapped)?, None)
        } else {
            let (definition, count) = batch(lowering, scope, token, entry.tapped)?;
            (definition, Some(count))
        };
        if entry.attacking && entry.tapped {
            definition.entry_mode = TokenEntryMode::TappedAttacking;
        }
        let size = if definition.size_at_creation == [false; 2] {
            None
        } else {
            Some(given_size(lowering, scope, token)?)
        };
        scope.tokens.push(definition);
        Ok(Batch {
            definition: parameter,
            count,
            size,
        })
    });
    let (batches, player) = (lowered?, player?);
    let attacked = attacked.transpose()?;
    let blocked = blocked.transpose()?;
    // A token with a size at creation has no input for a blocked creature,
    // and a creature does not both attack and block.
    if blocked.is_some()
        && (entry.attacking
            || batches.iter().any(|batch| batch.size.is_some())
            || blocked.is_some_and(|object| object.value_type != ValueType::Target))
    {
        return Err(lowering.refuse(
            "TokenSpec",
            &tokens,
            NodeCapability::Engine("token that enters blocking"),
        ));
    }
    // A token with a size at creation has no input for a stated defender.
    if attacked.is_some() && batches.iter().any(|batch| batch.size.is_some()) {
        return Err(lowering.refuse(
            "TokenSpec",
            &tokens,
            NodeCapability::Engine("defender that an instruction gives a new attacker"),
        ));
    }
    let tally = batches.iter().any(|batch| batch.count.is_none()).then(|| {
        super::receipt::load(
            scope,
            vizier_rules::TALLIED_PLAYERS_CAPTURE,
            ValueType::PlayerSet,
        )
    });
    scope.emitter.require(Capability::CreateTokenProposal);
    players::each_player(
        scope,
        player,
        several.unwrap_or(players::Timing::TurnOrder),
        |scope, player| {
            // One register holds each distinct flag value.
            let mut constants = [None; 2];
            for batch in &batches {
                // The proposal's fourth input enters the tokens tapped, its
                // fifth attacking. A given power and toughness is the sixth.
                let flags = [entry.tapped, entry.attacking];
                let used = if blocked.is_some() {
                    1
                } else if batch.size.is_some() || entry.attacking {
                    2
                } else {
                    usize::from(entry.tapped)
                };
                let count = batch.count.or_else(|| {
                    let set = tally?;
                    let out = scope.emitter.register(ValueType::Int);
                    scope.emitter.push(Operation::Query {
                        out,
                        kind: QueryKind::PlayerCount,
                        inputs: vec![player, set],
                    });
                    Some(out)
                });
                let mut inputs = vec![batch.definition, player];
                inputs.extend(count);
                let mut constant = |scope: &mut Scope, value: bool| {
                    *constants[usize::from(value)].get_or_insert_with(|| {
                        let out = scope.emitter.register(ValueType::Bool);
                        scope.emitter.push(Operation::ConstBool { out, value });
                        out
                    })
                };
                // A stated defender takes the place of the attacking flag.
                if let Some((defender, side)) = attacked {
                    inputs.push(constant(scope, entry.tapped));
                    inputs.push(defender);
                    inputs.push(constant(scope, side));
                } else {
                    for value in flags.into_iter().take(used) {
                        inputs.push(constant(scope, value));
                    }
                    inputs.extend(blocked);
                    if let Some((size, toughness)) = batch.size {
                        inputs.push(size);
                        inputs.extend(toughness);
                    }
                }
                // Tokens of several players or recipes are not one
                // receipt's set. Neither are those of one player's part of a
                // loop, whose proposal the batch of all players holds.
                if several.is_none() && scope.loop_player.is_none() {
                    created::record(scope, &inputs);
                }
                scope.emitter.push(Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    inputs,
                });
            }
        },
    );
    Ok(())
}

/// A recipe that is no printed definition.
fn other_recipe(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    token: &ir::TokenSpec,
    entry: Entry,
) -> Lowered<()> {
    if entry.blocked.is_some() {
        return Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("token that enters blocking"),
        ));
    }
    if entry.attacked.is_some() {
        return Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("defender that an instruction gives a new attacker"),
        ));
    }
    let flags = copy::Entry {
        tapped: entry.tapped,
        attacking: entry.attacking,
        counted: entry.counted,
    };
    match &token.recipe {
        ir::TokenRecipe::Copy { object, exceptions } => {
            copy::lower(lowering, scope, players, token, flags, object, exceptions)
        }
        ir::TokenRecipe::CopyNamed { .. } => Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("copiable values of a card outside the game"),
        )),
        ir::TokenRecipe::CopyAtRandom { .. } => Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("random card from outside the game"),
        )),
        ir::TokenRecipe::DraftedAbilitiesWithObjectNameAndColors { .. } => Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("drafted abilities"),
        )),
        ir::TokenRecipe::CopyEach {
            objects,
            exceptions,
        } => copy::of_set(
            lowering,
            scope,
            players,
            token,
            flags,
            (copy::Members::Each, objects),
            exceptions,
        ),
        ir::TokenRecipe::CopyOne {
            objects,
            exceptions,
        } => copy::of_set(
            lowering,
            scope,
            players,
            token,
            flags,
            (copy::Members::Chosen, objects),
            exceptions,
        ),
        // A printed definition is a batch.
        ir::TokenRecipe::Defined(_)
        | ir::TokenRecipe::DefinedWithMana { .. }
        | ir::TokenRecipe::Named(_) => {
            Err(lowering.refuse("TokenRecipe", &token.recipe, NodeCapability::Lowering))
        }
    }
}

fn token_amount(tokens: &[ir::TokenSpec]) -> Option<i64> {
    let [token] = tokens else { return None };
    if let ir::Expr::Constant(amount) = token.amount {
        Some(amount)
    } else {
        None
    }
}

/// Operand of the alternative-count token proposal. The branch consumer
/// compares this independently lowered definition and count with its peer.
pub(super) fn alternative_count_fact(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    tokens: &[ir::TokenSpec],
    entry: &ir::BattlefieldArrival,
) -> Option<(TokenSpec, ir::Expr)> {
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return None;
    }
    let [token] = tokens else { return None };
    if !matches!(token.words, ir::TokenWords::CreatingEffect) {
        return None;
    }
    let mut definition = recipe(lowering, &token.words, &token.recipe).ok()?;
    if definition.copy_target || !definition.abilities.is_empty() {
        return None;
    }
    if entry.tapped {
        definition.entry_mode = TokenEntryMode::Tapped;
    }
    Some((definition, token.amount.clone()))
}

/// One batch: its definition and how many tokens of it.
fn batch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    token: &ir::TokenSpec,
    tapped: bool,
) -> Lowered<(TokenSpec, vizier_rules::Register)> {
    let count = lowering.field("amount", |lowering| count(lowering, scope, &token.amount));
    let definition = lowering.field("recipe", |lowering| {
        sized_recipe(lowering, &token.words, &token.recipe)
    });
    let (mut definition, count) = (definition?, count?);
    if tapped {
        definition.entry_mode = TokenEntryMode::Tapped;
    }
    Ok((definition, count))
}

/// The definition of a batch whose number the tally holds for each player.
fn tallied_recipe(
    lowering: &mut Lowering,
    token: &ir::TokenSpec,
    tapped: bool,
) -> Lowered<TokenSpec> {
    let mut definition = lowering.field("recipe", |lowering| {
        sized_recipe(lowering, &token.words, &token.recipe)
    })?;
    if tapped {
        definition.entry_mode = TokenEntryMode::Tapped;
    }
    Ok(definition)
}

/// The values that fix a token's power and toughness, each read once as the
/// tokens are created (111.3, 608.2h). A negative value stays as it is.
fn given_size(
    lowering: &mut Lowering,
    scope: &mut Scope,
    token: &ir::TokenSpec,
) -> Lowered<(vizier_rules::Register, Option<vizier_rules::Register>)> {
    let size = token
        .definition()
        .and_then(|definition| definition.power_toughness.as_ref())
        .and_then(|(power, toughness)| created::size(power, toughness));
    let Some((value, toughness)) = size.and_then(|size| Some((size.value?, size.toughness))) else {
        return Err(lowering.refuse(
            "TokenRecipe",
            &token.recipe,
            NodeCapability::Engine("two values at the creation of a token"),
        ));
    };
    lowering.field("power_toughness", |lowering| {
        let power = values::lower_int(lowering, scope, value)?;
        let toughness = toughness
            .map(|toughness| values::lower_int(lowering, scope, toughness))
            .transpose()?;
        Ok((power, toughness))
    })
}

/// How many tokens one batch holds: any number, read once before the
/// batch is created (rule 608.2h). A number below zero is zero (rule
/// 107.1b). A printed number must fit the bound of one batch.
fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    amount: &ir::Expr,
) -> Lowered<vizier_rules::Register> {
    if let ir::Expr::Constant(value) = amount
        && !(1..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value)
    {
        return Err(lowering.refuse("Expr", amount, NodeCapability::Slot("token count")));
    }
    values::nonnegative(lowering, scope, amount)
}

/// A definition whose characteristics are all printed numbers.
pub(super) fn recipe(
    lowering: &mut Lowering,
    words: &ir::TokenWords,
    recipe: &ir::TokenRecipe,
) -> Lowered<TokenSpec> {
    let token = sized_recipe(lowering, words, recipe)?;
    if token.size_at_creation != [false; 2] {
        return Err(lowering.refuse(
            "TokenRecipe",
            recipe,
            NodeCapability::Slot("token power and toughness"),
        ));
    }
    Ok(token)
}

/// A definition that can leave its power and toughness to the instruction.
fn sized_recipe(
    lowering: &mut Lowering,
    words: &ir::TokenWords,
    recipe: &ir::TokenRecipe,
) -> Lowered<TokenSpec> {
    match recipe {
        ir::TokenRecipe::Defined(definition) => match words {
            ir::TokenWords::CreatingEffect => defined(lowering, definition),
            ir::TokenWords::Rules => match rules::lower(lowering, definition) {
                Some(token) => Ok(token),
                None => defined(lowering, definition),
            },
        },
        ir::TokenRecipe::DefinedWithMana {
            definition,
            mana_cost,
        } => defined_with_mana(lowering, definition, mana_cost),
        ir::TokenRecipe::Named(name) => named(lowering, recipe, name),
        ir::TokenRecipe::Copy { .. }
        | ir::TokenRecipe::CopyEach { .. }
        | ir::TokenRecipe::CopyOne { .. }
        | ir::TokenRecipe::CopyNamed { .. }
        | ir::TokenRecipe::CopyAtRandom { .. }
        | ir::TokenRecipe::DraftedAbilitiesWithObjectNameAndColors { .. } => {
            Err(lowering.refuse("TokenRecipe", recipe, NodeCapability::Lowering))
        }
    }
}

/// A token that only a name means: a predefined token (rule 111.10), or the
/// card of that name, whose definition the linker fills in (rule 111.11).
fn named(lowering: &mut Lowering, recipe: &ir::TokenRecipe, name: &str) -> Lowered<TokenSpec> {
    if let Some(predefined) = crate::predefined_token(name) {
        return Ok(predefined);
    }
    if name.trim().is_empty() {
        return Err(lowering.refuse("TokenRecipe", recipe, NodeCapability::Slot("token name")));
    }
    Ok(TokenSpec {
        transform_into: None,
        entry_mode: TokenEntryMode::Standard,
        name: name.to_owned(),
        mana_cost: None,
        copy_target: false,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: Vec::new(),
        subtypes: Vec::new(),
        power: 0,
        toughness: 0,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::new(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: true,
        size_at_creation: [false; 2],
    })
}

/// The mana cost is a copiable characteristic of the token (111.3).
/// Its colors follow the cost when no separate color is specified.
fn defined_with_mana(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
    symbols: &[ir::ManaSymbol],
) -> Lowered<TokenSpec> {
    if symbols.is_empty() || !definition.colors.is_empty() {
        return Err(lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Slot("token mana cost and colors"),
        ));
    }
    let symbols = lowering.each("mana_cost", symbols, |lowering, symbol| {
        // Unlike an activation cost, the printed zero is a characteristic.
        if matches!(symbol, ir::ManaSymbol::Generic(0)) {
            Ok(crate::ManaSymbol::Generic(0))
        } else {
            super::activation::lower_symbol(lowering, symbol)?
                .ok_or_else(|| lowering.refuse("ManaSymbol", symbol, NodeCapability::Lowering))
        }
    })?;
    let mana_cost = crate::ManaCostExpr { symbols };
    let colors = crate::catalog_builder::colors_from_cost(&mana_cost);
    let mut token = if definition.power_toughness.is_none() {
        defined_characteristic(lowering, definition)?
    } else {
        defined(lowering, definition)?
    };
    token.colors = crate::ManaColor::ALL
        .into_iter()
        .filter(|color| colors.contains(*color))
        .gather();
    token.mana_cost = Some(mana_cost);
    Ok(token)
}

/// Preserve the token's characteristic ability in the catalog's existing
/// embedded ability representation. Both values must be independently known.
fn defined_characteristic(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
) -> Lowered<TokenSpec> {
    let [
        ir::Ability::Static {
            kind,
            affected,
            changes,
        },
    ] = definition.abilities.as_slice()
    else {
        return Err(lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Slot("token characteristic ability"),
        ));
    };
    let Some((power, toughness)) = super::characteristic::power_toughness(kind, affected, changes)
    else {
        return Err(lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Slot("token characteristic ability"),
        ));
    };
    let mut literal = definition.clone();
    literal.abilities.clear();
    literal.power_toughness = Some((ir::Expr::Constant(0), ir::Expr::Constant(0)));
    let mut token = defined(lowering, &literal)?;
    token
        .abilities
        .push(crate::characteristic_count::definition_ast(power, Some(toughness)).0);
    token.abilities_as_sentence = true;
    Ok(token)
}

/// The abilities of a defined token. "Bands with other creatures named X",
/// where X is the token's own name, has no card owner, so it is read here.
fn defined_abilities(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
    hosts: Option<&[PermanentType]>,
) -> Lowered<abilities::Granted> {
    let name = match &definition.name {
        ir::TokenName::Explicit(name) => name.as_str(),
        ir::TokenName::FromSubtypes => "",
    };
    let face = abilities::Face {
        name,
        card_types: &definition.card_types,
        subtypes: &definition.subtypes,
        aura: hosts.map(|types| abilities::Aura {
            types,
            host: super::static_ability::enchant_host(&definition.abilities),
        }),
    };
    let bands = |ability: &ir::Ability| is_named_bands(ability, name);
    if !definition.abilities.iter().any(bands) {
        return abilities::lower(lowering, face, &definition.abilities);
    }
    let others = definition
        .abilities
        .iter()
        .filter(|ability| !bands(ability))
        .cloned()
        .gather::<Vec<_>>();
    let mut granted = abilities::lower(lowering, face, &others)?;
    // The declaration holds the whole rule, so it needs no node link.
    granted
        .abilities
        .push(crate::compiler_banding::source_bands_with_other());
    granted.sentence = true;
    Ok(granted)
}

fn is_named_bands(ability: &ir::Ability, bearer: &str) -> bool {
    let mut inner = ability;
    while let ir::Ability::WithPresentation { ability, .. } = inner {
        inner = ability;
    }
    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::BandsWithOthers,
        cost: None,
        amount: None,
        filter: Some(ir::ObjectFilter::AllOf(filters)),
    } = inner
    else {
        return false;
    };
    matches!(filters.as_slice(),
        [ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature), ir::ObjectFilter::Name(name)]
        | [ir::ObjectFilter::Name(name), ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)]
        if name == bearer && !name.is_empty())
}

/// A token the creating instruction describes.
fn defined(lowering: &mut Lowering, definition: &ir::TokenDefinition) -> Lowered<TokenSpec> {
    described(lowering, definition, None, None)
}

/// An Aura token that the creating instruction attaches. Only that
/// instruction gives a new Aura the host that it needs (rule 303.4i).
pub(super) fn defined_aura(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
    hosts: &[PermanentType],
) -> Lowered<TokenSpec> {
    described(lowering, definition, Some(hosts), None)
}

fn described(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
    hosts: Option<&[PermanentType]>,
    chosen_type: Option<&'static str>,
) -> Lowered<TokenSpec> {
    validate_characteristics(lowering, definition, chosen_type.is_some())?;
    let colors = lowering.each("colors", &definition.colors, vocabulary::color);
    let supertypes = lowering.each(
        "supertypes",
        &definition.supertypes,
        vocabulary::token_supertype,
    );
    let permanent_types = lowering.each("card_types", &definition.card_types, |lowering, kind| {
        vocabulary::permanent_type(kind)
            .ok_or_else(|| lowering.refuse("CardType", kind, NodeCapability::Lowering))
    });
    let subtypes = lowering.each("subtypes", &definition.subtypes, |lowering, kind| {
        if hosts.is_some() && matches!(kind, SubType::Aura) {
            Ok("Aura")
        } else {
            token_subtype(lowering, kind)
        }
    });
    let granted = defined_abilities(lowering, definition, hosts);
    let creature = definition
        .card_types
        .iter()
        .any(|kind| vocabulary::permanent_type(kind) == Some(PermanentType::Creature));
    let vehicle = definition
        .subtypes
        .iter()
        .any(|kind| matches!(kind, SubType::Vehicle));
    let power_toughness = lowering.field("power_toughness", |lowering| {
        // One input of the proposal carries one value.
        let capability = if definition.power_toughness.is_some() {
            NodeCapability::Engine("two values at the creation of a token")
        } else {
            NodeCapability::Slot("token power and toughness")
        };
        let size = match &definition.power_toughness {
            Some((power, toughness)) => {
                created::size(power, toughness).map(|size| (size.printed, size.given))
            }
            // Only a creature or a Vehicle needs the numbers (rules 208.3
            // and 301.7). A characteristic-defining ability of the token
            // gives a creature its own (rule 604.3).
            None => (!vehicle && (!creature || defines_size(definition)))
                .then_some(([0; 2], [false; 2])),
        };
        size.ok_or_else(|| {
            lowering.refuse("PowerToughness", &definition.power_toughness, capability)
        })
    });
    let (colors, supertypes, permanent_types, subtypes, granted, size) = (
        colors?,
        supertypes?,
        permanent_types?,
        subtypes?,
        granted?,
        power_toughness?,
    );
    let abilities::Granted {
        keywords,
        abilities,
        identities,
        sentence,
        links,
    } = granted;
    let ([power, toughness], size_at_creation) = size;
    // A noncreature token needs no other starting value only as an artifact,
    // enchantment, land or planeswalker. A planeswalker token has no loyalty
    // until an instruction puts counters on it (rule 306.5c). Only a Vehicle
    // has power and toughness there.
    let plain_noncreature = (definition.power_toughness.is_none() || vehicle)
        && !permanent_types.is_empty()
        && permanent_types.iter().all(|kind| {
            matches!(
                kind,
                PermanentType::Artifact
                    | PermanentType::Enchantment
                    | PermanentType::Land
                    | PermanentType::Planeswalker
            )
        });
    if !creature && !plain_noncreature {
        return Err(lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Slot("noncreature token"),
        ));
    }
    let mut subtypes = subtypes;
    subtypes.extend(chosen_type);
    let name = defined_name(lowering, definition, &subtypes)?;
    let token = TokenSpec {
        transform_into: None,
        entry_mode: TokenEntryMode::Standard,
        name,
        mana_cost: None,
        copy_target: false,
        colors: colors.into_iter().flatten().gather(),
        supertypes: supertypes.into_iter().map(str::to_owned).gather(),
        permanent_types,
        subtypes: subtypes.into_iter().map(str::to_owned).gather(),
        power,
        toughness,
        loyalty: None,
        keywords,
        abilities,
        abilities_as_sentence: sentence,
        ability_identities: identities,
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation,
    };
    for (ordinal, link) in links {
        lowering
            .token_links
            .insert(&token, ordinal, link)
            .map_err(|detail| {
                lowering.refuse("TokenDefinition", definition, NodeCapability::Slot(detail))
            })?;
    }
    Ok(token)
}

#[cfg(test)]
#[path = "tokens_copy_tests.rs"]
mod copy_tests;

#[cfg(test)]
#[path = "tokens_rules_tests.rs"]
mod rules_tests;

#[cfg(test)]
#[path = "tokens_embedded_tests.rs"]
mod embedded_tests;

/// One creation batch supplies the object identities to its scheduled
/// consumer (603.7). Both operations must use the same creation result.
pub(super) fn scheduled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    use super::bindings::{Extent, Resolution};
    use vizier_content_magic::token_lifecycle_program as lifecycle;
    use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};
    if scope.resolution == Resolution::Other
        || scope.extent != Extent::Whole
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || scope.scheduled.is_some()
    {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    tokens,
                    entry,
                },
            result,
        },
        ir::Instruction::Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [token] = tokens.as_slice() else {
        return None;
    };
    if entry.tapped
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        // A copy or a size from a value takes the ordinary creation and a
        // delayed ability that reads it.
        || !printed_definition(token)
    {
        return None;
    }
    let payload = if super::delayed::exile_created_at_end(delayed, result.0) {
        vizier_content_magic::captured_set_exile_program()
    } else if super::operation::sacrifices_created_at_end(delayed, result.0) {
        // Only the tokens that the controller still controls are sacrificed.
        vizier_content_magic::mobilize_program::sacrifice_program()
    } else {
        return None;
    };
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::End);
    let program = if let ir::Expr::Constant(n) = token.amount {
        lifecycle::fixed_batch(n, boundary)?
    } else if scope.resolution == Resolution::Activated
        && matches!(
            token.amount,
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Source,
                property: ir::Property::Power,
                information: ir::Information::CurrentOrLastKnown
            }
        )
    {
        lifecycle::source_power_batch(boundary)
    } else {
        return None;
    };
    Some(
        lowering
            .field("recipe", |lowering| {
                recipe(lowering, &token.words, &token.recipe)
            })
            .and_then(|definition| {
                scope.emitter.parameter(ValueType::Definition);
                scope.controller();
                scope.emitter.register(ValueType::Int);
                if matches!(token.amount, ir::Expr::ObjectProperty { .. }) {
                    scope.source_object().ok_or_else(|| {
                        lowering.refuse(
                            "Expr",
                            &token.amount,
                            NodeCapability::Engine(
                                "no record of the creation source of this token",
                            ),
                        )
                    })?;
                }
                scope.ability();
                if !scope.emitter.emit_sole_program(program) {
                    return Err(lowering.refuse(
                        "Program",
                        body,
                        NodeCapability::Binding("scheduled creation"),
                    ));
                }
                scope.tokens.push(definition);
                scope.scheduled = Some(Box::new(super::group::scheduled_part(
                    crate::TriggerStep::End,
                    payload,
                )));
                Ok(())
            }),
    )
}

fn defines_size(definition: &ir::TokenDefinition) -> bool {
    definition.abilities.iter().any(|ability| {
        let mut inner = ability;
        while let ir::Ability::WithPresentation { ability, .. } = inner {
            inner = ability;
        }
        matches!(inner, ir::Ability::Static { kind, affected, changes }
            if super::characteristic::power_toughness(kind, affected, changes).is_some())
    })
}

fn validate_characteristics(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
    linked: bool,
) -> Lowered<()> {
    // Only the linked creation supplies both a subtype-specific definition
    // and the color recorded by the source.
    if definition.chosen_color != linked || definition.chosen_creature_type != linked {
        return Err(lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Engine("characteristic of a token chosen before its creation"),
        ));
    }
    // A created token takes the abilities of its catalog definition only.
    if definition.abilities_of.is_some() {
        return Err(lowering.refuse(
            "TokenDefinition",
            definition,
            NodeCapability::Engine("token abilities read from objects at its creation"),
        ));
    }
    Ok(())
}

/// A token has the subtypes of its card types (rules 111.3 and 205.3b). An
/// Aura token also needs a host as it enters (rule 303.4f).
fn token_subtype(lowering: &mut Lowering, kind: &SubType) -> Lowered<&'static str> {
    if matches!(kind, SubType::Aura) {
        return Err(lowering.refuse(
            "SubType",
            kind,
            NodeCapability::Engine("host of an Aura token"),
        ));
    }
    vocabulary::permanent_subtype_name(kind)
        .ok_or_else(|| lowering.refuse("SubType", kind, vocabulary::unnamed_subtype(kind)))
}

fn defined_name(
    lowering: &mut Lowering,
    definition: &ir::TokenDefinition,
    subtypes: &[&str],
) -> Lowered<String> {
    let name = match &definition.name {
        ir::TokenName::FromSubtypes if subtypes.is_empty() => {
            return Err(lowering.refuse(
                "TokenDefinition",
                definition,
                NodeCapability::Slot("token name"),
            ));
        }
        // Rule 111.4: the subtypes followed by "Token".
        ir::TokenName::FromSubtypes => format!("{} Token", subtypes.join(" ")),
        ir::TokenName::Explicit(name) => name.clone(),
    };
    Ok(name)
}

/// A definition whose numbers are all printed.
fn printed_definition(token: &ir::TokenSpec) -> bool {
    token.definition().is_some_and(|definition| {
        definition
            .power_toughness
            .as_ref()
            .is_none_or(|(power, toughness)| {
                matches!(
                    (power, toughness),
                    (ir::Expr::Constant(_), ir::Expr::Constant(_))
                )
            })
    })
}
