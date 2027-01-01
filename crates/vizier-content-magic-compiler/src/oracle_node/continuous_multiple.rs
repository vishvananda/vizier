//! Build the programs and captures belonging to one continuous instruction.
//!
//! A resolution creates an effect from the contributions of its ability
//! whose captures it wrote. Capture each target and its values anew when the
//! programs coincide. Different layers for one fixed subject can share one
//! creation, and `continuous_creation` keeps other creations apart.

use super::{AFFECTED, Change, Emission};
use super::{Effect, Lowered, Lowering, Scope};
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation, Program,
    ProgramKind, QueryKind, Register, ValueType,
};

pub(super) struct Group {
    pub programs: Vec<Program>,
    pub captures: Vec<CaptureSpec>,
    pub values: Vec<(u16, Register)>,
}

pub(super) fn build(changes: &[Change]) -> Group {
    build_from(changes, AFFECTED)
}

pub(super) fn build_from(changes: &[Change], affected: CaptureSpec) -> Group {
    let mut group = Group {
        programs: Vec::new(),
        captures: vec![affected],
        values: Vec::new(),
    };
    let mut tag = affected.tag;
    for change in changes {
        if change.kind == Emission::GrantedInstance {
            let places = change
                .constants
                .as_ref()
                .expect("a granted instance names its place");
            for place in places {
                let place = usize::try_from(*place).expect("a bounded place");
                let mut program = crate::compiler_ability_grant::placeholder_contribution(place);
                program.captures = vec![affected];
                group.programs.push(program);
            }
            continue;
        }
        if change.kind == Emission::GrantedStatic {
            let mut program = crate::compiler_static::targeted_grant_ability_program(0, false);
            program.captures = vec![affected];
            group.programs.push(program);
            continue;
        }
        // The program a static ability emits for the same change. The
        // creation's one timestamp orders it against grants (rule 613.7).
        if change.kind == Emission::AbilityLoss {
            let mut program =
                crate::compiler_static_selected::static_selected_permanent_effects_program(&[
                    crate::StaticPermanentEffect::RemoveAllAbilities,
                ]);
            program.captures = vec![affected];
            group.programs.push(program);
            continue;
        }
        if let Emission::Captured(kind) = change.kind {
            tag += 1;
            let value = change.values[0];
            let spec = CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: value.value_type,
            };
            group.captures.push(spec);
            group.values.push((tag, value));
            group.programs.push(captured_program(kind, affected, spec));
            continue;
        }
        if change.kind == Emission::ColorProtection {
            tag += 1;
            let colors = CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            };
            group.captures.push(colors);
            group
                .values
                .extend(change.values.iter().map(|value| (tag, *value)));
            group
                .programs
                .push(color_protection_program(affected, colors));
            continue;
        }
        let mut contribution = vec![affected];
        let mut operations = Vec::new();
        let mut inputs = Vec::new();
        if let Some(constants) = &change.constants {
            for (index, value) in constants.iter().copied().enumerate() {
                let register = Register::new(
                    u16::try_from(index).expect("a change reads few values"),
                    ValueType::Int,
                );
                operations.push(Operation::ConstInt {
                    out: register,
                    value,
                });
                inputs.push(register);
            }
        }
        for (index, value) in change.values.iter().enumerate() {
            tag += 1;
            let spec = CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: value.value_type,
            };
            group.captures.push(spec);
            contribution.push(spec);
            group.values.push((tag, *value));
            let register = Register::new(
                u16::try_from(index).expect("a change reads few values"),
                value.value_type,
            );
            operations.push(Operation::LoadCapture {
                out: register,
                capture_tag: tag,
            });
            inputs.push(register);
        }
        operations.push(match change.kind {
            Emission::Contribution(kind) => Operation::EmitContribution { kind, inputs },
            Emission::Restriction(kind) => Operation::EmitRestriction { kind, inputs },
            Emission::Prohibition(act) => Operation::EmitProhibition {
                act,
                predicate: None,
                inputs,
            },
            Emission::GrantedStatic
            | Emission::GrantedInstance
            | Emission::ColorProtection
            | Emission::AbilityLoss
            | Emission::Captured(_) => {
                unreachable!("handled above")
            }
        });
        operations.push(Operation::Return);
        group.programs.push(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: Vec::new(),
            captures: contribution,
            required_capabilities: std::collections::BTreeSet::new(),
            operations,
        });
    }
    group
}

/// A pump carries its subject and both values in captures. Each creation
/// snapshots its own operands and retains its own duration.
pub(super) fn repeatable(effect: &Effect<'_>) -> bool {
    matches!(effect.affected, ir::EffectSubjects::Objects(..))
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(
            effect.changes,
            [ir::Change::Pump { .. } | ir::Change::DoubleStats { .. }]
        )
}

/// Only a fixed incarnation can share captures across layers (611.2c).
fn same_object(left: &ir::ObjectRef, right: &ir::ObjectRef) -> bool {
    match (left, right) {
        (
            ir::ObjectRef::Target { slot: a, index: i },
            ir::ObjectRef::Target { slot: b, index: j },
        ) => a.0 == b.0 && i == j,
        _ => matches!(
            (left, right),
            (ir::ObjectRef::Source, ir::ObjectRef::Source)
        ),
    }
}

fn temporary(step: &ir::Instruction) -> Option<(&ir::Operation, Effect<'_>, &ir::ObjectRef)> {
    let ir::Instruction::Effect {
        operation:
            operation @ ir::Operation::CreateContinuousEffect {
                source: source @ ir::ObjectRef::Source,
                affected: affected @ ir::EffectSubjects::Objects(ir::ObjectSet::One(object)),
                duration: duration @ ir::Duration::EndOfTurn,
                evaluation,
                changes,
            },
        ..
    } = step
    else {
        return None;
    };
    Some((
        operation,
        Effect {
            source,
            affected,
            changes,
            duration,
            evaluation,
        },
        object,
    ))
}

/// Snapshot independent changes in distinct layers on the same object.
/// A change of controller and haste may straddle one untap of that
/// object. The untap itself still executes after the control change.
pub(in super::super) fn combine(
    lowering: &mut Lowering,
    scope: &mut Scope,
    steps: &[ir::Instruction],
) -> Option<Lowered<usize>> {
    use ir::{Change, Expr, ObjectSet, Operation as Op};
    if steps.len() < 2
        || !scope.continuous.is_empty()
        || scope.choice.is_some()
        || scope.listed_keywords.is_some()
    {
        return None;
    }
    let (operation, first, subject) = temporary(&steps[0])?;
    if !matches!(first.evaluation, ir::EffectEvaluation::Snapshot) {
        return None;
    }
    let untap = if let ir::Instruction::Effect {
        operation:
            untap @ Op::SetTapped {
                objects: ObjectSet::One(object),
                tapped: false,
            },
        ..
    } = &steps[1]
    {
        if !same_object(subject, object) {
            return None;
        }
        Some(untap)
    } else {
        None
    };
    let offset = 1 + usize::from(untap.is_some());
    let (_, second, next) = temporary(steps.get(offset)?)?;
    if !same_object(subject, next) {
        return None;
    }
    let compatible = match (first.changes, second.changes) {
        (
            [Change::SetController(ir::PlayerRef::AbilityController)],
            [Change::GrantKeyword(ir::Keyword::Haste)],
        ) => matches!(second.evaluation, ir::EffectEvaluation::Snapshot),
        (
            [
                Change::Pump {
                    power: Expr::Constant(_),
                    toughness: Expr::Constant(_),
                },
            ],
            [Change::Rule(ir::RuleChange::AttackException { .. })],
        )
        | (
            [
                Change::Pump {
                    power: Expr::Constant(_),
                    toughness: Expr::Constant(_),
                }
                | Change::GrantKeyword(_),
            ],
            [
                Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(
                    ir::ObjectFilter::Any,
                ))),
            ],
        ) => {
            untap.is_none()
                && matches!(
                    second.evaluation,
                    ir::EffectEvaluation::LiveObjects | ir::EffectEvaluation::Snapshot
                )
        }
        _ => false,
    };
    if !compatible {
        return None;
    }
    let changes = [first.changes[0].clone(), second.changes[0].clone()];
    Some(lowering.field("operation", |lowering| {
        super::create(
            lowering,
            scope,
            operation,
            &Effect {
                changes: &changes,
                ..first
            },
        )?;
        if let Some(untap) = untap {
            super::super::operation::lower_operation(lowering, scope, untap)?;
        }
        Ok(offset + 1)
    }))
}

/// Contributions are selected per ability, so a conditional keyword needs
/// its own optional subject. Only the branch that grants it records that
/// subject. The ordinary pump uses its original, unconditional subject.
pub(super) fn optional_keyword(scope: &mut Scope, target: Register, changes: &[Change]) -> bool {
    if scope.conditional_keyword.is_some()
        || scope.continuous.len() != 1
        || !scope.continuous_repeatable
        || !matches!(changes,[Change{kind:Emission::Contribution(vizier_rules::ContributionKind::GrantKeyword),values,constants:None}] if values.len()==1)
    {
        return false;
    }
    // The subject and both pump scalars occupy tags zero through two.
    let affected = CaptureSpec { tag: 3, ..AFFECTED };
    let group = build_from(changes, affected);
    if !group
        .captures
        .iter()
        .all(|c| scope.emitter.capture_available(c.tag))
    {
        return false;
    }
    for spec in group.captures {
        scope.emitter.capture(spec);
    }
    scope.emitter.push(Operation::Capture {
        capture_tag: affected.tag,
        value: target,
    });
    for (capture_tag, value) in group.values {
        scope
            .emitter
            .push(Operation::Capture { capture_tag, value });
    }
    scope.continuous.extend(group.programs);
    scope.continuous_repeatable = false;
    scope.conditional_keyword = Some(target);
    true
}

/// Only the cast-time query and the optional captures can move before the
/// creation. No intervening effect may see the delayed modifier (608.2c).
pub(in super::super) fn finish_keyword(program: &mut Program, target: Register) -> bool {
    use vizier_rules::{ActionKind, DurationKind, QueryKind};
    let [
        prefix @ ..,
        Operation::ConstDuration {
            out: deadline,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Query {
            out: guard,
            kind: QueryKind::SpellCastDuringOwnMainPhase,
            inputs: args,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    if inputs.last() != Some(deadline)
        || !args.is_empty()
        || condition != guard
        || !else_operations.is_empty()
        || !matches!(then_operations.as_slice(),[Operation::ConstInt{out,..},Operation::Capture{capture_tag:3,value:recipient},Operation::Capture{capture_tag:4,value}] if *recipient==target && out==value)
        || !matches!(prefix,[Operation::ValidateTarget{target:locked,target_spec:1},Operation::ConstInt{..},Operation::ConstInt{..},
            Operation::Capture{capture_tag:0,value:recipient},Operation::Capture{capture_tag:1,..},Operation::Capture{capture_tag:2,..}]
            if *locked==target && *recipient==target)
    {
        return false;
    }
    let end = program.operations.len() - 1;
    program.operations[end - 3..end].rotate_left(1);
    true
}

/// A created paired observation supplies the opposite combatant.
pub(super) fn is_pair_other(subjects: &ir::EffectSubjects) -> bool {
    matches!(
        subjects,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::BlockPair(
            ir::BlockRole::Other
        )))
    )
}

pub(super) fn activated_grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    ability: &ir::Ability,
) -> Lowered<Change> {
    use super::NodeCapability;
    // Its recipients are checked with the duration.
    check_grant_room(lowering, scope, change)?;
    let granted = lowering.field("GrantAbility", |lowering| {
        super::super::attachment::lower_granted(lowering, ability)
    })?;
    if !matches!(&granted.ability, super::super::frame::NodeAbility::Activated(activation)
                if activation.body.scheduled.is_none()
                    && activation.body.continuous_grants.is_empty()
                    && activation.body.land_return.is_none()
                    && !activation.body.keyword_actions.contains("Cloak"))
    {
        return Err(lowering.refuse("Change", change, NodeCapability::Slot("activated grant")));
    }
    Ok(add_grant(
        scope,
        super::super::group::part(
            granted.ability,
            super::super::group::PartRole::ContinuousGrantCompanion,
        ),
    ))
}

/// "It becomes an Aura with enchant creature": the permanent gains the
/// enchant ability, which says what it can be attached to (rules 303.4 and
/// 702.5).
pub(super) fn enchant_grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    ability: &ir::Ability,
) -> Lowered<Change> {
    use super::NodeCapability;
    let ir::Ability::Enchant { hosts } = ability else {
        return Err(lowering.refuse("Change", change, NodeCapability::Slot("granted enchant")));
    };
    check_grant_room(lowering, scope, change)?;
    let enchant = lowering.field("GrantAbility", |lowering| {
        super::super::frame::lower_enchant(lowering, hosts)
    })?;
    Ok(add_grant(
        scope,
        super::super::group::part(
            super::super::frame::NodeAbility::Enchant(enchant),
            super::super::group::PartRole::ContinuousGrantCompanion,
        ),
    ))
}

/// A keyword whose activated ability functions while its card is in a
/// graveyard (rules 702.84 and 702.128).
pub(super) fn of_card(ability: &ir::Ability) -> bool {
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Embalm | ir::Mechanic::Unearth,
            ..
        }
    )
}

/// Such a keyword that the effect gives to cards, as an ability of each of
/// them for the interval of the effect.
pub(super) fn card_grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    ability: &ir::Ability,
) -> Lowered<Change> {
    check_grant_room(lowering, scope, change)?;
    let granted = lowering.field("GrantAbility", |lowering| {
        super::super::attachment::lower_granted(lowering, ability)
    })?;
    Ok(add_grant(
        scope,
        super::super::group::part(
            granted.ability,
            super::super::group::PartRole::ContinuousGrantCompanion,
        ),
    ))
}

/// A casting keyword that the effect gives to cards, as an ability of each
/// of them for the interval of the effect.
pub(super) fn casting_grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    grant: crate::GrantedCasting,
) -> Lowered<Change> {
    check_grant_room(lowering, scope, change)?;
    let granted = super::super::casting_grant::ability(grant);
    Ok(add_grant(
        scope,
        super::super::group::part(
            granted.ability,
            super::super::group::PartRole::ContinuousGrantCompanion,
        ),
    ))
}

/// One printed ability holds several granted abilities, each with its own
/// definition. An ability that is itself granted holds one.
pub(super) fn check_grant_room(
    lowering: &mut Lowering,
    scope: &Scope,
    change: &ir::Change,
) -> Lowered<()> {
    let room = if lowering.origin == crate::oracle_node::context::AbilityOrigin::Printed {
        crate::compiler_ability_grant::MAXIMUM_GRANTS
    } else {
        1
    };
    if scope.continuous_grants.len() < room {
        return Ok(());
    }
    Err(lowering.refuse(
        "Change",
        change,
        super::NodeCapability::Engine("more granted abilities than one ability holds"),
    ))
}

/// Adds one granted ability to the body. Its change names it by its place.
pub(super) fn add_grant(scope: &mut Scope, part: super::super::group::NodePart) -> Change {
    let place = i64::try_from(scope.continuous_grants.len()).expect("bounded grants");
    scope.continuous_grants.push(part);
    Change {
        kind: Emission::GrantedInstance,
        values: Vec::new(),
        constants: Some(vec![place]),
    }
}

/// The contribution of a change that reads the chosen color. Each recipient
/// captures the register, so one choice serves every recipient.
pub(super) fn chosen_color_change(change: &ir::Change, color: Register) -> Change {
    Change {
        kind: if matches!(change, ir::Change::ChosenColor { .. }) {
            Emission::Captured(vizier_rules::ContributionKind::SetSourceChosenColor)
        } else {
            Emission::Contribution(vizier_rules::ContributionKind::ProtectionFromCapturedColor)
        },
        values: vec![color],
        constants: None,
    }
}

/// A contribution on one locked recipient whose value the engine reads from
/// the capture: the chosen color, creature type or basic land type.
fn captured_program(
    kind: vizier_rules::ContributionKind,
    affected: CaptureSpec,
    value: CaptureSpec,
) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![affected, value],
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

/// The captured-color protection contribution on one locked recipient.
fn color_protection_program(affected: CaptureSpec, colors: CaptureSpec) -> Program {
    let target = Register::new(0, ValueType::Target);
    let object = Register::new(1, ValueType::Object);
    let mask = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![affected, colors],
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::StateQuery,
        ]),
        operations: vec![
            Operation::LoadCapture {
                out: target,
                capture_tag: affected.tag,
            },
            Operation::Query {
                out: object,
                kind: vizier_rules::QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::LoadCapture {
                out: mask,
                capture_tag: colors.tag,
            },
            Operation::EmitContribution {
                kind: vizier_rules::ContributionKind::ProtectionFromCapturedColors,
                inputs: vec![object, mask],
            },
            Operation::Return,
        ],
    }
}

/// Protection from fixed colors until end of turn.
pub(super) fn color_protection(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    word: &ir::Keyword,
) -> Lowered<Change> {
    use super::NodeCapability;
    // A later registration takes only the target, so no tag holds the colors.
    let mask = super::super::keyword::color_mask(word).filter(|_| !scope.before_delay);
    let Some(mask) = mask else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Slot("temporary color protection"),
        ));
    };
    Ok(Change {
        kind: Emission::ColorProtection,
        values: vec![scope.emitter.constant(mask)],
        constants: None,
    })
}

/// "Protection from each of that creature's colors": the colors are read once,
/// as the effect starts (rules 608.2h and 611.2c).
pub(super) fn object_color_protection(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    object: &ir::ObjectRef,
) -> Lowered<Change> {
    use super::NodeCapability;
    // A later registration takes only the target, so no tag holds the colors.
    if scope.before_delay {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Slot("temporary color protection"),
        ));
    }
    // "That creature" that an earlier instruction took answers with what it
    // last was (rule 608.2h).
    let object = if matches!(object, ir::ObjectRef::Recorded { .. }) {
        super::super::object_refs::known(lowering, scope, object)?
    } else {
        let operand = super::super::object_refs::lower_object(lowering, scope, object)?;
        super::super::object_refs::object_of(scope, operand)
    };
    scope.emitter.require(Capability::StateQuery);
    let mask = scope.emitter.register(ValueType::Int);
    scope.emitter.read_property(
        object,
        Operation::Query {
            out: mask,
            kind: QueryKind::ObjectColorMask,
            inputs: vec![object],
        },
    );
    Ok(Change {
        kind: Emission::ColorProtection,
        values: vec![mask],
        constants: None,
    })
}

/// Prowess or flanking until end of turn: an independent instance of the
/// ability on each recipient, with flanking's marker beside it.
pub(super) fn keyword_instance(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    word: &ir::Keyword,
) -> Lowered<Vec<Change>> {
    use super::NodeCapability;
    check_grant_room(lowering, scope, change)?;
    let Some(companion) = super::super::keyword::companion(word) else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("keyword that a temporary effect cannot grant"),
        ));
    };
    let mut changes = vec![add_grant(
        scope,
        super::super::group::part(
            companion.ability,
            super::super::group::PartRole::ContinuousGrantCompanion,
        ),
    )];
    if super::super::keyword::has_marker(word) {
        let marker = crate::GrantedKeyword::Flanking;
        if !scope.keywords.contains(&marker) {
            scope.keywords.push(marker);
        }
        let tag = marker.runtime_tag();
        let kind = Emission::Contribution(vizier_rules::ContributionKind::GrantKeyword);
        changes.push(if scope.before_delay {
            Change {
                kind,
                values: Vec::new(),
                constants: Some(vec![tag]),
            }
        } else {
            Change {
                kind,
                values: vec![scope.emitter.constant(tag)],
                constants: None,
            }
        });
    }
    Ok(changes)
}

/// Protection from a quality until end of turn: the recipient gains the
/// static abilities that a printed card has. A keyword that names two
/// qualities is two abilities (rule 702.16g), each with its own grant.
pub(super) fn protection_instance(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    word: &ir::Keyword,
) -> Lowered<Vec<Change>> {
    use super::NodeCapability;
    let Some(quality) = super::super::keyword::granted_quality(word)
        // A grant would read the choice of the permanent that gains it.
        .filter(|quality| {
            !matches!(
                quality,
                ir::Protection::Players(ir::PlayerSet::One(ir::PlayerRef::Chosen))
            )
        })
    else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("granted quality that is not one quality"),
        ));
    };
    let parts = lowering.field("GrantKeyword", |lowering| {
        lowering.field("Protection", |lowering| {
            super::super::keyword::protection(lowering, quality, None)
        })
    })?;
    parts
        .into_iter()
        .map(|part| {
            check_grant_room(lowering, scope, change)?;
            Ok(add_grant(
                scope,
                super::super::group::NodePart {
                    role: super::super::group::PartRole::ContinuousGrantCompanion,
                    ..part
                },
            ))
        })
        .gather()
}

/// A quoted ability joins the ability list of each permanent for the interval
/// of the effect, which its duration lowering admits or refuses. A set of
/// recipients is fixed as the effect begins (rule 611.2c).
pub(super) fn check_grant_recipients(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    subject: Option<&ir::ObjectRef>,
) -> Lowered<()> {
    use super::NodeCapability;
    super::triggered_grant::check(lowering, scope, operation, effect)?;
    let activated = effect.changes.iter().any(|change| {
        matches!(change, ir::Change::GrantAbility(ability)
            if matches!(ability.as_ref(), ir::Ability::Activated { .. }))
    });
    let keyword = effect.changes.iter().any(|change| {
        matches!(change, ir::Change::GrantKeyword(word)
            if super::super::keyword::companion(word).is_some()
                || matches!(word, ir::Keyword::Protection(quality)
                    if super::super::keyword::source_chosen_color(quality))
                || super::super::keyword::color_protection(word).is_some()
                || super::super::keyword::colors_of_object(word).is_some()
                || super::super::keyword::granted_quality(word).is_some())
    });
    let fixed_permanents = || {
        matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
            && super::triggered_grant::permanents(lowering, scope, effect.affected)
    };
    // A companion on a set has a fixed set of permanents, as one with a
    // quoted trigger does.
    if (activated || keyword) && subject.is_none() && !fixed_permanents() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("granted ability on a set that is not of fixed permanents"),
        ));
    }
    Ok(())
}

#[test]
fn granted_unearth_keeps_its_own_scheduled_payload() {
    use crate::oracle_node::group::PartRole;
    use crate::oracle_node::{NodeAbility, attachment};
    use crate::{AbilityZone, ActivationTiming};

    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind": "Mechanic",
        "args": {
            "mechanic": "Unearth",
            "cost": {"parts": [{"Mana": [{"Generic": 3}]}]},
            "amount": null,
            "filter": null
        }
    }))
    .unwrap();
    assert!(of_card(&ability));
    let granted = attachment::lower_granted(&mut Lowering::default(), &ability).unwrap();
    let Some(NodeAbility::Activated(printed)) = attachment::printed_part(&granted.ability) else {
        panic!("expected one printed activation");
    };
    assert_eq!(printed.activation.timing, ActivationTiming::Sorcery);
    assert_eq!(printed.activation.zones, Some(vec![AbilityZone::Graveyard]));
    let NodeAbility::Group(group) = granted.ability else {
        panic!("expected the linked payload");
    };
    assert_eq!(group.parts.len(), 2);
    assert_eq!(group.parts[1].role, PartRole::Scheduled);
}
