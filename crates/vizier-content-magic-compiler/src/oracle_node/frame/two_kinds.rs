//! "Target spell or nonland permanent", "target permanent or suspended
//! card": one target slot over several kinds of object (rule 115.1). The IR
//! writes it as implied modes, or as one target whose filter names either
//! kind, which is read as the same modes. Each mode is lowered on its own.
//! When they differ only in what may be targeted, they are one body whose
//! target keeps a predicate for each kind.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::TargetObjectDomain as Domain;
use vizier_rules::ObjectPredicate;

use super::{Frame, NodeBody, lower_mode};
use crate::TargetSpecPredicate;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::filter::CardZone;
use crate::oracle_node::{filter, targets};

/// The engine reads at most this many kinds for one target.
const MAXIMUM_KINDS: usize = 4;

/// The zone and the object that one option of the target names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Spell,
    Permanent,
    GraveyardCard,
    ExiledCard,
}

/// `None` is a mode selection of another kind.
pub(super) fn lower(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    selection: &ir::ModeSelection,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    if !matches!(selection.mechanism, ir::ModeMechanism::Implied)
        || !announcement.targets.is_empty()
        || !program.instructions.is_empty()
        || !(2..=MAXIMUM_KINDS).contains(&selection.options.len())
        || !one_of_them(selection)
    {
        return None;
    }
    if let Some(joined) = spell_or_ability(lowering, frame, selection) {
        return Some(joined);
    }
    if let Some(joined) = permanent_or_player(lowering, frame, selection) {
        return Some(joined);
    }
    let options = selection
        .options
        .iter()
        .map(|mode| {
            let target = slot(&mode.announcement)?;
            Some((mode, target, kind(target)?))
        })
        .collect::<Option<Vec<_>>>()?;
    // A single required spell-or-permanent target is not a mode choice.
    // Lower both alternatives with the real resolution context, retain each
    // predicate, and join only if their complete compiled bodies agree.
    if matches!(frame, Frame::Spell | Frame::Activated { .. })
        && options.len() == 2
        && options.iter().any(|(_, _, kind)| *kind == Kind::Spell)
        && options.iter().any(|(_, _, kind)| *kind == Kind::Permanent)
        && options
            .iter()
            .all(|(_, target, _)| matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1))))
        && options.iter().all(|(mode, _, _)| {
            matches!(
                mode.body.instructions.first(),
                Some(ir::Instruction::Effect {
                    operation: ir::Operation::ChooseValue {
                        kind: ir::ValueKind::Color,
                        ..
                    },
                    ..
                })
            )
        })
    {
        return Some(join_in_frame(lowering, frame, selection, &options, false));
    }
    Some(join(lowering, frame, selection, &options))
}

/// "Target spell or ability": one target of any stack object. The body of
/// the ability option is the one that names both kinds, because what it says
/// only of an ability does nothing to a spell.
fn spell_or_ability(
    lowering: &mut Lowering,
    frame: Frame,
    selection: &ir::ModeSelection,
) -> Option<Lowered<NodeBody>> {
    let [spell, ability] = selection.options.as_slice() else {
        return None;
    };
    let (first, second) = (slot(&spell.announcement)?, slot(&ability.announcement)?);
    let on_stack = |target: &ir::TargetSpec, kind: ir::ObjectKind| {
        matches!(&target.kind, ir::TargetKind::Object(domain)
            if domain.kind == kind && domain.zones == [ir::EventZone::Stack])
    };
    if !on_stack(first, ir::ObjectKind::Spell)
        || !on_stack(second, ir::ObjectKind::Ability)
        || format!("{:?}", first.filter) != format!("{:?}", second.filter)
        || !same_one(&first.count, &second.count)
        || spell.requires.is_some()
        || ability.requires.is_some()
        || !adds_to(&spell.body, &ability.body)
    {
        return None;
    }
    let mut one = ability.clone();
    one.announcement.targets[0].kind = ir::TargetKind::Object(ir::ObjectDomain {
        kind: ir::ObjectKind::Any,
        zones: vec![ir::EventZone::Stack],
    });
    Some(lower_mode(lowering, frame, &one, false))
}

/// Whether the ability option does what the spell option does, and also
/// destroys the permanent that a counter of an ability leaves to name. Equal
/// bodies are refused: the grammar gives them for a text whose last sentence
/// it does not keep.
fn adds_to(spell: &ir::Program, ability: &ir::Program) -> bool {
    let operations = |program: &ir::Program, keep_destroy: bool| {
        program
            .instructions
            .iter()
            .filter_map(|instruction| {
                let ir::Instruction::Effect { operation, .. } = instruction else {
                    return Some(format!("{instruction:?}"));
                };
                let of_an_ability = matches!(
                    operation,
                    ir::Operation::Destroy {
                        objects: ir::ObjectSet::One(ir::ObjectRef::Recorded { .. }),
                        ..
                    }
                );
                (keep_destroy || !of_an_ability).then(|| format!("{operation:?}"))
            })
            .collect::<Vec<_>>()
    };
    operations(spell, true) == operations(ability, false)
        && operations(ability, true) != operations(ability, false)
}

/// "Target permanent or player" and "target creature, planeswalker or
/// opponent", for words about counters: they act on whichever is chosen, so
/// the body of the permanent takes a target of either (rule 115.1).
fn permanent_or_player(
    lowering: &mut Lowering,
    frame: Frame,
    selection: &ir::ModeSelection,
) -> Option<Lowered<NodeBody>> {
    let [first, second] = selection.options.as_slice() else {
        return None;
    };
    let permanent = slot(&first.announcement)?;
    let [player] = second.announcement.targets.as_slice() else {
        return None;
    };
    let domain = if matches!(player.players, Some(ir::PlayerSet::All)) {
        Domain::AnyPermanentOrPlayer
    } else if matches!(
        player.players,
        Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
    ) {
        Domain::AnyPermanentOrOpponent
    } else {
        return None;
    };
    if kind(permanent) != Some(Kind::Permanent)
        || !matches!(player.kind, ir::TargetKind::Player)
        || !matches!(player.filter, ir::ObjectFilter::Any)
        || player.slot.0 != permanent.slot.0
        || !same_one(&permanent.count, &player.count)
        || player.distribute.is_some()
        || !player.constraints.is_empty()
        || player.chooser.is_some()
        || second.announcement.modes.is_some()
        || first.requires.is_some()
        || second.requires.is_some()
    {
        return None;
    }
    let act = counter_act(first, false)?;
    if counter_act(second, true) != Some(act) {
        return None;
    }
    Some(either_of(lowering, frame, first, permanent, domain))
}

fn either_of(
    lowering: &mut Lowering,
    frame: Frame,
    first: &ir::Mode,
    permanent: &ir::TargetSpec,
    domain: Domain,
) -> Lowered<NodeBody> {
    let (_, predicate, inputs) = predicate(lowering, permanent, Kind::Permanent)?;
    let mut body = lower_mode(lowering, frame, first, false)?;
    let (Some(mut spec), true, true) = (
        body.targets.pop(),
        body.targets.is_empty(),
        inputs.is_empty(),
    ) else {
        return Err(lowering.refuse(
            "TargetSpec",
            permanent,
            NodeCapability::Engine("one target slot over two kinds of object"),
        ));
    };
    spec.predicate = TargetSpecPredicate::ObjectMatching {
        domain,
        predicate,
        inputs,
    };
    body.targets.push(spec);
    Ok(body)
}

/// Both say "target X", or both "up to one target X".
fn same_one(first: &ir::Count, second: &ir::Count) -> bool {
    let one = |count: &ir::Expr| matches!(count, ir::Expr::Constant(1));
    if let (ir::Count::Exactly(first), ir::Count::Exactly(second))
    | (ir::Count::UpTo(first), ir::Count::UpTo(second)) = (first, second)
    {
        one(first) && one(second)
    } else {
        false
    }
}

/// What one option does with the counters of its target.
#[derive(PartialEq)]
enum CounterAct<'a> {
    /// Another counter of each kind, or of a chosen kind.
    More(&'a ir::CounterCopies),
    /// Remove a number, or up to a number, of counters of kinds that are
    /// chosen.
    Remove { up_to: bool, number: i64 },
}

/// The one instruction of a mode that acts on the counters of its target.
fn counter_act(mode: &ir::Mode, player: bool) -> Option<CounterAct<'_>> {
    let [instruction] = mode.body.instructions.as_slice() else {
        return None;
    };
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    if let ir::Operation::DuplicateCounters {
        from: ir::CounterSource::On(from),
        to,
        copies: copies @ (ir::CounterCopies::OneOfEachKind | ir::CounterCopies::One),
        kind: None,
    } = operation
    {
        // The words that receive are the words that give.
        return (its_target(from, player) && its_target(to, player))
            .then_some(CounterAct::More(copies));
    }
    let ir::Operation::RemoveCounters { removals } = operation else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients,
            amount: ir::CounterAmount::Count(count),
            kind: None,
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    let (number, up_to) = if let ir::Count::Exactly(ir::Expr::Constant(number)) = count {
        (*number, false)
    } else if let ir::Count::UpTo(ir::Expr::Constant(number)) = count {
        (*number, true)
    } else {
        return None;
    };
    its_target(recipients, player).then_some(CounterAct::Remove { up_to, number })
}

/// The recipients are the one target of the mode.
fn its_target(recipients: &ir::Recipients, player: bool) -> bool {
    if player {
        matches!(
            recipients,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target { index: 0, .. }))
        )
    } else {
        matches!(
            recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { index: 0, .. }))
        )
    }
}

/// The one target of an option: "target X" or "up to one target X".
fn slot(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    let one = |count: &ir::Expr| matches!(count, ir::Expr::Constant(1));
    let counted = match &target.count {
        ir::Count::Exactly(count) | ir::Count::UpTo(count) => one(count),
        ir::Count::AnyNumber
        | ir::Count::AtLeast(_)
        | ir::Count::Between { .. }
        | ir::Count::AsManyAsCan(_)
        | ir::Count::PerPlayer { .. }
        | ir::Count::All => false,
    };
    (announcement.modes.is_none()
        && target.slot.0 == 0
        && target.distribute.is_none()
        && target.constraints.is_empty()
        && target.chooser.is_none()
        && target.players.is_none()
        && counted)
        .then_some(target)
}

pub(super) fn kind(target: &ir::TargetSpec) -> Option<Kind> {
    [
        (Kind::Spell, ir::ObjectKind::Spell, ir::EventZone::Stack),
        (
            Kind::Permanent,
            ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        ),
        (
            Kind::GraveyardCard,
            ir::ObjectKind::Card,
            ir::EventZone::Graveyard,
        ),
        (Kind::ExiledCard, ir::ObjectKind::Card, ir::EventZone::Exile),
    ]
    .into_iter()
    .find(|(_, object, zone)| targets::target_domain(target, object, zone.clone()))
    .map(|(kind, ..)| kind)
}

/// `None` is an announcement of another shape.
pub(super) fn lower_union(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    let target = targets::single_target(announcement)?;
    // The scalar mixed-domain binder validates this announcement as a
    // single target. Splitting it first loses the domain when the body
    // itself reads that domain (for example, a spell-or-permanent effect).
    // Leave the full filter to the normal target owner.
    if targets::spell_or_permanent(&target.kind) {
        return None;
    }
    if !matches!(target.kind, ir::TargetKind::Object(_)) {
        return None;
    }
    if let ir::TargetKind::Object(domain) = &target.kind
        && domain.kind == ir::ObjectKind::Any
        && matches!(
            domain.zones.as_slice(),
            [ir::EventZone::Battlefield, ir::EventZone::Exile]
                | [ir::EventZone::Exile, ir::EventZone::Battlefield]
        )
    {
        return zone_alternatives(lowering, frame, announcement, target, program);
    }
    let (spell_filter, permanent_filter) = either_kind(&target.filter)?;
    let mode = |domain: ir::ObjectDomain, filter: ir::ObjectFilter| {
        let mut one = target.clone();
        one.kind = ir::TargetKind::Object(domain);
        one.filter = filter;
        ir::Mode {
            announcement: ir::Announcement {
                targets: vec![one],
                modes: None,
            },
            body: program.clone(),
            weight: 1,
            requires: None,
        }
    };
    let spell = mode(ir::ObjectDomain::spell(), spell_filter);
    let permanent = mode(ir::ObjectDomain::permanent(), permanent_filter);
    // One body may require a resolution continuation. Bind the union itself
    // before lowering the body, rather than treating each kind as a mode.
    // Each predicate is still independently checked in its own domain.
    if let Some(body) = lowering.trial(|lowering| {
        let (spell_domain, spell_predicate, spell_inputs) =
            predicate(lowering, &spell.announcement.targets[0], Kind::Spell)?;
        let (permanent_domain, permanent_predicate, permanent_inputs) = predicate(
            lowering,
            &permanent.announcement.targets[0],
            Kind::Permanent,
        )?;
        if !spell_inputs.is_empty()
            && !permanent_inputs.is_empty()
            && spell_inputs != permanent_inputs
        {
            return Err(lowering.refuse(
                "TargetSpec",
                target,
                NodeCapability::Engine("different operands for each kind of one target"),
            ));
        }
        let inputs = if spell_inputs.is_empty() {
            permanent_inputs
        } else {
            spell_inputs
        };
        let target_spec = crate::ability_spec::one(TargetSpecPredicate::KindsMatching {
            kinds: vec![
                (spell_domain, spell_predicate),
                (permanent_domain, permanent_predicate),
            ],
            inputs,
        });
        super::lower_mixed_frame(lowering, frame, announcement, program, &target_spec)
    }) {
        return Some(Ok(body));
    }
    Some(join(
        lowering,
        frame,
        announcement,
        &[
            (&spell, &spell.announcement.targets[0], Kind::Spell),
            (
                &permanent,
                &permanent.announcement.targets[0],
                Kind::Permanent,
            ),
        ],
    ))
}

/// A zone in one branch of a disjunction constrains that branch only.
/// Lower each with its own domain and join the checked programs only if
/// the target is the sole difference (rules 115.1 and 608.2b).
fn zone_alternatives(
    lowering: &mut Lowering,
    frame: Frame,
    announcement: &ir::Announcement,
    target: &ir::TargetSpec,
    program: &ir::Program,
) -> Option<Lowered<NodeBody>> {
    use ir::ObjectFilter as F;
    let F::AnyOf(branches) = &target.filter else {
        return None;
    };
    let [first, second] = branches.as_slice() else {
        return None;
    };
    let branch = |filter: &F| {
        let F::AllOf(terms) = filter else {
            return None;
        };
        let mut members = terms.clone();
        let position = members
            .iter()
            .position(|term| matches!(term, F::InZone(_)))?;
        let F::InZone(ir::ZoneScope::Shared(zone)) = members.remove(position) else {
            return None;
        };
        if members.is_empty() || members.iter().any(|term| matches!(term, F::InZone(_))) {
            return None;
        }
        let kind = if zone == ir::EventZone::Exile {
            ir::ObjectKind::Card
        } else if zone == ir::EventZone::Battlefield {
            ir::ObjectKind::Permanent
        } else {
            return None;
        };
        let mut choice = target.clone();
        choice.kind = ir::TargetKind::Object(ir::ObjectDomain {
            kind,
            zones: vec![zone],
        });
        choice.filter = if members.len() == 1 {
            members.pop()?
        } else {
            F::AllOf(members)
        };
        Some(ir::Mode {
            announcement: ir::Announcement {
                modes: None,
                targets: vec![choice],
            },
            body: program.clone(),
            weight: 1,
            requires: None,
        })
    };
    let left = branch(first)?;
    let right = branch(second)?;
    let a = &left.announcement.targets[0];
    let b = &right.announcement.targets[0];
    let (left_kind, right_kind) = (kind(a)?, kind(b)?);
    if left_kind == right_kind {
        return None;
    }
    Some(join_in_frame(
        lowering,
        frame,
        announcement,
        &[(&left, a, left_kind), (&right, b, right_kind)],
        false,
    ))
}

/// The filter of each kind, for "a spell, or a permanent of these", with the
/// terms that both kinds share.
fn either_kind(filter: &ir::ObjectFilter) -> Option<(ir::ObjectFilter, ir::ObjectFilter)> {
    use ir::ObjectFilter as F;
    let terms = if let F::AllOf(terms) = filter {
        terms.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut either = None;
    let mut shared = Vec::new();
    for term in terms {
        if let F::AnyOf(kinds) = term
            && either.is_none()
            && let [first, second] = kinds.as_slice()
        {
            either = Some((first, second));
        } else {
            shared.push(term.clone());
        }
    }
    let (first, second) = either?;
    let spell = |kind: &F| matches!(kind, F::OnStack(ir::StackTrait::Spell));
    let permanent = if spell(first) {
        second
    } else if spell(second) {
        first
    } else {
        return None;
    };
    let members = if let F::AllOf(members) = permanent {
        members.as_slice()
    } else {
        std::slice::from_ref(permanent)
    };
    let battlefield = |member: &F| {
        matches!(
            member,
            F::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
        )
    };
    if members.iter().filter(|member| battlefield(member)).count() != 1 {
        return None;
    }
    let mut own = shared.clone();
    for member in members {
        if !battlefield(member) {
            own.push(member.clone());
        }
    }
    let joined = |mut terms: Vec<F>| {
        if terms.len() > 1 {
            F::AllOf(terms)
        } else {
            terms.pop().unwrap_or(F::Any)
        }
    };
    Some((joined(shared), joined(own)))
}

/// Exactly one of the options, with no rule of its own.
fn one_of_them(selection: &ir::ModeSelection) -> bool {
    selection.budget.is_none()
        && matches!(
            selection.count,
            ir::ModeCount {
                minimum: ir::Expr::Constant(1),
                maximum: ir::Expr::Constant(1)
            }
        )
        && matches!(
            selection.rules,
            ir::ModeRules {
                availability: ir::ModeAvailability::Any,
                acceptance: ir::ModeAcceptance::Required,
                targets: ir::ModeTargetPolicy::MayShare,
                repetition: ir::ModeRepetition::OnceEach,
                surcharge: None
            }
        )
}

pub(super) fn join<N: serde::Serialize>(
    lowering: &mut Lowering,
    frame: Frame,
    node: &N,
    options: &[(&ir::Mode, &ir::TargetSpec, Kind)],
) -> Lowered<NodeBody> {
    join_in_frame(lowering, frame, node, options, true)
}

fn join_in_frame<N: serde::Serialize>(
    lowering: &mut Lowering,
    frame: Frame,
    node: &N,
    options: &[(&ir::Mode, &ir::TargetSpec, Kind)],
    modal: bool,
) -> Lowered<NodeBody> {
    let mut bodies = Vec::with_capacity(options.len());
    for (mode, _, _) in options {
        bodies.push(if modal {
            lower_mode(lowering, frame, mode, false)?
        } else {
            super::lower_mode_in_frame(lowering, frame, mode, false, false)?
        });
    }
    let mut kinds = Vec::with_capacity(options.len());
    let mut inputs = Vec::new();
    for (_, target, kind) in options {
        let (domain, predicate, own) = predicate(lowering, target, *kind)?;
        if !own.is_empty() {
            if !inputs.is_empty() && inputs != own {
                return Err(lowering.refuse(
                    "TargetSpec",
                    node,
                    NodeCapability::Engine("different operands for each kind of one target"),
                ));
            }
            inputs = own;
        }
        if kinds.iter().any(|(earlier, _)| *earlier == domain) {
            return Err(lowering.refuse(
                "TargetSpec",
                node,
                NodeCapability::Engine("one target slot over two kinds of object"),
            ));
        }
        kinds.push((domain, predicate));
    }
    let union = TargetSpecPredicate::KindsMatching { kinds, inputs };
    // Each option must have lowered to one program over one target.
    let mut joined = None;
    for body in &mut bodies {
        let (Some(mut spec), true) = (body.targets.pop(), body.targets.is_empty()) else {
            return Err(lowering.refuse(
                "TargetSpec",
                node,
                NodeCapability::Engine("one target slot over two kinds of object"),
            ));
        };
        spec.predicate = union.clone();
        if joined.get_or_insert_with(|| spec.clone()) != &spec {
            return Err(lowering.refuse(
                "TargetSpec",
                node,
                NodeCapability::Engine("a different operation for each kind of one target"),
            ));
        }
    }
    let first = bodies.swap_remove(0);
    if bodies.iter().any(|body| *body != first) {
        return Err(lowering.refuse(
            "TargetSpec",
            node,
            NodeCapability::Engine("a different operation for each kind of one target"),
        ));
    }
    let mut result = first;
    result.targets.extend(joined);
    Ok(result)
}

/// The domain and the predicate of one kind, and the values its atoms read.
fn predicate(
    lowering: &mut Lowering,
    target: &ir::TargetSpec,
    kind: Kind,
) -> Lowered<(
    Domain,
    ObjectPredicate,
    Vec<crate::TargetSpecPredicateInput>,
)> {
    let lowered = filter::lower_target_reading(
        lowering,
        &mut Scope::default(),
        targets::target_reads(&target.kind),
        &target.filter,
    )?;
    let zone = lowered.zone;
    let inputs = targets::target_inputs(lowered.inputs);
    // A filter that adds no condition accepts every object of its kind.
    let predicate = lowered
        .predicate
        .unwrap_or_else(|| ObjectPredicate::All(Vec::new()));
    let domain = match (kind, zone) {
        // The catalog admits a spell predicate that reads recorded
        // qualities alone.
        (Kind::Spell, None)
            if filter::spell_quality(&predicate) && !filter::reads_adventure(&predicate) =>
        {
            Some(Domain::Spell)
        }
        (Kind::Permanent, None) => Some(Domain::Permanent),
        (Kind::GraveyardCard, None | Some(CardZone::AnyGraveyard)) => Some(Domain::Graveyard),
        (Kind::GraveyardCard, Some(CardZone::YourGraveyard)) => Some(Domain::ControllerGraveyard),
        (Kind::ExiledCard, None | Some(CardZone::Exile))
            if targets::face_down_card_fails(&predicate) =>
        {
            Some(Domain::Exile)
        }
        (Kind::Spell | Kind::Permanent | Kind::GraveyardCard | Kind::ExiledCard, _) => None,
    };
    let (Some(domain), Some(inputs)) = (domain, inputs) else {
        return Err(lowering.refuse(
            "TargetSpec",
            target,
            NodeCapability::Engine("target predicate"),
        ));
    };
    Ok((domain, predicate, inputs))
}

#[test]
fn guarded_zone_branches_keep_their_own_predicates() {
    let mut value = serde_json::json!({
        "modes":null, "targets":[{
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":{"kind":"AnyOf","args":[
                {"kind":"AllOf","args":[{"kind":"State","args":"Suspended"},
                    {"kind":"InZone","args":{"Shared":"Exile"}}]},
                {"kind":"AllOf","args":[{"kind":"InZone","args":{"Shared":"Battlefield"}},
                    {"kind":"Not","args":{"kind":"CardType","args":"Land"}}]}
            ]},"kind":{"Object":{"kind":"Any","zones":["Battlefield","Exile"]}},
            "players":null,"slot":0
        }]
    });
    let program: ir::Program = serde_json::from_value(serde_json::json!({
        "instructions":[{"kind":"Effect","args":{"result":u32::MAX,"operation":{
            "kind":"Move","args":{"destination":{"OwnersHand":{"counters":[],"states":[]}},
            "objects":{"kind":"One","args":{"kind":"Target","args":{"index":0,"slot":0}}},
            "qualifiers":[]}
        }}}]
    }))
    .unwrap();
    let lower = |value: &serde_json::Value| {
        let announcement = serde_json::from_value(value.clone()).unwrap();
        super::lower_plain_spell(&mut Lowering::default(), &announcement, &program)
    };
    let body = lower(&value).unwrap();
    assert!(body.modes.is_none());
    assert_eq!(body.targets.len(), 1);
    let TargetSpecPredicate::KindsMatching { kinds, inputs } = &body.targets[0].predicate else {
        panic!("expected one multi-zone target");
    };
    assert!(inputs.is_empty());
    assert_eq!(
        kinds[0],
        (
            Domain::Exile,
            ObjectPredicate::State(vizier_rules::ObjectStateFact::Suspended)
        )
    );
    assert_eq!(
        kinds[1],
        (
            Domain::Permanent,
            ObjectPredicate::Not(Box::new(ObjectPredicate::CardTypes(
                crate::PermanentType::Land.runtime_bit()
            )))
        )
    );
    let mut duplicate = value.clone();
    duplicate["targets"][0]["filter"]["args"][0]["args"][1]["args"]["Shared"] =
        serde_json::json!("Battlefield");
    assert!(lower(&duplicate).is_err());
    value["targets"][0]["filter"]["args"][0]["args"][0] = serde_json::json!({"kind":"Any"});
    assert!(lower(&value).is_err());
}

#[cfg(test)]
#[path = "two_kinds_tests.rs"]
mod tests;
