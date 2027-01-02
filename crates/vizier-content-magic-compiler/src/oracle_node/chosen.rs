//! Public controller choices on resolution (608.2d). A choice binds a
//! domain. The change owner supplies its recipient and duration. The shared
//! continuation owns the whole decision, including target validation and
//! captures. No instruction may run ahead of it or follow its return.

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Host, Lowered, Lowering, NodeCapability};
use super::continuous::Effect;
use super::frame::NodeBody;
use crate::gather::Gather as _;
use crate::{PermanentType, TargetSpec, TextWordDomain};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::{chosen_colors, chosen_creature_type};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

pub(crate) fn controlled_choice(
    body: &ir::Program,
) -> Option<(&ir::ValueKind, &ir::ChoiceTerms, &ir::Operation)> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers,
                    kind,
                    terms,
                },
            ..
        },
        ir::Instruction::Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    public_controller(choosers, terms).then_some((kind, terms, operation))
}

pub(crate) fn exactly(terms: &ir::ChoiceTerms, count: i64) -> bool {
    matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(value)) if value == count)
}

pub(super) fn chosen_words(body: &ir::Program) -> Option<(TextWordDomain, &ir::Operation)> {
    let (kind, terms, operation) = controlled_choice(body)?;
    if !terms.ordered || !exactly(terms, 2) || !terms.options.is_empty() {
        return None;
    }
    let domain = if matches!(kind, ir::ValueKind::ColorWord) {
        TextWordDomain::Color
    } else if matches!(kind, ir::ValueKind::BasicLandType) {
        TextWordDomain::BasicLandType
    } else {
        return None;
    };
    Some((domain, operation))
}

pub(crate) fn word_roles(changes: &[ir::Change], domain: TextWordDomain) -> bool {
    let [ir::Change::ReplaceWord { from, to }] = changes else {
        return false;
    };
    let (family, first, second) = match domain {
        TextWordDomain::Color => (
            "ColorWord",
            "TheFirstChosenColorWord",
            "TheSecondChosenColorWord",
        ),
        TextWordDomain::BasicLandType => (
            "LandTypeWord",
            "TheFirstChosenLandType",
            "TheSecondChosenLandType",
        ),
        TextWordDomain::ColorOrBasicLandType => return false,
    };
    let is_role = |operand: &ir::Operand, name| {
        matches!(operand, ir::Operand::Vocabulary { family: word_family, form }
            if word_family == family && form == name)
    };
    is_role(from, first) && is_role(to, second)
}

#[derive(Debug)]
pub(super) enum Choice {
    /// A card name, which only a filter of this resolution reads.
    CardName(crate::NameRestriction),
    CreatureType {
        except_wall: bool,
    },
    Keyword(Vec<crate::GrantedKeyword>),
    Filter(Vec<ir::ObjectSet>),
    Color,
    /// "The color of its controller's choice": the controller of the object
    /// in this target register chooses (rules 608.2d and 109.4).
    ColorByController(vizier_rules::Register),
    Colors,
    LandType,
    ActivatedLandType(vizier_rules::Register),
    Number(i64, i64),
    Complete(Box<NodeBody>),
}

/// Whether the one value that the choice leaves out is the creature type Wall.
pub(super) fn leaves_out_wall(terms: &ir::ChoiceTerms) -> bool {
    matches!(terms.except.as_slice(), [ir::Operand::Vocabulary { family, form }]
        if family == "CreatureType" && form == "Wall")
}

pub(crate) fn public_controller(choosers: &ir::PlayerSet, terms: &ir::ChoiceTerms) -> bool {
    terms.except.is_empty() && chooses_publicly(choosers, terms)
}

/// A public choice of the controller, whatever values it leaves out.
fn chooses_publicly(choosers: &ir::PlayerSet, terms: &ir::ChoiceTerms) -> bool {
    matches!(
        choosers,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) && !terms.secret
        && !terms.unchosen
        && !terms.random
}

/// A public, contiguous integer domain stored on the source (rule 608.2d).
pub(super) fn number_range(
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> Option<(i64, i64)> {
    if kind != ir::ValueKind::Number
        || !public_controller(choosers, terms)
        || terms.ordered
        || !exactly(terms, 1)
    {
        return None;
    }
    let (ir::Operand::Integer(minimum), rest) = terms.options.split_first()? else {
        return None;
    };
    let maximum = rest.iter().try_fold(*minimum, |previous, item| {
        let ir::Operand::Integer(value) = item else {
            return None;
        };
        (previous.checked_add(1)? == *value).then_some(*value)
    })?;
    Some((*minimum, maximum))
}

pub(crate) fn nonempty_colors(terms: &ir::ChoiceTerms) -> bool {
    !terms.ordered
        && terms.options.is_empty()
        && matches!(terms.count, ir::ChoiceCount::AtLeast(ir::Expr::Constant(1)))
}

/// The unrestricted five-color domain, with no operands that narrow it.
fn any_color(options: &[ir::Operand]) -> bool {
    options.is_empty()
        || matches!(options,
            [ir::Operand::Term { family, form, operands }]
                if family == "ChoosableColor" && form == "AnyColor" && operands.is_empty())
}

/// Bind the independently lowered public choice inside a player action cost.
pub(super) fn bind_payment_choice(scope: &mut Scope, operation: &ir::Operation) -> bool {
    if let ir::Operation::ChooseValue {
        choosers,
        kind,
        terms,
    } = operation
        && matches!(kind, ir::ValueKind::Color)
        && public_controller(choosers, terms)
        && nonempty_colors(terms)
        && scope.choice.is_none()
    {
        scope.choice = Some(Choice::Colors);
        return true;
    }
    false
}

/// Ask the controller for a color and record it on the source.
fn record_source_color(scope: &mut Scope, source: vizier_rules::Register) {
    use vizier_rules::{
        Capability, DecisionKind, Operation, ProposalKind, SelectorKind, ValueType,
    };
    let player = scope.controller();
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let color = scope.emitter.register(ValueType::Color);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.require(Capability::ChoiceRecordProposal);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::ColorOptions,
        inputs: vec![],
        maximum: 5,
    });
    scope.emitter.push(Operation::Choose {
        out: color,
        player,
        options,
        kind: DecisionKind::Color,
        continuation_slot,
        maximum: 1,
    });
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::RecordChosenValue,
        inputs: vec![source, color],
    });
}

/// Ask the controller for a card name and record it on the source.
fn record_source_name(
    scope: &mut Scope,
    source: vizier_rules::Register,
    restriction: crate::NameRestriction,
) {
    use vizier_rules::{Capability, Operation, ProposalKind};
    scope.choice = Some(Choice::CardName(restriction));
    let name = super::chosen_filter::card_name(scope).expect("the open name choice");
    scope.choice = None;
    let source = super::objects::as_target(scope, source);
    scope.emitter.require(Capability::ChoiceRecordProposal);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::RecordChosenValue,
        inputs: vec![source, name],
    });
}

/// Ask for the basic land type of an activated change of a target.
fn ask_activated_land_type(scope: &mut Scope) -> vizier_rules::Register {
    use vizier_rules::{Capability, DecisionKind, Operation, SelectorKind, ValueType};
    let player = scope.controller();
    scope.ability();
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let value = scope.emitter.register(ValueType::Int);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::LandTypeOptions,
        inputs: vec![],
        maximum: 17,
    });
    scope.emitter.push(Operation::Choose {
        out: value,
        player,
        options,
        kind: DecisionKind::LandType,
        continuation_slot,
        maximum: 1,
    });
    value
}

pub(super) fn bind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> Lowered<()> {
    if kind == ir::ValueKind::Direction
        && public_controller(choosers, terms)
        && exactly(terms, 1)
        && !terms.ordered
        && terms.options.is_empty()
        && scope.choice.is_none()
        && scope.unread_choice.is_none()
        && scope.chosen_direction.is_none()
        && scope.whole_step
        && scope.emitter.body_is_empty()
        && !scope.bindings.announces()
        && (matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        ) || scope.resolution == Resolution::Spell && !scope.final_step)
    {
        use vizier_rules::{ActionKind, DecisionKind, SelectorKind, ValueType};
        let count = scope.emitter.constant(2);
        let chosen = super::listed_choice::ask_from(
            scope,
            SelectorKind::BranchOptions,
            vec![count],
            DecisionKind::Branch,
            ValueType::Int,
            2,
        );
        // A stand-alone choice is the record read by a linked ability.
        // Otherwise the player rule must consume it in this resolution.
        if scope.final_step {
            super::listed_choice::read(scope, chosen);
            super::operation::apply(scope, ActionKind::RecordSourceDirection, vec![chosen], 1);
        } else {
            scope.chosen_direction = Some(chosen);
        }
        return Ok(());
    }
    // The optional controller choice is one deployed action, including its
    // decline. The enclosing flow supplies the decision role independently.
    if lowering.origin == super::context::AbilityOrigin::Printed
        && scope.resolution == Resolution::Triggered
        && scope.bindings.has_source()
        && scope.optional_payment_context
        && scope.emitter.empty_optional_body()
        && !scope.bindings.announces()
        && scope.choice.is_none()
        && let Some((minimum, maximum)) = number_range(choosers, kind, terms)
    {
        lowering.stored_number.reader = true;
        scope.choice = Some(Choice::Number(minimum, maximum));
        return Ok(());
    }
    // A public color choice records its value on the original source. The
    // source is an information input, not an announced target; a preceding
    // proposal may have caused it to leave the battlefield.
    if scope.resolution == Resolution::Activated
        && scope.extent == Extent::Step
        && scope.final_step
        && !scope.bindings.announces()
        && scope.choice.is_none()
        && lowering.single_entry_value() == Some(crate::EntryValueKind::Color)
        && kind == ir::ValueKind::Color
        && public_controller(choosers, terms)
        && !terms.ordered
        && exactly(terms, 1)
        && any_color(&terms.options)
        && let Some(source) = scope.source_counter_choice.take()
    {
        record_source_color(scope, source);
        return Ok(());
    }
    // The name of an enters trigger is a record of the source, which its
    // static abilities read.
    if matches!(kind, ir::ValueKind::CardName)
        && scope.resolution == Resolution::Triggered
        && scope.source_entry
        && scope.final_step
        && scope.emitter.body_is_empty()
        && scope.choice.is_none()
        && public_controller(choosers, terms)
        && let Some(restriction) = named_cards(&terms.options)
        && matches!(lowering.entry_value, Some(super::replacement::EntryChoice::Single(
            crate::EntryValueKind::CardName(declared),
        )) if declared == restriction)
        && let Some(source) = scope.source_object()
    {
        record_source_name(scope, source, restriction);
        return Ok(());
    }
    if kind == ir::ValueKind::Recipient {
        return super::chosen_recipient::bind(lowering, scope, operation, choosers, terms);
    }
    if kind == ir::ValueKind::Player
        && let Some(players) = offered_player_set(choosers, terms)
    {
        return ask_player_set(lowering, scope, operation, players);
    }
    if kind == ir::ValueKind::Color
        && matches!(choosers, ir::PlayerSet::All)
        && any_color(&terms.options)
        && super::player_types::bind_colors(lowering, scope, terms)
    {
        return Ok(());
    }
    if let Some(result) =
        super::listed_choice::bind(lowering, scope, operation, choosers, kind, terms)
    {
        return result;
    }
    let gap = unasked(scope, choosers, kind, terms);
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    // Wall is the only creature type that the engine can leave out.
    let except_wall = kind == ir::ValueKind::CreatureType && leaves_out_wall(terms);
    if kind == ir::ValueKind::CreatureType && !terms.except.is_empty() && !except_wall {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("creature type choice that leaves out a type"),
        ));
    }
    if let Some(target) = target_controller_chooses(scope, choosers, kind, terms)
        && scope.choice.is_none()
        && scope.extent == Extent::Step
        && !scope.final_step
        && scope.emitter.body_is_empty()
        && scope.resolution == Resolution::Activated
    {
        scope.choice = Some(Choice::ColorByController(target));
        return Ok(());
    }
    let allowed = if except_wall {
        chooses_publicly(choosers, terms)
    } else {
        public_controller(choosers, terms)
    };
    if !allowed
        || terms.ordered
        || scope.choice.is_some()
        || kind == ir::ValueKind::Color && scope.unread_choice.is_some()
        || scope.extent != Extent::Step
        || scope.final_step
        || !scope.emitter.body_is_empty()
        || !matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
    {
        return Err(refuse(lowering));
    }
    let one = matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1)));
    let options = terms.options.as_slice();
    scope.choice = Some(
        if matches!(kind, ir::ValueKind::LandType)
            && one
            && options.is_empty()
            && scope.resolution == Resolution::Triggered
        {
            Choice::LandType
        } else if matches!(kind, ir::ValueKind::LandType)
            && one
            && options.is_empty()
            && scope.resolution == Resolution::Activated
            && scope.bindings.single_permanent_target()
        {
            Choice::ActivatedLandType(ask_activated_land_type(scope))
        } else if matches!(kind, ir::ValueKind::CardName | ir::ValueKind::Name)
            && one
            && let Some(restriction) = named_cards(options)
        {
            Choice::CardName(restriction)
        } else if matches!(kind, ir::ValueKind::CreatureType)
            && one
            && options.is_empty()
            && scope.resolution != Resolution::Triggered
        {
            Choice::CreatureType { except_wall }
        } else if kind == ir::ValueKind::Filter
            && one
            && scope.resolution == Resolution::Spell
            && options.len() >= 2
            && options.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        {
            Choice::Filter(lowering.each("options", options, |lowering, item| {
                if let ir::Operand::Objects(
                    set @ ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        kind: ir::ObjectKind::Permanent,
                        ..
                    },
                ) = item
                {
                    Ok(set.clone())
                } else {
                    Err(refuse(lowering))
                }
            })?)
        } else if kind == ir::ValueKind::Ability && one && scope.resolution == Resolution::Activated
        {
            Choice::Keyword(super::listed_choice::printed(lowering, operation, options)?)
        } else if matches!(kind, ir::ValueKind::Color)
            && one
            && scope.resolution != Resolution::Triggered
            && any_color(options)
        {
            Choice::Color
        } else if matches!(kind, ir::ValueKind::Color)
            && nonempty_colors(terms)
            && scope.resolution != Resolution::Triggered
        {
            Choice::Colors
        } else {
            return Err(refuse(lowering));
        },
    );
    Ok(())
}

/// Link a public choice made on resolution to its source's static readers
/// (rule 607). A choice used within a sequence keeps its local register.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LastPlayer {
    #[default]
    Unbound,
    Writer,
    Reader,
}

impl LastPlayer {
    pub(super) fn binding(ordinal: usize, abilities: &[ir::Ability]) -> Self {
        let mut writers = abilities.iter().enumerate().filter(|(_, ability)| {
            let mut item = *ability;
            while let ir::Ability::WithPresentation { ability, .. } = item {
                item = ability;
            }
            let ir::Ability::Triggered {
                event: ir::EventSpec::Turn { .. },
                announcement,
                body,
                ..
            } = item
            else {
                return false;
            };
            let [
                ir::Instruction::Effect {
                    operation:
                        ir::Operation::ChooseValue {
                            choosers,
                            kind: ir::ValueKind::Player,
                            terms,
                        },
                    ..
                },
            ] = body.instructions.as_slice()
            else {
                return false;
            };
            announcement.targets.is_empty()
                && announcement.modes.is_none()
                && matches!(
                    offered_player_set(choosers, terms),
                    Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
                )
        });
        match (writers.next(), writers.next()) {
            (Some((index, _)), None) if index == ordinal => Self::Writer,
            (Some(_), None) => Self::Reader,
            (None, _) | (Some(_), Some(_)) => Self::Unbound,
        }
    }
}

/// The printed player set of "choose a player ...", "choose an opponent ...",
/// or a narrowed player choice made by the controller as the ability resolves.
fn offered_player_set<'a>(
    choosers: &ir::PlayerSet,
    terms: &'a ir::ChoiceTerms,
) -> Option<&'a ir::PlayerSet> {
    if !public_controller(choosers, terms) || terms.ordered || !exactly(terms, 1) {
        return None;
    }
    let [ir::Operand::Players(players)] = terms.options.as_slice() else {
        return None;
    };
    Some(players)
}

/// Ask the controller to choose one player from a printed player set (rule
/// 608.2d). Unfiltered sets use their fixed domains; filtered sets gather
/// their matching players into a `PlayerSubset` decision domain.
fn ask_player_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
) -> Lowered<()> {
    if matches!(players, ir::PlayerSet::All) {
        return ask_player(lowering, scope, operation, false, false);
    }
    if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        if lowering.last_player == LastPlayer::Writer
            && lowering.origin == super::context::AbilityOrigin::Printed
            && scope.resolution == Resolution::Triggered
            && scope.emitter.body_is_empty()
            && let Some(source) = scope.source_object()
        {
            use vizier_rules::{Capability, Operation, ProposalKind};
            ask_player(lowering, scope, operation, true, false)?;
            let chosen = scope
                .resolution_player
                .expect("the public choice bound a player");
            scope.emitter.require(Capability::ChoiceRecordProposal);
            scope.emitter.push(Operation::ProposeEvent {
                kind: ProposalKind::RecordChosenValue,
                inputs: vec![source, chosen],
            });
            return Ok(());
        }
        return ask_player(lowering, scope, operation, true, false);
    }
    if !can_ask(lowering, scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("player choice outside the resolution of a stack object"),
        ));
    }
    let chosen = ask_among(lowering, scope, ("Operation", operation), players)?;
    scope.resolution_player = Some(chosen);
    scope.named_players.push(chosen);
    lowering.chooses_player = true;
    Ok(())
}

/// The controller chooses one player of a set that the game describes, such
/// as the players tied for the lowest life total (rule 608.2d). The matching
/// players are gathered into the offered options. Work: linear in the players.
pub(super) fn ask_among<T: serde::Serialize>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (kind, node): (&'static str, &T),
    players: &ir::PlayerSet,
) -> Lowered<vizier_rules::Register> {
    let visited = lowering.field("options", |lowering| {
        super::players::visited_players(lowering, scope, players)
    })?;
    let chosen = match visited {
        super::players::Visited::One(player) => player,
        super::players::Visited::Each(_) | super::players::Visited::LegalTarget(_) => {
            use vizier_rules::{
                Capability, DecisionKind, GATHERED_PLAYERS_CAPTURE, Operation, SelectorKind,
                ValueType,
            };
            let Some(set) =
                super::receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
            else {
                return Err(lowering.refuse(
                    kind,
                    node,
                    NodeCapability::Engine(super::receipt::GATHERED_SETS_SPENT),
                ));
            };
            super::players::each_player(
                scope,
                visited,
                super::players::Timing::TurnOrder,
                |scope, item| {
                    scope.emitter.push(Operation::Capture {
                        capture_tag: set,
                        value: item,
                    });
                },
            );
            let matching = super::receipt::load(scope, set, ValueType::PlayerSet);
            let options = scope.emitter.register(ValueType::DecisionOptionSet);
            let chosen = scope.emitter.register(ValueType::Player);
            let player = scope.controller();
            let continuation_slot = scope.emitter.continuation();
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.require(Capability::PlayerDecision);
            scope.emitter.push(Operation::Select {
                out: options,
                selector: SelectorKind::PlayerChoiceOptions,
                inputs: vec![matching],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            scope.emitter.push(Operation::Choose {
                out: chosen,
                player,
                options,
                kind: DecisionKind::Player,
                continuation_slot,
                maximum: 1,
            });
            chosen
        }
    };
    Ok(chosen)
}

/// Ask the controller for one player where the choice is printed (rule
/// 608.2d), or let the game draw one. Later instructions of the program read
/// the answer.
pub(super) fn ask_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    opponents: bool,
    by_chance: bool,
) -> Lowered<()> {
    if !can_ask(lowering, scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("player choice outside the resolution of a stack object"),
        ));
    }
    let chosen = asked(scope, opponents, by_chance);
    scope.resolution_player = Some(chosen);
    scope.named_players.push(chosen);
    lowering.chooses_player = true;
    Ok(())
}

/// The opponent that makes a choice which the text gives to "an opponent".
/// The controller names that player on resolution (rule 608.2d), once for one
/// instruction.
pub(super) fn one_opponent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<vizier_rules::Register> {
    if let Some(opponent) = scope.choosing_opponent {
        return Ok(opponent);
    }
    if !can_ask(lowering, scope) {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine("player choice outside the resolution of a stack object"),
        ));
    }
    let opponent = asked(scope, true, false);
    scope.choosing_opponent = Some(opponent);
    Ok(opponent)
}

/// The opponent of a clash that a later part names as "that player". The
/// controller chooses the player before the clash (rule 701.30b), so that the
/// clash and the later part read one register.
pub(super) fn clash_opponent(scope: &mut Scope) -> vizier_rules::Register {
    fresh_opponent(scope)
}

/// An independent choice on resolution, without reusing a previous answer.
pub(super) fn fresh_opponent(scope: &mut Scope) -> vizier_rules::Register {
    asked(scope, true, false)
}

/// Whether the program can wait for a player here. An activated ability
/// without a target can be a mana ability, which does not wait for a decision
/// (rule 605.1a).
pub(super) fn can_ask(lowering: &Lowering, scope: &Scope) -> bool {
    let resolves = match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => false,
    };
    resolves && scope.loop_player.is_none() && scope.choice.is_none()
}

/// The controller's question for one player, and the register of the answer.
fn asked(scope: &mut Scope, opponents: bool, by_chance: bool) -> vizier_rules::Register {
    use vizier_rules::{Capability, DecisionKind, Operation, SelectorKind, ValueType};
    let player = scope.controller();
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let chosen = scope.emitter.register(ValueType::Player);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: if opponents {
            SelectorKind::OpponentChoiceOptions
        } else {
            SelectorKind::PlayerChoiceOptions
        },
        inputs: vec![],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::Choose {
        out: chosen,
        player,
        options,
        kind: if by_chance {
            DecisionKind::PlayerAtRandom
        } else {
            DecisionKind::Player
        },
        continuation_slot,
        maximum: 1,
    });
    chosen
}

/// The one targeted permanent whose controller chooses a color.
fn target_controller_chooses(
    scope: &Scope,
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> Option<vizier_rules::Register> {
    let ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)) = choosers else {
        return None;
    };
    let ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    } = object.as_ref()
    else {
        return None;
    };
    let public = !terms.secret && !terms.unchosen && !terms.random && terms.except.is_empty();
    (kind == ir::ValueKind::Color
        && public
        && any_color(&terms.options)
        && !terms.ordered
        && exactly(terms, 1))
    .then(|| scope.bindings.target(0, 0))
    .flatten()
    .filter(|target| target.permanent && scope.bindings.single_permanent_target())
    .map(|target| target.register)
}

/// What the engine lacks for a choice that no owner asks.
fn unasked(
    scope: &Scope,
    choosers: &ir::PlayerSet,
    kind: ir::ValueKind,
    terms: &ir::ChoiceTerms,
) -> &'static str {
    use ir::ValueKind as K;
    if terms.random {
        return "random choice of a value";
    }
    if terms.secret {
        return "secret choice of a value";
    }
    if !public_controller(choosers, terms) {
        return "value choice that another player makes or that leaves out values";
    }
    if terms.ordered {
        return "ordered choice of two words";
    }
    if !exactly(terms, 1) {
        return "choice of several values";
    }
    match kind {
        K::Color | K::CreatureType | K::BasicLandType | K::Ability => {
            if scope.final_step || scope.extent == Extent::Whole {
                "value choice that nothing in its resolution reads"
            } else if scope.choice.is_some() || scope.unread_choice.is_some() {
                "second value choice of one resolution"
            } else {
                "value choice in this resolution"
            }
        }
        K::CardType | K::PermanentType => "card type choice during a resolution",
        K::CardName | K::Name => "restricted or later card name choice during a resolution",
        K::Number => "number choice during a resolution",
        K::Parity => "parity choice during a resolution",
        K::Player | K::Recipient => "player choice during a resolution",
        K::LandType | K::NonbasicLandType => "land type choice from this list",
        K::Word | K::ColorWord | K::Letter => "word choice during a resolution",
        K::ColorOrColorless => "choice of a color or colorless",
        K::Direction => "direction choice during a resolution",
        K::Filter | K::Object => "choice of a described set during a resolution",
        K::Action | K::PlaneswalkerType | K::ColorAndCreatureType | K::MagicArtist => {
            "choice of this kind of value"
        }
    }
}

pub(crate) fn first_basic_lands(parts: &[ir::ObjectFilter]) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::SuperType;
    parts.len() == 3
        && parts
            .iter()
            .any(|p| matches!(p, F::CardType(CardType::Land)))
        && parts
            .iter()
            .any(|p| matches!(p, F::Supertype(SuperType::Basic)))
        && parts.iter().any(|p| matches!(p, F::NthChosen(0)))
}

pub(crate) fn second_land_type(value: &ir::Operand) -> bool {
    matches!(value, ir::Operand::Term { family, form, operands }
        if family == "LandTypeVariable" && form == "TheSecondChosenLandType" && operands.is_empty())
}

pub(crate) fn controlled_chosen_type(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    let F::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 3
        && parts
            .iter()
            .any(|p| matches!(p, F::CardType(CardType::Creature)))
        && parts.iter().any(|p| {
            matches!(
                p,
                F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        })
        && parts
            .iter()
            .any(|p| matches!(p, F::Chosen(ir::ValueKind::CreatureType)))
}

fn tribal_pump(lowering: &mut Lowering, effect: &Effect<'_>) -> Lowered<NodeBody> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "EffectSubjects",
            effect.affected,
            NodeCapability::Engine("chosen creature type modifier of this form"),
        )
    };
    let [
        ir::Change::Pump {
            power: ir::Expr::Constant(power),
            toughness: ir::Expr::Constant(toughness),
        },
        rest @ ..,
    ] = effect.changes
    else {
        return Err(invalid(lowering));
    };
    let keyword = match rest {
        [] => None,
        [ir::Change::GrantKeyword(keyword)] => Some(super::keyword::marker(lowering, keyword)?),
        _ => return Err(invalid(lowering)),
    };
    let program = vizier_content_magic::chosen_type_pump_program(*power, *toughness, keyword);
    Ok(NodeBody {
        keywords: keyword.into_iter().gather(),
        continuous: crate::compiler_chosen_type_pump::pump_contributions(keyword),
        ..NodeBody::from_program(program)
    })
}

/// Whether a change takes the color that this resolution chooses.
pub(super) fn reads_color(change: &ir::Change) -> bool {
    matches!(change, ir::Change::ChosenColor { .. })
        || matches!(change, ir::Change::GrantKeyword(ir::Keyword::Protection(quality))
            if super::keyword::source_chosen_color(quality))
}

/// A single announced object whose color can be changed on resolution.
/// Mixed-domain bindings are admitted only by the target owner after it has
/// checked both the stack and battlefield predicates.
fn color_target(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    if !matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        })
    ) {
        return false;
    }
    let Some(target) = scope.bindings.single_target() else {
        return false;
    };
    target.permanent
        || (!scope.bindings.optional_groups.contains(&0)
            && (scope.bindings.spell_targets.contains(&target.register)
                || scope
                    .bindings
                    .spell_or_permanent_targets
                    .contains(&target.register)))
}

/// Whether the ordinary creation takes the open choice. The choice is made as
/// the effect resolves and before it begins (rule 608.2d), so every recipient
/// and every change of the ordinary path can read its register. A change of
/// one object by one value keeps its deployed program.
pub(super) fn open_for_creation(scope: &mut Scope, effect: &Effect<'_>) -> bool {
    let ir::EffectSubjects::Objects(objects) = effect.affected else {
        return false;
    };
    if !matches!(effect.source, ir::ObjectRef::Source)
        || !(matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
            || matches!(scope.choice, Some(Choice::CreatureType { .. }))
                && matches!(effect.changes, [ir::Change::Rule(_)]))
    {
        return false;
    }
    match scope.choice {
        Some(Choice::ColorByController(_)) => {
            if !effect.changes.iter().any(reads_color) {
                return false;
            }
            super::chosen_filter::color(scope);
            true
        }
        Some(Choice::Color) => {
            let source = matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source));
            let target = scope.bindings.single_permanent_target()
                && matches!(
                    objects,
                    ir::ObjectSet::One(ir::ObjectRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0
                    })
                )
                || color_target(scope, objects)
                    && matches!(
                        effect.changes,
                        [ir::Change::ChosenColor {
                            mode: ir::ChangeMode::Set
                        }]
                    );
            let deployed = scope.final_step && effect.changes.len() == 1 && (source || target);
            if deployed || !effect.changes.iter().any(reads_color) {
                return false;
            }
            // The source is validated ahead of the decision, so that the
            // position of the decision can be rebuilt.
            if source {
                scope.source();
            }
            super::chosen_filter::color(scope);
            true
        }
        // The filters ask for the type as they are lowered. A change of type
        // asks for it here.
        Some(Choice::CreatureType { .. }) => {
            let changes_type = effect.changes.iter().any(|change| {
                matches!(
                    change,
                    ir::Change::ChosenType {
                        kind: ir::ValueKind::CreatureType,
                        ..
                    }
                )
            });
            // A type that stays beside the printed ones has no program of
            // its own.
            let replaces_type = effect.changes.iter().any(|change| {
                matches!(
                    change,
                    ir::Change::ChosenType {
                        mode: ir::ChangeMode::Set,
                        ..
                    }
                )
            });
            let tribal = scope.final_step
                && scope.resolution == Resolution::Spell
                && matches!(objects, ir::ObjectSet::Zone { filter, .. }
                    if controlled_chosen_type(filter));
            // The deployed program of one chosen type on the source or on the
            // object that it is attached to.
            let deployed = scope.final_step
                && scope.resolution == Resolution::Activated
                && matches!(effect.duration, ir::Duration::EndOfTurn)
                && effect.changes.len() == 1
                && replaces_type
                && !scope.bindings.announces()
                && matches!(
                    objects,
                    ir::ObjectSet::One(
                        ir::ObjectRef::Source | ir::ObjectRef::AttachedToCurrentOrLastKnown(_)
                    )
                );
            if tribal || deployed {
                return false;
            }
            if changes_type {
                if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
                    scope.source();
                }
                super::chosen_filter::subtype(scope);
            }
            true
        }
        Some(
            Choice::Keyword(_)
            | Choice::Filter(_)
            | Choice::Colors
            | Choice::LandType
            | Choice::ActivatedLandType(_)
            | Choice::Number(..)
            | Choice::CardName(_)
            | Choice::Complete(_),
        )
        | None => false,
    }
}

pub(super) fn consume(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    use ir::{Change, ChangeMode, Duration, EffectSubjects, ObjectRef as R, ObjectSet as S};
    let gap = unapplied(scope);
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    let EffectSubjects::Objects(objects) = effect.affected else {
        return Err(invalid(lowering));
    };
    if (!scope.final_step && !matches!(scope.choice, Some(Choice::ActivatedLandType(_))))
        || !matches!(effect.source, R::Source)
        || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        return Err(invalid(lowering));
    }
    let unannounced = !scope.bindings.announces();
    let attached = unannounced
        && lowering.host == Some(Host::Typed(PermanentType::Creature))
        && matches!(objects, S::One(R::AttachedToCurrentOrLastKnown(holder)) if matches!(holder.as_ref(), R::Source));
    let target = scope.bindings.single_permanent_target()
        && matches!(
            objects,
            S::One(R::Target {
                slot: ir::TargetSlot(0),
                index: 0
            })
        );
    // The choice and the grant are separate nodes. The latter captures both
    // the announced incarnation and the selected land subtype.
    if let Some(Choice::ActivatedLandType(value)) = scope.choice.as_ref()
        && target
        && matches!(effect.duration, Duration::EndOfTurn)
        && let [Change::GrantKeyword(ir::Keyword::Landwalk(filter))] = effect.changes
        && let ir::ObjectFilter::AllOf(parts) = filter.as_ref()
        && parts.len() == 2
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::Chosen(ir::ValueKind::LandType)))
        && parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Snow)
            )
        })
        && scope.continuous.is_empty()
        && scope.emitter.capture_available(0)
        && scope.emitter.capture_available(1)
    {
        use vizier_rules::{
            ActionKind, Capability, CaptureKind, CaptureSpec, DurationKind, Operation, ValueType,
        };
        let value = *value;
        let target = scope.bindings.target(0, 0).expect("single target").register;
        let ability = scope.ability();
        for (tag, kind, value_type, register) in [
            (1, CaptureKind::LockedTarget, ValueType::Target, target),
            (0, CaptureKind::ChosenValue, ValueType::Int, value),
        ] {
            scope.emitter.capture(CaptureSpec {
                tag,
                kind,
                value_type,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: tag,
                value: register,
            });
        }
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        });
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::CreateContinuousEffect));
        scope.emitter.push(Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        });
        scope.continuous.push(
            crate::compiler_static::ice::captured_snow_land_type_landwalk_program_with_captures(
                1, 0,
            ),
        );
        scope.choice = None;
        scope.chosen_snow_landwalk = true;
        return Ok(());
    }
    let body = match (
        scope.choice.as_ref(),
        scope.resolution,
        effect.duration,
        effect.changes,
    ) {
        (
            Some(Choice::LandType),
            Resolution::Triggered,
            Duration::EndOfTurn,
            [Change::GrantKeyword(ir::Keyword::Landwalk(filter))],
        ) if unannounced
            && matches!(objects, S::One(R::Source))
            && matches!(
                filter.as_ref(),
                ir::ObjectFilter::Chosen(ir::ValueKind::LandType)
            ) =>
        {
            fixed(
                crate::compiler_value_choice::lower_source_land_type_ability(),
                crate::compiler_static::ice::captured_land_type_landwalk_program(),
            )
        }
        (Some(Choice::Keyword(keywords)), Resolution::Activated, _, _)
            if source_modes(scope, effect) =>
        {
            keyword_modes(lowering, operation, effect, keywords)?
        }
        (
            Some(Choice::CreatureType { .. }),
            Resolution::Activated,
            Duration::EndOfTurn,
            [
                Change::ChosenType {
                    kind: ir::ValueKind::CreatureType,
                    mode: ChangeMode::Set,
                },
            ],
        ) if unannounced => {
            if attached {
                fixed(
                    chosen_creature_type::attached_resolution(),
                    chosen_creature_type::attached_contribution(),
                )
            } else if matches!(objects, S::One(R::Source)) {
                fixed(
                    chosen_creature_type::resolution(),
                    chosen_creature_type::contribution(),
                )
            } else {
                return Err(invalid(lowering));
            }
        }
        (Some(Choice::CreatureType { .. }), Resolution::Spell, Duration::EndOfTurn, _)
            if unannounced
                && matches!(objects, S::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent, filter,
            } if controlled_chosen_type(filter)) =>
        {
            tribal_pump(lowering, effect)?
        }
        (
            Some(Choice::Color),
            resolution @ (Resolution::Activated | Resolution::Spell),
            duration,
            [change],
        ) => {
            let recipient = if target
                || color_target(scope, objects)
                    && matches!(
                        change,
                        Change::ChosenColor {
                            mode: ChangeMode::Set
                        }
                    ) {
                crate::EffectRecipient::Target
            } else if resolution == Resolution::Activated
                && unannounced
                && scope.bindings.has_source()
                && matches!(objects, S::One(R::Source))
            {
                crate::EffectRecipient::Source
            } else {
                return Err(invalid(lowering));
            };
            let lifetime = if matches!(duration, Duration::EndOfTurn) {
                vizier_rules::DurationKind::UntilEndOfTurn
            } else if matches!(duration, Duration::Indefinite) {
                vizier_rules::DurationKind::Permanent
            } else {
                return Err(invalid(lowering));
            };
            let program = crate::compiler_value_choice::color_choice(recipient, lifetime)
                .ok_or_else(|| invalid(lowering))?;
            let mut contribution =
                crate::compiler_continuous_effect::source_chosen_color_contribution();
            contribution.captures.clone_from(&program.captures);
            match change {
                Change::ChosenColor {
                    mode: ChangeMode::Set,
                } => {}
                Change::GrantKeyword(ir::Keyword::Protection(quality))
                    if super::keyword::source_chosen_color(quality)
                        && matches!(duration, Duration::EndOfTurn) =>
                {
                    use vizier_rules::{ContributionKind, Operation, Register, ValueType};
                    let color = Register::new(0, ValueType::Color);
                    contribution.operations = vec![
                        Operation::LoadCapture {
                            out: color,
                            capture_tag:
                                crate::compiler_continuous_captures::SOURCE_CHOSEN_COLOR_CAPTURE,
                        },
                        Operation::EmitContribution {
                            kind: ContributionKind::ProtectionFromCapturedColor,
                            inputs: vec![color],
                        },
                        Operation::Return,
                    ];
                }
                Change::Primitive { .. }
                | Change::PlayerRule(_)
                | Change::Rule(_)
                | Change::Pump { .. }
                | Change::DoubleStats { .. }
                | Change::SetBasePowerToughness { .. }
                | Change::AllCreatureTypes
                | Change::Colors { .. }
                | Change::ChosenAbility
                | Change::ChosenColor { .. }
                | Change::ChosenType { .. }
                | Change::AddCardType(_)
                | Change::RemoveCardType(_)
                | Change::AddSupertype(_)
                | Change::Subtypes(_)
                | Change::SetCardTypes(_)
                | Change::GrantKeyword(_)
                | Change::GrantAbility(_)
                | Change::RemoveAllAbilities
                | Change::SetController(_)
                | Change::RemoveSupertype(_)
                | Change::SwitchPowerToughness
                | Change::EntersWithCounters { .. }
                | Change::SpellCost(_)
                | Change::CantBeCountered
                | Change::ActivationRule(_)
                | Change::LosesAbility(_)
                | Change::SetLandType(_)
                | Change::CopyOf { .. }
                | Change::AddEnchantmentType(_)
                | Change::SetName(_)
                | Change::GainAbilitiesOf { .. }
                | Change::ReplaceWord { .. }
                | Change::Continuing { .. }
                | Change::Copiable(_)
                | Change::LandTypes { .. }
                | Change::CreatureTypesOf { .. }
                | Change::GrantAbilityIfAbsent(_)
                | Change::AddNames(_)
                | Change::ColorlessDamageSource
                | Change::TextOf { .. }
                | Change::Incorporate(_)
                | Change::ColorOfMana { .. }
                | Change::ChosenName
                | Change::ReplaceCardTypes(_) => return Err(invalid(lowering)),
            }
            fixed(program, contribution)
        }
        (
            Some(Choice::Colors),
            Resolution::Spell | Resolution::Activated,
            Duration::EndOfTurn,
            [
                Change::ChosenColor {
                    mode: ChangeMode::Set,
                },
            ],
        ) if target => fixed(
            chosen_colors::until_end_of_turn(),
            chosen_colors::contribution(),
        ),
        (
            Some(Choice::Colors),
            resolution,
            Duration::Indefinite,
            [
                Change::ChosenColor {
                    mode: ChangeMode::Set,
                },
            ],
        ) if (resolution == Resolution::Spell && target)
            || (resolution == Resolution::Activated && attached) =>
        {
            // The same locked-target program serves both a spell's announced
            // target and an Aura's implicit attached object.
            NodeBody {
                uses_attached_object: attached,
                ..fixed(chosen_colors::resolution(), chosen_colors::contribution())
            }
        }
        (
            Some(Choice::Colors),
            Resolution::Triggered,
            Duration::Indefinite,
            [
                Change::ChosenColor {
                    mode: ChangeMode::Set,
                },
            ],
        ) if unannounced && matches!(objects, S::One(R::Source)) && scope.optional_resolution => {
            fixed(
                chosen_colors::source_trigger_resolution(),
                chosen_colors::contribution(),
            )
        }
        _ => return Err(invalid(lowering)),
    };
    scope.choice = Some(Choice::Complete(Box::new(body)));
    Ok(())
}

/// Whether the effect gives the chosen keyword to the source of an
/// untargeted activated ability as its last instruction. The ability then has
/// one mode for each keyword.
pub(super) fn source_modes(scope: &Scope, effect: &Effect<'_>) -> bool {
    use ir::{Change, Expr};
    scope.final_step
        && scope.resolution == Resolution::Activated
        && !scope.bindings.announces()
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && matches!(
            effect.changes,
            [Change::ChosenAbility]
                | [
                    Change::Pump {
                        power: Expr::Constant(_),
                        toughness: Expr::Constant(_),
                    },
                    Change::ChosenAbility,
                ]
        )
}

/// All alternatives share the printed operands and have independent
/// captures. Choosing on resolution leaves activation targetless.
fn keyword_modes(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    keywords: &[crate::GrantedKeyword],
) -> Lowered<NodeBody> {
    let modes = lowering.each("keywords", keywords, |lowering, keyword| {
        let mut mode = Scope {
            resolution: Resolution::Activated,
            bindings: super::bindings::Bindings::with_source(),
            chosen_keyword: Some(*keyword),
            ..Scope::default()
        };
        super::continuous::create(lowering, &mut mode, operation, effect)?;
        Ok(NodeBody {
            continuous: mode.continuous,
            keywords: mode.keywords,
            ..NodeBody::from_program(mode.emitter.finish(vizier_rules::ProgramKind::Resolution))
        })
    })?;
    Ok(on_resolution(modes))
}

/// Whether the choice admits every card name. The answer of a restricted
/// choice is not checked during a resolution.
/// The cards whose names the choice admits, or nothing for a restriction
/// that no choice checks.
fn named_cards(options: &[ir::Operand]) -> Option<crate::NameRestriction> {
    match options {
        [] => Some(crate::NameRestriction::Any),
        [cards] => super::name_choice::restriction(cards),
        [_, _, ..] => None,
    }
}

/// What the engine lacks to apply a chosen value to this effect.
fn unapplied(scope: &Scope) -> &'static str {
    match scope.choice {
        Some(Choice::CardName(_)) => "effect beside a chosen card name",
        Some(Choice::Keyword(_)) => "chosen ability after another instruction",
        Some(Choice::Color | Choice::ColorByController(_)) => {
            "one chosen color for this effect in this position"
        }
        Some(Choice::Colors) => "several chosen colors for this effect in this position",
        Some(Choice::CreatureType { .. }) => "chosen creature type for this effect",
        Some(Choice::LandType | Choice::ActivatedLandType(_)) => "chosen land type for this effect",
        Some(Choice::Filter(_)) => "effect beside a choice of a described set",
        Some(Choice::Number(..)) => "effect beside a chosen number",
        Some(Choice::Complete(_)) => "second effect of a chosen value",
        None => "effect of a chosen value that the resolution does not hold",
    }
}

/// Each filter is evaluated against the battlefield when the player
/// chooses. The selected mode keeps the destruction's regeneration flag.
pub(super) fn destroy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    regeneration: bool,
) -> Lowered<()> {
    let Some(Choice::Filter(sets)) = scope.choice.take() else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("destruction beside a choice of another value"),
        ));
    };
    let modes = lowering.each("options", &sets, |lowering, set| {
        let mut mode = Scope {
            resolution: Resolution::Spell,
            extent: Extent::Whole,
            ..Scope::default()
        };
        super::operation::destroy(lowering, &mut mode, set, regeneration)?;
        Ok(NodeBody::from_program(
            mode.emitter.finish(vizier_rules::ProgramKind::Resolution),
        ))
    })?;
    scope.choice = Some(Choice::Complete(Box::new(on_resolution(modes))));
    Ok(())
}

pub(super) fn on_resolution(modes: Vec<NodeBody>) -> NodeBody {
    let mut body = super::frame::modal_body(1, 1, false, modes, Vec::new());
    body.modes
        .as_mut()
        .expect("modal body")
        .decision
        .on_resolution = true;
    body
}

fn fixed(program: vizier_rules::Program, contribution: vizier_rules::Program) -> NodeBody {
    NodeBody {
        continuous: vec![contribution],
        ..NodeBody::from_program(program)
    }
}

pub(super) fn finish(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
    choice: Choice,
    targets: Vec<TargetSpec>,
) -> Lowered<NodeBody> {
    if let Choice::Number(minimum, maximum) = choice {
        if scope.resolution == Resolution::Triggered
            && scope.optional_resolution
            && targets.is_empty()
            && scope.emitter.body_is_empty()
            && matches!(
                program.instructions.as_slice(),
                [ir::Instruction::Optional { .. }]
            )
            && let Some(program) = crate::compiler_stored_integer::lower_resolution(
                0,
                minimum,
                maximum,
                true,
                vizier_rules::ProgramKind::TriggerResolution,
            )
        {
            return Ok(NodeBody::from_program(program));
        }
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("number choice beyond the optional stored number"),
        ));
    }
    if let Choice::Complete(mut body) = choice
        // The payment binder consumes the receipt before the final
        // choice effect. Both paths require an isolated pair of steps.
        && ((scope.resolution == Resolution::Triggered && scope.optional_resolution && program.instructions.len() == 2)
        || matches!(
            program.instructions.as_slice(),
            [
                ir::Instruction::Effect { .. },
                ir::Instruction::Effect { .. }
            ]
        ))
        && scope.emitter.body_is_empty()
        && (body.modes.is_none() || targets.is_empty())
    {
        body.targets = targets;
        body.optional_resolution = scope.optional_resolution;
        return Ok(*body);
    }
    Err(lowering.refuse(
        "Program",
        program,
        NodeCapability::Engine("chosen value that no instruction reads"),
    ))
}
