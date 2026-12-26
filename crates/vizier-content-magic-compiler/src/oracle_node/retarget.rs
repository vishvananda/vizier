//! New targets for a spell or ability on the stack (rule 115.7), and the
//! targets that are told by what is on the stack.
//!
//! One action takes the object, the player who chooses, the rule and the new
//! target that the effect names.
//!
//! A change of "the targets" (all or none, rule 115.7a) and of "any targets"
//! (rule 115.7c) read the same, so both lower only for an object that has
//! exactly one target.

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use crate::TargetSpecPredicate;
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    RetargetChange, RetargetControl, RetargetRule, SoleTarget, StackController, StackKinds,
};
use vizier_rules::{ActionKind, Register};

/// A spell or ability on the stack that is told by its kind, its controller,
/// its source or its own targets. The forms with an older predicate keep it:
/// the caller reads this one last.
pub(super) fn stack_object(
    kind: &ir::ObjectKind,
    filter: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    let mut read = Read {
        kinds: match kind {
            ir::ObjectKind::Spell => StackKinds::SPELL.bits(),
            ir::ObjectKind::Ability => StackKinds::ACTIVATED.bits() | StackKinds::TRIGGERED.bits(),
            ir::ObjectKind::Any => StackKinds::ALL.bits(),
            ir::ObjectKind::Permanent | ir::ObjectKind::Card => return None,
        },
        ..Read::default()
    };
    read.conjunct(filter)?;
    let sole = match (read.single, read.only) {
        (false, None) => None,
        (true, None) => Some(SoleTarget::Any),
        (true, Some(only)) => Some(only),
        // "Targets" without "only" admits other targets too.
        (false, Some(_)) => return None,
    };
    let kinds = StackKinds::from_bits(read.kinds)?;
    // "Target spell", "target spell with a single target" and the card types
    // of a spell alone have their own predicates.
    if kinds == StackKinds::SPELL
        && read.controller.is_none()
        && matches!(sole, None | Some(SoleTarget::Any))
        && (read.spell_types.is_empty() || sole.is_none())
    {
        return None;
    }
    if !read.source_types.is_empty() && kinds.contains(StackKinds::SPELL) {
        return None;
    }
    Some(TargetSpecPredicate::StackObject {
        kinds,
        spell_types: read.spell_types,
        sole,
        controller: read.controller,
        source_types: read.source_types,
        matching: None,
    })
}

/// What the parts of the conjunction have said.
#[derive(Default)]
struct Read {
    kinds: u8,
    spell_types: Vec<String>,
    single: bool,
    only: Option<SoleTarget>,
    controller: Option<StackController>,
    source_types: Vec<String>,
}

impl Read {
    fn conjunct(&mut self, filter: &ir::ObjectFilter) -> Option<()> {
        use ir::ObjectFilter as F;
        if let F::Any = filter {
        } else if let F::AllOf(parts) = filter {
            for part in parts {
                self.conjunct(part)?;
            }
        } else if let F::OnStack(ir::StackTrait::SingleTarget) = filter
            && !self.single
        {
            self.single = true;
        } else if let F::OnStack(stack) = filter {
            self.narrow(trait_kind(*stack)?.bits())?;
        } else if let F::AnyOf(alternatives) = filter
            && self.only.is_none()
            && a_permanent_or_player(alternatives)
        {
            self.only = Some(SoleTarget::PermanentOrPlayer);
        } else if let F::AnyOf(alternatives) = filter {
            self.alternatives(alternatives)?;
        } else if let F::TargetsAny(recipients) = filter
            && self.only.is_none()
        {
            self.only = Some(sole_target(recipients)?);
        } else if let F::ControlledBy(players) = filter
            && self.controller.is_none()
        {
            self.controller = Some(controller(players)?);
        } else if let F::Not(inner) = filter
            && self.controller.is_none()
        {
            let F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)) =
                inner.as_ref()
            else {
                return None;
            };
            self.controller = Some(StackController::NotYou);
        } else if let F::AbilityOf(source) = filter
            && self.source_types.is_empty()
        {
            self.source_types = if let F::CardType(_) = source.as_ref() {
                card_type_names(std::slice::from_ref(source.as_ref()))?
            } else if let F::AnyOf(types) = source.as_ref() {
                card_type_names(types)?
            } else {
                return None;
            };
        } else {
            return None;
        }
        Some(())
    }

    fn narrow(&mut self, kinds: u8) -> Option<()> {
        self.kinds &= kinds;
        (self.kinds != 0).then_some(())
    }

    /// "Instant spell, sorcery spell, or triggered ability": each alternative
    /// is a kind of stack object, or a card type of a spell.
    fn alternatives(&mut self, alternatives: &[ir::ObjectFilter]) -> Option<()> {
        let mut kinds = 0;
        let mut types = Vec::new();
        let mut every_spell = false;
        for alternative in alternatives {
            if let ir::ObjectFilter::OnStack(stack) = alternative {
                let kind = trait_kind(*stack)?;
                every_spell |= kind == StackKinds::SPELL;
                kinds |= kind.bits();
            } else if let ir::ObjectFilter::CardType(_) = alternative {
                types.push(alternative);
                kinds |= StackKinds::SPELL.bits();
            } else {
                return None;
            }
        }
        self.narrow(kinds)?;
        // A second list of card types would be another conjunct.
        if !types.is_empty() && !every_spell {
            if !self.spell_types.is_empty() {
                return None;
            }
            let types: Vec<ir::ObjectFilter> = types.into_iter().cloned().gather();
            self.spell_types = card_type_names(&types)?;
        }
        Some(())
    }
}

fn trait_kind(stack: ir::StackTrait) -> Option<StackKinds> {
    match stack {
        ir::StackTrait::Spell => Some(StackKinds::SPELL),
        ir::StackTrait::Activated => Some(StackKinds::ACTIVATED),
        ir::StackTrait::Triggered => Some(StackKinds::TRIGGERED),
        ir::StackTrait::Mana
        | ir::StackTrait::Loyalty
        | ir::StackTrait::XInCost
        | ir::StackTrait::TapSymbolInCost
        | ir::StackTrait::SingleTarget
        | ir::StackTrait::Keyword(_)
        | ir::StackTrait::DungeonRoom
        | ir::StackTrait::OfEmblem
        | ir::StackTrait::ThisAbility => None,
    }
}

fn controller(players: &ir::PlayerSet) -> Option<StackController> {
    if let ir::PlayerSet::One(ir::PlayerRef::AbilityController) = players {
        Some(StackController::You)
    } else if let ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) = players {
        Some(StackController::Opponent)
    } else if let ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController) = players {
        // "You don't control".
        Some(StackController::NotYou)
    } else {
        None
    }
}

fn card_type_names(types: &[ir::ObjectFilter]) -> Option<Vec<String>> {
    let mut names = types
        .iter()
        .map(|kind| {
            let ir::ObjectFilter::CardType(card_type) = kind else {
                return None;
            };
            Some(
                super::vocabulary::card_type(card_type)?
                    .oracle_name()
                    .to_owned(),
            )
        })
        .gather::<Option<Vec<_>>>()?;
    names.sort_unstable();
    names.dedup();
    (!names.is_empty()).then_some(names)
}

/// What the one target of the targeted object must be.
fn sole_target(recipients: &ir::Recipients) -> Option<SoleTarget> {
    match recipients {
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)) => {
            Some(SoleTarget::Source)
        }
        ir::Recipients::Objects(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter:
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        }) => Some(SoleTarget::Creature),
        ir::Recipients::Players(ir::PlayerSet::All) => Some(SoleTarget::Player),
        ir::Recipients::Objects(_)
        | ir::Recipients::Players(_)
        | ir::Recipients::Targets(_)
        | ir::Recipients::Union(_)
        | ir::Recipients::AttackedBy(_)
        | ir::Recipients::Target { .. }
        | ir::Recipients::Chosen
        | ir::Recipients::DamagedByEvent => None,
    }
}

/// "A permanent or player", in either order.
fn a_permanent_or_player(alternatives: &[ir::ObjectFilter]) -> bool {
    let player = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::TargetsAny(recipients)
            if matches!(recipients.as_ref(), ir::Recipients::Players(ir::PlayerSet::All)))
    };
    let permanent = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::TargetsAny(recipients)
        if matches!(recipients.as_ref(), ir::Recipients::Objects(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::Any,
        })))
    };
    matches!(alternatives, [first, second]
        if (player(first) && permanent(second)) || (permanent(first) && player(second)))
}

/// Whether the filter says that the object has exactly one target.
pub(super) fn has_single_target(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::OnStack(ir::StackTrait::SingleTarget) = filter {
        true
    } else if let ir::ObjectFilter::AllOf(filters) = filter {
        filters.iter().any(has_single_target)
    } else {
        false
    }
}

/// What "another creature" leaves out.
#[derive(Clone, Copy)]
enum Excluded {
    /// The object that is the target now.
    CurrentTarget,
    Source,
}

/// "Another creature": every creature but the current target of `retargeted`,
/// or but the source.
fn creatures(set: &ir::ObjectSet, retargeted: &ir::ObjectRef) -> Option<Excluded> {
    use ir::ObjectFilter::{AllOf, CardType, Not, SameObject};
    use oracle_ir_grammar::model::mtg_types::CardType::Creature;
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: AllOf(parts),
    } = set
    else {
        return None;
    };
    let ([CardType(Creature), Not(excluded)] | [Not(excluded), CardType(Creature)]) =
        parts.as_slice()
    else {
        return None;
    };
    if let SameObject(ir::ObjectRef::SoleTargetOf(of)) = excluded.as_ref()
        && same_slot(of, retargeted)
    {
        Some(Excluded::CurrentTarget)
    } else if let SameObject(ir::ObjectRef::Source) = excluded.as_ref() {
        Some(Excluded::Source)
    } else {
        None
    }
}

fn same_slot(first: &ir::ObjectRef, second: &ir::ObjectRef) -> bool {
    matches!(
        (first, second),
        (
            ir::ObjectRef::Target { slot, index },
            ir::ObjectRef::Target {
                slot: other,
                index: at,
            },
        ) if slot.0 == other.0 && index == at
    )
}

/// "You may change the target": the change itself can be declined, so it
/// asks no question of its own first.
pub(super) fn optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::Retarget {
                    actor: ir::PlayerSet::One(actor),
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let own = |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::AbilityController);
    if !(own(decider) && own(actor)) {
        return None;
    }
    Some(retarget(lowering, scope, operation, true))
}

/// "Gain control of target spell. You may choose new targets for it": the
/// control changes first, so the new targets are those that the new
/// controller can target (rules 115.7 and 608.2c).
pub(super) fn take(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::TakeSpell {
        actor,
        object,
        targets,
    } = operation
    else {
        unreachable!("the caller selects TakeSpell");
    };
    let (
        ir::NewTargets::May,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        ir::ObjectRef::Target { slot, index },
    ) = (targets, actor, object)
    else {
        return Err(refuse(
            lowering,
            operation,
            "no control change of a spell on the stack",
        ));
    };
    let target = scope
        .bindings
        .target(slot.0, *index)
        .map(|binding| binding.register)
        .filter(|register| scope.bindings.spell_targets.contains(register));
    let Some(target) = target else {
        return Err(refuse(
            lowering,
            operation,
            "no control change of this stack object",
        ));
    };
    let chooser = lowering.field("actor", |lowering| {
        super::players::lower_player(lowering, scope, &ir::PlayerRef::AbilityController)
    })?;
    let object = super::object_refs::object_of(scope, target);
    let rule = RetargetRule {
        control: RetargetControl::Taken,
        ..RetargetRule::new(RetargetChange::MayKeep)
    };
    let rule = scope.emitter.constant(rule.operand());
    let inputs = vec![object, chooser, rule];
    super::operation::apply(scope, ActionKind::RetargetStackObject, inputs, 1);
    Ok(())
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    retarget(lowering, scope, operation, false)
}

fn refuse(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    gap: &'static str,
) -> super::context::Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
}

fn retarget(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    may_decline: bool,
) -> Lowered<()> {
    let ir::Operation::Retarget {
        actor,
        object,
        targets,
        suppress_triggers,
    } = operation
    else {
        unreachable!("the caller selects Retarget");
    };
    if suppress_triggers.is_some() {
        return Err(refuse(
            lowering,
            operation,
            "new targets that trigger nothing",
        ));
    }
    let ir::PlayerSet::One(actor) = actor else {
        return Err(refuse(
            lowering,
            operation,
            "new targets chosen by several players",
        ));
    };
    // A bound target on the stack. Another reference to a stack object needs
    // a frame that captures it.
    let target = if let ir::ObjectRef::Target { slot, index } = object {
        scope
            .bindings
            .target(slot.0, *index)
            .map(|binding| binding.register)
            .filter(|register| {
                scope.bindings.stack_targets.contains(register)
                    || scope.bindings.spell_targets.contains(register)
            })
    } else {
        None
    };
    let Some(target) = target else {
        return Err(refuse(
            lowering,
            operation,
            "new targets for this stack object",
        ));
    };
    // Whether the object is known to have exactly one target.
    let single = scope.bindings.sole_stack_targets.contains(&target)
        || scope.bindings.single_target_spell == Some(target);
    let mut creatures_only = false;
    let (change, players_only, named) = match targets {
        // "Change any targets" lets each target stay (rule 115.7c), as a
        // choice of new targets does.
        ir::NewTargets::May | ir::NewTargets::AnyNumber => (RetargetChange::MayKeep, false, None),
        ir::NewTargets::Must => (RetargetChange::All, false, None),
        ir::NewTargets::ToPlayers(ir::PlayerSet::All) if single => {
            (RetargetChange::All, true, None)
        }
        // "To another creature": the engine changes only a single target,
        // and the new one differs from it.
        ir::NewTargets::To(set) if let Some(excluded) = creatures(set, object) => {
            creatures_only = true;
            let excluded = match excluded {
                Excluded::CurrentTarget => None,
                // The engine leaves out the object that this operand names.
                Excluded::Source => {
                    let Some(source) = scope.source_object() else {
                        return Err(refuse(
                            lowering,
                            operation,
                            "a departed source as the new target",
                        ));
                    };
                    Some(source)
                }
            };
            (RetargetChange::All, false, excluded)
        }
        ir::NewTargets::To(ir::ObjectSet::One(ir::ObjectRef::Source)) => {
            let Some(source) = scope.source_object() else {
                return Err(refuse(
                    lowering,
                    operation,
                    "a departed source as the new target",
                ));
            };
            (RetargetChange::One, false, Some(source))
        }
        ir::NewTargets::Same
        | ir::NewTargets::To(_)
        | ir::NewTargets::ToPlayers(_)
        | ir::NewTargets::Random(_)
        | ir::NewTargets::Each(_)
        | ir::NewTargets::EachLegal
        | ir::NewTargets::EachPlayer(_) => {
            let gap = super::stack_target::new_targets_gap(targets)
                .unwrap_or("new targets for this stack object");
            return Err(refuse(lowering, operation, gap));
        }
    };
    let chooser = lowering.field("actor", |lowering| {
        super::players::lower_player(lowering, scope, actor)
    })?;
    let object = super::object_refs::object_of(scope, target);
    let rule = RetargetRule {
        change,
        players_only,
        may_decline,
        creatures_only,
        control: RetargetControl::Kept,
    };
    let rule = scope.emitter.constant(rule.operand());
    let mut inputs: Vec<Register> = vec![object, chooser, rule];
    inputs.extend(named);
    super::operation::apply(scope, ActionKind::RetargetStackObject, inputs, 1);
    Ok(())
}
