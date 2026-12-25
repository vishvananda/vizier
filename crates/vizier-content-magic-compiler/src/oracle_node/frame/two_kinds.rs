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
enum Kind {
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
    Some(join(lowering, frame, selection, &options))
}

/// "Target permanent or player", for one more counter of each kind: the
/// same words act on whichever is chosen, so the body of the permanent takes
/// a target of either (rule 115.1).
fn permanent_or_player(
    lowering: &mut Lowering,
    frame: Frame,
    selection: &ir::ModeSelection,
) -> Option<Lowered<NodeBody>> {
    let [first, second] = selection.options.as_slice() else {
        return None;
    };
    let permanent = slot(&first.announcement)?;
    let player = second.announcement.targets.as_slice();
    let [player] = player else {
        return None;
    };
    if kind(permanent) != Some(Kind::Permanent)
        || !matches!(permanent.filter, ir::ObjectFilter::Any)
        || !matches!(player.kind, ir::TargetKind::Player)
        || !matches!(player.players, Some(ir::PlayerSet::All))
        || !matches!(player.filter, ir::ObjectFilter::Any)
        || player.slot.0 != permanent.slot.0
        || !matches!(permanent.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || !matches!(player.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || player.distribute.is_some()
        || !player.constraints.is_empty()
        || player.chooser.is_some()
        || second.announcement.modes.is_some()
        || first.requires.is_some()
        || second.requires.is_some()
        || !another_of_each_on(first, false)
        || !another_of_each_on(second, true)
    {
        return None;
    }
    Some(lower_mode(lowering, frame, first).and_then(|mut body| {
        let (Some(mut spec), true) = (body.targets.pop(), body.targets.is_empty()) else {
            return Err(lowering.refuse(
                "TargetSpec",
                permanent,
                NodeCapability::Engine("one target slot over two kinds of object"),
            ));
        };
        spec.predicate = TargetSpecPredicate::ObjectMatching {
            domain: Domain::AnyPermanentOrPlayer,
            predicate: ObjectPredicate::All(Vec::new()),
            inputs: Vec::new(),
        };
        body.targets.push(spec);
        Ok(body)
    }))
}

/// The mode gives its one target another counter of each kind on it.
fn another_of_each_on(mode: &ir::Mode, player: bool) -> bool {
    let [instruction] = mode.body.instructions.as_slice() else {
        return false;
    };
    let ir::Instruction::Effect {
        operation:
            ir::Operation::DuplicateCounters {
                from: ir::CounterSource::On(from),
                to,
                copies: ir::CounterCopies::OneOfEachKind,
                kind: None,
            },
        ..
    } = instruction
    else {
        return false;
    };
    let recipient = if player {
        matches!(
            to,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target { index: 0, .. }))
        )
    } else {
        matches!(
            to,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { index: 0, .. }))
        )
    };
    // The words that receive are the words that give.
    let gives = if player {
        matches!(
            from,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Target { index: 0, .. }))
        )
    } else {
        matches!(
            from,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { index: 0, .. }))
        )
    };
    recipient && gives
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

fn kind(target: &ir::TargetSpec) -> Option<Kind> {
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
    if !matches!(target.kind, ir::TargetKind::Object(_)) {
        return None;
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

fn join<N: serde::Serialize>(
    lowering: &mut Lowering,
    frame: Frame,
    node: &N,
    options: &[(&ir::Mode, &ir::TargetSpec, Kind)],
) -> Lowered<NodeBody> {
    let mut bodies = Vec::with_capacity(options.len());
    for (mode, _, _) in options {
        bodies.push(lower_mode(lowering, frame, mode, false)?);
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
