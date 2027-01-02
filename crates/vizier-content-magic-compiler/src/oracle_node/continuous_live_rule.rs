//! A rule that a resolving spell or ability states for a set of permanents
//! that a description gives, not the identities (rules 611.2a and 611.2c).
//! The rule changes no characteristic, so the effect keeps the predicate and
//! the engine asks it at the time of each rules question. The players,
//! objects and numbers that the description names are read once, as the
//! effect is created (rule 608.2h).
//!
//! Work: one pass over the atoms of the filter.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    CaptureKind, CaptureSpec, CombatCostUnit, CombatTax, DurationKind, IntegerComparison,
    IterationAuthority, LiveRule, LiveWindow, ObjectPredicate, Operation, ProgramKind,
    ProhibitedAct, QueryKind, Register, ValueType,
};

use super::{
    AFFECTED, Effect, check_effect_source, create_effect, creation, lower_duration, source_presence,
};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{filter, object_refs, objects, players, result_objects, values};

/// What the rule says about each permanent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::oracle_node) enum Stated {
    /// "Can't block" (rule 509.1b).
    CantBlock,
    Rule(LiveRule),
    /// A cost to attack or to block (rules 508.1h and 509.1d).
    Tax(CombatTax, CombatCostUnit),
    /// "Can't be the targets of blue or black spells" (rule 115.4): the color
    /// bits, and whether only spells of opponents count.
    ColoredSpells {
        colors: u8,
        opponents: bool,
    },
}

/// The permanents that the effect describes.
enum Members<'a> {
    Matching(&'a ir::ObjectFilter),
    /// One permanent, which the effect names by identity.
    Object(&'a ir::ObjectRef),
    /// One permanent that the program already holds.
    Register(Register),
}

/// Whether the set holds identities that the effect fixes as it begins, so
/// each member can keep the rule itself (rules 608.2b and 611.2c).
pub(in crate::oracle_node) fn fixed_set(
    affected: &ir::EffectSubjects,
    evaluation: &ir::EffectEvaluation,
) -> bool {
    let ir::EffectSubjects::Objects(set) = affected else {
        return false;
    };
    matches!(evaluation, ir::EffectEvaluation::Snapshot) || names_identities(set)
}

fn names_identities(set: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = set
    {
        return identity_filter(filter);
    }
    matches!(
        set,
        ir::ObjectSet::One(..)
            | ir::ObjectSet::Targets(..)
            | ir::ObjectSet::Created(..)
            | ir::ObjectSet::Selected(..)
            | ir::ObjectSet::Recorded(..)
            | ir::ObjectSet::Affected(..)
            | ir::ObjectSet::Transition { .. }
            | ir::ObjectSet::MovedBy { .. }
    )
}

/// Whether every object that the filter accepts is one that the effect or an
/// earlier instruction names. A later permanent cannot join them.
fn identity_filter(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return parts.iter().any(identity_filter);
    }
    if let ir::ObjectFilter::AnyOf(parts) = filter {
        return !parts.is_empty() && parts.iter().all(identity_filter);
    }
    matches!(
        filter,
        ir::ObjectFilter::SameObject(..)
            | ir::ObjectFilter::DamagedBy(..)
            | ir::ObjectFilter::InSet(..)
    )
}

/// The filter of a subject that describes permanents on the battlefield and
/// gains and loses members while the effect lasts.
pub(in crate::oracle_node) fn described<'a>(
    affected: &'a ir::EffectSubjects,
    evaluation: &ir::EffectEvaluation,
) -> Option<&'a ir::ObjectFilter> {
    if fixed_set(affected, evaluation) {
        return None;
    }
    if let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    }) = affected
    {
        Some(filter)
    } else {
        None
    }
}

/// State the rule for the described permanents, or for the one permanent that
/// keeps it through changes of control.
pub(in crate::oracle_node) fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    stated: Stated,
) -> Lowered<()> {
    except_chosen(lowering, scope, operation, effect, stated)
        .unwrap_or_else(|| state(lowering, scope, operation, effect, stated, Second::None))
}

/// "Creatures they control other than the chosen one": the choice holds at
/// most one permanent. The effect captures it, and with no choice it excepts
/// nothing, also for permanents that enter later (rule 611.2c).
fn except_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    stated: Stated,
) -> Option<Lowered<()>> {
    let ir::ObjectFilter::AllOf(parts) = described(effect.affected, effect.evaluation)? else {
        return None;
    };
    let (place, excepted) = parts.iter().enumerate().find_map(|(place, part)| {
        let ir::ObjectFilter::Not(part) = part else {
            return None;
        };
        let ir::ObjectFilter::SameObject(object @ ir::ObjectRef::Result { .. }) = part.as_ref()
        else {
            return None;
        };
        Some((place, object))
    })?;
    let chosen = result_objects::one(scope, excepted)?;
    let mut others = parts.clone();
    others.remove(place);
    let others = ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(others),
    });
    let effect = Effect {
        source: effect.source,
        affected: &others,
        changes: effect.changes,
        duration: effect.duration,
        evaluation: effect.evaluation,
    };
    Some(state_without(
        lowering, scope, operation, &effect, stated, chosen,
    ))
}

/// The rule without the one member of `chosen`, or for all when it is empty.
fn state_without(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    stated: Stated,
    chosen: Register,
) -> Lowered<()> {
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let each = state(
        lowering,
        scope,
        operation,
        effect,
        stated,
        Second::Except(item),
    );
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: chosen,
        item,
        maximum: 1,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    each?;
    let size = values::query_int(scope, QueryKind::ObjectSetSize, chosen);
    let none = scope.emitter.constant(0);
    let nobody = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: nobody,
        left: size,
        right: none,
        comparison: IntegerComparison::Equal,
    });
    scope.emitter.open_block();
    let all = state(lowering, scope, operation, effect, stated, Second::None);
    let then_operations = scope.emitter.close_block();
    scope.emitter.push(Operation::If {
        condition: nobody,
        then_operations,
        else_operations: Vec::new(),
    });
    all
}

/// "Target creature attacks that player each combat if able": the effect
/// captures the player too (rules 508.1d and 608.2h).
pub(super) fn create_attack_requirement(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    let stated = Stated::Rule(LiveRule::AttacksCapturedPlayerIfAble);
    let second = Second::Player(player);
    state(lowering, scope, operation, effect, stated, second)
}

/// "You can't attack that player this turn": the effect captures the player
/// (rules 508.1c and 611.2c).
pub(super) fn create_attack_ban(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    let stated = Stated::Rule(LiveRule::CantAttackCapturedPlayer);
    let second = Second::Player(player);
    state(lowering, scope, operation, effect, stated, second)
}

/// "You can't sacrifice those creatures this turn": each member keeps the
/// rule and captures the player (rules 101.2 and 611.2c).
pub(super) fn create_sacrifice_ban(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    set: &ir::ObjectSet,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    let stated = Stated::Rule(LiveRule::CantBeSacrificedByCapturedPlayer);
    let members = lowering.field("changes", |lowering| {
        objects::lower_objects(lowering, scope, set)
    })?;
    match members {
        objects::Objects::One(member) => {
            let second = Second::Barred(member, player);
            state(lowering, scope, operation, effect, stated, second)
        }
        objects::Objects::Set(collection, maximum) => {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let second = Second::Barred(item, player);
            let created = state(lowering, scope, operation, effect, stated, second);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
            created
        }
    }
}

/// "Each creature those players control attacks the other chosen player":
/// one effect for each pair of two different players of the group, which
/// captures the attacked one and describes the creatures of the other one
/// (rules 508.1d and 611.2c). Work: the square of the number of players.
pub(super) fn create_other_player_requirement(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    group: &ir::PlayerSet,
) -> Lowered<()> {
    let creatures = ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::CardType(CardType::Creature),
    });
    let effect = Effect {
        source: effect.source,
        affected: &creatures,
        changes: effect.changes,
        duration: effect.duration,
        evaluation: effect.evaluation,
    };
    let attacked = players::visited_players(lowering, scope, group)?;
    let attackers = players::visited_players(lowering, scope, group)?;
    let order = players::Timing::TurnOrder;
    players::each_player(scope, attacked, order, |scope, attacked| {
        players::each_player(scope, attackers, order, |scope, attacker| {
            let same = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(Operation::Query {
                out: same,
                kind: QueryKind::SamePlayer,
                inputs: vec![attacked, attacker],
            });
            scope.emitter.open_block();
            let stated = Stated::Rule(LiveRule::AttacksCapturedPlayerIfAble);
            let second = Second::Directed { attacked, attacker };
            let created = state(lowering, scope, operation, &effect, stated, second);
            let else_operations = scope.emitter.close_block();
            scope.emitter.push(Operation::If {
                condition: same,
                then_operations: Vec::new(),
                else_operations,
            });
            created
        })
    })
}

/// "This creature can be the target of spells and abilities controlled by
/// that player as though it didn't have shroud": the effect captures the
/// player (rules 702.18a and 608.2h).
pub(super) fn create_ignored_shroud(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    let stated = Stated::Rule(LiveRule::ShroudIgnoredByCapturedPlayer);
    let second = Second::Player(player);
    state(lowering, scope, operation, effect, stated, second)
}

/// The permanents don't untap during the next untap step of the player whom
/// the duration names. A described set is asked again at that step, and each
/// member of a fixed set keeps the rule itself (rules 502.3 and 611.2c).
pub(super) fn create_named_untap_skip(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    let stated = Stated::Rule(LiveRule::DoesNotUntap);
    match effect.affected {
        ir::EffectSubjects::Objects(set)
            if !matches!(set, ir::ObjectSet::One(..))
                && fixed_set(effect.affected, effect.evaluation) =>
        {
            state_each(lowering, scope, operation, effect, stated, (set, None))
        }
        ir::EffectSubjects::Objects(..) | ir::EffectSubjects::Players(..) => {
            state(lowering, scope, operation, effect, stated, Second::None)
        }
    }
}

/// State the rule one time for each member of a fixed set, with the attacker
/// that the rule names, if it names one.
fn state_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    stated: Stated,
    (set, attacker): (&ir::ObjectSet, Option<&ir::ObjectRef>),
) -> Lowered<()> {
    let members = lowering.field("affected", |lowering| {
        lowering.field("Objects", |lowering| {
            objects::lower_objects(lowering, scope, set)
        })
    })?;
    let second = |member| {
        attacker.map_or(Second::Item(member), |attacker| {
            Second::Member(member, attacker)
        })
    };
    match members {
        objects::Objects::One(member) => {
            state(lowering, scope, operation, effect, stated, second(member))
        }
        objects::Objects::Set(collection, maximum) => {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let created = state(lowering, scope, operation, effect, stated, second(item));
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
            created
        }
    }
}

/// "Target creature blocks it this turn if able": the effect captures the
/// attacker too (rules 509.1c and 608.2h).
pub(in crate::oracle_node) fn create_block_requirement(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    attacker: &ir::ObjectRef,
) -> Lowered<()> {
    // "Blocks that creature" names a creature, which a spell is not.
    if matches!(attacker, ir::ObjectRef::Source) && scope.resolution == Resolution::Spell {
        return Err(unsupported(lowering, operation));
    }
    let stated = Stated::Rule(LiveRule::BlocksCapturedIfAble);
    let second = Second::Attacker(attacker);
    let ir::EffectSubjects::Objects(set) = effect.affected else {
        return state(lowering, scope, operation, effect, stated, second);
    };
    // A creature that was chosen as the effect resolved is held in a
    // register, which no predicate describes.
    let chosen = matches!(set, ir::ObjectSet::One(ir::ObjectRef::Result { result, .. })
        if scope.chosen_results.contains(&result.0));
    if !chosen
        && (matches!(set, ir::ObjectSet::One(..)) || !fixed_set(effect.affected, effect.evaluation))
    {
        return state(lowering, scope, operation, effect, stated, second);
    }
    // Each creature that the effect fixes keeps its own requirement
    // (rules 509.1c and 611.2c).
    let each = (set, Some(attacker));
    state_each(lowering, scope, operation, effect, stated, each)
}

/// "Creatures that match can't be blocked this turn by creatures that match"
/// (rules 509.1b and 611.2c): each set is described, and neither is fixed.
pub(super) fn create_block_restriction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    blockers: &ir::ObjectFilter,
) -> Lowered<()> {
    state(
        lowering,
        scope,
        operation,
        effect,
        Stated::Rule(LiveRule::CantBeBlockedByDescribed),
        Second::Blockers(blockers),
    )
}

/// "That creature attacks during its controller's next combat phase if
/// able" (rule 508.1d).
pub(in crate::oracle_node) fn create_next_combat_attack(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    object: &ir::ObjectRef,
    until: &ir::Duration,
) -> Lowered<()> {
    let affected = ir::EffectSubjects::Objects(ir::ObjectSet::One(object.clone()));
    let effect = Effect {
        source: &ir::ObjectRef::Source,
        affected: &affected,
        changes: &[],
        duration: until,
        evaluation: &ir::EffectEvaluation::LiveObjects,
    };
    state(
        lowering,
        scope,
        operation,
        &effect,
        Stated::Rule(LiveRule::AttacksIfAble),
        Second::None,
    )
}

/// "Creatures that match can't attack planeswalkers that match" (rules
/// 508.1c and 611.2c): each set is described, and neither is fixed.
pub(super) fn create_described_attack_ban(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    attacked: &ir::ObjectFilter,
) -> Lowered<()> {
    state(
        lowering,
        scope,
        operation,
        effect,
        Stated::Rule(LiveRule::CantAttackDescribed),
        Second::Blockers(attacked),
    )
}

/// "Creatures can't attack unless their controller pays {N} for each of
/// those creatures": the effect captures the amount as it begins (rules
/// 508.1h and 608.2h).
pub(super) fn create_tax(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    (tax, unit): (CombatTax, CombatCostUnit),
    amount: Register,
) -> Lowered<()> {
    state(
        lowering,
        scope,
        operation,
        effect,
        Stated::Tax(tax, unit),
        Second::Amount(amount),
    )
}

/// What a rule names besides its members.
#[derive(Clone, Copy)]
enum Second<'a> {
    None,
    Attacker(&'a ir::ObjectRef),
    /// One member of a fixed set, already in a register, and its attacker.
    Member(Register, &'a ir::ObjectRef),
    Blockers(&'a ir::ObjectFilter),
    /// One member of a fixed set, which the program already holds.
    Item(Register),
    /// The amount of a tax, already in a register.
    Amount(Register),
    /// The player that the permanent attacks, or who can target it.
    Player(&'a ir::PlayerRef),
    /// One member of a fixed set, and the player whom the rule binds.
    Barred(Register, &'a ir::PlayerRef),
    /// One permanent, already in a register, that the description leaves out.
    Except(Register),
    /// The permanents of one player, and the player that they attack.
    Directed {
        attacked: Register,
        attacker: Register,
    },
}

fn state(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    stated: Stated,
    second: Second<'_>,
) -> Lowered<()> {
    let members = match effect.affected {
        ir::EffectSubjects::Objects(..)
            if matches!(
                second,
                Second::Member(..) | Second::Item(..) | Second::Barred(..)
            ) =>
        {
            let (Second::Member(member, _) | Second::Item(member) | Second::Barred(member, _)) =
                second
            else {
                return Err(unsupported(lowering, operation));
            };
            Members::Register(member)
        }
        ir::EffectSubjects::Objects(ir::ObjectSet::One(object))
            if matches!(
                stated,
                Stated::Rule(
                    LiveRule::DoesNotUntap
                        | LiveRule::AttacksIfAble
                        | LiveRule::AttacksOtherThanControllerIfAble
                        | LiveRule::BlocksCapturedIfAble
                        | LiveRule::CantAttackController
                        | LiveRule::CantAttackControllerOrPlaneswalkers
                        | LiveRule::CantAttackControllerOrPermanents
                        | LiveRule::AttacksCapturedPlayerIfAble
                        | LiveRule::ShroudIgnoredByCapturedPlayer
                        | LiveRule::AssignsDamageAsUnblocked
                        | LiveRule::CantBeTargetedByOpponents
                        | LiveRule::CantBeBlockedByDescribed
                        | LiveRule::CantAttackDescribed
                )
            ) =>
        {
            Members::Object(object)
        }
        ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        }) if matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects) => {
            Members::Matching(filter)
        }
        ir::EffectSubjects::Objects(..) | ir::EffectSubjects::Players(..) => {
            return Err(lowering.field("affected", |lowering| {
                lowering.refuse(
                    "EffectSubjects",
                    effect.affected,
                    NodeCapability::Engine("timed rule over a set that no predicate describes"),
                )
            }));
        }
    };
    let source = check_effect_source(lowering, effect);
    // The ability parameter precedes the values, as in every effect the
    // engine creates for an ability.
    let ability = scope.ability();
    let timing = timing(lowering, scope, effect, stated, &members);
    let (window, named, mut duration) = timing?;
    source?;
    let (mut predicate, mut inputs) = lowering.field("affected", |lowering| {
        describe(lowering, scope, operation, &members)
    })?;
    if let Second::Except(excepted) = second {
        let same = ObjectPredicate::SameObject(
            u16::try_from(inputs.len()).map_err(|_| unsupported(lowering, operation))?,
        );
        predicate = ObjectPredicate::All(vec![predicate, ObjectPredicate::Not(Box::new(same))]);
        inputs.push(filter::Input::Register(excepted));
    }
    if let Second::Directed { attacker, .. } = second {
        let index = u16::try_from(inputs.len()).map_err(|_| unsupported(lowering, operation))?;
        predicate = ObjectPredicate::All(vec![predicate, ObjectPredicate::ControlledBy(index)]);
        inputs.push(filter::Input::Register(attacker));
    }
    let tag = if scope.continuous.is_empty() {
        AFFECTED.tag
    } else {
        creation::next(lowering, scope, operation, &[])?.tag
    };
    // The first capture is the controller of the effect, which names this
    // creation. A player that bounds the window is the second.
    let controller = scope.controller();
    let controller = objects::as_target(scope, controller);
    let mut captured = Captured {
        first: tag,
        captures: vec![capture(tag, ValueType::Target)],
        values: vec![controller],
    };
    if let Some(player) = named {
        let player = players::lower_player(lowering, scope, player)?;
        let player = objects::as_target(scope, player);
        let position = captured.add(ValueType::Target, player);
        if let DurationKind::DuringNextTurn { capture } = &mut duration {
            *capture = captured.captures[position].tag;
        }
    }
    // The engine reads the attacker as the second capture.
    if let Second::Attacker(attacker) | Second::Member(_, attacker) = second {
        if captured.captures.len() != 1 {
            return Err(unsupported(lowering, operation));
        }
        let attacker = lowering.field("attacker", |lowering| {
            objects::lower_object(lowering, scope, attacker)
        })?;
        let attacker = object_refs::object_of(scope, attacker);
        captured.add(ValueType::Object, attacker);
    }
    // The engine reads the amount of a tax as the second capture.
    if let Second::Player(player) | Second::Barred(_, player) = second {
        if captured.captures.len() != 1 {
            return Err(unsupported(lowering, operation));
        }
        let player = lowering.field("changes", |lowering| {
            players::lower_player(lowering, scope, player)
        })?;
        let player = objects::as_target(scope, player);
        captured.add(ValueType::Target, player);
    }
    if let Second::Directed { attacked, .. } = second {
        if captured.captures.len() != 1 {
            return Err(unsupported(lowering, operation));
        }
        let player = objects::as_target(scope, attacked);
        captured.add(ValueType::Target, player);
    }
    if let Second::Amount(amount) = second {
        if captured.captures.len() != 1 {
            return Err(unsupported(lowering, operation));
        }
        captured.add(ValueType::Int, amount);
    }
    let blockers = match second {
        Second::Blockers(blockers) => Some(lowering.field("changes", |lowering| {
            describe(lowering, scope, operation, &Members::Matching(blockers))
        })?),
        Second::None
        | Second::Attacker(..)
        | Second::Member(..)
        | Second::Item(..)
        | Second::Barred(..)
        | Second::Amount(..)
        | Second::Player(..)
        | Second::Except(..)
        | Second::Directed { .. } => None,
    };
    let mut contribution = Scope::default();
    let mut registers = Vec::with_capacity(inputs.len());
    for input in inputs {
        registers.push(load(
            lowering,
            scope,
            operation,
            &mut captured,
            &mut contribution,
            input,
        )?);
    }
    let blockers = match blockers {
        Some((predicate, inputs)) => {
            let mut registers = Vec::with_capacity(inputs.len());
            for input in inputs {
                registers.push(load(
                    lowering,
                    scope,
                    operation,
                    &mut captured,
                    &mut contribution,
                    input,
                )?);
            }
            Some((predicate, registers))
        }
        None => None,
    };
    // The engine keeps the controller and at most two other values.
    if captured.captures.len() > 3 {
        return Err(unsupported(lowering, operation));
    }
    let act = match stated {
        Stated::CantBlock => ProhibitedAct::Block,
        Stated::Rule(rule) => ProhibitedAct::Live(rule, window),
        Stated::Tax(tax, unit) => ProhibitedAct::Tax(tax, unit),
        Stated::ColoredSpells { colors, opponents } => {
            ProhibitedAct::KeptFromColoredSpells { colors, opponents }
        }
    };
    contribution.emitter.push(Operation::EmitProhibition {
        act,
        predicate: Some(predicate),
        inputs: registers,
    });
    if let Some((predicate, inputs)) = blockers {
        contribution.emitter.push(Operation::EmitProhibition {
            act: ProhibitedAct::Block,
            predicate: Some(predicate),
            inputs,
        });
    }
    let mut program = contribution
        .emitter
        .finish(ProgramKind::ContinuousContribution);
    program.captures.clone_from(&captured.captures);
    scope.continuous_repeatable = false;
    scope.continuous.push(program);
    for capture in &captured.captures {
        scope.emitter.capture(*capture);
    }
    let present = source_presence(lowering, scope, effect.duration, &duration)?;
    if matches!(scope.resolution, Resolution::Activated)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    for (capture, value) in captured.captures.iter().zip(captured.values) {
        scope.emitter.push(Operation::Capture {
            capture_tag: capture.tag,
            value,
        });
    }
    create_effect(scope, ability, duration, present);
    Ok(())
}

/// The register of the contribution that holds one input of a predicate.
fn load(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    captured: &mut Captured,
    contribution: &mut Scope,
    input: filter::Input,
) -> Lowered<Register> {
    let (position, value_type) = match input {
        filter::Input::Subtype(value) => {
            let register = contribution.emitter.register(ValueType::Subtype);
            contribution.emitter.push(Operation::ConstSubtype {
                out: register,
                value,
            });
            return Ok(register);
        }
        filter::Input::Controller => (0, ValueType::Target),
        filter::Input::Source => {
            let source = scope.source_object().ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    &ir::ObjectRef::Source,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            })?;
            (captured.add(ValueType::Object, source), ValueType::Object)
        }
        filter::Input::Register(value) if value.value_type == ValueType::Player => {
            let player = objects::as_target(scope, value);
            (captured.add(ValueType::Target, player), ValueType::Target)
        }
        // An object, a number and a chosen subtype are captured as they are.
        filter::Input::Register(value)
            if matches!(
                value.value_type,
                ValueType::Object | ValueType::Int | ValueType::Subtype
            ) =>
        {
            (captured.add(value.value_type, value), value.value_type)
        }
        filter::Input::Register(..)
        | filter::Input::ChosenX
        | filter::Input::Counted(_)
        | filter::Input::SourceSuccessor
        | filter::Input::EventSuccessor
        | filter::Input::DefendingPlayer
        | filter::Input::ActivePlayer
        | filter::Input::EventObject(_)
        | filter::Input::ControllerGraveyardSize
        | filter::Input::EventAmount
        | filter::Input::EventPlayer => {
            return Err(unsupported(lowering, operation));
        }
    };
    let register = contribution.emitter.register(value_type);
    contribution.emitter.push(Operation::LoadCapture {
        out: register,
        capture_tag: captured.captures[position].tag,
    });
    Ok(register)
}

/// The predicate of the members and the inputs that it names.
fn describe(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    members: &Members<'_>,
) -> Lowered<(ObjectPredicate, Vec<filter::Input>)> {
    if let Members::Register(member) = members {
        return Ok((
            ObjectPredicate::SameObject(0),
            vec![filter::Input::Register(*member)],
        ));
    }
    let lowered = match members {
        Members::Matching(members) => filter::lower_performed(lowering, scope, members)?,
        Members::Object(object) => filter::lower_performed(
            lowering,
            scope,
            &ir::ObjectFilter::SameObject((*object).clone()),
        )?,
        Members::Register(_) => return Err(unsupported(lowering, operation)),
    };
    let inputs = lowered.inputs.into_iter().gather::<Vec<_>>();
    match lowered.predicate {
        Some(predicate) if vizier_content_magic::matching_predicate_is_supported(&predicate) => {
            Ok((predicate, inputs))
        }
        Some(_) | None => Err(unsupported(lowering, operation)),
    }
}

fn unsupported(
    lowering: &mut Lowering,
    operation: &ir::Operation,
) -> crate::oracle_node::context::Refused {
    lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("timed rule over a set that no predicate describes"),
    )
}

struct Captured {
    first: u16,
    captures: Vec<CaptureSpec>,
    values: Vec<Register>,
}

impl Captured {
    /// The position of the added value.
    fn add(&mut self, value_type: ValueType, value: Register) -> usize {
        let position = self.captures.len();
        let offset = u16::try_from(position).expect("a filter names few values");
        self.captures.push(capture(self.first + offset, value_type));
        self.values.push(value);
        position
    }
}

/// A value that the creation captures.
fn capture(tag: u16, value_type: ValueType) -> CaptureSpec {
    CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    }
}

/// The window of the rule, the player who bounds it, and the duration of its
/// effect. A window that ends with a step or a turn of a named player takes
/// its deadline from that player as the engine creates the effect, so the
/// duration here is the placeholder of the current turn.
fn timing<'a>(
    lowering: &mut Lowering,
    scope: &Scope,
    effect: &Effect<'a>,
    stated: Stated,
    members: &Members<'a>,
) -> Lowered<(LiveWindow, Option<&'a ir::PlayerRef>, DurationKind)> {
    let refuse = |lowering: &mut Lowering, part: &'static str| {
        Err(lowering.field("duration", |lowering| {
            lowering.refuse("Duration", effect.duration, NodeCapability::Engine(part))
        }))
    };
    if stated == Stated::Rule(LiveRule::DoesNotUntap) {
        // "Their controllers' next untap steps" name one player when one
        // player controls each member.
        let player = if let ir::Duration::DuringNextUntapStep(player) = effect.duration {
            Some(player)
        } else if matches!(
            effect.duration,
            ir::Duration::DuringControllersNextUntapStep
        ) && let Members::Matching(members) = members
        {
            sole_controller(members)
        } else {
            None
        };
        // Another duration bounds the rule as it bounds any other rule.
        let untap_step = matches!(
            effect.duration,
            ir::Duration::DuringNextUntapStep(..)
                | ir::Duration::DuringControllersNextUntapStep
                | ir::Duration::UntilNextUntapStep(..)
                | ir::Duration::DuringControllersNextUntapSteps(..)
        );
        if untap_step {
            return match player {
                Some(ir::PlayerRef::AbilityController) => Ok((
                    LiveWindow::ControllerUntapStep,
                    None,
                    DurationKind::UntilEndOfTurn,
                )),
                Some(player) => Ok((
                    LiveWindow::NamedPlayerUntapStep,
                    Some(player),
                    DurationKind::UntilEndOfTurn,
                )),
                None => refuse(lowering, "untap restriction for this duration"),
            };
        }
    }
    // "Attacks during its controller's next combat phase if able."
    if stated == Stated::Rule(LiveRule::AttacksIfAble)
        && let ir::Duration::UntilNext {
            point: ir::TurnPoint::CombatEnds,
            players: ir::PlayerSet::One(player),
        } = effect.duration
    {
        return Ok((
            LiveWindow::NamedPlayerCombat,
            Some(player),
            DurationKind::UntilEndOfTurn,
        ));
    }
    // The creation names the capture of the player (`create`).
    if let ir::Duration::DuringNextTurn(player) = effect.duration {
        return Ok((
            LiveWindow::Lasting,
            Some(player),
            DurationKind::DuringNextTurn { capture: 0 },
        ));
    }
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, effect.duration, Some(scope.resolution))
    })?;
    // A rule keeps no condition of its own. "While you control it" is part
    // of its duration (`query_duration`).
    if let DurationKind::WhileConditions(conditions) = &duration
        && !super::is_source_control(conditions)
    {
        return refuse(lowering, "timed rule while this condition holds");
    }
    Ok((LiveWindow::Lasting, None, duration))
}

/// The one player whom the filter requires to control each member.
fn sole_controller(filter: &ir::ObjectFilter) -> Option<&ir::PlayerRef> {
    if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player)) = filter {
        return Some(player);
    }
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return parts.iter().find_map(sole_controller);
    }
    None
}
