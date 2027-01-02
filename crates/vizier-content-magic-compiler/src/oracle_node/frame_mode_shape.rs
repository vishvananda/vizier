//! Typed announcement bounds and choices for modal spells and triggers.
use super::{Frame, Lowered, Lowering, NodeCapability, ir};
use crate::oracle_node::condition_frame;
use crate::oracle_node::context::same_ir;
/// The bounds, the history and the rules of a mode choice the controller
/// announces. A choice by another player or at random, a cost per
/// mode or targets distinct across modes is refused with the engine gap.
pub(super) fn mode_shape(
    lowering: &mut Lowering,
    frame: Frame,
    selection: &ir::ModeSelection,
) -> Lowered<(u16, u16, bool, Option<crate::ModeHistory>)> {
    let history = mode_history(lowering, frame, selection)?;
    if let Some(gap) = mode_gap(selection)
        .or_else(|| draw_gap(frame, selection))
        .or_else(|| opponent_gap(frame, selection))
    {
        return Err(lowering.refuse("ModeSelection", selection, NodeCapability::Engine(gap)));
    }
    let options = selection.options.len();
    if let Some(budget) = &selection.budget {
        return match budget_total(frame, selection, budget) {
            Some(total) => Ok((
                0,
                total,
                selection.rules.repetition == ir::ModeRepetition::MayRepeat,
                history,
            )),
            None => Err(lowering.refuse(
                "ModeSelection",
                selection,
                NodeCapability::Engine("this budget of mode weights"),
            )),
        };
    }
    if let Some(count) = conditional_count(frame, selection) {
        return Ok((count.minimum, count.maximum, false, history));
    }
    if value_count(frame, selection).is_some() {
        let maximum = u16::try_from(options).unwrap_or(u16::MAX);
        return Ok((0, maximum, false, history));
    }
    if matches!(frame, Frame::Spell)
        && options == 2
        && selection.rules.repetition == ir::ModeRepetition::OnceEach
        && commander_both(&selection.count)
    {
        return Ok((1, 2, false, history));
    }
    match (
        bound(&selection.count.minimum),
        bound(&selection.count.maximum),
    ) {
        // A spell or a trigger can offer no mode (rule 700.2).
        (Some(0), Some(maximum))
            if options >= 2
                && maximum >= 1
                && !matches!(frame, Frame::Activated { .. })
                && (matches!(frame, Frame::Spell)
                    || selection.rules.repetition == ir::ModeRepetition::OnceEach)
                && (usize::from(maximum) <= options
                    || selection.rules.repetition == ir::ModeRepetition::MayRepeat) =>
        {
            Ok((
                0,
                maximum,
                selection.rules.repetition == ir::ModeRepetition::MayRepeat,
                history,
            ))
        }
        (Some(minimum), Some(maximum))
            if options >= 2
                && 1 <= minimum
                && minimum <= maximum
                && (usize::from(maximum) <= options
                    || selection.rules.repetition == ir::ModeRepetition::MayRepeat) =>
        {
            Ok((
                minimum,
                maximum,
                selection.rules.repetition == ir::ModeRepetition::MayRepeat,
                history,
            ))
        }
        (Some(0), Some(_)) => Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("choice of no mode in an activation"),
        )),
        _ if matches!(frame, Frame::Spell)
            && matches!(selection.count.maximum, ir::Expr::AnnouncedX) =>
        {
            Err(lowering.refuse(
                "ModeSelection",
                selection,
                NodeCapability::Engine("a count of spell modes that sets X"),
            ))
        }
        _ => Err(lowering.refuse(
            "ModeSelection",
            selection,
            NodeCapability::Engine("mode count set by a condition or a value"),
        )),
    }
}

/// The total of a budget of a spell: a constant that every printed weight is
/// within, over modes of which none need be chosen (rule 700.2i).
fn budget_total(frame: Frame, selection: &ir::ModeSelection, budget: &ir::Expr) -> Option<u16> {
    let ir::Expr::Constant(total) = budget else {
        return None;
    };
    let total = u16::try_from(*total).ok()?;
    let weights_fit = selection
        .options
        .iter()
        .all(|mode| u16::try_from(mode.weight).is_ok_and(|weight| 1 <= weight && weight <= total));
    (matches!(frame, Frame::Spell) && weights_fit && bound(&selection.count.minimum) == Some(0))
        .then_some(total)
}

/// The weight of each mode, in printed order; empty without a budget.
pub(super) fn weights(selection: &ir::ModeSelection) -> Vec<u16> {
    if selection.budget.is_none() {
        return Vec::new();
    }
    selection
        .options
        .iter()
        .filter_map(|mode| u16::try_from(mode.weight).ok())
        .collect()
}

/// Whether the mode announces one player and no other player, so that the
/// players of two modes can be compared.
fn one_player(mode: &ir::Mode) -> bool {
    let mut players = mode
        .announcement
        .targets
        .iter()
        .filter(|target| matches!(target.kind, ir::TargetKind::Player));
    players
        .next()
        .is_some_and(|target| matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1))))
        && players.next().is_none()
}

/// What the announcement of these modes needs that the engine does not have.
pub(in crate::oracle_node) fn mode_gap(selection: &ir::ModeSelection) -> Option<&'static str> {
    let chooser = match &selection.mechanism {
        ir::ModeMechanism::Announced { chooser, .. } => chooser,
        // The IR writes one target of two kinds as two modes (rule 601.2c).
        ir::ModeMechanism::Implied => return Some("one target slot over two kinds of object"),
        ir::ModeMechanism::AnnouncedShared { .. } => {
            return Some("modes that share one program");
        }
    };
    let ir::ModeRules {
        repetition: _,
        availability: _,
        surcharge,
        targets,
        acceptance,
    } = &selection.rules;
    if matches!(chooser, ir::ModeChooser::OneOf(set) if !opponents(set)) {
        Some("modes chosen by another player")
    } else if surcharge.is_some() {
        Some("a cost for each chosen mode")
    } else if *targets == ir::ModeTargetPolicy::Distinct
        && !selection.options.iter().all(one_player)
    {
        Some("targets that differ across modes")
    } else if *acceptance == ir::ModeAcceptance::MayDecline {
        Some("a mode choice that can be declined")
    } else {
        None
    }
}

/// Who chooses the modes of a selection that `mode_shape` admitted.
pub(in crate::oracle_node) fn chooser(
    selection: &ir::ModeSelection,
) -> vizier_content_magic::ModeChooser {
    if drawn(selection) {
        vizier_content_magic::ModeChooser::Random
    } else if by_opponent(selection) {
        vizier_content_magic::ModeChooser::Opponent
    } else {
        vizier_content_magic::ModeChooser::Controller
    }
}

fn opponents(set: &ir::PlayerSet) -> bool {
    matches!(
        set,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    )
}

fn by_opponent(selection: &ir::ModeSelection) -> bool {
    matches!(
        &selection.mechanism,
        ir::ModeMechanism::Announced {
            chooser: ir::ModeChooser::OneOf(set),
            ..
        } if opponents(set)
    )
}

/// The engine hands the one mode of a spell to an opponent as it is cast.
fn opponent_gap(frame: Frame, selection: &ir::ModeSelection) -> Option<&'static str> {
    if !by_opponent(selection) {
        None
    } else if !matches!(frame, Frame::Spell) {
        Some("modes of an ability chosen by another player")
    } else if (
        bound(&selection.count.minimum),
        bound(&selection.count.maximum),
    ) != (Some(1), Some(1))
        || selection.rules.repetition != ir::ModeRepetition::OnceEach
    {
        Some("more than one mode chosen by another player")
    } else {
        None
    }
}

fn drawn(selection: &ir::ModeSelection) -> bool {
    matches!(
        selection.mechanism,
        ir::ModeMechanism::Announced {
            method: ir::ModePicking::Random,
            ..
        }
    )
}

/// The engine draws one mode of a triggered ability as the ability is put on
/// the stack (rules 700.2b and 603.3c).
fn draw_gap(frame: Frame, selection: &ir::ModeSelection) -> Option<&'static str> {
    if !drawn(selection) {
        return None;
    }
    if matches!(frame, Frame::Spell | Frame::Activated { .. }) {
        Some("modes chosen at random outside a triggered ability")
    } else if (
        bound(&selection.count.minimum),
        bound(&selection.count.maximum),
    ) != (Some(1), Some(1))
        || selection.rules.repetition != ir::ModeRepetition::OnceEach
        || !matches!(selection.rules.availability, ir::ModeAvailability::Any)
    {
        Some("a random choice of other than one mode")
    } else {
        None
    }
}

/// The record that a choice of unchosen modes reads. The engine keeps it on
/// the object of an activated or triggered ability, for one required or
/// optional mode at a time.
fn mode_history(
    lowering: &mut Lowering,
    frame: Frame,
    selection: &ir::ModeSelection,
) -> Lowered<Option<crate::ModeHistory>> {
    let history = match &selection.rules.availability {
        ir::ModeAvailability::Any => return Ok(None),
        ir::ModeAvailability::Unchosen(history) => history,
    };
    let gap = if matches!(frame, Frame::Spell) {
        "record of the modes a spell chose"
    } else if selection.rules.repetition != ir::ModeRepetition::OnceEach {
        "repeated choice of an unchosen mode"
    } else {
        match history {
            ir::ModeHistory::ThisTurn => return Ok(Some(crate::ModeHistory::ThisTurn)),
            ir::ModeHistory::ThisGame => return Ok(Some(crate::ModeHistory::ThisGame)),
            ir::ModeHistory::LastCombat(_) => "record of the modes chosen in a combat",
        }
    };
    Err(lowering.refuse("ModeSelection", selection, NodeCapability::Engine(gap)))
}

/// The catalog checks this condition at announcement, before targets or costs.
pub(super) fn commander_both(count: &ir::ModeCount) -> bool {
    let ir::ModeCount {
        minimum: ir::Expr::Constant(1),
        maximum:
            ir::Expr::Conditional {
                condition,
                then,
                otherwise,
            },
    } = count
    else {
        return false;
    };
    matches!(
        super::super::values::control_count(condition),
        Some((
            ir::PlayerRef::AbilityController,
            ir::ObjectFilter::State(ir::ObjectState::Commander),
            1
        ))
    ) && matches!(then.as_ref(), ir::Expr::Constant(2))
        && matches!(otherwise.as_ref(), ir::Expr::Constant(1))
}

fn bound(expr: &ir::Expr) -> Option<u16> {
    if let ir::Expr::Constant(value) = expr {
        u16::try_from(*value).ok()
    } else {
        None
    }
}

/// The bounds of a choice that a test changes. `minimum` and `otherwise`
/// hold while the test does not; `raised` and `maximum` hold while it does.
struct Conditional<'a> {
    condition: &'a ir::Condition,
    minimum: u16,
    otherwise: u16,
    raised: u16,
    maximum: u16,
}

/// A choice of distinct modes whose bounds depend on a condition. A spell
/// that reads only whether its caster controls a commander keeps its own flag.
fn conditional_count(frame: Frame, selection: &ir::ModeSelection) -> Option<Conditional<'_>> {
    let ir::Expr::Conditional {
        condition,
        then,
        otherwise,
    } = &selection.count.maximum
    else {
        return None;
    };
    // "Both" names the two modes of a choice of two. A spell of two modes
    // states the commander test by the catalog's own flag.
    if matches!(frame, Frame::Activated { .. })
        || (commander_both(&selection.count)
            && (matches!(frame, Frame::Spell) || selection.options.len() != 2))
        || !distinct_modes(selection)
    {
        return None;
    }
    // "Choose both instead" raises the minimum by the same condition.
    let (minimum, raised) = if let ir::Expr::Conditional {
        condition: least,
        then,
        otherwise,
    } = &selection.count.minimum
        && same_ir(least, condition)
    {
        (bound(otherwise)?, bound(then)?)
    } else {
        let other = &selection.count.minimum;
        (bound(other)?, bound(other)?)
    };
    let maximum = bound(then)?;
    let otherwise = bound(otherwise)?;
    (1 <= minimum
        && minimum <= otherwise
        && otherwise < maximum
        && minimum <= raised
        && raised <= maximum
        && usize::from(maximum) <= selection.options.len())
    .then_some(Conditional {
        condition,
        minimum,
        otherwise,
        raised,
        maximum,
    })
}

/// "Choose up to X", where the game gives X as a trigger is put on the stack.
fn value_count(frame: Frame, selection: &ir::ModeSelection) -> Option<&ir::Expr> {
    let ir::ModeCount { minimum, maximum } = &selection.count;
    (!matches!(frame, Frame::Spell | Frame::Activated { .. })
        && matches!(minimum, ir::Expr::Constant(0))
        && !matches!(
            maximum,
            ir::Expr::Constant(_) | ir::Expr::Conditional { .. }
        )
        && selection.options.len() >= 2
        && distinct_modes(selection))
    .then_some(maximum)
}

fn distinct_modes(selection: &ir::ModeSelection) -> bool {
    selection.rules.repetition == ir::ModeRepetition::OnceEach
        && matches!(selection.rules.availability, ir::ModeAvailability::Any)
}

/// Whether a condition asks whether the source of the trigger was kicked.
fn source_kicked(frame: Frame, condition: &ir::Condition) -> bool {
    !matches!(frame, Frame::Spell)
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::State(ir::ObjectState::Kicked),
            }
        )
}

/// The test of that choice.
pub(super) fn count_condition(
    lowering: &mut Lowering,
    frame: Frame,
    selection: &ir::ModeSelection,
) -> Lowered<Option<Box<crate::ModeCountSpec>>> {
    if let Some(value) = value_count(frame, selection) {
        if let ir::Expr::Performed(result) = value
            && let Some((id, maximum)) = lowering
                .lifting
                .as_ref()
                .and_then(|lifting| lifting.repeated_mana)
            && result.0 == id
        {
            return Ok(Some(Box::new(crate::ModeCountSpec {
                test: crate::ModeCountTestSpec::PaidTimes(maximum),
                minimum: 0,
                otherwise: 0,
            })));
        }
        let value = lowering.field("maximum", |lowering| {
            crate::oracle_node::target_bound::counted(lowering, value)
        })?;
        return Ok(Some(Box::new(crate::ModeCountSpec {
            test: crate::ModeCountTestSpec::Value {
                program: value.program,
                register: value.register,
            },
            minimum: 0,
            otherwise: 0,
        })));
    }
    let Some(count) = conditional_count(frame, selection) else {
        return Ok(None);
    };
    let test = if source_kicked(frame, count.condition) {
        crate::ModeCountTestSpec::SourceKicked
    } else {
        crate::ModeCountTestSpec::Chooser(lowering.field("condition", |lowering| {
            condition_frame::lower_before_cast(
                lowering,
                count.condition,
                condition_frame::Frame {
                    slot: "mode count condition",
                    general: true,
                    source: false,
                    subject_is_source: false,
                    step_player: false,
                    event_object: false,
                    event_object_present: false,
                    event_spell: false,
                    source_attacked: false,
                    live: false,
                },
                false,
            )
        })?)
    };
    Ok(Some(Box::new(crate::ModeCountSpec {
        test,
        minimum: count.raised,
        otherwise: count.otherwise,
    })))
}
