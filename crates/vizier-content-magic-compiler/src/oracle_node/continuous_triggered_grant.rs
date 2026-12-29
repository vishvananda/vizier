//! A resolving effect gives an object a whole triggered ability (rules
//! 611.2 and 613.1f), quoted or named by its keyword. The owner of the
//! printed ability lowers it as an ability of the object that receives it
//! (rule 113.7a). It compiles to a linked definition of the printed ability, and the effect
//! grants it by ordinal, as it does for a granted activated ability.
//!
//! Work: one lowering of the granted ability, and one pass over the lowered
//! printed ability. The engine finds a granted trigger in the same ability
//! list as a printed one.

use crate::gather::Gather as _;
use crate::oracle_node::event_subject::Role;
use crate::oracle_node::exiled_card::GAINED_SUSPEND;
use oracle_ir_grammar::model::ir;

use super::{Change, Effect};
use crate::oracle_node::bindings::{Resolution, Scope};
use crate::oracle_node::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use crate::oracle_node::frame::{self, NodeAbility, NodeActivated, NodeBody, NodeTriggered};
use crate::oracle_node::group::{self, GroupKind, NodePart, PartRole};

/// The quoted ability beneath its presentation.
fn quoted(ability: &ir::Ability) -> &ir::Ability {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return quoted(ability);
    }
    ability
}

/// A quoted trigger, or a keyword ability other than the two that a
/// recipient has as a marker.
pub(super) fn is_triggered(ability: &ir::Ability) -> bool {
    matches!(quoted(ability), ir::Ability::Triggered { .. })
        || matches!(quoted(ability), ir::Ability::Mechanic { mechanic, .. }
            if !matches!(mechanic, ir::Mechanic::Banding | ir::Mechanic::Phasing))
}

/// Whether the part is a static ability that only states a rule about its
/// holder. The engine reads such a rule from the abilities that each
/// permanent has now, so a granted one works as a printed one does (rule
/// 613.1f).
fn states_rule(part: &NodePart) -> bool {
    matches!(&part.ability, NodeAbility::Static(ability)
        if ability.contribution.is_none()
            && ability.grant.is_none()
            && ability.zones.is_none()
            && ability.additional_costs.is_empty()
            && (vizier_content_magic::decode_static_restriction(&ability.program).is_ok()
                || vizier_content_magic::decode_static_cost_modifier(&ability.program).is_ok()))
}

/// A change that the contribution readers ask each recipient for, such as
/// power and toughness or a rule of combat (rules 613.1f and 613.4c). Each
/// such grant is an instance of its own.
fn contributes(part: &NodePart) -> bool {
    matches!(&part.ability, NodeAbility::Static(ability)
        if (ability.contribution.is_some() || !ability.effects.is_empty())
            && crate::oracle_node::granted_static::is_read(ability))
}

/// The quoted ability as its recipient has it. A granted ability that defines
/// power and toughness is no characteristic-defining ability (rule 604.3a):
/// it functions on the battlefield and applies in layer 7b (rule 613.4b).
fn granted_form(ability: &ir::Ability) -> ir::Ability {
    let mut ability = ability.clone();
    let mut inner = &mut ability;
    while let ir::Ability::WithPresentation { ability, .. } = inner {
        inner = ability;
    }
    if let ir::Ability::Static {
        kind,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
    } = inner
        && matches!(
            kind,
            ir::StaticKind::CharacteristicDefining { keyword: None, .. }
        )
        && changes
            .iter()
            .all(|change| matches!(change, ir::Change::SetBasePowerToughness { .. }))
    {
        *kind = ir::StaticKind::Ordinary;
    }
    ability
}

/// The parts of the quoted ability, lowered as its recipient's. Rules that
/// one quotation joins are one ability each.
fn recipient_parts(lowering: &mut Lowering, ability: &ir::Ability) -> Option<Vec<NodePart>> {
    let ability = granted_form(ability);
    lowering
        .trial(|lowering| {
            lowering.on_recipient(|lowering| frame::lower_ability(lowering, &ability))
        })
        .and_then(granted_parts)
}

/// Whether the quoted static ability is one that the recipient is asked for.
pub(super) fn is_rule(lowering: &mut Lowering, ability: &ir::Ability) -> bool {
    recipient_parts(lowering, ability).is_some_and(|parts| parts.iter().all(states_rule))
}

/// Whether the quoted static ability contributes to what it describes.
pub(super) fn is_modifier(lowering: &mut Lowering, ability: &ir::Ability) -> bool {
    recipient_parts(lowering, ability).is_some_and(|parts| {
        parts.iter().any(contributes)
            && parts
                .iter()
                .all(|part| states_rule(part) || contributes(part))
    })
}

/// The granted trigger as the one granted ability of this creation.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    ability: &ir::Ability,
) -> Lowered<Change> {
    grant(lowering, scope, change, ability, admitted)
}

/// As `lower`, for an ability that a card keeps in every zone. Its spell is
/// then a source too, which the cast observers read.
pub(super) fn recorded(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    ability: &ir::Ability,
) -> Lowered<Change> {
    grant(lowering, scope, change, ability, |part| {
        admitted(part) || own_cast_trigger(part) || own_entry_rule(part)
    })
}

/// A rule of the entry of the card itself, which the entry reads from the
/// record of the card: "this permanent enters tapped". A rule that names a
/// keyword, a subtype or a token definition needs more than the ability.
fn own_entry_rule(part: &NodePart) -> bool {
    matches!(&part.ability, NodeAbility::Replacement(entry)
        if entry.counter_keyword.is_none()
            && entry.entry_subtype.is_none()
            && entry.tokens.is_empty())
}

/// A trigger of the spell that the card becomes: "when you cast this spell".
fn own_cast_trigger(part: &NodePart) -> bool {
    matches!(&part.ability, NodeAbility::Triggered(triggered)
        if triggered.zones.as_deref() == Some(&[crate::AbilityZone::Stack][..])
            && triggered.trigger.spec.event == crate::TriggerEventKind::SpellCast
            && triggered.trigger.spec.subject == crate::TriggerSubject::Source
            && triggered.trigger.alternatives.is_empty()
            && triggered.condition.is_none()
            && self_contained(&triggered.body))
}

fn grant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    ability: &ir::Ability,
    admitted: fn(&NodePart) -> bool,
) -> Lowered<Change> {
    // A granted ability that grants again has no definition of its own.
    if lowering.origin != AbilityOrigin::Printed {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("granted ability that grants another ability"),
        ));
    }
    super::multiple::check_grant_room(lowering, scope, change)?;
    // The engine counts a limited trigger's uses for printed and static
    // abilities, not for an instance that a resolution grants.
    if let ir::Ability::Triggered {
        intervening_if,
        limits,
        ..
    } = super::unscoped(ability)
        && (intervening_if.is_some() || limits.per_turn.is_some() || limits.total.is_some())
    {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine(
                "use limit or \"if\" condition of a trigger that an effect grants",
            ),
        ));
    }
    let form = granted_form(ability);
    let (granted, reads_card_link) = lowering.on_recipient(|lowering| {
        let granted = lowering.field("GrantAbility", |lowering| {
            frame::lower_ability(lowering, &form)
        });
        (granted, lowering.reads_card_link())
    });
    let granted = granted?;
    if reads_card_link {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Binding("value of the granting card"),
        ));
    }
    let Some(granted) = granted_parts(granted) else {
        return Err(lowering.refuse(
            "Change",
            change,
            // A delayed ability is linked to the printed ability, and a grant
            // gives one ability instance only.
            NodeCapability::Engine("grant of a keyword that has several abilities"),
        ));
    };
    // The engine reads a toxic value from each current instance, so toxic
    // is granted as the ability it is (rule 702.164).
    let toxic = matches!(
        quoted(ability),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Toxic,
            ..
        }
    ) && matches!(granted.as_slice(), [part] if matches!(part.ability, NodeAbility::Static(_)));
    let mut parts: Vec<NodePart> = granted.into_iter().flat_map(per_event).gather();
    if !toxic && let Some(part) = parts.iter().find(|part| !admitted(part)) {
        let gap = NodeCapability::Engine(unread(part));
        return Err(lowering.refuse("Change", change, gap));
    }
    // The change names a place for each ability that the quotation holds.
    let mut granted: Option<Change> = None;
    for part in &mut parts {
        super::multiple::check_grant_room(lowering, scope, change)?;
        part.role = PartRole::ContinuousGrantCompanion;
        let next = super::multiple::add_grant(scope, part.clone());
        let Some(first) = &mut granted else {
            granted = Some(next);
            continue;
        };
        if let (Some(places), Some(more)) = (&mut first.constants, next.constants) {
            places.extend(more);
        }
    }
    Ok(granted.expect("a quotation holds an ability"))
}

/// Whether the engine reads the ability from each permanent that gains it.
fn admitted(part: &NodePart) -> bool {
    states_rule(part) || contributes(part) || collected_trigger(part)
}

/// What the engine lacks to read this ability from a recipient.
fn unread(part: &NodePart) -> &'static str {
    let ability = if let NodeAbility::Group(pair) = &part.ability {
        pair.parts.first().map(|primary| &primary.ability)
    } else {
        Some(&part.ability)
    };
    let Some(NodeAbility::Triggered(triggered)) = ability else {
        return "grant of an ability that no reader takes from a recipient";
    };
    if collected(triggered) {
        "granted trigger that needs a second definition"
    } else {
        "granted trigger that no observer collects from each instance"
    }
}

/// A trigger that the engine collects, alone or with the delayed ability that
/// it schedules.
fn collected_trigger(part: &NodePart) -> bool {
    let ability = if let NodeAbility::Group(pair) = &part.ability {
        pair.parts.first().map(|primary| &primary.ability)
    } else {
        Some(&part.ability)
    };
    matches!(ability, Some(NodeAbility::Triggered(triggered))
        if collected(triggered) && self_contained(&triggered.body))
}

/// The abilities that one quotation or keyword states, each as a part to
/// grant. A trigger that schedules a delayed ability stays with it: the grant
/// compiles the two as a linked group of its own (rule 603.7).
fn granted_parts(node: NodeAbility) -> Option<Vec<NodePart>> {
    match node {
        NodeAbility::Group(group) => {
            if group.declaration.is_some()
                || !matches!(group.kind, GroupKind::Mechanic | GroupKind::Keyword)
            {
                return None;
            }
            let mut parts: Vec<NodePart> = Vec::new();
            for part in group.parts {
                if part.role == PartRole::Printed {
                    parts.push(part);
                } else if part.role == PartRole::Scheduled {
                    let primary = parts.pop()?;
                    parts.push(linked(group.keyword, primary, part)?);
                } else {
                    return None;
                }
            }
            (!parts.is_empty()).then_some(parts)
        }
        NodeAbility::Triggered(mut triggered) => {
            let scheduled = triggered.body.scheduled.take();
            let primary = group::part(NodeAbility::Triggered(triggered), PartRole::Printed);
            match scheduled {
                None => Some(vec![primary]),
                Some(scheduled) if scheduled.role == PartRole::Scheduled => {
                    Some(vec![linked("", primary, *scheduled)?])
                }
                Some(_) => None,
            }
        }
        NodeAbility::Static(ability) => Some(vec![group::part(
            NodeAbility::Static(ability),
            PartRole::Printed,
        )]),
        NodeAbility::Replacement(entry) => Some(vec![group::part(
            NodeAbility::Replacement(entry),
            PartRole::Printed,
        )]),
        NodeAbility::Spell(..)
        | NodeAbility::Activated(..)
        | NodeAbility::Keyword(..)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(..)
        | NodeAbility::Enchant(..) => None,
    }
}

/// A trigger and the delayed ability that it schedules, as one part. The
/// delayed ability schedules nothing more.
fn linked(keyword: &'static str, primary: NodePart, scheduled: NodePart) -> Option<NodePart> {
    let schedules_again = matches!(&scheduled.ability, NodeAbility::Triggered(later)
        if later.body.scheduled.is_some());
    if schedules_again || !matches!(primary.ability, NodeAbility::Triggered(_)) {
        return None;
    }
    let pair = group::NodeGroup {
        kind: GroupKind::Mechanic,
        keyword,
        listed: false,
        declaration: None,
        parts: vec![primary, scheduled],
        catalog: None,
    };
    Some(group::part(
        NodeAbility::Group(Box::new(pair)),
        PartRole::Printed,
    ))
}

/// A trigger that names several events is one ability for each event, as a
/// printed one is (rule 603.2). Each event then triggers it once.
fn per_event(part: NodePart) -> Vec<NodePart> {
    let NodeAbility::Triggered(triggered) = &part.ability else {
        return vec![part];
    };
    if triggered.trigger.alternatives.is_empty() {
        return vec![part];
    }
    std::iter::once(&triggered.trigger.spec)
        .chain(&triggered.trigger.alternatives)
        .map(|spec| {
            let mut one = part.clone();
            if let NodeAbility::Triggered(triggered) = &mut one.ability {
                triggered.trigger.spec = spec.clone();
                triggered.trigger.alternatives.clear();
            }
            one
        })
        .gather()
}

/// A trigger that the engine reads for each instance, with nothing that only
/// a printed ability has. A trigger that looks back reads the counters the
/// object had as it left (rules 603.10a, 702.79a and 702.93a).
fn collected(triggered: &NodeTriggered) -> bool {
    let spec = &triggered.trigger.spec;
    let intervening = spec.intervening_condition.as_ref().is_none_or(|condition| {
        spec.event == crate::TriggerEventKind::ZoneChange
            && spec.subject == crate::TriggerSubject::Source
            && spec.from_zone == Some(crate::AbilityZone::Battlefield)
            && matches!(
                condition,
                crate::TriggerConditionSpec::SourceHasNoCounter { .. }
            )
    });
    crate::oracle_node::attachment::granted_trigger_is_read(triggered)
        && intervening
        && triggered.condition.is_none()
        && triggered.zones.is_none()
}

/// The body needs no second companion definition.
fn self_contained(body: &NodeBody) -> bool {
    body.modes.is_none()
        && body.scheduled.is_none()
        && body.continuous_grants.is_empty()
        && body.land_return.is_none()
        && !body.keyword_actions.contains("Cloak")
}

/// A granted trigger is on permanents that are fixed as the effect begins
/// (rule 611.2c). It ends as any other change does (rule 611.2a).
pub(super) fn check(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    let grants_trigger = effect.changes.iter().any(|change| {
        matches!(change, ir::Change::GrantAbility(ability)
                if is_triggered(ability) && super::super::casting_grant::read(ability).is_none()
                    && !super::multiple::of_card(ability))
    });
    let fixed = matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && (permanents(lowering, scope, effect.affected)
            || matches!(effect.affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(object))
                if is_cast_spell(scope, object)));
    if !grants_trigger || fixed {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("granted ability on a set that is not of fixed permanents"),
    ))
}

/// The spell of a cast trigger. The permanent that it becomes keeps what it
/// gained on the stack (rule 400.7a), and enters with it (rule 614.12).
pub(in crate::oracle_node) fn is_cast_spell(scope: &Scope, object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject
    ) && scope.subject_role == Role::CastSpell
}

/// Whether every recipient is a permanent. A spell or a card outside the
/// battlefield would hold a trigger that no collector reads.
pub(super) fn permanents(
    lowering: &Lowering,
    scope: &Scope,
    affected: &ir::EffectSubjects,
) -> bool {
    let ir::EffectSubjects::Objects(set) = affected else {
        return false;
    };
    permanent_set(lowering, scope, set)
}

pub(in crate::oracle_node) fn permanent_set(
    lowering: &Lowering,
    scope: &Scope,
    set: &ir::ObjectSet,
) -> bool {
    // What a payment put onto the battlefield is a permanent.
    if super::super::paid::entered(scope, set) {
        return true;
    }
    if let ir::ObjectSet::Union(parts) = set {
        return parts
            .iter()
            .all(|part| permanent_set(lowering, scope, part));
    }
    if let ir::ObjectSet::Targets(slot) = set {
        return scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.permanent);
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = set {
        return scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|target| target.permanent);
    }
    // The other creature of a block is a permanent (rule 509.1a).
    if matches!(set, ir::ObjectSet::One(ir::ObjectRef::BlockPair(_))) {
        return true;
    }
    // "Each of those creatures": a set that was chosen on the battlefield.
    if let ir::ObjectSet::Selected(result) = set {
        return scope.chosen_results.contains(&result.0) || scope.noted_targets.contains(&result.0);
    }
    // Each object that a set restricts to the battlefield is a permanent
    // (rule 110.1).
    if matches!(
        set,
        ir::ObjectSet::InZone {
            zone: ir::EventZone::Battlefield,
            ..
        }
    ) {
        return true;
    }
    if matches!(set, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return scope.resolution != Resolution::Spell && lowering.battlefield_only();
    }
    // Tokens that the program created, and the object that it moved onto
    // the battlefield, are permanents.
    if let ir::ObjectSet::Created(receipt) = set {
        return scope.creations.contains_key(&receipt.0);
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = set
    {
        if scope
            .battlefield_transition_producers
            .contains_key(&result.0)
        {
            return true;
        }
        if let Some((_, region)) = scope.moved_objects.get(&result.0) {
            return *region == vizier_rules::RegionKind::Battlefield;
        }
    }
    // What an earlier instruction put onto the battlefield is a permanent.
    if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = set
    {
        return crate::oracle_node::receipt::entered_battlefield(scope, result.0)
            || crate::oracle_node::performed::entered(scope, result.0, false);
    }
    if let ir::ObjectSet::One(ir::ObjectRef::Result {
        result,
        index: 0,
        phase: ir::ObjectPhase::After,
    }) = set
        && (crate::oracle_node::receipt::entered_battlefield(scope, result.0)
            || crate::oracle_node::performed::entered(scope, result.0, true))
    {
        return true;
    }
    matches!(
        set,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield)
                | ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    ..
                },
            kind: ir::ObjectKind::Permanent,
            ..
        }
    )
}

/// A prepared grant and its contribution go together. A frame that keeps
/// the contribution and drops the granted ability would grant the printed
/// ability itself, so refuse it.
pub(in crate::oracle_node) fn check_links(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    node: NodeAbility,
) -> Lowered<NodeAbility> {
    if grants(&node).is_some_and(|bodies| bodies <= 1) || shared_chapters(&node) {
        return Ok(node);
    }
    Err(lowering.refuse(
        "Ability",
        ability,
        NodeCapability::Engine("more than one ability grant beneath one printed ability"),
    ))
}

/// The chapters of one line, as in "I, II", are one ability with one body
/// (rule 714.2c). The line joins them only when they are alike, so their
/// grant is one grant.
fn shared_chapters(node: &NodeAbility) -> bool {
    let NodeAbility::Group(group) = node else {
        return false;
    };
    if group.kind != GroupKind::Chapters {
        return false;
    }
    let mut first: Option<&Box<NodeTriggered>> = None;
    for part in &group.parts {
        if grants(&part.ability) == Some(0) {
            continue;
        }
        let NodeAbility::Triggered(chapter) = &part.ability else {
            return false;
        };
        let Some(first) = first else {
            first = Some(chapter);
            continue;
        };
        let mut alike = chapter.clone();
        alike.trigger.spec.event = first.trigger.spec.event;
        if alike != *first {
            return false;
        }
    }
    first.is_some_and(|first| first.body.continuous_grants.len() == 1)
}

/// The number of bodies beneath one printed ability that grant, or `None`
/// for a grant without its contribution or the reverse.
fn grants(node: &NodeAbility) -> Option<usize> {
    let body = match node {
        NodeAbility::Spell(body) | NodeAbility::Activated(NodeActivated { body, .. }) => body,
        NodeAbility::Triggered(triggered) => &triggered.body,
        NodeAbility::Group(group) => {
            return group
                .parts
                .iter()
                .try_fold(0, |total, part| Some(total + grants(&part.ability)?));
        }
        NodeAbility::Keyword(_)
        | NodeAbility::Prototype
        | NodeAbility::DeckRule(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Static(_)
        | NodeAbility::Replacement(_) => return Some(0),
    };
    let place = crate::compiler_ability_grant::placeholder_index;
    let modes = || body.modes.iter().flat_map(|modes| &modes.modes);
    let named: std::collections::BTreeSet<usize> = body
        .continuous
        .iter()
        .chain(modes().flat_map(|mode| &mode.continuous))
        .filter_map(place)
        .chain(
            std::iter::once(&body.program)
                .chain(body.payment_alternate.iter())
                .chain(body.payment_branches.iter().flat_map(|branches| {
                    let (preparation, alternate) = &**branches;
                    [preparation, alternate]
                }))
                .chain(modes().map(|mode| &mode.program))
                .flat_map(|program| {
                    crate::oracle_node::perpetual::companion_places(&program.operations)
                }),
        )
        .collect();
    // The upkeep ability of gained suspend has no place in a program: the
    // engine finds it by its mechanic.
    let found_by_mechanic = matches!(body.continuous_grants.as_slice(), [part]
        if part.role == PartRole::Named(GAINED_SUSPEND));
    if !found_by_mechanic && !named.into_iter().eq(0..body.continuous_grants.len()) {
        return None;
    }
    let scheduled = match &body.scheduled {
        Some(part) => grants(&part.ability)?,
        None => 0,
    };
    Some(usize::from(!body.continuous_grants.is_empty()) + scheduled)
}
