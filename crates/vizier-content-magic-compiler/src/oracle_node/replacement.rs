//! Owner of `ir::Ability::Replacement` and `ir::Operation::CreateReplacement`.
//!
//! A replacement effect modifies an event as it happens and is not a
//! trigger (rules 614.1 and 614.12).
//!
//! The frame lowers a permanent's replacement of its own entry, which
//! applies as the permanent enters (rule 614.12): it enters tapped, with
//! counters, or after a choice. A condition reads the game before the
//! permanent enters, so "other" lands never counts the entering one. The
//! engine stores the ability's program in the catalog's replacement slot,
//! where the entry reads it.
//!
//! The body form lowers the effect that creates a damage prevention
//! (rule 615.1): a shield that prevents the next
//! damage dealt to a target (rule 615.7), and the prevention of all combat
//! damage.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{EntryPermanentCountBound, EntryPermanentThreshold, EntryTapException};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register,
    SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{NodeAbility, group, objects, players, vocabulary};
use crate::{EntryValueKind, PermanentType};

/// Whether a rule about damage covers each damage of a recipient. "If damage
/// would be dealt to this creature" is one event for the damage that all
/// sources deal to it together (rules 615.1 and 616.1); a rule that also names
/// a source has one event for each source.
pub(super) fn covers_each_damage(grouping: &ir::DamageGrouping) -> bool {
    match grouping {
        ir::DamageGrouping::SourceRecipient | ir::DamageGrouping::Recipient => true,
        ir::DamageGrouping::Source
        | ir::DamageGrouping::Batch
        | ir::DamageGrouping::SourceController => false,
    }
}

mod action;
mod battlefield;
mod battlefield_entry;
mod count;
pub(super) use count::{FirstGuard, first_tokens};
mod counter_choice;
mod damage_rule;
mod damaged_this_way;
mod departure;
mod discard;
mod draw_payment;
mod draw_rule;
mod entry_condition;
pub(super) use entry_condition::reads_cast_record;
mod entry_action;
mod entry_copy;
mod entry_copy_changes;
mod entry_hand_look;
mod entry_program;
mod entry_result;
mod entry_selection;
mod escape;
mod gain_rule;
pub(super) use escape::as_it_escapes;
mod event_body;
mod gaps;
mod kicked_entry;
mod mana;
mod object;
mod player;
mod prevention;
mod redirection;
mod zone;
mod zone_created;
pub(super) use zone_created::offered_destination;

use redirection::{attached_redirection, creature_redirection, source_redirection};

const TYPE: &str = "Ability";

/// A permanent's replacement of its own entry and the program the engine
/// runs as the permanent enters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeReplacement {
    pub program: Program,
    /// Register any keyword the entering permanent gets from its counters.
    pub counter_keyword: Option<crate::GrantedKeyword>,
    /// Bind this count operand when the catalog assigns subtype IDs.
    pub entry_subtype: Option<String>,
    /// The definition that holds the listed exceptions of an entry copy.
    pub tokens: Vec<crate::TokenSpec>,
}

fn is_reveal_and_shuffle_source(body: &ir::Program) -> bool {
    let reveal = |instruction: &ir::Instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Reveal {
                    objects: ir::ObjectSet::One(
                        ir::ObjectRef::Source | ir::ObjectRef::EventSubject
                    ),
                    ..
                },
                ..
            }
        )
    };
    let to_library = |instruction: &ir::Instruction| {
        matches!(
            modification(instruction),
            Some(ir::EventChange::SetDestination(
                ir::Destination::OwnersLibraryShuffled
            ))
        )
    };
    match body.instructions.as_slice() {
        [only] => to_library(only),
        [first, second] => reveal(first) && to_library(second),
        _ => false,
    }
}

/// A condition around one replacement of the source's own entry. Each fixed
/// counter addition uses the existing conditional-entry and counter owners.
/// Other branches and event modifications remain with their ordinary owners.
pub(super) fn conditional_own_entry(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &[ir::Ability],
    otherwise: &[ir::Ability],
) -> Option<Lowered<NodeAbility>> {
    if !otherwise.is_empty() {
        return None;
    }
    let [
        ir::Ability::Replacement {
            active: ir::ReplacementActive::SourceEntering,
            event:
                ir::ReplacementEvent::Enter {
                    objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                },
            body,
        },
    ] = then
    else {
        return None;
    };
    if body.instructions.is_empty()
        || !body.instructions.iter().all(|instruction| {
            matches!(
                modification(instruction),
                Some(ir::EventChange::AddCounters {
                    amount: ir::Expr::Constant(amount), ..
                }) if u32::try_from(*amount).is_ok_and(|amount| amount > 0)
            )
        })
    {
        return None;
    }
    let empty = ir::Program {
        instructions: Vec::new(),
    };
    Some(lowering.field("then", |lowering| {
        lowering.field("body", |lowering| {
            entry_condition::lower(lowering, condition, body, &empty)
        })
    }))
}

/// Lower a replacement ability.
pub fn lower_replacement(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    let ir::Ability::Replacement {
        active,
        event,
        body,
    } = ability
    else {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Lowering));
    };
    if matches!(active, ir::ReplacementActive::Battlefield)
        && let ir::ReplacementEvent::FirstEachTurn(first) = event
        && matches!(first.as_ref(), ir::ReplacementEvent::Tokens { .. })
    {
        return count::first_tokens(lowering, first, body, FirstGuard::Always);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && zone::dies_or_card_from_elsewhere(event).is_some()
    {
        return zone::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && matches!(
            event,
            ir::ReplacementEvent::Counters { .. }
                | ir::ReplacementEvent::Tokens { .. }
                | ir::ReplacementEvent::Caused { .. }
                | ir::ReplacementEvent::Player {
                    event: ir::ReplacedPlayerEvent::Mill
                        | ir::ReplacedPlayerEvent::Proliferate
                        | ir::ReplacedPlayerEvent::Scry
                        | ir::ReplacedPlayerEvent::GetEnergy
                        | ir::ReplacedPlayerEvent::LoseLife,
                    ..
                }
        )
    {
        return count::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && let ir::ReplacementEvent::EachPoint(point) = event
    {
        return point_damage(lowering, point, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && (matches!(
            event,
            ir::ReplacementEvent::Damage(_) | ir::ReplacementEvent::Either(_)
        ) || matches!(event, ir::ReplacementEvent::Measured { event, .. }
            if matches!(event.as_ref(), ir::ReplacementEvent::Damage(_))))
    {
        return battlefield::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && matches!(event, ir::ReplacementEvent::Object { .. })
    {
        return object::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && matches!(event, ir::ReplacementEvent::Player { .. })
    {
        return player::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && let ir::ReplacementEvent::FirstEachTurn(first) = event
        && let ir::ReplacementEvent::Player {
            event: kind,
            players: recipients,
        } = first.as_ref()
        && matches!(kind, ir::ReplacedPlayerEvent::DrawExceptFirstInDrawStep)
        && lowering.battlefield_only()
    {
        return draw_rule::lower(lowering, first, *kind, recipients, body, true);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && matches!(event, ir::ReplacementEvent::Discard { .. })
    {
        return discard::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && matches!(event, ir::ReplacementEvent::ProduceMana { .. })
    {
        return mana::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && matches!(event, ir::ReplacementEvent::ZoneChange { .. })
    {
        return zone::lower(lowering, event, body);
    }
    if matches!(active, ir::ReplacementActive::Everywhere)
        && matches!(event, ir::ReplacementEvent::Discard { .. })
    {
        return discard::own_card_enters(lowering, event, body);
    }
    // A self-replacement on the back face of a disturbed card applies
    // from every zone, including the stack (rules 113.6 and 614.1).
    if matches!(active, ir::ReplacementActive::Everywhere)
        && matches!(
            event,
            ir::ReplacementEvent::ZoneChange {
                from: None,
                to: ir::EventZone::Graveyard,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            }
        )
    {
        if let [instruction] = body.instructions.as_slice()
            && matches!(
                modification(instruction),
                Some(ir::EventChange::SetDestination(ir::Destination::Exile))
            )
        {
            return Ok(NodeAbility::Static(super::NodeStatic {
                contribution: None,
                effects: Vec::new(),
                zones: Some(vec![crate::AbilityZone::Any]),
                program: crate::compiler_graveyard_exile::source(),
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            }));
        }
        if is_reveal_and_shuffle_source(body) {
            return Ok(NodeAbility::Static(super::NodeStatic {
                contribution: None,
                effects: Vec::new(),
                zones: Some(vec![crate::AbilityZone::Any]),
                program: super::mechanic_cast::restriction(
                    vizier_rules::RestrictionKind::SourceToLibraryShuffled,
                    &[],
                ),
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            }));
        }
    }
    if matches!(active, ir::ReplacementActive::Battlefield)
        && let ir::ReplacementEvent::Enter { objects } = event
    {
        return battlefield_entry::lower(lowering, objects, body);
    }
    if matches!(active, ir::ReplacementActive::SourceEntering)
        && let ir::ReplacementEvent::Enter { objects } = event
        && escape::own_entry(objects)
    {
        return lowering.field("body", |lowering| escape::entry(lowering, body));
    }
    // The permanent's own entry applies while it is not yet on the
    // battlefield (rule 614.12). A replacement that works on the
    // battlefield or everywhere changes another event.
    let active = match active {
        ir::ReplacementActive::SourceEntering => Ok(()),
        ir::ReplacementActive::Battlefield | ir::ReplacementActive::Everywhere => Err(lowering
            .field("active", |lowering| {
                lowering.refuse("ReplacementActive", active, gaps::event(event))
            })),
    };
    let own_entry = matches!(
        event,
        ir::ReplacementEvent::Enter {
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        }
    );
    let event = if own_entry {
        Ok(())
    } else {
        Err(lowering.field("event", |lowering| {
            lowering.refuse("ReplacementEvent", event, gaps::event(event))
        }))
    };
    // The body of another event's replacement modifies that event, which the
    // entry forms below cannot read.
    active?;
    event?;
    lowering.field("body", |lowering| {
        if let Some(facts) = super::body::entry_exile_facts(body)
            && let Some(replacement) = entry_exile_replacement(&facts)
        {
            return Ok(NodeAbility::Replacement(replacement));
        }
        entry_body(lowering, body)
    })
}

/// The runtime action selects up to cast X creature cards from the controller's
/// graveyard, exiles them, and only enters when all X were moved. It offers
/// the encoded counter choices once for each successfully exiled creature.
fn entry_exile_replacement(facts: &[super::bindings::EntryExileFact]) -> Option<NodeReplacement> {
    use super::bindings::EntryExileFact as Fact;
    let [
        Fact::SelectCreatureCards { result: selected },
        Fact::ExileSelection {
            selection,
            result: moved,
        },
        Fact::CompareExiledToCastX {
            result: tested,
            then,
            otherwise,
        },
    ] = facts
    else {
        return None;
    };
    let [
        Fact::EntryCounters {
            result: counted,
            kinds,
        },
    ] = then.as_slice()
    else {
        return None;
    };
    if selected != selection
        || selected == moved
        || moved != tested
        || moved != counted
        || otherwise.as_slice() != [Fact::OwnersGraveyard]
        || kinds.len() != 3
    {
        return None;
    }
    let options = crate::CounterKind::runtime_choice_tag(kinds)?;
    let incoming = Register::new(0, ValueType::Target);
    let x = Register::new(1, ValueType::Int);
    let choice = Register::new(2, ValueType::Int);
    Some(NodeReplacement {
        program: Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: vec![incoming, x],
            captures: Vec::new(),
            required_capabilities: [Capability::CoreAction(ActionKind::PutEntryCounters)].into(),
            operations: vec![
                Operation::ConstInt {
                    out: choice,
                    value: options,
                },
                Operation::ApplyAction {
                    kind: ActionKind::PutEntryCounters,
                    inputs: vec![incoming, choice, x],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        },
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

/// The static restriction consumes one independently read counter guard,
/// removal and prevention, and handles each damage point in event order.
fn point_damage(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no counter-backed prevention but of damage to the source"),
        )
    };
    if !lowering.battlefield_only()
        || !matches!(
            event,
            ir::ReplacementEvent::Damage(ir::DamageEvent {
                kind: ir::DamageKind::Any,
                source_kind: ir::ObjectKind::Any,
                sources: ir::ObjectFilter::Any,
                recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(
                    ir::ObjectRef::Source
                )),
                subject: ir::DamageSubject::Recipient,
                grouping: ir::DamageGrouping::SourceRecipient | ir::DamageGrouping::Recipient,
            })
        )
    {
        return Err(invalid(lowering));
    }
    let (counter, facts) = lowering
        .field("body", |lowering| {
            super::body::point_replacement_facts(lowering, body)
        })
        .ok_or_else(|| invalid(lowering))?;
    if facts.as_slice()
        != [
            super::bindings::PointReplacementFact::RemoveSourceCounter(counter),
            super::bindings::PointReplacementFact::PreventPoint,
        ]
    {
        return Err(invalid(lowering));
    }
    let program = super::mechanic_cast::restriction(
        vizier_rules::RestrictionKind::CounterBackedSelfPrevention,
        &[counter.runtime_tag()],
    );
    Ok(NodeAbility::Static(super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

/// Whether the filter names untapped Forests.
pub(super) fn takes_untapped_forests(filter: &ir::ObjectFilter) -> bool {
    entry_selection::untapped_forests(filter)
}

fn choice_operation(instruction: &ir::Instruction) -> Option<&ir::Operation> {
    if let ir::Instruction::Effect {
        operation: operation @ ir::Operation::ChooseValue { .. },
        ..
    } = instruction
    {
        Some(operation)
    } else {
        None
    }
}

/// "This enters under the control of an opponent of your choice." The player
/// who would control it chooses as it enters (rule 614.12a). The answer is the
/// controller of the entry and no value that the permanent records.
fn entry_controller(body: &ir::Program) -> Option<NodeReplacement> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    let Some(ir::EventChange::SetController(ir::PlayerRef::OneOf(players))) =
        modification(instruction)
    else {
        return None;
    };
    let ir::PlayerSet::OpponentsOf(player) = players.as_ref() else {
        return None;
    };
    if !matches!(player, ir::PlayerRef::AbilityController) {
        return None;
    }
    entry_choices(&[EntryValueKind::ControllingOpponent])
}

/// "As this creature enters, choose another creature you control."
fn entry_creature(body: &ir::Program) -> Option<NodeReplacement> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    if !chooses_other_creature(instruction) {
        return None;
    }
    entry_choices(&[EntryValueKind::OtherCreature])
}

/// Whether the instruction chooses one other creature of the controller.
fn chooses_other_creature(instruction: &ir::Instruction) -> bool {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return false;
    };
    let ir::Operation::ChooseObjects {
        player: PlayerRef::AbilityController,
        objects,
        count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
        constraints,
    } = operation
    else {
        return false;
    };
    if !constraints.is_empty() {
        return false;
    }
    let Some(Filter::AllOf(parts)) = objects.battlefield_filter() else {
        return false;
    };
    let [
        Filter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        Filter::Not(other),
    ] = parts.as_slice()
    else {
        return false;
    };
    matches!(other.as_ref(), Filter::SameObject(ObjectRef::Source))
}

/// The body of the source's entry replacement.
fn entry_body(lowering: &mut Lowering, body: &ir::Program) -> Lowered<NodeAbility> {
    if let Some(program) = entry_result::program(body) {
        return Ok(NodeAbility::Replacement(NodeReplacement {
            program,
            counter_keyword: None,
            entry_subtype: None,
            tokens: Vec::new(),
        }));
    }
    if entry_action::applies(body) {
        return entry_action::lower(lowering, body);
    }
    if let Some(program) = entry_controller(body) {
        return Ok(NodeAbility::Replacement(program));
    }
    if let Some(program) = entry_creature(body) {
        return Ok(NodeAbility::Replacement(program));
    }
    if entry_program::offers(body) {
        return entry_program::lower(lowering, body).map(NodeAbility::Replacement);
    }
    match body.instructions.as_slice() {
        [] => Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no entry program that runs an operation and reads its result"),
        )),
        [instruction] => lowering.at(
            super::context::PathStep::Field("instructions"),
            |lowering| {
                lowering.at(super::context::PathStep::Index(0), |lowering| {
                    entry_instruction(lowering, instruction)
                })
            },
        ),
        [..] => entry_instructions(lowering, body),
    }
}

/// Instructions that make no offer do not read one another, so each is its own
/// program of the one printed ability (rule 614.1c). The values chosen share
/// one program: the engine asks them in printed order and numbers each in its
/// own domain.
fn entry_instructions(lowering: &mut Lowering, body: &ir::Program) -> Lowered<NodeAbility> {
    // A condition can read a chosen value, which its own program cannot.
    let chooses = body
        .instructions
        .iter()
        .any(|instruction| choice_operation(instruction).is_some());
    let lowered = lowering.each(
        "instructions",
        &body.instructions,
        |lowering, instruction| {
            if chooses && entry_hand_look::is_one(instruction) {
                Ok((vec![EntryValueKind::LookedAtOpponent], None))
            } else if let Some(operation) = choice_operation(instruction) {
                let binding =
                    lowering.field("operation", |lowering| entry_choice(lowering, operation))?;
                Ok((chosen_kinds(binding), None))
            } else if modification(instruction).is_some()
                || (!chooses && conditional_changes(instruction))
            {
                entry_instruction(lowering, instruction).map(|effect| (Vec::new(), Some(effect)))
            } else {
                // A copy, a payment or a condition beside another instruction
                // can be read by it, which separate programs cannot express.
                Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Engine(
                        "no entry program that runs an operation and reads its result",
                    ),
                ))
            }
        },
    )?;
    let mut choices = Vec::new();
    let mut parts = Vec::new();
    let mut first_choice = None;
    for (kinds, effect) in lowered {
        if effect.is_none() {
            first_choice.get_or_insert(parts.len());
        }
        choices.extend(kinds);
        parts.extend(effect.map(|effect| group::part(effect, group::PartRole::Printed)));
    }
    if let Some(position) = first_choice {
        let program = entry_choices(&choices).ok_or_else(|| {
            lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("no single entry question for these values"),
            )
        })?;
        let part = group::part(NodeAbility::Replacement(program), group::PartRole::Printed);
        parts.insert(position, part);
    }
    if parts.len() == 1 {
        return Ok(parts.remove(0).ability);
    }
    // A tap and then a choice can be printed as two sentences of one line. The
    // printed address counts both, so the line is bound to its two clauses.
    if let [tap, second] = body.instructions.as_slice()
        && matches!(modification(tap), Some(ir::EventChange::SetTapped(true)))
        && choice_operation(second).is_some()
    {
        return Ok(NodeAbility::Group(Box::new(group::NodeGroup {
            kind: group::GroupKind::EntryClauses,
            keyword: "",
            listed: false,
            declaration: None,
            parts,
            catalog: None,
        })));
    }
    Ok(group::printed_parts(parts))
}

/// A condition around nothing but entry changes.
fn conditional_changes(instruction: &ir::Instruction) -> bool {
    matches!(instruction, ir::Instruction::If { then, otherwise, .. }
        if entry_condition::only_changes(then, otherwise))
}

/// The values one choice instruction records, in order.
fn chosen_kinds(binding: EntryChoice) -> Vec<EntryValueKind> {
    match binding {
        EntryChoice::Single(kind) => vec![kind],
        EntryChoice::LandPair => vec![EntryValueKind::BasicLandType; 2],
        EntryChoice::ColorPair => vec![EntryValueKind::Color; 2],
        EntryChoice::ColorAndOpponent => vec![EntryValueKind::Color, EntryValueKind::Opponent],
        EntryChoice::CreatureTypeAndColor => {
            vec![EntryValueKind::CreatureType, EntryValueKind::Color]
        }
    }
}

/// The change a plain instruction makes to the entering event.
fn modification(instruction: &ir::Instruction) -> Option<&ir::EventChange> {
    if let ir::Instruction::Effect {
        operation: ir::Operation::ModifyEvent { change },
        ..
    } = instruction
    {
        Some(change)
    } else {
        None
    }
}

fn entry_instruction(
    lowering: &mut Lowering,
    instruction: &ir::Instruction,
) -> Lowered<NodeAbility> {
    if let ir::Instruction::Optional { decider, body } = instruction {
        return entry_copy::lower(lowering, instruction, decider, body);
    }
    if let ir::Instruction::Effect { operation, .. } = instruction
        && super::operation::entry_controller_life_loss(operation)
    {
        return Ok(NodeAbility::Replacement(NodeReplacement {
            program: crate::player_life::lose_current_total_on_entry(),
            counter_keyword: None,
            entry_subtype: None,
            tokens: Vec::new(),
        }));
    }
    if let Some(copy) = entry_copy::conditional(lowering, instruction) {
        return copy;
    }
    if let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
        && otherwise.instructions.is_empty()
        && (kicked(condition) || kicked_entry::names_cost(condition))
    {
        return lowering.field("condition", |lowering| {
            if entry_action::applies(then) {
                return entry_action::conditional(lowering, condition, then);
            }
            kicked_entry::lower(lowering, condition, then)
        });
    }
    if let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
        && entry_condition::only_changes(then, otherwise)
        && !kicked(condition)
    {
        // The fixed exceptions first; any other condition is a program.
        if let Some(fixed) = lowering.trial(|lowering| entry_modification(lowering, instruction)) {
            return Ok(NodeAbility::Replacement(fixed));
        }
        return lowering.field("condition", |lowering| {
            entry_condition::lower(lowering, condition, then, otherwise)
        });
    }
    entry_modification(lowering, instruction).map(NodeAbility::Replacement)
}

/// "If this creature was kicked": the cast record answers it, not a game state.
fn kicked(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Kicked),
        }
    )
}

fn entry_modification(
    lowering: &mut Lowering,
    instruction: &ir::Instruction,
) -> Lowered<NodeReplacement> {
    match instruction {
        ir::Instruction::Effect {
            operation:
                ir::Operation::PayRepeatedly {
                    player,
                    cost,
                    at_most,
                },
            ..
        } => {
            let maximum = super::entry_counts::life_payment_limit(at_most);
            if matches!(player, ir::PlayerRef::AbilityController)
                && matches!(
                    cost.parts.as_slice(),
                    [ir::CostPart::Life(ir::Expr::Constant(1))]
                )
                && let Some(maximum) = maximum
            {
                return Ok(NodeReplacement {
                    program: crate::compiler_stored_integer::lower_entry_life_payment(0, maximum),
                    counter_keyword: None,
                    entry_subtype: None,
                    tokens: Vec::new(),
                });
            }
            Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("no entry offer but a fixed life payment"),
            ))
        }
        ir::Instruction::Effect {
            operation: ir::Operation::ModifyEvent { change },
            ..
        } => lowering.field("operation", |lowering| entry_change(lowering, change)),
        // "Pay any amount of life" is bounded by the life total alone
        // (rule 119.4). The amount paid is recorded on the permanent.
        ir::Instruction::Effect {
            operation:
                ir::Operation::PayAnyAmount {
                    actor,
                    resource: ir::PaidResource::Life,
                },
            ..
        } if players::is_controller(actor) => Ok(NodeReplacement {
            program: crate::compiler_stored_integer::lower_entry_life_total_payment(0),
            counter_keyword: None,
            entry_subtype: None,
            tokens: Vec::new(),
        }),
        ir::Instruction::Effect {
            operation: operation @ ir::Operation::ChooseValue { .. },
            ..
        } => {
            if lowering.origin == super::context::AbilityOrigin::Printed
                && let ir::Operation::ChooseValue {
                    choosers,
                    kind,
                    terms,
                } = operation
                && let Some((minimum, maximum)) =
                    super::chosen::number_range(choosers, *kind, terms)
                && let Some(program) =
                    crate::compiler_stored_integer::lower_entry(0, minimum, maximum)
            {
                lowering.stored_number.entry = true;
                return Ok(NodeReplacement {
                    program,
                    counter_keyword: None,
                    entry_subtype: None,
                    tokens: Vec::new(),
                });
            }
            let binding =
                lowering.field("operation", |lowering| entry_choice(lowering, operation))?;
            entry_choices(&chosen_kinds(binding)).ok_or_else(|| {
                lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Engine("no entry question for these values together"),
                )
            })
        }
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        } => lowering.field("condition", |lowering| {
            // Day is initialized only while this permanent enters an
            // undesignated game (rules 614.12 and 731.1).
            if matches!(condition, ir::Condition::ItsNeitherDayNorNight)
                && otherwise.instructions.is_empty()
                && let [
                    ir::Instruction::Effect {
                        operation: ir::Operation::Keyword { action, actor },
                        ..
                    },
                ] = then.instructions.as_slice()
                && let Some(program) = super::keyword_action::initialize_day(action, actor)
            {
                return Ok(NodeReplacement {
                    program,
                    counter_keyword: None,
                    entry_subtype: None,
                    tokens: Vec::new(),
                });
            }
            if let Some(result) = death_history_counters(lowering, condition, then, otherwise) {
                result
            } else if let Some(result) =
                guarded_entry_counters(lowering, condition, then, otherwise)
            {
                result
            } else {
                conditional_tapped(lowering, instruction, condition, then, otherwise)
            }
        }),
        ir::Instruction::Effect { operation, .. } => {
            Err(lowering.refuse("Instruction", instruction, gaps::entry_operation(operation)))
        }
        ir::Instruction::Optional { .. }
        | ir::Instruction::Group(..)
        | ir::Instruction::Repeatable(..)
        | ir::Instruction::ForEachPlayer { .. }
        | ir::Instruction::ChooseOne { .. }
        | ir::Instruction::RepeatableWithLimit { .. }
        | ir::Instruction::ForEachObject { .. }
        | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        | ir::Instruction::ForEachPlayerInChosenOrder { .. } => Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("instruction of this kind that a permanent does as it enters"),
        )),
    }
}

/// These guards use the entry slot's incoming object and casting predecessor.
/// The catalog currently admits their fixed-counter branch only.
fn guarded_entry_counters(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<NodeReplacement>> {
    let guard = entry_guard(condition)?;
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let [instruction] = then.instructions.as_slice() else {
        return None;
    };
    let change @ ir::EventChange::AddCounters {
        amount: ir::Expr::Constant(count),
        ..
    } = modification(instruction)?
    else {
        return None;
    };
    if u32::try_from(*count).is_err() {
        return None;
    }
    Some(entry_change(lowering, change).map(|mut entry| {
        let incoming = entry.program.parameters[0];
        entry.program.operations.pop();
        let inner = std::mem::take(&mut entry.program.operations);
        entry
            .program
            .required_capabilities
            .insert(Capability::StateQuery);
        let player = Register::new(3, ValueType::Player);
        let a = Register::new(4, ValueType::Int);
        let b = Register::new(5, ValueType::Int);
        let c = Register::new(6, ValueType::Int);
        let holds = Register::new(7, ValueType::Bool);
        let mut ops = match guard {
            EntryGuard::Departure => vec![
                Operation::Query {
                    out: player,
                    kind: QueryKind::TargetController,
                    inputs: vec![incoming],
                },
                Operation::Query {
                    out: holds,
                    kind: QueryKind::PlayerPermanentLeftBattlefieldThisTurn,
                    inputs: vec![player],
                },
            ],
            EntryGuard::Mana(color, minimum) => vec![
                Operation::ConstInt {
                    out: a,
                    value: i64::from(color.map_or(0, crate::ManaColor::runtime_bit)),
                },
                Operation::Query {
                    out: b,
                    kind: QueryKind::SpellManaSpent,
                    inputs: vec![a],
                },
                Operation::ConstInt {
                    out: c,
                    value: i64::from(minimum),
                },
                Operation::CompareInt {
                    out: holds,
                    left: b,
                    right: c,
                    comparison: IntegerComparison::GreaterThanOrEqual,
                },
            ],
            EntryGuard::CreaturePower(threshold) => vec![
                Operation::Query {
                    out: player,
                    kind: QueryKind::TargetController,
                    inputs: vec![incoming],
                },
                Operation::ConstInt {
                    out: a,
                    value: threshold,
                },
                Operation::Query {
                    out: b,
                    kind: QueryKind::ControlledCreaturesPowerAtLeastCount,
                    inputs: vec![player, a],
                },
                Operation::ConstInt { out: c, value: 0 },
                Operation::CompareInt {
                    out: holds,
                    left: b,
                    right: c,
                    comparison: IntegerComparison::GreaterThan,
                },
            ],
        };
        ops.push(Operation::If {
            condition: holds,
            then_operations: inner,
            else_operations: Vec::new(),
        });
        ops.push(Operation::Return);
        entry.program.operations = ops;
        entry
    }))
}

enum EntryGuard {
    Departure,
    Mana(Option<crate::ManaColor>, u32),
    CreaturePower(i64),
}

fn entry_guard(condition: &ir::Condition) -> Option<EntryGuard> {
    if let Some((color, minimum)) = super::spent_mana::mana_spent_at_least(condition) {
        return Some(EntryGuard::Mana(color, minimum));
    }
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    if matches!(left, ir::Expr::EventHistory { event, window: ir::HistoryWindow::ThisTurn, measure: ir::HistoryMeasure::Occurrences }
        if matches!(event.as_ref(), ir::EventSpec::Object { event: ir::ObjectEvent::LeavesBattlefield,
            objects: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))) }
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject)))
    {
        return Some(EntryGuard::Departure);
    }
    let ir::Expr::CountObjects(objects) = left else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Battlefield,
            },
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let ([
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test,
        },
    ]
    | [
        ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test,
        },
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
    ]) = filters.as_slice()
    else {
        return None;
    };
    let ir::NumberTest::Compare {
        comparison: ir::Comparison::GreaterOrEqual,
        value: ir::Expr::Constant(threshold),
    } = test
    else {
        return None;
    };
    Some(EntryGuard::CreaturePower(*threshold))
}

/// A creature that died this turn causes the incoming permanent to get counters.
fn death_history_counters(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Option<Lowered<NodeReplacement>> {
    if !otherwise.instructions.is_empty()
        || !matches!(condition, ir::Condition::Compare {
            left,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
        } if super::values::creature_deaths(left))
    {
        return None;
    }
    let [instruction] = then.instructions.as_slice() else {
        return None;
    };
    let ir::EventChange::AddCounters {
        kind,
        amount: ir::Expr::Constant(amount),
    } = modification(instruction)?
    else {
        return None;
    };
    if u32::try_from(*amount).is_err() {
        return None;
    }
    Some(
        vocabulary::counter_kind(lowering, kind).map(|counter| NodeReplacement {
            program: crate::compiler_morbid::guard_entry(entry_counters(counter, Some(*amount))),
            counter_keyword: crate::GrantedKeyword::from_counter(counter),
            entry_subtype: None,
            tokens: Vec::new(),
        }),
    )
}

/// A modification of the entering event that holds no condition.
fn entry_change(lowering: &mut Lowering, change: &ir::EventChange) -> Lowered<NodeReplacement> {
    match change {
        ir::EventChange::Entry(ir::BattlefieldState::ChooseChanges(options)) => {
            entry_profiles(lowering, options, change)
        }
        ir::EventChange::Entry(offered @ ir::BattlefieldState::CountersOfChoice { .. }) => {
            counter_choice::lower(lowering, change, offered)
        }
        ir::EventChange::Entry(ir::BattlefieldState::Prepared) => Ok(NodeReplacement {
            program: crate::compiler_prepare::lower_source(ProgramKind::Replacement),
            counter_keyword: None,
            entry_subtype: None,
            tokens: Vec::new(),
        }),
        ir::EventChange::SetTapped(true) => Ok(NodeReplacement {
            program: enters_tapped(),
            counter_keyword: None,
            entry_subtype: None,
            tokens: Vec::new(),
        }),
        ir::EventChange::AddCounters { kind, amount } => {
            let counter = vocabulary::counter_kind(lowering, kind)?;
            // The counters are placed as the permanent enters (rule
            // 614.1c), so the program names the entering object.
            if let ir::Expr::Constant(count) = amount
                && u32::try_from(*count).is_ok()
            {
                Ok(NodeReplacement {
                    program: entry_counters(counter, Some(*count)),
                    counter_keyword: crate::GrantedKeyword::from_counter(counter),
                    entry_subtype: None,
                    tokens: Vec::new(),
                })
            } else if super::spent_mana::distinct_cast_colors(amount) {
                Ok(NodeReplacement {
                    program: entry_color_counters(counter),
                    counter_keyword: crate::GrantedKeyword::from_counter(counter),
                    entry_subtype: None,
                    tokens: Vec::new(),
                })
            } else if let ir::Expr::CastX(ir::ObjectRef::Source) = amount {
                // X is the value chosen as the permanent is cast.
                Ok(NodeReplacement {
                    program: entry_counters(counter, None),
                    counter_keyword: crate::GrantedKeyword::from_counter(counter),
                    entry_subtype: None,
                    tokens: Vec::new(),
                })
            } else {
                lowering.field("amount", |lowering| {
                    super::entry_counts::lower(lowering, counter, amount)
                })
            }
        }
        ir::EventChange::SetTapped(false)
        | ir::EventChange::SetController(..)
        | ir::EventChange::PreventDamage(..)
        | ir::EventChange::Cancel
        | ir::EventChange::SetAmount(..)
        | ir::EventChange::RedirectDamage { .. }
        | ir::EventChange::SetDestination(..)
        | ir::EventChange::Entry(..)
        | ir::EventChange::AddMana(..)
        | ir::EventChange::ReplaceMana { .. }
        | ir::EventChange::ReplaceTokens { .. }
        | ir::EventChange::RollExtraDie(..)
        | ir::EventChange::SearchTop(..)
        | ir::EventChange::Repeats(..)
        | ir::EventChange::AddCopy { .. }
        | ir::EventChange::FlipExtraCoin
        | ir::EventChange::DamageAsInfect
        | ir::EventChange::IgnoreCounters(..)
        | ir::EventChange::Then(..)
        | ir::EventChange::ExchangeDieResult { .. }
        | ir::EventChange::LeaveLoyalty(..)
        | ir::EventChange::ReplaceManaChoices(..)
        | ir::EventChange::SetShuffledLibraryDestination(..)
        | ir::EventChange::PhysicalEntry { .. } => {
            Err(lowering.refuse("EventChange", change, gaps::entry_change(change)))
        }
    }
}

/// Each copiable change contributes one operand to the bounded entry action.
/// The action adds no card type, so each option must name exactly the card
/// types of the face.
fn entry_profiles(
    lowering: &mut Lowering,
    options: &[Vec<ir::Change>],
    change: &ir::EventChange,
) -> Lowered<NodeReplacement> {
    // The deployed action retains the entrant's copiable card types; it
    // has no operands for adding them.
    let refusal = |lowering: &mut Lowering| {
        lowering.refuse(
            "EventChange",
            change,
            NodeCapability::Engine("no entry change that adds a card type the face lacks"),
        )
    };
    if lowering.origin != super::context::AbilityOrigin::Printed {
        return Err(refusal(lowering));
    }
    let Some(face_types) = lowering
        .printed_face
        .as_ref()
        .map(|face| face.card_types.clone())
    else {
        return Err(refusal(lowering));
    };
    if !options
        .iter()
        .all(|option| adds_exactly(option, &face_types))
    {
        return Err(refusal(lowering));
    }
    let profiles = options
        .iter()
        .map(|option| entry_profile(lowering, option))
        .collect::<Option<Vec<_>>>();
    let program = profiles
        .as_deref()
        .and_then(crate::compiler_entry_choice::enters_choose_characteristics_program)
        .filter(|program| {
            matches!(
                vizier_content_magic::decode_entry_characteristics(program),
                Ok(Some(_))
            )
        })
        .ok_or_else(|| {
            lowering.refuse(
                "EventChange",
                change,
                NodeCapability::Engine("no entry choice between these characteristics"),
            )
        })?;
    Ok(NodeReplacement {
        program,
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

fn entry_profile(
    lowering: &mut Lowering,
    changes: &[ir::Change],
) -> Option<crate::EntryCharacteristicsOptionSpec> {
    let (mut stats, mut subtype) = (None, None);
    let mut keywords = Vec::new();
    for change in changes {
        let ir::Change::Copiable(parts) = change else {
            return None;
        };
        for part in parts {
            if let ir::Change::AddCardType(_) = part {
                // `adds_exactly` compares these with the face.
            } else if let ir::Change::SetBasePowerToughness {
                power: Some(ir::Expr::Constant(power)),
                toughness: Some(ir::Expr::Constant(toughness)),
            } = part
            {
                if stats.replace((*power, *toughness)).is_some() {
                    return None;
                }
            } else if let ir::Change::Subtypes(ir::SubtypeEdit::Add(types)) = part {
                let [ty] = types.as_slice() else { return None };
                let name = vocabulary::creature_type_name(ty)?;
                if subtype.replace(name.to_owned()).is_some() {
                    return None;
                }
            } else if let ir::Change::GrantKeyword(keyword) = part {
                let keyword = super::keyword::marker(lowering, keyword).ok()?;
                if keywords.contains(&keyword) {
                    return None;
                }
                keywords.push(keyword);
            } else {
                return None;
            }
        }
    }
    let (power, toughness) = stats?;
    Some(crate::EntryCharacteristicsOptionSpec {
        power,
        toughness,
        add_subtype: subtype,
        keywords,
    })
}

/// Whether the card types that an option adds are those of the face, each
/// one time, with "creature" among them.
fn adds_exactly(
    changes: &[ir::Change],
    face_types: &[oracle_ir_grammar::model::mtg_types::CardType],
) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let added = changes
        .iter()
        .filter_map(|change| {
            if let ir::Change::Copiable(parts) = change {
                Some(parts)
            } else {
                None
            }
        })
        .flatten()
        .filter_map(|part| {
            if let ir::Change::AddCardType(kind) = part {
                Some(kind)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    added.len() == face_types.len()
        && face_types.iter().all(|kind| {
            added
                .iter()
                .any(|other| std::mem::discriminant(*other) == std::mem::discriminant(kind))
        })
        && added.iter().any(|kind| matches!(kind, CardType::Creature))
}

/// The program of "enters tapped": the entering object becomes tapped.
fn enters_tapped() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let tapped = Register::new(1, ValueType::Bool);
    let mut operations = vec![Operation::ConstBool {
        out: tapped,
        value: true,
    }];
    operations.extend(set_tapped(incoming, tapped));
    operations.push(Operation::Return);
    replacement(
        vec![incoming],
        &[Capability::CoreAction(ActionKind::SetObjectTapped)],
        operations,
    )
}

fn set_tapped(incoming: Register, tapped: Register) -> [Operation; 1] {
    [Operation::ApplyAction {
        kind: ActionKind::SetObjectTapped,
        inputs: vec![incoming, tapped],
        continuation_slot: None,
        item_bound: 1,
    }]
}

fn replacement(
    parameters: Vec<Register>,
    capabilities: &[Capability],
    operations: Vec<Operation>,
) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities.iter().copied().collect(),
        operations,
    }
}

/// The program of "enters with counters": a fixed count, or the X chosen
/// as the permanent was cast.
pub(super) fn entry_counters(counter: crate::CounterKind, fixed: Option<i64>) -> Program {
    counted_entry(counter, fixed.map_or(EntryAmount::X, EntryAmount::Fixed))
}

pub(super) fn entry_color_counters(counter: crate::CounterKind) -> Program {
    counted_entry(counter, EntryAmount::ManaColors)
}

#[derive(Clone, Copy)]
enum EntryAmount {
    Fixed(i64),
    X,
    ManaColors,
}

fn counted_entry(counter: crate::CounterKind, amount: EntryAmount) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let (parameters, kind, count) = if matches!(amount, EntryAmount::X) {
        let chosen = Register::new(1, ValueType::Int);
        (
            vec![incoming, chosen],
            Register::new(2, ValueType::Int),
            chosen,
        )
    } else {
        (
            vec![incoming],
            Register::new(1, ValueType::Int),
            Register::new(2, ValueType::Int),
        )
    };
    let mut operations = vec![Operation::ConstInt {
        out: kind,
        value: counter.runtime_tag(),
    }];
    let mut capabilities = vec![Capability::CoreAction(ActionKind::PutEntryCounters)];
    match amount {
        EntryAmount::Fixed(value) => operations.push(Operation::ConstInt { out: count, value }),
        EntryAmount::X => {}
        EntryAmount::ManaColors => {
            capabilities.push(Capability::StateQuery);
            operations.push(Operation::Query {
                out: count,
                kind: QueryKind::SpellManaColorsSpent,
                inputs: Vec::new(),
            });
        }
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs: vec![incoming, kind, count],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    replacement(parameters, &capabilities, operations)
}

/// "Enters tapped unless" a condition holds as the permanent enters, or
/// "if" a condition holds, which is its negation. The condition reads the
/// game before the permanent enters (rule 614.12).
fn conditional_tapped(
    lowering: &mut Lowering,
    instruction: &ir::Instruction,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<NodeReplacement> {
    let taps = matches!(
        then.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::ModifyEvent {
                change: ir::EventChange::SetTapped(true)
            },
            ..
        }]
    );
    if !taps || !otherwise.instructions.is_empty() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no conditional entry change but counters or tapping"),
        ));
    }
    let (inner, negated) = if let ir::Condition::Not(inner) = condition {
        (inner.as_ref(), true)
    } else {
        (condition, false)
    };
    let unless = exception(lowering, condition, inner, negated)?;
    let program = match unless {
        EntryTapException::AnyPlayerLifeAtMost(threshold) => enters_tapped_unless_life(threshold),
        EntryTapException::OpponentsAtLeast(minimum) => {
            vizier_content_magic::enters_tapped_unless_opponents_program(minimum)
        }
        EntryTapException::ControlledPermanentThreshold(threshold) => {
            vizier_content_magic::enters_tapped_unless_permanents_program(threshold)
        }
    };
    Ok(NodeReplacement {
        program,
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

/// The condition under which the permanent does not enter tapped.
fn exception(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    inner: &ir::Condition,
    negated: bool,
) -> Lowered<EntryTapException> {
    if let ir::Condition::Compare {
        left: ir::Expr::CountPlayers(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(minimum),
            },
    } = inner
        && negated
        && let Some(minimum) = u16::try_from(*minimum).ok().filter(|minimum| *minimum > 0)
    {
        return Ok(EntryTapException::OpponentsAtLeast(minimum));
    }
    if let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test: ir::NumberTest::Compare { comparison, value },
    } = inner
    {
        let bound = threshold_bound(comparison, value, negated);
        if let Some(bound) = bound
            && let Some(threshold) = controlled_set(objects, bound)
        {
            return Ok(EntryTapException::ControlledPermanentThreshold(threshold));
        }
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("no entry condition on this count"),
        ));
    }
    if negated
        && let ir::Condition::ExistsPlayer {
            players: ir::PlayerSet::All,
            binding,
            condition: life,
        } = inner
        && let ir::Condition::Compare {
            left:
                ir::Expr::PlayerNumber {
                    player: ir::PlayerRef::Bound(player),
                    number: ir::PlayerNumber::Life,
                },
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::LessOrEqual,
                    value: ir::Expr::Constant(threshold),
                },
        } = life.as_ref()
        && player.0 == binding.0
    {
        return Ok(EntryTapException::AnyPlayerLifeAtMost(*threshold));
    }
    Err(lowering.refuse(
        "Condition",
        condition,
        NodeCapability::Engine("no entry condition of this form"),
    ))
}

/// The bound under which the permanent enters untapped. "Unless you control
/// N or more" is at least N. "If you control N or more, it enters tapped"
/// is "unless you control at most N - 1", and the other direction adds one.
fn threshold_bound(
    comparison: &ir::Comparison,
    value: &ir::Expr,
    negated: bool,
) -> Option<EntryPermanentCountBound> {
    let ir::Expr::Constant(count) = value else {
        return None;
    };
    let count = u16::try_from(*count).ok()?;
    if matches!(comparison, ir::Comparison::GreaterOrEqual) {
        Some(if negated {
            EntryPermanentCountBound::AtLeast(count)
        } else {
            EntryPermanentCountBound::AtMost(count.checked_sub(1)?)
        })
    } else if matches!(comparison, ir::Comparison::LessOrEqual) {
        Some(if negated {
            EntryPermanentCountBound::AtMost(count)
        } else {
            EntryPermanentCountBound::AtLeast(count.checked_add(1)?)
        })
    } else {
        None
    }
}

/// The permanents the condition counts: one type, optionally basic, that
/// the controller controls, optionally other than the source.
fn controlled_set(
    objects: &ir::ObjectSet,
    bound: EntryPermanentCountBound,
) -> Option<EntryPermanentThreshold> {
    use ir::{EventZone::Battlefield, ObjectFilter, ObjectRef, PlayerRef, PlayerSet, ZoneScope};
    use oracle_ir_grammar::model::mtg_types::SuperType;

    let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let mut controller_bound = match scope {
        ZoneScope::Shared(Battlefield) => false,
        ZoneScope::Players {
            zone: Battlefield,
            players: PlayerSet::One(PlayerRef::AbilityController),
        } => true,
        ZoneScope::Shared(..) | ZoneScope::Players { .. } => return None,
    };
    let filters = if let ObjectFilter::AllOf(filters) = filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut card_type: Option<PermanentType> = None;
    let mut basic_only = false;
    let mut exclude_source = false;
    for filter in filters {
        if let ObjectFilter::CardType(kind) = filter
            && card_type.is_none()
        {
            card_type = Some(vocabulary::permanent_type(kind)?);
        } else if matches!(filter, ObjectFilter::Supertype(SuperType::Basic)) && !basic_only {
            basic_only = true;
        } else if matches!(
            filter,
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        ) && !controller_bound
        {
            controller_bound = true;
        } else if let ObjectFilter::Not(inner) = filter
            && !exclude_source
            && matches!(inner.as_ref(), ObjectFilter::SameObject(ObjectRef::Source))
        {
            exclude_source = true;
        } else {
            return None;
        }
    }
    controller_bound.then_some(EntryPermanentThreshold {
        card_type: card_type?,
        basic_only,
        exclude_source,
        bound,
    })
}

/// The program of "enters tapped unless a player has N or less life": the
/// exception is read from the game before the permanent enters.
fn enters_tapped_unless_life(threshold: i64) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let limit = Register::new(1, ValueType::Int);
    let exception = Register::new(2, ValueType::Bool);
    let tapped = Register::new(3, ValueType::Bool);
    replacement(
        vec![incoming],
        &[
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ],
        vec![
            Operation::ConstInt {
                out: limit,
                value: threshold,
            },
            Operation::Query {
                out: exception,
                kind: QueryKind::AnyPlayerLifeAtMost,
                inputs: vec![limit],
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::If {
                condition: exception,
                then_operations: Vec::new(),
                else_operations: set_tapped(incoming, tapped).into(),
            },
            Operation::Return,
        ],
    )
}

/// Typed entry declarations available to linked abilities on this face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EntryChoice {
    Single(EntryValueKind),
    LandPair,
    ColorPair,
    ColorAndOpponent,
    CreatureTypeAndColor,
}

fn hidden_agenda(ability: &ir::Ability) -> bool {
    let ability = if let ir::Ability::WithPresentation { ability, .. } = ability {
        ability.as_ref()
    } else {
        ability
    };
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::HiddenAgenda,
            ..
        }
    )
}

/// "When this land enters, choose a land card name." The choice of the enters
/// trigger is the record that the linked static abilities read (rules 607.2d
/// and 603.6a). They match nothing until the trigger resolves.
pub(super) fn name_chosen_on_entering(abilities: &[ir::Ability]) -> Option<EntryChoice> {
    let mut choices = abilities.iter().filter_map(entering_name_choice);
    match (choices.next(), choices.next()) {
        (Some(restriction), None) => {
            Some(EntryChoice::Single(EntryValueKind::CardName(restriction)))
        }
        (None, _) | (Some(_), Some(_)) => None,
    }
}

/// The names that the enters trigger of the source chooses from, when the
/// choice is all that it does.
pub(super) fn entering_name_choice(ability: &ir::Ability) -> Option<crate::NameRestriction> {
    let mut ability = ability;
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Triggered {
        announcement,
        event:
            ir::EventSpec::ZoneChange {
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                from: None,
                to: ir::EventZone::Battlefield,
            },
        intervening_if: None,
        body,
        ..
    } = ability
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    kind: ir::ValueKind::CardName,
                    terms,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let public = !terms.secret && !terms.unchosen && !terms.random && terms.except.is_empty();
    let [cards] = terms.options.as_slice() else {
        return None;
    };
    (public && announcement.targets.is_empty() && announcement.modes.is_none())
        .then(|| super::name_choice::restriction(cards))
        .flatten()
}

/// A linked ability can read a unique choice made by this permanent's
/// own entry replacement (rule 607.2d). Other kinds of choices, including
/// choices made during resolution, never bind this selector.
pub(super) fn entry_value(abilities: &[ir::Ability]) -> Option<EntryChoice> {
    // Rule 702.106a: the hidden agenda of a conspiracy chooses a card name as
    // it is put into the command zone, the zone that its abilities are in.
    if abilities.iter().any(hidden_agenda) {
        return Some(EntryChoice::Single(EntryValueKind::CardName(
            crate::NameRestriction::Any,
        )));
    }
    let mut choices = abilities.iter().filter_map(|ability| {
        let mut ability = ability;
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        let ir::Ability::Replacement {
            active: ir::ReplacementActive::SourceEntering,
            event:
                ir::ReplacementEvent::Enter {
                    objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                },
            body,
        } = ability
        else {
            return None;
        };
        // Only the choices of the body record values; its other steps do not.
        let kinds = body
            .instructions
            .iter()
            .filter_map(|instruction| {
                if chooses_other_creature(instruction) {
                    return Some(Some(EntryChoice::Single(EntryValueKind::OtherCreature)));
                }
                choice_operation(instruction)
                    .map(|operation| entry_choice(&mut Lowering::default(), operation).ok())
            })
            .collect::<Vec<_>>();
        Some(match kinds.as_slice() {
            [] => return None,
            [one] => *one,
            [Some(EntryChoice::Single(a)), Some(EntryChoice::Single(b))] => {
                paired_entry_choices(*a, *b)
            }
            // The land-type reader queries the source's typed basic-land
            // choice. Prove that it is unique even when other domains have
            // independent entry decisions.
            [_, _, _] => {
                let contains = |kind| kinds.contains(&Some(EntryChoice::Single(kind)));
                (contains(EntryValueKind::BasicLandType)
                    && contains(EntryValueKind::Color)
                    && contains(EntryValueKind::Opponent))
                .then_some(EntryChoice::Single(EntryValueKind::BasicLandType))
            }
            [..] => None,
        })
    });
    let choice = choices.next()??;
    match (choice, choices.next(), choices.next()) {
        (choice, None, None) => Some(choice),
        (EntryChoice::Single(a), Some(Some(EntryChoice::Single(b))), None) => {
            paired_entry_choices(a, b).filter(|pair| *pair == EntryChoice::CreatureTypeAndColor)
        }
        _ => None,
    }
}

fn paired_entry_choices(a: EntryValueKind, b: EntryValueKind) -> Option<EntryChoice> {
    match (a, b) {
        (EntryValueKind::Color, EntryValueKind::Opponent)
        | (EntryValueKind::Opponent, EntryValueKind::Color) => Some(EntryChoice::ColorAndOpponent),
        (EntryValueKind::CreatureType, EntryValueKind::Color)
        | (EntryValueKind::Color, EntryValueKind::CreatureType) => {
            Some(EntryChoice::CreatureTypeAndColor)
        }
        _ => None,
    }
}

/// One value the entering permanent's controller chooses as it enters.
fn entry_choice(lowering: &mut Lowering, operation: &ir::Operation) -> Lowered<EntryChoice> {
    let ir::Operation::ChooseValue {
        choosers,
        kind,
        terms,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if let Some(kind) = entry_hand_look::noncreature_card_type(choosers, *kind, terms) {
        return Ok(EntryChoice::Single(kind));
    }
    let entering_controller = matches!(choosers,
        ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject));
    let public = if entering_controller {
        super::chosen::public_controller(
            &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            terms,
        )
    } else {
        super::chosen::public_controller(choosers, terms)
    };
    if !public || terms.ordered {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no entry choice that is secret or ordered"),
        ));
    }
    // A single public choice of two distinct colors (rules 105.4 and
    // 607.2d). Independent color choices keep their separate declarations.
    if *kind == ir::ValueKind::Color
        && terms.options.is_empty()
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(2)))
    {
        return Ok(EntryChoice::ColorPair);
    }
    let domain = entry_value_kind(*kind, &terms.options).ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no stored entry value of this kind"),
        )
    })?;
    if matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1))) {
        return Ok(EntryChoice::Single(domain));
    }
    if domain == EntryValueKind::BasicLandType
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(2)))
    {
        return Ok(EntryChoice::LandPair);
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no single entry question for these values"),
    ))
}

/// The printed list of types that these options are.
///
/// Work: one visit of each option for each list.
fn listed_types(kind: ir::ValueKind, options: &[ir::Operand]) -> Option<EntryValueKind> {
    let (family, quality) = match kind {
        ir::ValueKind::CreatureType => ("CreatureType", EntryValueKind::CreatureType),
        ir::ValueKind::CardType => ("CardType", EntryValueKind::CardType),
        ir::ValueKind::LandType | ir::ValueKind::BasicLandType => {
            ("LandType", EntryValueKind::BasicLandType)
        }
        ir::ValueKind::Color => ("Color", EntryValueKind::Color),
        ir::ValueKind::ColorOrColorless
        | ir::ValueKind::NonbasicLandType
        | ir::ValueKind::Number
        | ir::ValueKind::Parity
        | ir::ValueKind::Direction
        | ir::ValueKind::Word
        | ir::ValueKind::Player
        | ir::ValueKind::Ability
        | ir::ValueKind::ColorWord
        | ir::ValueKind::PlaneswalkerType
        | ir::ValueKind::CardName
        | ir::ValueKind::Name
        | ir::ValueKind::Recipient
        | ir::ValueKind::Filter
        | ir::ValueKind::Object
        | ir::ValueKind::PermanentType
        | ir::ValueKind::Letter
        | ir::ValueKind::Action
        | ir::ValueKind::ColorAndCreatureType
        | ir::ValueKind::MagicArtist => return None,
    };
    let words = options
        .iter()
        .map(|option| {
            let ir::Operand::Vocabulary {
                family: stated,
                form,
            } = option
            else {
                return None;
            };
            (stated == family).then_some(form.as_str())
        })
        .gather::<Option<std::collections::BTreeSet<_>>>()?;
    vizier_rules::ListedTypes::ALL
        .into_iter()
        .find(|list| {
            list.words().len() == words.len()
                && list.words().iter().all(|word| words.contains(word))
                && list.quality() == quality
        })
        .map(EntryValueKind::Listed)
}

/// The kind of value the engine stores for an entry choice.
fn entry_value_kind(kind: ir::ValueKind, options: &[ir::Operand]) -> Option<EntryValueKind> {
    use ir::{Operand, PlayerRef, PlayerSet, ValueKind};
    match (kind, options) {
        (ValueKind::BasicLandType, []) => Some(EntryValueKind::BasicLandType),
        (ValueKind::CreatureType, []) => Some(EntryValueKind::CreatureType),
        (ValueKind::CardType, []) => Some(EntryValueKind::CardType),
        (ValueKind::Parity, []) => Some(EntryValueKind::Parity),
        (
            ValueKind::CreatureType
            | ValueKind::CardType
            | ValueKind::LandType
            | ValueKind::BasicLandType,
            listed,
        ) => listed_types(kind, listed),
        (ValueKind::CardName, [cards]) => {
            super::name_choice::restriction(cards).map(EntryValueKind::CardName)
        }
        (ValueKind::Word, [Operand::Text(first), Operand::Text(second)]) => {
            let first = vizier_rules::AnchorWord::from_printed(first)?;
            let second = vizier_rules::AnchorWord::from_printed(second)?;
            (first != second).then_some(EntryValueKind::AnchorWords { first, second })
        }
        (ValueKind::Player, [Operand::Players(PlayerSet::All)]) => Some(EntryValueKind::Player),
        (ValueKind::Player, [Operand::Players(PlayerSet::OpponentsOf(player))])
            if matches!(player, PlayerRef::AbilityController)
                || matches!(player, PlayerRef::ControllerOf(object) if matches!(object.as_ref(), ir::ObjectRef::EventSubject)) =>
        {
            Some(EntryValueKind::Opponent)
        }
        (
            ValueKind::Color,
            [
                Operand::Term {
                    family,
                    form,
                    operands,
                },
            ],
        ) if family == "ChoosableColor" => match (form.as_str(), operands.as_slice()) {
            ("ColorList", colors) => listed_types(kind, colors),
            ("AnyColor", []) => Some(EntryValueKind::Color),
            ("Other", [Operand::Vocabulary { family, form }]) if family == "Color" => {
                match form.as_str() {
                    "White" => Some(EntryValueKind::ColorExceptWhite),
                    "Blue" => Some(EntryValueKind::ColorExceptBlue),
                    "Black" => Some(EntryValueKind::ColorExceptBlack),
                    "Red" => Some(EntryValueKind::ColorExceptRed),
                    "Green" => Some(EntryValueKind::ColorExceptGreen),
                    _ => None,
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// The replacement that stores each value the controller chooses as the
/// permanent enters, in printed order.
fn entry_choices(choices: &[EntryValueKind]) -> Option<NodeReplacement> {
    if !(1..=16).contains(&choices.len()) {
        return None;
    }
    let mut operations = Vec::with_capacity(choices.len() * 2 + 1);
    for (index, choice) in choices.iter().enumerate() {
        let domain = Register::new(u16::try_from(index).ok()?, ValueType::EntryValueDomain);
        operations.push(Operation::ConstEntryValueDomain {
            out: domain,
            value: *choice,
        });
        operations.push(Operation::ApplyAction {
            kind: ActionKind::ChooseEntryValue,
            inputs: vec![domain],
            continuation_slot: Some(u16::try_from(index).ok()?),
            item_bound: 1,
        });
    }
    operations.push(Operation::Return);
    Some(NodeReplacement {
        counter_keyword: None,
        entry_subtype: None,
        program: replacement(
            Vec::new(),
            &[
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ChooseEntryValue),
            ],
            operations,
        ),
        tokens: Vec::new(),
    })
}

fn replace_chosen_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<()> {
    if let ir::ReplacementEvent::Damage(damage) = event
        && consume_chosen_damage_source(scope, damage, limit, duration, body)
    {
        return Ok(());
    }
    // Any other effect takes the chosen source as one side of the damage.
    if prevention::lower(lowering, scope, event, limit, duration, body)?
        && scope.chosen_damage_source.is_none()
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine(prevention::chosen_source_gap(event, limit, body)),
    ))
}

fn create_next_draw_replacement(
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::Draw,
        players,
    } = event
        && super::players::is_controller(players)
        && matches!(limit, ir::ReplacementLimit::NextOccurrence)
        && matches!(duration, ir::Duration::EndOfTurn)
        && scope.created_replacement_frame == Some(true)
        && scope.final_step
        && scope.extent == super::bindings::Extent::Whole
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && scope.emitter.has_no_captures()
        && scope.variable_x
        && let Some(facts) = super::body::draw_replacement_facts(body)
        && let [
            super::bindings::DrawReplacementFact::Cancel,
            super::bindings::DrawReplacementFact::LookControllerTopX { result: observed },
            super::bindings::DrawReplacementFact::ChooseObservedOne {
                observed: choice_observed,
                result: selected,
            },
            super::bindings::DrawReplacementFact::BottomRandomRemainder {
                observed: remainder_observed,
                selected: remainder_selected,
            },
            super::bindings::DrawReplacementFact::DrawControllerOne,
        ] = facts.as_slice()
        && observed == choice_observed
        && observed == remainder_observed
        && selected == remainder_selected
    {
        let _player = scope.controller();
        let ability = scope.ability();
        let count = scope.announced_x().expect("variable X checked");
        let tag = crate::DRAW_REPLACEMENT_COUNT_CAPTURE;
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value: count,
        });
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        });
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::CreateReplacementEffect));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        return true;
    }
    if let ir::ReplacementEvent::Player {
        event: ir::ReplacedPlayerEvent::Draw,
        players,
    } = event
        && super::players::is_controller(players)
        && matches!(limit, ir::ReplacementLimit::NextOccurrence)
        && matches!(duration, ir::Duration::EndOfTurn)
        && scope.created_replacement_frame == Some(true)
        && scope.final_step
        && scope.extent == super::bindings::Extent::Whole
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && scope.emitter.has_no_captures()
        && matches!(
            super::body::draw_replacement_facts(body).as_deref(),
            Some([
                super::bindings::DrawReplacementFact::Cancel,
                super::bindings::DrawReplacementFact::WishControllerAnyUnrevealed,
            ])
        )
    {
        let _player = scope.controller();
        let ability = scope.ability();
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        });
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::CreateReplacementEffect));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        return true;
    }
    false
}

/// Lower the creation of a replacement effect inside an ability's body.
///
fn dying_exile_target(
    scope: &Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    this_turn: bool,
    body: &ir::Program,
) -> Option<(ir::TargetSlot, u16)> {
    if let ir::ReplacementEvent::ZoneChange {
        objects: ir::ObjectFilter::SameObject(object),
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    } = event
        && matches!(limit, ir::ReplacementLimit::UntilExpired)
        && this_turn
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::ModifyEvent {
                    change: ir::EventChange::SetDestination(ir::Destination::Exile)
                },
                ..
            }]
        )
    {
        if let ir::ObjectRef::Target { slot, index } = object {
            return Some((slot.clone(), *index));
        }
        if let ir::ObjectRef::RecipientObject { slot, index } = object
            && scope
                .creature_recipient
                .is_some_and(|(s, i, _)| s == slot.0 && i == *index)
        {
            return Some((slot.clone(), *index));
        }
    }
    None
}

#[path = "arrival_departure.rs"]
mod arrival_departure;

/// A damage prevention is a replacement effect that applies to damage as it
/// would be dealt (rule 615.1). A shield prevents the next `n` damage dealt
/// to its recipient this turn (rule 615.7); the engine creates one for the
/// target the ability announced.
pub fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<()> {
    // "1 or more damage" is every damage event, because a source that would
    // deal no damage deals none (rule 120.8).
    let event = if let ir::ReplacementEvent::Measured {
        event: inner,
        comparison: ir::Comparison::GreaterOrEqual,
        amount: ir::Expr::Constant(1),
    } = event
        && matches!(inner.as_ref(), ir::ReplacementEvent::Damage(_))
    {
        inner.as_ref()
    } else {
        event
    };
    if let Some((result, _)) = scope.arrival_grant.as_ref() {
        return arrival_departure::lower(lowering, scope, *result, event, limit, duration, body);
    }
    if super::planar_rules::planeswalk_by_die(scope, event, limit, duration, body) {
        return Ok(());
    }
    if arrival_departure::damaged_exile(lowering, scope, event, limit, duration, body)? {
        return Ok(());
    }
    if zone_created::controlled_exile(lowering, scope, event, limit, duration, body)? {
        return Ok(());
    }
    if damaged_this_way::created(lowering, scope, event, limit, duration, body)? {
        return Ok(());
    }
    if departure::created(scope, event, limit, duration, body) {
        return Ok(());
    }
    if gain_rule::created(lowering, scope, event, limit, duration, body)? {
        return Ok(());
    }
    if destruction_replacement(scope, event, limit, duration, body) {
        return Ok(());
    }
    if create_next_draw_replacement(scope, event, limit, duration, body)
        || event_body::next_draw(lowering, scope, event, limit, duration, body)?
        || event_body::next_loss(lowering, scope, event, limit, duration, body)?
    {
        return Ok(());
    }
    if let ir::ReplacementEvent::Counters { .. } | ir::ReplacementEvent::Tokens { .. } = event {
        return count::this_turn(lowering, scope, operation, (event, body));
    }
    if let ir::ReplacementEvent::Enter { objects } = event {
        return battlefield_entry::this_turn(lowering, scope, operation, (objects, body));
    }
    if scope.chosen_damage_source.is_some() {
        return replace_chosen_damage(lowering, scope, operation, event, limit, duration, body);
    }
    let prevents_all = prevents_all_damage(body);
    let this_turn = matches!(duration, ir::Duration::EndOfTurn);
    if let Some((slot, index)) = dying_exile_target(scope, event, limit, this_turn, body) {
        return dying_exile(lowering, scope, slot, index);
    }
    if let ir::ReplacementEvent::Either(events) = event {
        if prevents_all
            && this_turn
            && matches!(limit, ir::ReplacementLimit::UntilExpired)
            && let [first, second] = events.as_slice()
            && let Some(object) =
                combat_to_and_by(first, second).or_else(|| combat_to_and_by(second, first))
        {
            let target = objects::lower_object(lowering, scope, object)?;
            super::operation::apply(
                scope,
                ActionKind::CreateObjectCombatDamagePrevention,
                vec![target],
                1,
            );
            return Ok(());
        }
        if prevention::lower(lowering, scope, event, limit, duration, body)? {
            return Ok(());
        }
        return Err(lowering.field("event", |lowering| {
            lowering.refuse("ReplacementEvent", event, gaps::event(event))
        }));
    }
    let ir::ReplacementEvent::Damage(damage) = event else {
        return Err(lowering.field("event", |lowering| {
            lowering.refuse("ReplacementEvent", event, gaps::event(event))
        }));
    };
    if redirect_to_player(lowering, scope, damage, limit, duration, body)? {
        return Ok(());
    }
    if attached_redirection(scope, damage, limit, duration, body) {
        return Ok(());
    }
    if source_redirection(scope, damage, limit, duration, body) {
        return Ok(());
    }
    if creature_redirection(scope, damage, limit, duration, body) {
        return Ok(());
    }
    if !prevents_all || !this_turn {
        if prevention::lower(lowering, scope, event, limit, duration, body)? {
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no created replacement of damage with this change"),
        ));
    }
    let grouped = covers_each_damage(&damage.grouping)
        && matches!(damage.subject, ir::DamageSubject::Recipient);
    if grouped && dealer_prevention(lowering, scope, damage, limit)? {
        return Ok(());
    }
    if grouped && installed_combat_prevention(lowering, scope, damage, limit)? {
        return Ok(());
    }
    let plain = matches!(damage.source_kind, ir::ObjectKind::Any)
        && matches!(damage.sources, ir::ObjectFilter::Any)
        && grouped;
    if !plain {
        if prevention::lower(lowering, scope, event, limit, duration, body)? {
            return Ok(());
        }
        return Err(lowering.field("event", |lowering| {
            lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("no stored prevention for these sources and recipients"),
            )
        }));
    }
    let any_kind = matches!(damage.kind, ir::DamageKind::Any);
    let combat = matches!(damage.kind, ir::DamageKind::Combat);
    let amount = if let ir::ReplacementLimit::TotalDamage(amount) = limit {
        (matches!(amount, ir::Expr::Constant(value) if *value > 0)
            || matches!(amount, ir::Expr::AnnouncedX))
        .then_some(amount)
    } else {
        None
    };
    // The recipient is one announced target, which the engine validates as
    // the ability resolves.
    let recipient = if let ir::DamageRecipients::Target { slot, index } = &damage.recipients {
        Some((slot.clone(), *index))
    } else if let ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(
        ir::ObjectRef::Target { slot, index },
    )) = &damage.recipients
    {
        Some((slot.clone(), *index))
    } else {
        None
    };
    if matches!(damage.recipients, ir::DamageRecipients::Any)
        && combat
        && matches!(limit, ir::ReplacementLimit::UntilExpired)
    {
        // "Prevent all combat damage that would be dealt this turn."
        super::operation::apply(
            scope,
            ActionKind::CreateCombatDamagePrevention,
            Vec::new(),
            1,
        );
        return Ok(());
    }
    if let (Some((slot, index)), true, Some(amount)) = (recipient, any_kind, amount) {
        // "Prevent the next N damage that would be dealt to target ..."
        let receipt = scope.result;
        let target_slot = slot.0;
        shield(lowering, scope, slot, index, amount)?;
        if scope.resolution == super::bindings::Resolution::Spell
            && scope.bindings.first_target_type == Some(crate::PermanentType::Creature)
            && scope.bindings.single_permanent_target()
            && scope.emitter.prevention_shield_operands().is_some()
            && let Some(result) = receipt.filter(|result| *result != u32::MAX)
        {
            scope.prevention_receipt = Some((result, target_slot, index));
        }
        return Ok(());
    }
    if any_kind && let Some(amount) = amount {
        let target = if matches!(
            &damage.recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) {
            let player = scope.controller();
            let target = scope.emitter.register(ValueType::Target);
            scope.emitter.push(Operation::AsTarget {
                out: target,
                input: player,
            });
            Some(target)
        } else if matches!(
            &damage.recipients,
            ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
        ) && scope.emitter.body_is_empty()
            && scope.final_step
            && scope.extent == super::bindings::Extent::Whole
        {
            scope.source_information_target()
        } else if let ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(
            object @ ir::ObjectRef::AttachedToCurrentOrLastKnown(_),
        )) = &damage.recipients
        {
            capture_shield_source(lowering, scope, object)?;
            Some(objects::lower_object(lowering, scope, object)?)
        } else {
            None
        };
        if let Some(target) = target {
            return emit_shield(lowering, scope, target, amount);
        }
    }
    // Every other shape is a general prevention effect.
    if prevention::lower(lowering, scope, event, limit, duration, body)? {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no stored prevention of this shape"),
    ))
}

/// A prevention of damage from permanents that a stored program installs:
/// all attackers without flying, or the combat damage of one target.
fn installed_combat_prevention(
    lowering: &mut Lowering,
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
) -> Lowered<bool> {
    if matches!(damage.source_kind, ir::ObjectKind::Permanent)
        && matches!(damage.kind, ir::DamageKind::Any)
        && matches!(
            damage.recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        && matches!(limit, ir::ReplacementLimit::UntilExpired)
        && attacking_nonflying_creatures(&damage.sources)
    {
        let player = scope.controller();
        let kind = ActionKind::InstallAttackingCreaturesWithoutFlyingDamagePrevention;
        super::operation::apply(scope, kind, vec![player], 1);
        return Ok(true);
    }
    // The marker is program-wide. The body owner verifies after lowering
    // that no other instruction shares its capture or action.
    if matches!(damage.source_kind, ir::ObjectKind::Permanent)
        && matches!(damage.kind, ir::DamageKind::Combat)
        && matches!(damage.recipients, ir::DamageRecipients::Any)
        && matches!(limit, ir::ReplacementLimit::UntilExpired)
        && scope.emitter.body_is_empty()
        && scope
            .emitter
            .capture_available(SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE)
        && let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index }) = &damage.sources
        && scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|binding| {
                binding.permanent && binding.register.value_type == ValueType::Target
            })
    {
        let target = objects::lower_object(
            lowering,
            scope,
            &ir::ObjectRef::Target {
                slot: slot.clone(),
                index: *index,
            },
        )?;
        prevent_combat_damage_from_source(scope, target);
        return Ok(true);
    }
    Ok(false)
}

/// The deployed replacement captures the locked target and expires after
/// one destruction event or at end of turn, whichever comes first.
fn destruction_replacement(
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    use super::bindings::DestructionReplacementFact as Fact;
    let ir::ReplacementEvent::Object {
        event: ir::ReplacedObjectEvent::Destroyed,
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index }),
    } = event
    else {
        return false;
    };
    let Some(binding) = scope.bindings.target(slot.0, *index) else {
        return false;
    };
    if !binding.permanent
        || !scope.emitter.validated_target_prefix(binding.register)
        || scope.created_replacement_frame.is_none()
        || !scope.final_step
        || !matches!(scope.extent, super::bindings::Extent::Whole)
        || !matches!(limit, ir::ReplacementLimit::NextOccurrence)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(
            super::body::destruction_replacement_facts(body).as_deref(),
            Some([Fact::Cancel, Fact::RemoveDamageFromEventSubject])
        )
    {
        return false;
    }
    let ability = scope.ability();
    let tag = vizier_content_magic::DESTRUCTION_REPLACEMENT_TARGET_CAPTURE;
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: binding.register,
    });
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::CreateReplacementEffect));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateReplacementEffect,
        inputs: vec![ability, duration],
        continuation_slot: None,
        item_bound: 1,
    });
    true
}

fn capture_shield_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("the source as an object in this frame"),
        )
    })?;
    if scope
        .emitter
        .capture_available(super::emit::EXPLICIT_SOURCE.tag)
    {
        scope.emitter.capture_source(source);
    }
    Ok(())
}

fn prevent_combat_damage_from_source(scope: &mut Scope, target: Register) {
    let marker = scope.emitter.register(ValueType::Bool);
    scope.emitter.capture(CaptureSpec {
        tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Bool,
    });
    scope.emitter.push(Operation::ConstBool {
        out: marker,
        value: true,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE,
        value: marker,
    });
    scope.emitter.require(Capability::CoreAction(
        ActionKind::CreateObjectCombatDamagePrevention,
    ));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateObjectCombatDamagePrevention,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    });
    scope.source_combat_marker = true;
}

fn unblocked_creatures(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return false;
    };
    filters.len() == 2
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
            )
        })
        && filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::State(ir::ObjectState::Unblocked)))
}

/// Bind a source decision without emitting it until its replacement consumes it.
pub(super) fn bind_damage_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    player: &ir::PlayerRef,
    objects: &ir::ObjectSet,
    count: &ir::Count,
    constraints: &[ir::SelectionConstraint],
) -> Lowered<()> {
    use super::bindings::ChosenDamageSource;

    let unsupported = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no damage source choice with these operands"),
        )
    };
    if !scope.emitter.body_is_empty()
        || !scope.emitter.has_no_captures()
        || scope.created_replacement_frame.is_none()
        || scope.final_step
        || scope.chosen_damage_source.is_some()
        || !matches!(player, ir::PlayerRef::AbilityController)
        || !constraints.is_empty()
    {
        return Err(unsupported(lowering));
    }
    let result = scope.result.ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("damage source result"),
        )
    })?;
    let choice = if let ir::ObjectSet::DamageSources(filter) = objects
        && matches!(count, ir::Count::Exactly(ir::Expr::Constant(1)))
    {
        if let Some(mask) = shared_colors(lowering, scope, filter)? {
            ChosenDamageSource::MatchingColors { result, mask }
        } else if let Some((kind, mask)) = source_filter(filter) {
            ChosenDamageSource::Filtered { result, kind, mask }
        } else {
            return Err(unsupported(lowering));
        }
    } else if unblocked_choice_domain(objects)
        && matches!(count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
    {
        ChosenDamageSource::Unblocked { result }
    } else {
        return Err(unsupported(lowering));
    };
    scope.chosen_damage_source = Some(choice);
    Ok(())
}

/// Read the comparison colors once at resolution. The chooser and the
/// resulting effect share this register. No colors means no choice.
fn shared_colors(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<Register>> {
    let (kind, inputs) = if scope.resolution == super::bindings::Resolution::Activated
        && matches!(
            filter,
            ir::ObjectFilter::SharesColorWithMana(ir::ManaOccurrence::SpentOnActivation)
        ) {
        (QueryKind::ActivationManaColorMask, Vec::new())
    } else if let ir::ObjectFilter::SharesColorWith(ir::ObjectRef::Query { objects, index: 0 }) =
        filter
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
            }
        )
    {
        // A singular reference reads every card of the record (rule 607.3).
        let cards = super::exile_record::read(lowering, scope, objects)
            .expect("the source's exile record")?;
        (QueryKind::ObjectSetColorMask, vec![cards])
    } else {
        return Ok(None);
    };
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query { out, kind, inputs });
    Ok(Some(out))
}

pub(super) fn unblocked_choice_domain(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield), filter,
    } if unblocked_creatures(filter))
}

fn source_filter(filter: &ir::ObjectFilter) -> Option<(vizier_rules::ChosenSourceFilterKind, i64)> {
    use vizier_rules::ChosenSourceFilterKind as Kind;
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some((Kind::Any, 0));
    }
    // The color is read when the source is chosen.
    if matches!(filter, ir::ObjectFilter::Chosen(ir::ValueKind::Color)) {
        return Some((Kind::ChosenColor, 0));
    }
    if let ir::ObjectFilter::CardType(card_type) = filter {
        return vocabulary::permanent_type(card_type)
            .map(|kind| (Kind::PermanentType, i64::from(kind.runtime_bit())));
    }
    let colors = if let ir::ObjectFilter::AnyOf(colors) = filter {
        colors.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut mask = 0;
    for color in colors {
        let ir::ObjectFilter::Color(color) = color else {
            return None;
        };
        let color =
            vocabulary::fixed_color(color).filter(|color| *color != crate::ManaColor::Colorless)?;
        mask |= i64::from(color.runtime_bit());
    }
    (mask != 0).then_some((Kind::Color, mask))
}

fn prevents_all_damage(body: &ir::Program) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
            },
            ..
        }]
    )
}

fn consume_unblocked_source(
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
    result: u32,
) -> bool {
    let valid_sources = if let ir::ObjectFilter::AllOf(filters) = &damage.sources {
        filters.len() == 2
                && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::State(ir::ObjectState::Unblocked)))
                && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Result { result: chosen, phase: ir::ObjectPhase::After, index: 0 }) if chosen.0 == result))
    } else {
        false
    };
    if !scope.final_step
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || !matches!(limit, ir::ReplacementLimit::NextOccurrence)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(damage.source_kind, ir::ObjectKind::Permanent)
        || !matches!(damage.kind, ir::DamageKind::Combat)
        || !covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
        || !matches!(
            damage.recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        || !valid_sources
    {
        return false;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ModifyEvent {
                    change:
                        ir::EventChange::PreventDamage(ir::DamagePrevention::AllBut(
                            ir::Expr::Constant(amount),
                        )),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    if *amount < 0 {
        return false;
    }
    let amount = scope.emitter.constant(*amount);
    emit_chosen_action(
        scope,
        ActionKind::CreateUnblockedCombatDamagePrevention,
        vec![amount],
    );
    scope.chosen_damage_source = None;
    true
}

fn consume_chosen_damage_source(
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> bool {
    let Some(choice) = scope.chosen_damage_source else {
        return false;
    };
    if let super::bindings::ChosenDamageSource::Unblocked { result } = choice {
        return consume_unblocked_source(scope, damage, limit, duration, body, result);
    }
    let super::bindings::ChosenDamageSource::Filtered { result, kind, .. } = choice else {
        return false;
    };
    if !scope.final_step
        || !scope.emitter.body_is_empty()
        || !matches!(limit, ir::ReplacementLimit::NextOccurrence)
        || !matches!(duration, ir::Duration::EndOfTurn)
        || !matches!(damage.source_kind, ir::ObjectKind::Any)
        || !matches!(&damage.sources, ir::ObjectFilter::SameObject(ir::ObjectRef::Result { result: source, phase: ir::ObjectPhase::Before, index: 0 }) if source.0 == result)
        || !matches!(damage.kind, ir::DamageKind::Any)
        || !covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
    {
        return false;
    }
    if kind == vizier_rules::ChosenSourceFilterKind::Any
        && !scope.bindings.announces()
        && matches!(
            damage.recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        && matches!(body.instructions.as_slice(), [ir::Instruction::Effect { operation: ir::Operation::DealDamage {
            source: ir::ObjectRef::Source,
            recipients: ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(source))),
            amount: ir::Expr::EventAmount, preventable: true, rider: None, additional,
        }, .. }] if additional.is_empty() && matches!(source.as_ref(), ir::ObjectRef::Damage(ir::DamageSubject::Source)))
    {
        emit_chosen_action(
            scope,
            ActionKind::CreateChosenSourceDamageReflection,
            Vec::new(),
        );
        scope.chosen_damage_source = None;
        return true;
    }
    // The general damage effect owns every other body on a chosen source.
    false
}

fn emit_chosen_action(scope: &mut Scope, action: ActionKind, inputs: Vec<Register>) {
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.require(Capability::CoreAction(action));
    let continuation = scope.emitter.continuation();
    scope.emitter.push(Operation::ApplyAction {
        kind: action,
        inputs,
        continuation_slot: Some(continuation),
        item_bound: 1,
    });
}

fn attacking_nonflying_creatures(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return false;
    };
    filters.len() == 3
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)))
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::Attacking))
        && filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::HasKeyword(ir::Keyword::Flying))))
}

fn dealer_prevention(
    lowering: &mut Lowering,
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
) -> Lowered<bool> {
    // These actions install shields over the damage dealer, not its
    // recipient. Both last until cleanup and have no per-event limit.
    if matches!(damage.source_kind, ir::ObjectKind::Permanent)
        && matches!(damage.kind, ir::DamageKind::Any)
        && matches!(limit, ir::ReplacementLimit::UntilExpired)
    {
        if matches!(damage.recipients, ir::DamageRecipients::Any)
            && let ir::ObjectFilter::SameObject(object @ ir::ObjectRef::Target { slot, index }) =
                &damage.sources
            && scope
                .bindings
                .target(slot.0, *index)
                .is_some_and(|binding| {
                    binding.permanent && binding.register.value_type == ValueType::Target
                })
        {
            let target = objects::lower_object(lowering, scope, object)?;
            scope.emitter.require(Capability::CoreAction(
                ActionKind::InstallObjectDamagePrevention,
            ));
            scope.emitter.push(Operation::ApplyAction {
                kind: ActionKind::InstallObjectDamagePrevention,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            });
            return Ok(true);
        }
        if matches!(
            damage.recipients,
            ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) && flying_creatures(&damage.sources)
            && scope.emitter.body_is_empty()
            && scope.final_step
            && scope.extent == super::bindings::Extent::Whole
        {
            let mode = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::ConstInt {
                out: mode,
                value: vizier_rules::SPECIAL_PREVENTION_FLYING_CREATURES,
            });
            scope
                .emitter
                .require(Capability::CoreAction(ActionKind::SpecialDamagePrevention));
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.require(Capability::PlayerDecision);
            let continuation = scope.emitter.continuation();
            scope.emitter.push(Operation::ApplyAction {
                kind: ActionKind::SpecialDamagePrevention,
                inputs: vec![mode],
                continuation_slot: Some(continuation),
                item_bound: 1,
            });
            return Ok(true);
        }
    }
    Ok(false)
}

fn flying_creatures(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return false;
    };
    filters.len() == 2
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature)
            )
        })
        && filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::HasKeyword(ir::Keyword::Flying)))
}

/// The two alternatives must describe the same object incarnation, and the
/// shield applies to each source/recipient pair, not to a whole damage batch.
fn combat_to_and_by<'a>(
    to: &'a ir::ReplacementEvent,
    by: &ir::ReplacementEvent,
) -> Option<&'a ir::ObjectRef> {
    let ir::ReplacementEvent::Damage(to) = to else {
        return None;
    };
    let ir::ReplacementEvent::Damage(by) = by else {
        return None;
    };
    if !covers_each_damage(&to.grouping)
        || !covers_each_damage(&by.grouping)
        || !matches!(to.subject, ir::DamageSubject::Recipient)
        || !matches!(by.subject, ir::DamageSubject::Recipient)
        || !matches!(to.kind, ir::DamageKind::Combat)
        || !matches!(by.kind, ir::DamageKind::Combat)
        || !matches!(to.source_kind, ir::ObjectKind::Any)
        || !matches!(to.sources, ir::ObjectFilter::Any)
        || !matches!(by.source_kind, ir::ObjectKind::Permanent)
        || !matches!(by.recipients, ir::DamageRecipients::Any)
    {
        return None;
    }
    let ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(object)) = &to.recipients else {
        return None;
    };
    let ir::ObjectFilter::SameObject(source) = &by.sources else {
        return None;
    };
    let same = if let (
        ir::ObjectRef::Target { slot: a, index: i },
        ir::ObjectRef::Target { slot: b, index: j },
    ) = (object, source)
    {
        a.0 == b.0 && i == j
    } else {
        matches!(
            (object, source),
            (ir::ObjectRef::Source, ir::ObjectRef::Source)
                | (ir::ObjectRef::EventSubject, ir::ObjectRef::EventSubject)
        )
    };
    same.then_some(object)
}

/// A shield of `amount` on the announced target.
fn shield(
    lowering: &mut Lowering,
    scope: &mut Scope,
    slot: ir::TargetSlot,
    index: u16,
    amount: &ir::Expr,
) -> Lowered<()> {
    let target = objects::lower_object(lowering, scope, &ir::ObjectRef::Target { slot, index })?;
    emit_shield(lowering, scope, target, amount)
}

fn emit_shield(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: Register,
    amount: &ir::Expr,
) -> Lowered<()> {
    let count = super::values::lower_int(lowering, scope, amount)?;
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::CreatePreventionShield));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreatePreventionShield,
        inputs: vec![target, count],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(())
}

/// "If that creature would die this turn, exile it instead." The engine
/// replaces the announced target's death until end of turn (rules 614.1a
/// and 700.4): it moves to exile and not to the graveyard.
fn dying_exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    slot: ir::TargetSlot,
    index: u16,
) -> Lowered<()> {
    let target = objects::lower_object(lowering, scope, &ir::ObjectRef::Target { slot, index })?;
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: vizier_rules::DurationKind::UntilEndOfTurn,
    });
    scope.emitter.require(Capability::CoreAction(
        ActionKind::CreateDyingCreatureExileReplacement,
    ));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CreateDyingCreatureExileReplacement,
        inputs: vec![target, duration],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(())
}

fn redirect_to_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    damage: &ir::DamageEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    // The deployed action takes an object, a player and a positive damage
    // budget. Its duration is the current turn and it redirects all of each
    // covered event up to that budget.
    if let ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(recipient)) =
        &damage.recipients
        && covers_each_damage(&damage.grouping)
        && matches!(damage.subject, ir::DamageSubject::Recipient)
        && matches!(damage.kind, ir::DamageKind::Any)
        && matches!(damage.source_kind, ir::ObjectKind::Any)
        && matches!(damage.sources, ir::ObjectFilter::Any)
        && matches!(duration, ir::Duration::EndOfTurn)
        && let ir::ReplacementLimit::TotalDamage(ir::Expr::Constant(amount)) = limit
        && *amount > 0
        && let Some([super::bindings::DamageReplacementFact::RedirectAllTo(player)]) =
            super::body::damage_replacement_facts(body).as_deref()
    {
        if matches!(recipient, ir::ObjectRef::Source)
            && matches!(player, ir::PlayerRef::OwnerOf(object) if matches!(object.as_ref(),ir::ObjectRef::Source))
            && scope.resolution == super::bindings::Resolution::Activated
        {
            let program = crate::compiler_prevention::source_owner_redirection(*amount)
                .expect("positive amount");
            return Ok(scope.emitter.install_unbound_sole_program(program));
        }
        let target = objects::lower_object(lowering, scope, recipient)?;
        let player = super::players::lower_player(lowering, scope, player)?;
        let amount = scope.emitter.constant(*amount);
        super::operation::apply(
            scope,
            ActionKind::CreateDamageRedirectionToPlayer,
            vec![target, player, amount],
            1,
        );
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod entry_profile_tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    #[test]
    fn entry_characteristic_profiles_normal_and_catalog() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000173",
            "name":"Generic Malleable Construct", "layout":"normal", "mana_cost":"{4}",
            "type_line":"Artifact Creature — Shapeshifter",
            "oracle_text":"As this creature enters, it becomes your choice of a 3/3 artifact creature, a 2/2 artifact creature with flying, or a 1/6 Wall artifact creature with defender in addition to its other types. (A creature with defender can't attack.)",
            "power":"*", "toughness":"*"
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let choice = vizier_content_magic::decode_entry_characteristics(&card.abilities[0].program)
            .unwrap()
            .unwrap();
        assert_eq!(choice.options.len(), 3);
        assert_eq!(
            (choice.options[0].power, choice.options[0].toughness),
            (3, 3)
        );
        assert_eq!(choice.options[1].keywords, [crate::GrantedKeyword::Flying]);
        assert_eq!(choice.options[2].add_subtype.as_deref(), Some("Wall"));
        assert_eq!(
            choice.options[2].keywords,
            [crate::GrantedKeyword::Defender]
        );
        assert!(
            card.abilities[0]
                .keywords
                .contains(&crate::GrantedKeyword::Flying)
        );
        assert!(
            card.abilities[0]
                .keywords
                .contains(&crate::GrantedKeyword::Defender)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn entry_characteristic_profiles_refuse_missing_and_duplicate_operands() {
        use oracle_ir_grammar::model::mtg_types::CardType;

        let option: Vec<ir::Change> = serde_json::from_value(serde_json::json!([
            {"kind":"Copiable","args":[{"kind":"SetBasePowerToughness","args":{"power":{"kind":"Constant","args":3},"toughness":{"kind":"Constant","args":3}}}]},
            {"kind":"Copiable","args":[{"kind":"AddCardType","args":"Artifact"}]},
            {"kind":"Copiable","args":[{"kind":"AddCardType","args":"Creature"}]}
        ])).unwrap();
        assert!(entry_profile(&mut Lowering::default(), &option).is_some());
        let change: ir::EventChange = serde_json::from_value(
            serde_json::json!({"Entry":{"ChooseChanges":[option.clone(), option.clone()]}}),
        )
        .unwrap();
        assert!(
            entry_profiles(
                &mut Lowering::default(),
                &[option.clone(), option.clone()],
                &change
            )
            .is_err()
        );

        // The card types are compared with those of the face.
        let face = [CardType::Artifact, CardType::Creature];
        assert!(adds_exactly(&option, &face));
        let mut missing = option.clone();
        missing.pop();
        assert!(!adds_exactly(&missing, &face));
        let mut duplicate = option.clone();
        duplicate.push(option[0].clone());
        assert!(entry_profile(&mut Lowering::default(), &duplicate).is_none());
        let mut noncopiable = option.clone();
        if let ir::Change::Copiable(parts) = &option[0] {
            noncopiable[0] = parts[0].clone();
        }
        assert!(entry_profile(&mut Lowering::default(), &noncopiable).is_none());
    }
}
