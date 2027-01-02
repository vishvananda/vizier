//! Owner of `ir::Ability::Scoped` and `ir::Ability::Conditional`: the zones
//! an ability functions in and the condition under which it is present.
//!
//! An ability functions only in the zones its text names, and in the
//! battlefield when it names none (rules 113.6 and 113.6b). A static ability
//! with a condition applies only while the condition holds, checked
//! continuously (rule 604.1). The frame lowers the inner ability through the
//! owner of its kind and adds the zones or the condition: the zones of the
//! catalog's ability, and a
//! `Conditional` effect around the effects of a static ability.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use super::group::{self, GroupKind, NodeGroup, NodePart, PartRole};
use super::static_ability::NodeStatic;
use super::vocabulary;
use crate::{
    AbilityZone, EffectCondition, EffectRecipient, EffectSpec, ObjectSetSelector,
    PermanentSetColor, PermanentType,
};
use oracle_ir_grammar::model::mtg_types::{CardType, SuperType};

const TYPE: &str = "Ability";

#[path = "scoped_devoured.rs"]
mod devoured;
pub(super) use devoured::creature_devour_face;

#[path = "scoped_contribution_guard.rs"]
mod contribution_guard;
#[path = "scoped_early_layer.rs"]
mod early_layer;
#[path = "scoped_own_grant.rs"]
mod own_grant;
#[path = "restriction_guard.rs"]
mod restriction_guard;
use early_layer::{before_types_form, refuse_early_layer};

/// What a condition guards: the catalog holds most as a condition around
/// the effect, and "as long as it's untapped" as the tapped state of the
/// affected creature.
#[derive(Clone)]
enum Guard {
    Condition(EffectCondition),
    /// A condition that reads more than the early layers. Only a rule that
    /// the engine asks at a declaration can hold it.
    Declared(vizier_rules::Program),
    /// The source has this keyword, which its own layer can take away
    /// (rule 613.8a). A keyword that the source gives itself can hold it;
    /// for any other change the condition is the program of a declaration.
    SourceKeyword(crate::GrantedKeyword, Option<vizier_rules::Program>),
    SourceTapped(bool),
    SourceAttacking,
    SourcePaired,
    SourceOnBattlefield,
    SourceState(vizier_rules::ObjectStateFact),
    AttachedSubtype(String),
    AttachedSupertype(vizier_content_magic::Supertype),
    AttachedBlocking,
    AttachedTapped(bool),
    All(Vec<Guard>),
}

/// The zones of a trigger that states none. "When you cast or cycle this
/// spell" scopes only its cast half. The cycled card is observed where it
/// arrived (rule 702.29c), which is each zone, as a scoped cycling trigger
/// states.
pub(super) fn unstated_zones(
    lowering: &Lowering,
    trigger: &super::trigger::NodeTrigger,
) -> Option<Vec<AbilityZone>> {
    (lowering.zones.is_none()
        && trigger.spec.zone_change_reason == crate::ZoneChangeReasonFilter::Cycling
        && trigger.spec.subject == crate::TriggerSubject::Source)
        .then(|| {
            vec![
                AbilityZone::Battlefield,
                AbilityZone::Graveyard,
                AbilityZone::Hand,
                AbilityZone::Library,
                AbilityZone::Stack,
                AbilityZone::Exile,
                AbilityZone::Command,
                AbilityZone::Ante,
            ]
        })
}

/// Lower a scoped ability: the inner ability, and the zones it functions
/// in. A condition beside the zones holds for a static ability only.
pub fn lower_scoped(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    zones: &[ir::EventZone],
    condition: Option<&ir::Condition>,
    inner: &ir::Ability,
) -> Lowered<NodeAbility> {
    if lowering.zones.is_some() {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("nested scoped ability")));
    }
    let zones = lowering.field("zones", |lowering| {
        let lowered = lowering.each("zones", zones, |lowering, zone| {
            ability_zone(lowering, zone)
        });
        match lowered {
            Ok(zones) if zones.is_empty() => {
                Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("scoped without a zone")))
            }
            lowered => lowered,
        }
    });
    // A zone-local count guards the restriction program itself. It must
    // be evaluated while the spell remains on the stack.
    let stack_count = if matches!(zones.as_deref(), Ok([AbilityZone::Stack])) {
        condition.and_then(stack_count)
    } else {
        None
    };
    let printed = condition;
    let condition = condition
        .filter(|_| stack_count.is_none())
        .map_or(Ok(None), |condition| {
            lowering
                .field("condition", |lowering| lower_condition(lowering, condition))
                .map(Some)
        });
    let zones = zones?;
    // The inner ability's owners read the zones: a cycling cost discards the
    // source only from the hand.
    lowering.zones = Some(zones.clone());
    let previous_damage_guard = lowering.guards.damage;
    lowering.guards.damage = if matches!(&condition, Ok(Some(Guard::SourceAttacking))) {
        Some(crate::StaticDamageCondition::SourceAttacking)
    } else if matches!(&condition, Ok(Some(Guard::SourceTapped(false)))) {
        Some(crate::StaticDamageCondition::SourceUntapped)
    } else {
        previous_damage_guard
    };
    let previous_conditional = lowering.guards.conditional;
    lowering.guards.conditional |= matches!(&condition, Ok(Some(_)));
    let inner = lowering.field("ability", |lowering| frame::lower_ability(lowering, inner));
    lowering.guards.damage = previous_damage_guard;
    lowering.guards.conditional = previous_conditional;
    lowering.zones = None;
    let (condition, inner) = (condition?, inner?);
    // The plot collector observes only the plotted incarnation in exile,
    // regardless of the other zones in which the grammar scopes the ability.
    // It does not consult active_zones, so refuse a scope excluding exile.
    let plotted = matches!(&inner, NodeAbility::Triggered(node)
        if node.trigger.spec.event == crate::TriggerEventKind::BecomesPlotted
            && node.trigger.spec.subject == crate::TriggerSubject::Source
            && node.trigger.alternatives.is_empty());
    // CR 702.29c observes the cycled card in its destination, including
    // a zone chosen by a replacement, and a discarded card is observed in
    // the hand that it leaves. Preserve every declared zone.
    let discarded = matches!(&inner, NodeAbility::Triggered(node)
        if matches!(
                node.trigger.spec.zone_change_reason,
                crate::ZoneChangeReasonFilter::Cycling | crate::ZoneChangeReasonFilter::Discard
            )
            && node.trigger.spec.subject == crate::TriggerSubject::Source
            && node.trigger.alternatives.is_empty());
    let zones = if discarded {
        zones
    } else if plotted {
        if !zones.contains(&AbilityZone::Exile) {
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("plot trigger scope")));
        }
        vec![AbilityZone::Exile]
    } else if describes_own_zones(&inner) || command_and_battlefield_cost(&zones, &inner) {
        // The engine reads the characteristics that a card states for itself
        // from each zone that it can be in (rule 113.6), and command-zone
        // cost modifiers from cards in the command zone.
        zones
    } else if zones.contains(&AbilityZone::Command) && super::command_zone::works(&zones, &inner) {
        zones
    } else {
        if zones.iter().any(|zone| {
            matches!(
                zone,
                AbilityZone::Library | AbilityZone::Command | AbilityZone::Ante
            )
        }) {
            let gap = "ability that works from the library, command or ante zone";
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(gap)));
        }
        zones
    };
    if let Some((count, minimum)) = stack_count {
        let NodeAbility::Static(mut node) = inner else {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("guarded stack ability"),
            ));
        };
        if !matches!(
            node.effects.as_slice(),
            [EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::SpellCantBeCountered
            )]
        ) {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Slot("guarded stack restriction"),
            ));
        }
        node.program =
            crate::compiler_source_count_condition::guard(node.program, count, minimum, Vec::new())
                .ok_or_else(|| {
                    lowering.refuse(TYPE, ability, NodeCapability::Slot("stack count"))
                })?;
        node.effects.clear();
        node.zones = Some(zones);
        return Ok(NodeAbility::Static(node));
    }
    match inner {
        NodeAbility::Static(mut node) => {
            if let (Some(printed), Some(condition)) = (printed, condition) {
                // A change holds its own condition. A permission of the card
                // keeps it on the ability.
                let changed = lowering.trial(|lowering| {
                    conditional(lowering, ability, node.clone(), condition.clone())
                });
                let Some(changed) = changed else {
                    return restriction_guard::lower(lowering, ability, printed, node, condition)
                        .map(|guarded| guarded.scoped(zones).into_ability());
                };
                node = changed;
            }
            node.zones = Some(zones);
            Ok(NodeAbility::Static(node))
        }
        NodeAbility::Activated(mut activated) if condition.is_none() => {
            activated.activation.zones = Some(zones);
            Ok(NodeAbility::Activated(activated))
        }
        NodeAbility::Triggered(mut triggered) if condition.is_none() => {
            triggered.zones = Some(zones);
            Ok(NodeAbility::Triggered(triggered))
        }
        NodeAbility::Group(group)
            if group.kind == GroupKind::Conditional && condition.is_none() =>
        {
            // The conditional owner propagated the scope to the grant and
            // its companion, or to each independently selected effect.
            Ok(NodeAbility::Group(group))
        }
        NodeAbility::Group(group)
            if condition.is_none()
                && zones == [AbilityZone::Graveyard]
                && matches!(
                    group.declaration,
                    Some(
                        super::mechanic_cast::NodeDeclaration::AlternativeCast(_)
                            | super::mechanic_cast::NodeDeclaration::GraveyardDiscardPermission(_)
                            | super::mechanic_cast::NodeDeclaration::MutateGraveyardPermission
                    )
                ) =>
        {
            Ok(NodeAbility::Group(group))
        }
        NodeAbility::Activated(_) | NodeAbility::Triggered(_) => {
            Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("scoped condition")))
        }
        NodeAbility::Spell(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::DeckRule(_)
        | NodeAbility::Prototype
        | NodeAbility::Keyword(_)
        | NodeAbility::Group(_)
        | NodeAbility::Replacement(_) => Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("zone scope or condition on a group or keyword ability"),
        )),
    }
}

/// "As long as this creature didn't enter this turn, it can attack as though
/// it had haste."
fn haste_after_entry_turn(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    then: &[ir::Ability],
) -> Lowered<NodeAbility> {
    let children = lowering.each("then", then, frame::lower_ability)?;
    if let [NodeAbility::Static(child)] = children.as_slice()
        && lowering.source_creature
        && child.contribution.is_none()
        && child.effects.is_empty()
        && child.grant.is_none()
        && child.zones.is_none()
        && crate::decode_static_operation(&child.program)
            == Ok(crate::StaticOperation::CanAttackAsThoughHaste)
    {
        return Ok(NodeAbility::Static(
            super::static_ability::selected_contribution(
                crate::compiler_static::haste::source_creature_selector(),
                crate::compiler_effects::constant_restriction_program(
                    Vec::new(),
                    vizier_rules::RestrictionKind::CanAttackAsThoughHasteUnlessEnteredThisTurn,
                ),
                Vec::new(),
                false,
            ),
        ));
    }
    Err(lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Slot("entry history restriction"),
    ))
}

/// "... can't be blocked unless it attacks its owner": the one rule that
/// reads this condition states it itself.
fn owner_evasion(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    then: &[ir::Ability],
) -> Lowered<NodeAbility> {
    let previous = lowering.guards;
    lowering.guards.owner_evasion = true;
    let children = lowering.each("then", then, frame::lower_ability);
    lowering.guards = previous;
    let children = children?;
    if let [NodeAbility::Static(child)] = children.as_slice()
        && child.contribution.is_some()
        && child.effects.is_empty()
        && child.grant.is_none()
        && crate::decode_static_operation(&child.program)
            == Ok(crate::StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent)
    {
        return Ok(NodeAbility::Static(child.clone()));
    }
    Err(lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Slot("owner evasion consumer"),
    ))
}

fn guarded_spell_grant(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    printed: &ir::Condition,
    then: &[NodeAbility],
    condition: &Guard,
) -> Lowered<Option<NodeAbility>> {
    // A spell grant and its trigger must remain in one link group. Guard only
    // the standing rule: the companion is an ability of the granted spell.
    if matches!(
        printed,
        ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
    ) && let [NodeAbility::Group(group)] = then
        && group.kind == GroupKind::Mechanic
        && group.keyword.is_empty()
        && !group.listed
        && group.declaration.is_none()
        && group.catalog.is_none()
        && let [primary, companion] = group.parts.as_slice()
        && primary.role == PartRole::Printed
        && primary.condition.is_none()
        && primary.preparation.is_none()
        && primary.effects.is_empty()
        && primary.duration.is_none()
        && primary.syntax_form.is_none()
        && primary.mechanic_id.is_none()
        && companion.role == PartRole::CreatedWatch(vizier_content_magic::GRANTED_SPELL_LINK_ROLE)
        && matches!(companion.ability, NodeAbility::Triggered(_))
        && let NodeAbility::Static(rule) = &primary.ability
        && super::spell_trigger_grant::counted_cascade(&rule.program)
    {
        let guarded =
            restriction_guard::lower(lowering, ability, printed, rule.clone(), condition.clone())?;
        if !matches!(&guarded, restriction_guard::Guarded::Ability(..)) {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("guarded counted spell grant"),
            ));
        }
        let mut group = group.clone();
        group.parts[0] = guarded.into_part();
        return Ok(Some(NodeAbility::Group(group)));
    }
    Ok(None)
}

/// A replacement of the first token creation of each turn under a guard.
fn guarded_first_tokens(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &[ir::Ability],
    otherwise: &[ir::Ability],
) -> Option<Lowered<NodeAbility>> {
    if otherwise.is_empty()
        && matches!(
            condition,
            ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
        )
        && let [
            ir::Ability::Replacement {
                active: ir::ReplacementActive::Battlefield,
                event: ir::ReplacementEvent::FirstEachTurn(first),
                body,
            },
        ] = then
        && matches!(first.as_ref(), ir::ReplacementEvent::Tokens { .. })
    {
        return Some(lowering.field("then", |lowering| {
            super::replacement::first_tokens(
                lowering,
                first,
                body,
                super::replacement::FirstGuard::YourTurn,
            )
        }));
    }
    // A condition on the attachment is tested when the replacement
    // would apply. It does not restrict which creations count as first.
    if otherwise.is_empty()
        && let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::AttachedTo(host),
        } = condition
        && let ir::ObjectFilter::InSet(set) = host.as_ref()
        && matches!(
            set.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::CardType(CardType::Creature),
            }
        )
        && let [
            ir::Ability::Replacement {
                active: ir::ReplacementActive::Battlefield,
                event: ir::ReplacementEvent::FirstEachTurn(first),
                body,
            },
        ] = then
        && matches!(first.as_ref(), ir::ReplacementEvent::Tokens { .. })
    {
        return Some(lowering.field("then", |lowering| {
            super::replacement::first_tokens(
                lowering,
                first,
                body,
                super::replacement::FirstGuard::AttachedToCreature,
            )
        }));
    }
    None
}

/// A guarded ability that is no static change: the condition grants it.
fn add_companion(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    (printed, condition, single): (&ir::Condition, &Guard, bool),
    mut node: NodeAbility,
    parts: &mut Vec<NodePart>,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("condition around an ability that is not a static change"),
        )
    };
    // Self-grants name exactly one companion. Multi-event triggers
    // and delayed programs require additional catalog ordinals.
    let granted_while = match condition {
        // A settled designation is read on the recipient of the grant.
        // A zone guard still has to agree with the grant's active zones.
        Guard::Condition(EffectCondition::SourceControllerMaxSpeed) | Guard::SourceState(_) => true,
        // "• Khans — ..." is an ability that the permanent has while
        // that word is chosen (rule 607.2d).
        Guard::Condition(_) => matches!(printed, ir::Condition::ChosenWord(_)),
        Guard::All(guards) => {
            guards
                .iter()
                .any(|guard| matches!(guard, Guard::SourceState(_)))
                && guards.iter().all(|guard| {
                    matches!(guard, Guard::SourceState(_) | Guard::SourceOnBattlefield)
                })
        }
        Guard::SourcePaired
        | Guard::SourceOnBattlefield
        | Guard::SourceAttacking
        | Guard::SourceTapped(_)
        | Guard::AttachedTapped(_)
        | Guard::AttachedSubtype(_)
        | Guard::AttachedSupertype(_)
        | Guard::AttachedBlocking
        | Guard::SourceKeyword(..)
        | Guard::Declared(_) => false,
    };
    if !single || !granted_while {
        return Err(refuse(lowering));
    }
    match &mut node {
        NodeAbility::Activated(child)
            if child.activation.zones.is_none()
                && child.body.scheduled.is_none()
                && !child.equip
                && child.keyword.is_none() =>
        {
            child.activation.zones.clone_from(&lowering.zones);
        }
        NodeAbility::Triggered(child)
            if child.zones.is_none()
                && child.trigger.alternatives.is_empty()
                && child.body.scheduled.is_none() =>
        {
            child.zones.clone_from(&lowering.zones);
        }
        NodeAbility::Activated(_)
        | NodeAbility::Triggered(_)
        | NodeAbility::Static(_)
        | NodeAbility::Replacement(_)
        | NodeAbility::Group(_)
        | NodeAbility::DeckRule(_)
        | NodeAbility::Prototype
        | NodeAbility::Keyword(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Spell(_) => return Err(refuse(lowering)),
    }
    let mut grant = super::static_ability::source_contribution(
        super::attachment::grant_program(0),
        Vec::new(),
        false,
    );
    grant.zones.clone_from(&lowering.zones);
    let grant = conditional(lowering, ability, grant, condition.clone())?;
    parts.push(group::part(
        NodeAbility::Static(grant),
        PartRole::SourceGrant,
    ));
    parts.push(group::part(node, PartRole::SourceCompanion));
    Ok(())
}

/// A single condition can guard several independent static changes or
/// grant an ordinary ability to the source while the condition is true.
pub fn lower_conditional(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &ir::Condition,
    then: &[ir::Ability],
    otherwise: &[ir::Ability],
) -> Lowered<NodeAbility> {
    if let Some(result) =
        super::replacement::conditional_own_entry(lowering, condition, then, otherwise)
    {
        return result;
    }
    if let Some(result) = guarded_first_tokens(lowering, condition, then, otherwise) {
        return result;
    }
    if let Some(node) = combat_characteristic(lowering, condition, then, otherwise) {
        return Ok(node);
    }
    if otherwise.is_empty()
        && let Some(node) = super::rule_change::guarded_spell_cost(lowering, condition, then)
    {
        return node;
    }
    if otherwise.is_empty() && owner_evasion_condition(condition) {
        return owner_evasion(lowering, ability, then);
    }
    if otherwise.is_empty() && super::turn_history::source_did_not_enter(condition) {
        return haste_after_entry_turn(lowering, ability, then);
    }
    if otherwise.is_empty()
        && let [
            ir::Ability::Static {
                kind: ir::StaticKind::Ordinary,
                affected: ir::EffectSubjects::Players(players),
                changes,
            },
        ] = then
        && let [
            ir::Change::PlayerRule(ir::PlayerRule::Prohibit(
                action @ ir::PlayerAction::CastSpell { .. },
            )),
        ] = changes.as_slice()
        && matches!(
            condition,
            ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController)
        )
    {
        return super::player_rule::opponents_turn_prohibition(
            lowering, condition, players, action,
        )
        .map(super::library_access::restriction);
    }
    if let Some(node) = super::conditional_stats::lower(condition, then, otherwise, lowering.host) {
        return Ok(NodeAbility::Static(node));
    }
    if otherwise.is_empty()
        && let Some(rule) = super::guarded::turn_rule(condition, then)
            .or_else(|| super::rule_change::snow_land_blocking(condition, then))
    {
        return Ok(NodeAbility::Static(rule));
    }
    let printed = condition;
    let condition = lowering.field("condition", |lowering| lower_condition(lowering, condition));
    // The damage restriction has a native inverse guard for this predicate.
    // Each branch still lowers independently; inspect the resulting restriction
    // before accepting the inverse, since other restrictions cannot carry it.
    let inverse_damage = matches!(
        &condition,
        Ok(Guard::Condition(
            EffectCondition::AttachedObjectHasPermanentType(PermanentType::Enchantment)
        ))
    );
    let previous = lowering.guards;
    if inverse_damage && !otherwise.is_empty() {
        lowering.guards.damage = Some(crate::StaticDamageCondition::AttachedObjectNotEnchantment);
    }
    let turn_guard = lowering.zones.is_none()
        && lowering.origin == super::context::AbilityOrigin::Printed
        && !otherwise.is_empty()
        && matches!(
            &condition,
            Ok(Guard::Condition(
                EffectCondition::SourceControllerIsActivePlayer
            ))
        );
    lowering.guards.turn_characteristics = turn_guard;
    let otherwise_nodes = lowering.each("otherwise", otherwise, frame::lower_ability);
    lowering.guards = previous;
    let otherwise = otherwise_nodes.and_then(|nodes| {
        guard_otherwise(
            lowering,
            ability,
            printed,
            nodes,
            turn_guard,
            inverse_damage,
        )
    });
    // The enchant ability admits several types. The condition narrows
    // the host only for its own contributions, and is checked continuously.
    let guarded_host = if lowering
        .host
        .is_some_and(super::context::Host::admits_noncreature)
    {
        if let Ok(Guard::Condition(EffectCondition::AttachedObjectHasPermanentType(kind))) =
            &condition
        {
            Some(*kind)
        } else {
            None
        }
    } else {
        None
    };
    let previous_guards = lowering.guards;
    lowering.guards.turn_characteristics = turn_guard;
    lowering.guards.conditional = true;
    lowering.guards.damage = if matches!(&condition, Ok(Guard::SourceAttacking)) {
        Some(crate::StaticDamageCondition::SourceAttacking)
    } else if matches!(&condition, Ok(Guard::SourceTapped(false))) {
        Some(crate::StaticDamageCondition::SourceUntapped)
    } else {
        None
    };
    let then = lowering.each("then", then, |lowering, ability| {
        if matches!(condition, Ok(Guard::SourcePaired)) {
            return super::static_ability::lower_paired(lowering, ability);
        }
        if let Some(host) = guarded_host
            && matches!(ability, ir::Ability::Static { .. })
        {
            return super::static_ability::lower_static(lowering, ability, Some(host));
        }
        frame::lower_ability(lowering, ability)
    });
    lowering.guards = previous_guards;
    let (condition, otherwise, then) = (condition?, otherwise?, then?);
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("condition around an ability that is not a static change"),
        )
    };
    if otherwise.is_empty()
        && let Some(grant) = guarded_spell_grant(lowering, ability, printed, &then, &condition)?
    {
        return Ok(grant);
    }
    let mut parts = Vec::new();
    let then: Vec<NodeAbility> = restriction_guard::sentence_rules(then);
    let condition = before_types_form(lowering, printed, condition, &then);
    let single = then.len() == 1 && otherwise.is_empty();
    for node in then {
        if let NodeAbility::Static(mut child) = node {
            if single {
                return restriction_guard::lower(lowering, ability, printed, child, condition)
                    .map(restriction_guard::Guarded::into_ability);
            }
            if child.zones.is_some()
                && !(turn_guard && child.zones.as_deref() == Some([AbilityZone::Any].as_slice()))
            {
                return Err(refuse(lowering));
            }
            if child.zones.is_none() {
                child.zones.clone_from(&lowering.zones);
            }
            let guarded =
                restriction_guard::lower(lowering, ability, printed, child, condition.clone())?;
            parts.push(guarded.into_part());
            continue;
        }
        add_companion(
            lowering,
            ability,
            (printed, &condition, single),
            node,
            &mut parts,
        )?;
    }
    parts.extend(otherwise);
    if parts.is_empty() {
        return Err(refuse(lowering));
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Conditional,
        keyword: "",
        listed: false,
        parts,
        declaration: None,
        catalog: None,
    })))
}

fn selector_guard(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    node: NodeStatic,
    guard: &Guard,
) -> Lowered<NodeStatic> {
    // Ordinary static contributions function on the battlefield by
    // default (113.6). Never discard this guard on another active zone.
    if matches!(guard, Guard::SourceOnBattlefield) {
        if [lowering.zones.as_deref(), node.zones.as_deref()]
            .into_iter()
            .all(|zones| matches!(zones, None | Some([AbilityZone::Battlefield])))
        {
            return Ok(node);
        }
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("battlefield condition on another zone"),
        ));
    }
    // The live selector tests the relation itself on both recipients,
    // including the recipient of a quoted grant. A separate condition on
    // a scoped or unrelated selector cannot use this representation.

    let paired = |selector: &crate::StaticPermanentSelector| {
        selector.object_relation == crate::StaticObjectRelation::PairedWithSource
    };
    if node.effects.is_empty()
        && (node.grant.is_some() || node.contribution.is_some())
        && node.grant.as_ref().is_none_or(|g| paired(&g.selector))
        && node
            .contribution
            .as_ref()
            .is_none_or(|c| paired(&c.selector))
    {
        return Ok(node);
    }
    Err(lowering.refuse(
        TYPE,
        ability,
        NodeCapability::Engine("paired condition on another recipient"),
    ))
}

fn check_ignore_permission(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    node: &NodeStatic,
) -> Lowered<()> {
    if node.program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::EmitRestriction {
                kind: vizier_rules::RestrictionKind::AllowControllerIgnoreAttachedRestrictions,
                ..
            }
        )
    }) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("conditional ignore permission"),
        ));
    }
    Ok(())
}

fn damage_guard_applied(node: &NodeStatic, guard: &Guard) -> bool {
    if node.effects.is_empty()
        && node.contribution.is_none()
        && let Ok(crate::StaticRestriction::DamageInterception { condition, .. }) =
            crate::decode_static_restriction(&node.program)
        && matches!(
            (guard, condition),
            (
                Guard::SourceAttacking,
                crate::StaticDamageCondition::SourceAttacking
            ) | (
                Guard::SourceTapped(false),
                crate::StaticDamageCondition::SourceUntapped
            )
        )
    {
        return true;
    }

    false
}

fn conditional_grant(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    node: NodeStatic,
    guard: &Guard,
) -> Lowered<NodeStatic> {
    // An attached recipient selector states the host's type itself, and it
    // is evaluated continuously.
    if let Some(grant) = &node.grant
        && let Guard::Condition(EffectCondition::AttachedObjectHasPermanentType(kind)) = guard
        && grant.selector.object_relation == crate::StaticObjectRelation::AttachedToSource
        && grant.selector.permanent_types == [*kind]
        && node.contribution.is_none()
        && node.effects.is_empty()
    {
        return Ok(node);
    }
    own_grant::lower(lowering, ability, node, guard)
}

/// Whether the node changes the permanent that its source is attached to and
/// nothing else.
fn changes_attached_host(node: &NodeAbility) -> bool {
    let NodeAbility::Static(node) = node else {
        return false;
    };
    node.effects.is_empty()
        && node.grant.is_none()
        && node.contribution.as_ref().is_some_and(|contribution| {
            contribution.selector.object_relation == crate::StaticObjectRelation::AttachedToSource
        })
}

/// The changes of "Otherwise" hold while the condition is false.
fn guard_otherwise(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    printed: &ir::Condition,
    nodes: Vec<NodeAbility>,
    turn_guard: bool,
    inverse_damage: bool,
) -> Lowered<Vec<NodePart>> {
    if nodes.is_empty() {
        return Ok(Vec::new());
    }
    // A damage interception holds its inverse condition in its operands.
    if inverse_damage
        && nodes.iter().all(|node| {
            if let NodeAbility::Static(child) = node {
                return child.effects.is_empty()
                    && child.contribution.is_none()
                    && child.grant.is_none()
                    && matches!(
                        crate::decode_static_restriction(&child.program),
                        Ok(crate::StaticRestriction::DamageInterception {
                            source: crate::StaticDamageSource::AttachedObject,
                            condition: crate::StaticDamageCondition::AttachedObjectNotEnchantment,
                            ..
                        })
                    );
            }
            false
        })
    {
        return Ok(nodes
            .into_iter()
            .map(|node| group::part(node, PartRole::Printed))
            .gather());
    }
    let negated = ir::Condition::Not(Box::new(printed.clone()));
    let previous = lowering.guards;
    lowering.guards.changes_host_only = nodes.iter().all(changes_attached_host);
    let guard = lowering.field("condition", |lowering| lower_condition(lowering, &negated));
    lowering.guards = previous;
    let guard = guard?;
    let nodes: Vec<NodeAbility> = nodes
        .into_iter()
        .flat_map(group::printed_abilities)
        .gather();
    let mut parts = Vec::new();
    for node in nodes {
        let NodeAbility::Static(mut child) = node else {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("otherwise branch that is not a static change"),
            ));
        };
        // A characteristic of a card in any zone takes the condition itself.
        if turn_guard
            && child.zones.as_deref() == Some([AbilityZone::Any].as_slice())
            && matches!(
                crate::decode_static_operation(&child.program),
                Ok(crate::StaticOperation::DefinePowerToughness { .. })
            )
        {
            let child = conditional(lowering, ability, child, guard.clone())?;
            parts.push(group::part(NodeAbility::Static(child), PartRole::Printed));
            continue;
        }
        if child.zones.is_none() {
            child.zones.clone_from(&lowering.zones);
        }
        let guarded = restriction_guard::lower(lowering, ability, &negated, child, guard.clone())?;
        parts.push(guarded.into_part());
    }
    Ok(parts)
}

/// A static ability's effects guarded by a condition. The catalog guards a
/// change of power and toughness, keywords and the selected permanent
/// effects.
fn conditional(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    mut node: NodeStatic,
    guard: Guard,
) -> Lowered<NodeStatic> {
    if let Guard::All(guards) = guard {
        for guard in guards {
            node = conditional(lowering, ability, node, guard)?;
        }
        return Ok(node);
    }
    guard_static(lowering, ability, node, guard)
}

fn guard_static(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    mut node: NodeStatic,
    guard: Guard,
) -> Lowered<NodeStatic> {
    check_ignore_permission(lowering, ability, &node)?;
    if matches!(guard, Guard::SourcePaired | Guard::SourceOnBattlefield) {
        return selector_guard(lowering, ability, node, &guard);
    }
    if node.grant.is_some() {
        return conditional_grant(lowering, ability, node, &guard);
    }
    if let Some(contribution) = &mut node.contribution {
        contribution_guard::apply(lowering, ability, contribution, &mut node.program, guard)?;
        return Ok(node);
    }
    if damage_guard_applied(&node, &guard) {
        return Ok(node);
    }
    if matches!(guard, Guard::Condition(_))
        && let Some(selected) = contribution_guard::nonbasic_land_change(&node)
    {
        return guard_static(lowering, ability, selected, guard);
    }
    if let Guard::SourceKeyword(required, _) = &guard
        && let Some(selected) = contribution_guard::own_keywords_while(&node, *required)
    {
        return Ok(selected);
    }
    // An empty effect list cannot encode a guard. In particular,
    // accepting it through `all` would silently discard the condition.
    if node.effects.is_empty() {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("rule that the engine asks without a condition"),
        ));
    }
    let condition = match guard {
        Guard::SourcePaired | Guard::SourceOnBattlefield => {
            unreachable!("selector guard handled above")
        }
        Guard::Condition(condition) => condition,
        Guard::SourceState(_)
        | Guard::AttachedSubtype(_)
        | Guard::AttachedSupertype(_)
        | Guard::AttachedBlocking => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("condition that the host selector cannot hold"),
            ));
        }
        Guard::All(_) => unreachable!("conjunction handled above"),
        Guard::Declared(_) | Guard::SourceKeyword(..) => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("a static guard cannot read this while layers apply"),
            ));
        }
        Guard::SourceAttacking => {
            if !node.effects.iter().all(|effect| {
                matches!(
                    effect,
                    EffectSpec::StaticPowerToughness { selector, .. }
                        if selector.object_relation == crate::StaticObjectRelation::Source
                )
            }) {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("rule that the engine asks without a condition"),
                ));
            }
            for effect in &mut node.effects {
                if let EffectSpec::StaticPowerToughness { selector, .. } = effect {
                    selector.attacking = true;
                }
            }
            return Ok(node);
        }
        // Test the state of the same object the modifier selects (604.1).
        Guard::SourceTapped(tapped) | Guard::AttachedTapped(tapped) => {
            let relation = if matches!(guard, Guard::AttachedTapped(_)) {
                crate::StaticObjectRelation::AttachedToSource
            } else {
                crate::StaticObjectRelation::Source
            };
            let tests_recipient = |effect: &EffectSpec| {
                matches!(
                    effect,
                    EffectSpec::StaticPowerToughness { selector, .. }
                        if selector.object_relation == relation
                            && selector.tapped.is_none()
                )
            };
            if !node.effects.iter().all(tests_recipient) {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Engine("rule that the engine asks without a condition"),
                ));
            }
            for effect in &mut node.effects {
                if let EffectSpec::StaticPowerToughness { selector, .. } = effect {
                    selector.tapped = Some(tapped);
                }
            }
            return Ok(node);
        }
    };
    // Untap restrictions are read directly from the turn procedure's
    // program. It must query the Aura's current counters at each untap.
    if let [
        EffectSpec::StaticUntapRestriction(
            subject @ crate::UntapRestrictionSubject::AttachedObject,
        ),
    ] = node.effects.as_mut_slice()
        && let EffectCondition::SourceCounterCountAtLeast { counter, count: 1 } = condition
    {
        *subject = crate::UntapRestrictionSubject::AttachedObjectIfSourceCounter { counter };
        node.program = crate::compiler_static::static_untap_restriction_program(*subject);
        return Ok(node);
    }
    if let [EffectSpec::StaticUntapRestriction(subject @ crate::UntapRestrictionSubject::Source)] =
        node.effects.as_mut_slice()
        && let EffectCondition::SourceCounterCountAtLeast { counter, count: 1 } = condition
    {
        *subject = crate::UntapRestrictionSubject::SourceIfCounter { counter };
        node.program = crate::compiler_static::static_untap_restriction_program(*subject);
        return Ok(node);
    }
    refuse_early_layer(lowering, ability, &condition, &node.program)?;
    // The engine asks the guard of a block requirement at each declaration.
    let guarded = node.effects.iter().all(|effect| {
        matches!(
            effect,
            EffectSpec::StaticPowerToughness { .. }
                | EffectSpec::StaticSelectedPermanentEffects { .. }
                | EffectSpec::StaticAttachedMustBeBlockedByAllAble { .. }
                | EffectSpec::StaticEffectDiscardMayTopdeck(
                    crate::StaticRuleEffect::MustBeBlockedIfAble
                )
        )
    });
    if !guarded {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("rule that the engine asks without a condition"),
        ));
    }
    // The catalog holds the keyword an Aura grants under a condition as a
    // selected-permanent effect of its own, without the zero change of
    // power and toughness that an unconditional grant carries.
    if let [
        EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            selector,
            keyword: Some(keyword),
        },
    ] = node.effects.as_slice()
        && selector.object_relation == crate::StaticObjectRelation::AttachedToSource
    {
        let (selector, keyword) = (selector.clone(), *keyword);
        let mut emitter = super::emit::Emitter::default();
        let tag = emitter.constant(keyword.runtime_tag());
        emitter.push(vizier_rules::Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::GrantKeyword,
            inputs: vec![tag],
        });
        node.program = emitter.finish(vizier_rules::ProgramKind::ContinuousContribution);
        node.effects = vec![EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![crate::StaticPermanentEffect::GrantKeyword(keyword)],
        }];
    }
    node.effects = node
        .effects
        .into_iter()
        .map(|effect| EffectSpec::Conditional {
            condition: condition.clone(),
            effect: Box::new(effect),
            otherwise: None,
        })
        .gather();
    Ok(node)
}

/// The catalog's zone for a zone of the text. Library, command and ante
/// can be represented here, but their use is restricted after the inner
/// event is lowered. Outside and planar-deck scopes have no mapping.
/// Whether the ability changes the characteristics of its own card outside
/// the battlefield.
fn describes_own_zones(ability: &NodeAbility) -> bool {
    let NodeAbility::Static(node) = ability else {
        return false;
    };
    node.contribution
        .as_ref()
        .and_then(|contribution| contribution.selector.object_relation.zone_domain())
        .is_some_and(|domain| domain.subject == vizier_content_magic::StaticZoneSubject::Source)
}

fn command_and_battlefield_cost(zones: &[AbilityZone], ability: &NodeAbility) -> bool {
    matches!(
        zones,
        [AbilityZone::Command, AbilityZone::Battlefield]
            | [AbilityZone::Battlefield, AbilityZone::Command]
    ) && matches!(ability, NodeAbility::Static(node)
        if node.contribution.is_none()
            && vizier_content_magic::decode_static_cost_modifier(&node.program).is_ok())
}

fn ability_zone(lowering: &mut Lowering, zone: &ir::EventZone) -> Lowered<AbilityZone> {
    match zone {
        ir::EventZone::Battlefield => Ok(AbilityZone::Battlefield),
        ir::EventZone::Graveyard => Ok(AbilityZone::Graveyard),
        ir::EventZone::Hand => Ok(AbilityZone::Hand),
        ir::EventZone::Stack => Ok(AbilityZone::Stack),
        ir::EventZone::Exile => Ok(AbilityZone::Exile),
        ir::EventZone::Library => Ok(AbilityZone::Library),
        ir::EventZone::Command => Ok(AbilityZone::Command),
        ir::EventZone::Ante => Ok(AbilityZone::Ante),
        ir::EventZone::Outside | ir::EventZone::PlanarDeck => {
            Err(lowering.refuse("EventZone", zone, NodeCapability::Slot("scoped zone")))
        }
    }
}

/// The defending player is either the attached object's owner or the
/// controller of the attacked permanent. Both alternatives are required.
pub(super) fn owner_evasion_condition(condition: &ir::Condition) -> bool {
    let ir::Condition::Not(inner) = condition else {
        return false;
    };
    let ir::Condition::ObjectMatches {
        object,
        filter: ir::ObjectFilter::AnyOf(parts),
    } = inner.as_ref()
    else {
        return false;
    };
    let attached = |object: &ir::ObjectRef| matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source));
    let owner = |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::OwnerOf(object) if attached(object));
    attached(object) && parts.len() == 2
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::AttackingDefender(defender)
            if matches!(defender.as_ref(), ir::AttackDefenders::Players(ir::PlayerSet::One(player)) if owner(player))))
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::AttackingDefender(defender)
            if matches!(defender.as_ref(), ir::AttackDefenders::Objects(ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player))) if owner(player))))
}

/// A condition of a static ability. A form that the catalog states directly
/// keeps that form. Any other condition is one read-only program over the
/// source and its controller, which the engine asks whenever it derives the
/// characteristics that the ability changes (rules 604.1 and 613.1).
fn lower_condition(lowering: &mut Lowering, condition: &ir::Condition) -> Lowered<Guard> {
    if devoured::source_condition(condition) {
        return devoured::guard(lowering, condition);
    }
    let direct = lowering.trial(|lowering| catalog_condition(lowering, condition));
    // One contribution holds one condition, so two of them need the program.
    let several = matches!(&direct, Some(Guard::All(guards))
        if guards.iter().filter(|guard| matches!(guard, Guard::Condition(_))).count() > 1);
    if let Some(guard) = &direct
        && !several
    {
        return Ok(guard.clone());
    }
    if let Some(program) = lowering.trial(|lowering| guard_program(lowering, condition)) {
        return Ok(Guard::Condition(EffectCondition::Program(Box::new(
            program,
        ))));
    }
    if let Some(guard) = direct {
        return Ok(guard);
    }
    let declared = lowering.trial(|lowering| declared_program(lowering, condition));
    // The recipient selector asks for a keyword of the source after layer 6,
    // with or without a program.
    if let Some(keyword) = source_keyword(condition) {
        return Ok(Guard::SourceKeyword(keyword, declared));
    }
    if let Some(program) = declared {
        return Ok(Guard::Declared(program));
    }
    // Neither reads it. The refusal of whichever owner knows why names what
    // is missing.
    if super::condition_frame::unread_count(condition).is_some() {
        return catalog_condition(lowering, condition);
    }
    guard_program(lowering, condition)
        .map(|program| Guard::Condition(EffectCondition::Program(Box::new(program))))
}

/// The keyword that a condition states of the source, as in "as long as it
/// has defender".
fn source_keyword(condition: &ir::Condition) -> Option<crate::GrantedKeyword> {
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::HasKeyword(keyword),
    } = condition
    {
        super::granted_keyword(keyword)
    } else {
        None
    }
}

fn guard_program(
    lowering: &mut Lowering,
    condition: &ir::Condition,
) -> Lowered<vizier_rules::Program> {
    read_program(
        lowering,
        condition,
        vizier_content_magic::guards_static_ability,
    )
}

/// The program of a guard that the engine asks only at a declaration.
fn declared_program(
    lowering: &mut Lowering,
    condition: &ir::Condition,
) -> Lowered<vizier_rules::Program> {
    read_program(
        lowering,
        condition,
        vizier_content_magic::guards_declared_rule,
    )
}

fn read_program(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    admits: fn(&vizier_rules::Program) -> bool,
) -> Lowered<vizier_rules::Program> {
    const SLOT: &str = "static condition";
    let program = super::condition_frame::lower(
        lowering,
        condition,
        super::condition_frame::Frame {
            slot: SLOT,
            general: true,
            source: true,
            subject_is_source: false,
            step_player: false,
            event_object: false,
            event_object_present: false,
            live: true,
            event_spell: false,
            source_attacked: false,
        },
    )?;
    if admits(&program) {
        return Ok(program);
    }
    Err(lowering.refuse(
        "Condition",
        condition,
        NodeCapability::Engine("a static guard cannot read this while layers apply"),
    ))
}

/// A condition that the catalog holds directly. A condition on
/// the objects a player controls, the cards in their graveyard, the turn or
/// a player's state is lowered; any other is refused.
fn catalog_condition(lowering: &mut Lowering, condition: &ir::Condition) -> Lowered<Guard> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("static condition"),
        )
    };
    if let Some(count) = super::condition_frame::unread_count(condition) {
        return Err(lowering.refuse("Condition", condition, NodeCapability::Engine(count)));
    }
    if let Some(condition) = unique_most_common_color(lowering, condition) {
        return Ok(Guard::Condition(condition));
    }
    if super::pairing::source_paired(condition) {
        return Ok(Guard::SourcePaired);
    }
    if let ir::Condition::AllOf(conditions) = condition {
        if conditions.is_empty() {
            return Err(refuse(lowering));
        }
        return lowering
            .each("AllOf", conditions, catalog_condition)
            .map(Guard::All);
    }
    if let ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController) = condition {
        return Ok(Guard::Condition(
            EffectCondition::SourceControllerIsActivePlayer,
        ));
    }
    if let ir::Condition::Not(inner) = condition {
        let inner = lowering.field("Not", |lowering| catalog_condition(lowering, inner))?;
        return match inner {
            // A permanent has a nonnegative number of counters of a kind.
            // Absence therefore has a direct, non-negated representation.
            Guard::Condition(EffectCondition::SourceCounterCountAtLeast { counter, count: 1 }) => {
                Ok(Guard::Condition(EffectCondition::SourceCounterCountExact {
                    counter,
                    count: 0,
                }))
            }
            // Other complements cannot be expressed by one such quantifier.
            Guard::Condition(
                EffectCondition::SourceCounterCountExact { .. }
                | EffectCondition::SourceCounterCountAtLeast { .. },
            ) => Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Slot("negated source counter condition"),
            )),
            Guard::Condition(inner) => Ok(Guard::Condition(EffectCondition::Not(Box::new(inner)))),
            Guard::SourceTapped(tapped) => Ok(Guard::SourceTapped(!tapped)),
            Guard::AttachedTapped(tapped) => Ok(Guard::AttachedTapped(!tapped)),
            Guard::Declared(_)
            | Guard::SourceKeyword(..)
            | Guard::SourceState(_)
            | Guard::SourceOnBattlefield => Err(refuse(lowering)),
            Guard::SourcePaired => Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Slot("negated paired relation"),
            )),
            Guard::SourceAttacking => Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Slot("negated source attacking condition"),
            )),
            Guard::AttachedSubtype(_)
            | Guard::AttachedSupertype(_)
            | Guard::AttachedBlocking
            | Guard::All(_) => Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Slot("negated attached selector"),
            )),
        };
    }
    if let ir::Condition::PlayerState {
        player: ir::PlayerRef::AbilityController,
        state,
    } = condition
    {
        return match state {
            ir::PlayerState::CitysBlessing => Ok(Guard::Condition(
                EffectCondition::SourceControllerHasCitysBlessing,
            )),
            ir::PlayerState::EnduringStory => Ok(Guard::Condition(
                EffectCondition::SourceControllerHasEnduringStory,
            )),
            ir::PlayerState::MaxSpeed => {
                Ok(Guard::Condition(EffectCondition::SourceControllerMaxSpeed))
            }
            ir::PlayerState::Monarch
            | ir::PlayerState::FullParty
            | ir::PlayerState::StartingPlayer
            | ir::PlayerState::InTheirUpkeep
            | ir::PlayerState::InTheirMainPhase
            | ir::PlayerState::CompletedDungeon
            | ir::PlayerState::Initiative
            | ir::PlayerState::Descended
            | ir::PlayerState::CommittedCrime
            | ir::PlayerState::BeingAttacked
            | ir::PlayerState::Poisoned
            | ir::PlayerState::ReceivedAVote
            | ir::PlayerState::HasBoon
            | ir::PlayerState::CouldMulligan
            | ir::PlayerState::WholePoolInDeck
            | ir::PlayerState::PossibleDefender
            | ir::PlayerState::RolledHighest
            | ir::PlayerState::ShuffledThisWay
            | ir::PlayerState::CanDraw
            | ir::PlayerState::HeadChef => Err(refuse(lowering)),
        };
    }
    if let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
        && let Some(lowered) = lowering.field("Compare", |lowering| {
            compare(lowering, left, comparison, *value)
        })?
    {
        return Ok(Guard::Condition(lowered));
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::AttachedTo(source),
        filter,
    } = condition
        && matches!(source.as_ref(), ir::ObjectRef::Source)
    {
        if matches!(filter, ir::ObjectFilter::Blocking) {
            return Ok(Guard::AttachedBlocking);
        }
        if matches!(filter, ir::ObjectFilter::Tapped) {
            return Ok(Guard::AttachedTapped(true));
        }
        if matches!(filter, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Tapped))
        {
            return Ok(Guard::AttachedTapped(false));
        }
        if let Some(land) = vocabulary::attached_basic_land(filter) {
            return Ok(Guard::Condition(
                EffectCondition::AttachedObjectIsBasicLand(land),
            ));
        }
        if let ir::ObjectFilter::Subtype(subtype) = filter {
            return lowering
                .field("Subtype", |lowering| {
                    vocabulary::creature_type(lowering, subtype)
                })
                .map(|name| Guard::AttachedSubtype(name.to_owned()));
        }
        if let ir::ObjectFilter::Supertype(supertype) = filter {
            return Ok(Guard::AttachedSupertype(vocabulary::supertype(supertype)));
        }
        if let ir::ObjectFilter::CardType(kind) = filter
            && let Some(kind) = vocabulary::permanent_type(kind)
        {
            return Ok(Guard::Condition(
                EffectCondition::AttachedObjectHasPermanentType(kind),
            ));
        }
        if let ir::ObjectFilter::Color(color) = filter
            && let Some(color) = vocabulary::fixed_color(color)
        {
            return Ok(Guard::Condition(EffectCondition::AttachedObjectHasColor(
                color,
            )));
        }
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
        && let Some(guard) =
            lowering.field("ObjectMatches", |lowering| source_state(lowering, filter))?
    {
        return Ok(guard);
    }
    if let ir::Condition::ExistsPlayer {
        players,
        binding,
        condition: inner,
    } = condition
        && let Some(condition) = player_operand(players, binding, inner)
    {
        return Ok(Guard::Condition(condition));
    }
    if let ir::Condition::ExistsPlayer {
        players,
        binding,
        condition: inner,
    } = condition
        && matches!(
            players,
            ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
        && let Some(condition) = player_controls(
            lowering,
            binding,
            inner,
            matches!(players, ir::PlayerSet::All),
        )?
    {
        return Ok(Guard::Condition(condition));
    }
    Err(refuse(lowering))
}

/// Lower quantifiers whose bound player can be represented by the catalog's
/// turn scope or opponent counter threshold. The bound reference must belong
/// to this quantifier; another binding cannot be silently substituted.
pub(super) fn player_operand(
    players: &ir::PlayerSet,
    binding: &ir::LoopBinding,
    condition: &ir::Condition,
) -> Option<EffectCondition> {
    if matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    ) && matches!(condition, ir::Condition::PlayerIsActive(ir::PlayerRef::Bound(player)) if player.0 == binding.0)
    {
        return Some(EffectCondition::Not(Box::new(
            EffectCondition::SourceControllerIsActivePlayer,
        )));
    }
    if !matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        return None;
    }
    if let ir::Condition::Compare {
        left:
            ir::Expr::CountCounters {
                recipients,
                kind:
                    Some(oracle_ir::counter::CounterKind::Named(
                        oracle_ir::counter::CounterName::PoisonCounter,
                    )),
                information: ir::Information::CurrentOrLastKnown,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(count),
            },
    } = condition
        && matches!(recipients.as_ref(), ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Bound(player))) if player.0 == binding.0)
        && let Ok(count) = u32::try_from(*count)
        && count > 0
    {
        return Some(EffectCondition::OpponentCountersAtLeast(
            vizier_content_magic::OpponentCounterThreshold {
                counter: crate::CounterKind::Poison,
                count,
            },
        ));
    }
    None
}

/// What the source is: tapped or untapped, or holds counters.
fn source_state(lowering: &mut Lowering, filter: &ir::ObjectFilter) -> Lowered<Option<Guard>> {
    if matches!(
        filter,
        ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
    ) {
        return Ok(Some(Guard::SourceOnBattlefield));
    }
    if let ir::ObjectFilter::State(state @ ir::ObjectState::Harnessed) = filter {
        let fact =
            super::filter_state::lower(lowering, filter, *state, super::filter::Reads::default())?;
        return Ok(Some(Guard::SourceState(fact)));
    }
    if matches!(filter, ir::ObjectFilter::State(ir::ObjectState::Equipped)) {
        return Ok(Some(Guard::Condition(EffectCondition::SourceEquipped)));
    }
    if let ir::ObjectFilter::Attacking = filter {
        return Ok(Some(Guard::SourceAttacking));
    }
    if let ir::ObjectFilter::Tapped = filter {
        return Ok(Some(Guard::SourceTapped(true)));
    }
    if let ir::ObjectFilter::Not(inner) = filter
        && matches!(inner.as_ref(), ir::ObjectFilter::Tapped)
    {
        return Ok(Some(Guard::SourceTapped(false)));
    }
    if let ir::ObjectFilter::Counters {
        comparison,
        kind: Some(kind),
        value: ir::Expr::Constant(value),
    } = filter
    {
        let counter = vocabulary::counter_kind(lowering, kind)?;
        let at_least = |count: i64| u32::try_from(count).ok().filter(|count| *count >= 1);
        return Ok(match comparison {
            ir::Comparison::Equal => at_least(*value)
                .map(|count| EffectCondition::SourceCounterCountExact { counter, count }),
            ir::Comparison::GreaterOrEqual => at_least(*value)
                .map(|count| EffectCondition::SourceCounterCountAtLeast { counter, count }),
            ir::Comparison::Greater => value
                .checked_add(1)
                .and_then(at_least)
                .map(|count| EffectCondition::SourceCounterCountAtLeast { counter, count }),
            ir::Comparison::Less
            | ir::Comparison::LessOrEqual
            | ir::Comparison::NotEqual
            | ir::Comparison::SameParity
            | ir::Comparison::DifferentParity => None,
        }
        .map(Guard::Condition));
    }
    Ok(None)
}

/// Existence of a player controlling a permanent. For a single colored
/// permanent the unrestricted quantifier can use the entire battlefield.
/// Higher thresholds need a count for each player separately.
fn player_controls(
    lowering: &mut Lowering,
    binding: &ir::LoopBinding,
    condition: &ir::Condition,
    any_player: bool,
) -> Lowered<Option<EffectCondition>> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(minimum),
            },
    } = condition
    else {
        return Ok(None);
    };
    let Ok(minimum) = u32::try_from(*minimum) else {
        return Ok(None);
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Battlefield,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
            },
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects.as_ref()
    else {
        return Ok(None);
    };
    if player.0 != binding.0 || minimum == 0 {
        return Ok(None);
    }
    if minimum == 1
        && let ir::ObjectFilter::Color(color) = filter
    {
        return Ok(vocabulary::color(lowering, color)?.map(|color| {
            if any_player {
                EffectCondition::ObjectSetNonEmpty(Box::new(
                    crate::compiler_permanent_condition::battlefield_selector(
                        None,
                        Some(PermanentSetColor::Constant(color)),
                        false,
                    ),
                ))
            } else {
                EffectCondition::OpponentControlsPermanent { color }
            }
        }));
    }
    if any_player {
        return Ok(None);
    }
    controls(
        lowering,
        filter,
        false,
        minimum,
        EffectRecipient::TargetController,
    )
}

/// A comparison of a count, or `None` when it is not one the catalog holds.
fn compare(
    lowering: &mut Lowering,
    left: &ir::Expr,
    comparison: &ir::Comparison,
    value: i64,
) -> Lowered<Option<EffectCondition>> {
    if let ir::Expr::PlayerNumber {
        player: ir::PlayerRef::AbilityController,
        number: ir::PlayerNumber::Life,
    } = left
    {
        if matches!(comparison, ir::Comparison::LessOrEqual) && value >= 0 {
            return Ok(Some(EffectCondition::SourceControllerLifeAtMost(value)));
        }
        if matches!(comparison, ir::Comparison::GreaterOrEqual) && value > 0 {
            return Ok(Some(EffectCondition::Not(Box::new(
                EffectCondition::SourceControllerLifeAtMost(value - 1),
            ))));
        }
    }
    if let Some(condition) = hand_size_condition(left, comparison, value) {
        return Ok(Some(condition));
    }
    // Counts are nonnegative. Express supported comparisons as a positive
    // threshold, optionally inverted; do not discard an unrepresentable bound.
    let threshold = match comparison {
        ir::Comparison::GreaterOrEqual => Some((value, false)),
        ir::Comparison::Greater => value.checked_add(1).map(|n| (n, false)),
        ir::Comparison::Less => Some((value, true)),
        ir::Comparison::LessOrEqual => value.checked_add(1).map(|n| (n, true)),
        ir::Comparison::Equal if value == 0 => Some((1, true)),
        ir::Comparison::NotEqual if value == 0 => Some((1, false)),
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => None,
    };
    let threshold = threshold.and_then(|(n, negated)| {
        u32::try_from(n)
            .ok()
            .filter(|n| *n > 0)
            .map(|n| (n, negated))
    });
    // One opponent controlling at least one matching permanent is
    // equivalent to a single existential test on the opposing battlefield.
    // A higher per-player threshold cannot be combined across opponents.
    if let Some((1, negated)) = threshold
        && let ir::Expr::CountPlayers(ir::PlayerSet::Intersection(sets)) = left
        && let [
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
            ir::PlayerSet::Matching { binding, condition },
        ]
        | [
            ir::PlayerSet::Matching { binding, condition },
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        ] = sets.as_slice()
        && matches!(
            condition.as_ref(),
            ir::Condition::Compare {
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(1)
                },
                ..
            }
        )
        && let Some(condition) = player_controls(lowering, binding, condition, false)?
    {
        return Ok(Some(if negated {
            EffectCondition::Not(Box::new(condition))
        } else {
            condition
        }));
    }
    // Delirium: "four or more card types among cards in your graveyard".
    if let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::CardTypes,
    } = left
        && let Some((minimum, negated)) = threshold
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            }
        )
    {
        let condition = EffectCondition::SourceControllerGraveyardCardTypesAtLeast(minimum);
        return Ok(Some(if negated {
            EffectCondition::Not(Box::new(condition))
        } else {
            condition
        }));
    }
    if let Some((minimum, negated)) = threshold
        && let Some(event) = super::turn_history::turn_history(left)
        && let Some(guard) = match event {
            ir::EventSpec::Player {
                event: ir::PlayerEvent::Draws,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: None,
            } => Some(EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(
                minimum,
            )),
            ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                spells,
            } => {
                let qualifier = if matches!(spells, ir::ObjectFilter::Any) {
                    None
                } else {
                    let Some(kind) = super::filter::cast_qualifier(spells) else {
                        return Ok(None);
                    };
                    Some(kind)
                };
                Some(EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(
                    qualifier, minimum,
                ))
            }
            ir::EventSpec::Activated { .. }
            | ir::EventSpec::Discard { .. }
            | ir::EventSpec::ZoneChange { .. }
            | ir::EventSpec::Object { .. }
            | ir::EventSpec::Spell { .. }
            | ir::EventSpec::Turn { .. }
            | ir::EventSpec::Damage(_)
            | ir::EventSpec::State { .. }
            | ir::EventSpec::AnyOf(_)
            | ir::EventSpec::Filtered { .. }
            | ir::EventSpec::SagaChapter(_)
            | ir::EventSpec::Primitive { .. }
            | ir::EventSpec::FirstEachTurn(_)
            | ir::EventSpec::Player { .. }
            | ir::EventSpec::NthEachTurn { .. }
            | ir::EventSpec::Pair { .. }
            | ir::EventSpec::BecomesTarget { .. }
            | ir::EventSpec::Attack { .. }
            | ir::EventSpec::Batch { .. }
            | ir::EventSpec::Counters { .. }
            | ir::EventSpec::ClassLevel { .. }
            | ir::EventSpec::FirstForObjectEachTurn(_)
            | ir::EventSpec::FirstEachGame(_)
            | ir::EventSpec::Caused { .. }
            | ir::EventSpec::ZoneChangeFromElsewhere { .. }
            | ir::EventSpec::NthCounter { .. }
            | ir::EventSpec::AttackUnblocked { .. }
            | ir::EventSpec::AllAttack(_)
            | ir::EventSpec::OntoStack(_)
            | ir::EventSpec::Resolves(_)
            | ir::EventSpec::CausesTrigger { .. }
            | ir::EventSpec::ExploresCard { .. }
            | ir::EventSpec::TappedForManaOf { .. }
            | ir::EventSpec::ManaAdded { .. }
            | ir::EventSpec::TargetsChosen { .. }
            | ir::EventSpec::ControlChanges { .. }
            | ir::EventSpec::CountersOnPlayer { .. }
            | ir::EventSpec::AttacksWith { .. }
            | ir::EventSpec::AttacksAsGroup { .. }
            | ir::EventSpec::SpellTargeting { .. }
            | ir::EventSpec::SpellOrActivation { .. }
            | ir::EventSpec::PaysToActivate { .. }
            | ir::EventSpec::ObjectBecomes(_)
            | ir::EventSpec::WhileActivating { .. }
            | ir::EventSpec::StateWithPlayer { .. }
            | ir::EventSpec::WithOtherObject { .. }
            | ir::EventSpec::OptionalCostUnpaid { .. } => None,
        }
    {
        return Ok(Some(if negated {
            EffectCondition::Not(Box::new(guard))
        } else {
            guard
        }));
    }
    if let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = left
        && matches!(comparison, ir::Comparison::GreaterOrEqual)
        && value == 1
        && matches!(
            event.as_ref(),
            ir::EventSpec::Player {
                event: ir::PlayerEvent::GainsLife,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: None,
            }
        )
    {
        return Ok(Some(EffectCondition::SourceControllerGainedLifeThisTurn));
    }
    if let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = left
        && matches!(comparison, ir::Comparison::GreaterOrEqual)
        && value == 2
        && nonland_permanents_entered(event)
    {
        return Ok(Some(EffectCondition::SourceControllerCelebration));
    }
    if let ir::Expr::CountObjects(objects) = left
        && let Some((minimum, negated)) = threshold
    {
        return Ok(
            objects_at_least(lowering, objects, minimum)?.map(|condition| {
                if negated {
                    EffectCondition::Not(Box::new(condition))
                } else {
                    condition
                }
            }),
        );
    }
    Ok(None)
}

/// "A nonland permanent entered the battlefield under your control."
pub(super) fn nonland_permanents_entered(event: &ir::EventSpec) -> bool {
    let ir::EventSpec::ZoneChange {
        from: None,
        to: ir::EventZone::Battlefield,
        objects: ir::ObjectFilter::AllOf(filters),
    } = event
    else {
        return false;
    };
    let yours = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let nonland = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::Not(land)
                if matches!(land.as_ref(), ir::ObjectFilter::CardType(CardType::Land))
        )
    };
    matches!(filters.as_slice(), [a, b] if (yours(a) && nonland(b)) || (nonland(a) && yours(b)))
}

/// A hand count belongs to the ability controller and is read live.
pub(super) fn hand_size_guard(condition: &ir::Condition) -> Option<EffectCondition> {
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    hand_size_condition(left, comparison, *value)
}

fn hand_size_condition(
    left: &ir::Expr,
    comparison: &ir::Comparison,
    value: i64,
) -> Option<EffectCondition> {
    if let ir::Expr::CountObjects(objects) = left
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            }
        )
    {
        if matches!(comparison, ir::Comparison::Equal) && value == 0 {
            return Some(EffectCondition::SourceControllerHandEmpty);
        }
        let (minimum, negated) = match comparison {
            ir::Comparison::GreaterOrEqual => (Some(value), false),
            ir::Comparison::Greater => (value.checked_add(1), false),
            ir::Comparison::Less => (Some(value), true),
            ir::Comparison::LessOrEqual => (value.checked_add(1), true),
            ir::Comparison::Equal
            | ir::Comparison::NotEqual
            | ir::Comparison::SameParity
            | ir::Comparison::DifferentParity => (None, false),
        };
        if let Some(minimum) = minimum
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
        {
            let condition = EffectCondition::SourceControllerHandSizeAtLeast(minimum);
            return Some(if negated {
                EffectCondition::Not(Box::new(condition))
            } else {
                condition
            });
        }
        return None;
    }
    None
}

/// "There are N or more permanent cards in your graveyard" (descend): the
/// filter names each of the six permanent card types.
pub(super) fn permanent_card_union(filters: &[ir::ObjectFilter]) -> bool {
    let required = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
    filters.len() == required.len()
        && required.iter().all(|expected| {
            filters.iter().any(|filter| {
                matches!(filter, ir::ObjectFilter::CardType(kind)
                    if std::mem::discriminant(kind) == std::mem::discriminant(expected))
            })
        })
}

/// A union counts each matching card once even if it has several types.
/// A subtype alone makes no claim about the card's other types.
fn graveyard_card_filter(filter: &ir::ObjectFilter) -> Option<crate::GraveyardCardFilter> {
    use crate::GraveyardCardFilter;
    let card_type = |filter: &ir::ObjectFilter| {
        let ir::ObjectFilter::CardType(ty) = filter else {
            return None;
        };
        vocabulary::card_type(ty)
    };
    if let ir::ObjectFilter::Subtype(ty) = filter {
        let subtype = vocabulary::spell_subtype_name(ty)?.to_owned();
        return Some(GraveyardCardFilter::Subtype(subtype));
    }
    let types = if let ir::ObjectFilter::AnyOf(filters) = filter
        && !filters.is_empty()
    {
        filters.iter().map(card_type).collect::<Option<Vec<_>>>()?
    } else {
        vec![card_type(filter)?]
    };
    Some(GraveyardCardFilter::Types(types))
}

/// "You control N or more X" and "there are N or more cards in your
/// graveyard".
fn objects_at_least(
    lowering: &mut Lowering,
    objects: &ir::ObjectSet,
    minimum: u32,
) -> Lowered<Option<EffectCondition>> {
    if minimum == 1
        && let Some(condition) = vocabulary::other_on_host(objects)
    {
        return Ok(Some(condition));
    }
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = objects
    else {
        return Ok(None);
    };
    match (scope, kind) {
        (
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            ir::ObjectKind::Card,
        ) if matches!(filter, ir::ObjectFilter::Any) => Ok(Some(
            EffectCondition::SourceControllerGraveyardCardCountAtLeast(minimum),
        )),
        (
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            ir::ObjectKind::Card,
        ) if matches!(filter, ir::ObjectFilter::AnyOf(types) if permanent_card_union(types)) => Ok(
            Some(EffectCondition::SourceControllerGraveyardPermanentCardCountAtLeast(minimum)),
        ),
        (
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            ir::ObjectKind::Card,
        ) => Ok(graveyard_card_filter(filter).map(|filter| {
            EffectCondition::SourceControllerGraveyardFilteredCountAtLeast { filter, minimum }
        })),
        (
            ir::ZoneScope::Players {
                zone: ir::EventZone::Battlefield,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            ir::ObjectKind::Permanent,
        ) => {
            if minimum == 1 && vocabulary::own_commander(filter) {
                return Ok(Some(EffectCondition::SourceControllerControlsOwnCommander));
            }
            // "You control a snow land" has a condition of its own.
            if minimum == 1 && snow_land(filter) {
                return Ok(Some(EffectCondition::SourceControllerControlsSnowLand));
            }
            controls(
                lowering,
                filter,
                false,
                minimum,
                EffectRecipient::AbilityController,
            )
        }
        (
            ir::ZoneScope::Players {
                zone: ir::EventZone::Battlefield,
                players: ir::PlayerSet::One(ir::PlayerRef::Chosen),
            },
            ir::ObjectKind::Permanent,
        ) if lowering.entry_value == Some(super::replacement::EntryChoice::ColorAndOpponent) => {
            controls(
                lowering,
                filter,
                false,
                minimum,
                EffectRecipient::ChosenPlayer { slot: 0 },
            )
        }
        // "Permanents you control" may name the controller in the filter.
        (ir::ZoneScope::Shared(ir::EventZone::Battlefield), ir::ObjectKind::Permanent) => controls(
            lowering,
            filter,
            true,
            minimum,
            EffectRecipient::AbilityController,
        ),
        _ => Ok(None),
    }
}

/// A snow land: a land with the snow supertype (rule 205.4a).
pub(super) fn snow_land(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::AllOf(filters) if matches!(filters.as_slice(),
        [ir::ObjectFilter::CardType(CardType::Land), ir::ObjectFilter::Supertype(SuperType::Snow)]
            | [ir::ObjectFilter::Supertype(SuperType::Snow), ir::ObjectFilter::CardType(CardType::Land)]))
}

/// The permanents a player controls that a filter selects: the type, subtype,
/// color and "nontoken" of the catalog's battlefield selector.
fn controls(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    names_controller: bool,
    minimum: u32,
    owner: EffectRecipient,
) -> Lowered<Option<EffectCondition>> {
    let mut selector = ObjectSetSelector {
        region: vizier_rules::RegionKind::Battlefield,
        color_negated: false,
        region_owner: None,
        owner: None,
        controller: None,
        color: None,
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    };
    // The catalog's card-type field is a union. Restrict this bridge to the
    // exact existential controlled artifact-or-enchantment condition.
    if minimum == 1
        && !names_controller
        && owner == EffectRecipient::AbilityController
        && matches!(filter, ir::ObjectFilter::AnyOf(types) if matches!(types.as_slice(),
            [ir::ObjectFilter::CardType(CardType::Artifact), ir::ObjectFilter::CardType(CardType::Enchantment)]
            | [ir::ObjectFilter::CardType(CardType::Enchantment), ir::ObjectFilter::CardType(CardType::Artifact)]))
    {
        selector.permanent_types = vec![PermanentType::Artifact, PermanentType::Enchantment];
        selector.controller = Some(owner);
        return Ok(Some(EffectCondition::ObjectSetNonEmpty(Box::new(selector))));
    }
    let mut controlled = !names_controller;
    let filters = if let ir::ObjectFilter::AllOf(filters) = filter
        && !filters.is_empty()
    {
        filters.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    for filter in filters {
        if let ir::ObjectFilter::Not(inner) = filter
            && matches!(
                inner.as_ref(),
                ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
            )
        {
            selector.exclude_source = true;
            continue;
        }
        if !add_atom(lowering, &mut selector, &mut controlled, filter)? {
            return Ok(None);
        }
    }
    if !controlled {
        return Ok(None);
    }
    selector.controller = Some(owner);
    Ok(Some(if minimum == 1 {
        EffectCondition::ObjectSetNonEmpty(Box::new(selector))
    } else {
        EffectCondition::ObjectSetCountAtLeast {
            selector: Box::new(selector),
            count: minimum,
        }
    }))
}

/// The state observer captures the matching battlefield objects, excluding
/// tokens and its source. Preserve each independent filter in the selector.
pub(super) fn observed_permanents(atoms: &[ir::ObjectFilter]) -> Option<EffectCondition> {
    let mut set = crate::compiler_permanent_condition::battlefield_selector(None, None, false);
    for atom in atoms {
        if let ir::ObjectFilter::Not(exclusion) = atom {
            if !set.nontoken && matches!(exclusion.as_ref(), ir::ObjectFilter::Token) {
                set.nontoken = true;
            } else if !set.exclude_source
                && matches!(
                    exclusion.as_ref(),
                    ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
                )
            {
                set.exclude_source = true;
            } else {
                return None;
            }
        } else if set.original_expansion.is_none() {
            set.original_expansion = Some(vocabulary::original_expansion(atom)?);
        } else {
            return None;
        }
    }
    (set.original_expansion.is_some() && set.nontoken && set.exclude_source)
        .then(|| EffectCondition::ObjectSetNonEmpty(Box::new(set)))
}

/// The catalog condition reads the unique source-chosen color and player.
fn unique_most_common_color(
    lowering: &Lowering,
    condition: &ir::Condition,
) -> Option<EffectCondition> {
    if lowering.entry_value != Some(super::replacement::EntryChoice::ColorAndOpponent) {
        return None;
    }
    let ir::Condition::MostCommonColor {
        color,
        objects,
        tied: false,
    } = condition
    else {
        return None;
    };
    if !matches!(color.as_ref(), ir::Operand::Vocabulary { family, form }
        if family == "Color" && form == "TheChosenColor")
    {
        return None;
    }
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let ([
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Chosen)),
        ir::ObjectFilter::Not(excluded),
    ]
    | [
        ir::ObjectFilter::Not(excluded),
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Chosen)),
    ]) = filters.as_slice()
    else {
        return None;
    };
    matches!(excluded.as_ref(), ir::ObjectFilter::Token)
        .then_some(EffectCondition::ChosenColorIsUniqueMostCommonNontokenColor)
}

/// State triggers compare a battlefield count with zero. A shared
/// battlefield does not imply a controller. Only the explicit filter
/// or the player-scoped zone restricts it (603.8).
pub(super) fn permanent_state(
    lowering: &mut Lowering,
    condition: &ir::Condition,
) -> Lowered<Option<EffectCondition>> {
    if let ir::Condition::Not(inner) = condition
        && let Some(positive) = unique_most_common_color(lowering, inner)
    {
        return Ok(Some(EffectCondition::Not(Box::new(positive))));
    }
    if let Some(positive) = unique_most_common_color(lowering, condition) {
        return Ok(Some(positive));
    }
    if let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        binding,
        condition,
    } = condition
        && let ir::Condition::Compare {
            left:
                ir::Expr::PlayerNumber {
                    player: ir::PlayerRef::Bound(player),
                    number: ir::PlayerNumber::Life,
                },
            test:
                ir::NumberTest::Compare {
                    comparison,
                    value: ir::Expr::Constant(value),
                },
        } = condition.as_ref()
        && player.0 == binding.0
    {
        return compare(
            lowering,
            &ir::Expr::PlayerNumber {
                player: ir::PlayerRef::AbilityController,
                number: ir::PlayerNumber::Life,
            },
            comparison,
            *value,
        );
    }
    if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
        && let Some(Guard::Condition(
            condition @ (EffectCondition::SourceCounterCountAtLeast { .. }
            | EffectCondition::SourceCounterCountExact { .. }),
        )) = source_state(lowering, filter)?
    {
        return Ok(Some(condition));
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return Ok(None);
    };
    let absent = match (comparison, value) {
        (ir::Comparison::Equal, 0) => true,
        (ir::Comparison::Greater, 0) | (ir::Comparison::GreaterOrEqual, 1) => false,
        _ => return Ok(None),
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope,
        filter,
    } = objects.as_ref()
    else {
        return Ok(None);
    };
    let mut controlled = if matches!(scope, ir::ZoneScope::Shared(ir::EventZone::Battlefield)) {
        false
    } else if matches!(
        scope,
        ir::ZoneScope::Players {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            zone: ir::EventZone::Battlefield,
        }
    ) {
        true
    } else {
        return Ok(None);
    };
    let mut chosen_controller = false;
    let mut selector = crate::compiler_permanent_condition::battlefield_selector(None, None, false);
    let atoms = if let ir::ObjectFilter::AllOf(filters) = filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    for atom in atoms {
        if matches!(
            atom,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Chosen))
        ) {
            if controlled
                || chosen_controller
                || lowering.entry_value != Some(super::replacement::EntryChoice::ColorAndOpponent)
            {
                return Ok(None);
            }
            chosen_controller = true;
        } else if matches!(
            atom,
            ir::ObjectFilter::Not(inner)
                if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
        ) {
            selector.exclude_source = true;
        } else {
            if chosen_controller && matches!(atom, ir::ObjectFilter::ControlledBy(_)) {
                return Ok(None);
            }
            if !add_atom(lowering, &mut selector, &mut controlled, atom)? {
                return Ok(None);
            }
        }
    }
    if selector.permanent_types.is_empty()
        && selector.required_subtypes.is_empty()
        && !matches!(
            selector.color,
            Some(PermanentSetColor::SourceChosenColor { .. })
        )
    {
        return Ok(None);
    }
    selector.controller = if chosen_controller {
        Some(EffectRecipient::ChosenPlayer { slot: 0 })
    } else {
        controlled.then_some(EffectRecipient::AbilityController)
    };
    let state = EffectCondition::ObjectSetNonEmpty(Box::new(selector));
    Ok(Some(if absent {
        EffectCondition::Not(Box::new(state))
    } else {
        state
    }))
}

/// Record one atom of a filter in `selector`; `false` when the catalog's
/// selector cannot hold it.
fn add_atom(
    lowering: &mut Lowering,
    selector: &mut ObjectSetSelector,
    controlled: &mut bool,
    filter: &ir::ObjectFilter,
) -> Lowered<bool> {
    if let ir::ObjectFilter::CardType(kind) = filter {
        let Some(kind) = vocabulary::permanent_type(kind) else {
            return Ok(false);
        };
        if !selector.permanent_types.is_empty() {
            return Ok(false);
        }
        selector.permanent_types.push(kind);
        return Ok(true);
    }
    if let ir::ObjectFilter::Subtype(kind) = filter {
        if !selector.required_subtypes.is_empty() {
            return Ok(false);
        }
        let Some(name) = vocabulary::permanent_subtype_name(kind) else {
            return Ok(false);
        };
        // A subtype alone does not imply a card type: kindred permanents can
        // have creature subtypes without being creatures.
        selector.required_subtypes.push(name.to_owned());
        return Ok(true);
    }
    if let ir::ObjectFilter::Color(color) = filter {
        if selector.color.is_some() {
            return Ok(false);
        }
        let Some(color) = vocabulary::color(lowering, color)? else {
            return Ok(false);
        };
        selector.color = Some(PermanentSetColor::Constant(color));
        return Ok(true);
    }
    if matches!(filter, ir::ObjectFilter::Chosen(ir::ValueKind::Color)) {
        if selector.color.is_some()
            || (lowering.single_entry_value() != Some(crate::EntryValueKind::Color)
                && lowering.entry_value != Some(super::replacement::EntryChoice::ColorAndOpponent))
        {
            return Ok(false);
        }
        selector.color = Some(PermanentSetColor::SourceChosenColor { slot: 0 });
        return Ok(true);
    }
    // "A blue or red permanent." The export orders the two colors, not the
    // text. The catalog's selector holds the pair as a set, so the order
    // does not change what it matches.
    if let ir::ObjectFilter::AnyOf(colors) = filter {
        let [
            ir::ObjectFilter::Color(first),
            ir::ObjectFilter::Color(second),
        ] = colors.as_slice()
        else {
            return Ok(false);
        };
        if selector.color.is_some() {
            return Ok(false);
        }
        let first = lowering.field("Color", |lowering| vocabulary::color(lowering, first))?;
        let second = lowering.field("Color", |lowering| vocabulary::color(lowering, second))?;
        let (Some(first), Some(second)) = (first, second) else {
            return Ok(false);
        };
        if first == second {
            return Ok(false);
        }
        selector.color = Some(PermanentSetColor::AnyOfTwo(first, second));
        return Ok(true);
    }
    if let ir::ObjectFilter::Not(inner) = filter
        && matches!(inner.as_ref(), ir::ObjectFilter::Token)
    {
        selector.nontoken = true;
        return Ok(true);
    }
    if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)) =
        filter
    {
        *controlled = true;
        return Ok(true);
    }
    Ok(matches!(filter, ir::ObjectFilter::Any))
}

/// The Case guard can encode only a minimum count of controlled permanent
/// types. Check the complete selector so no other predicate gets dropped.
pub(super) fn case_count(
    lowering: &mut Lowering,
    condition: &ir::Condition,
) -> Lowered<EffectCondition> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Slot("Case permanent count"),
        )
    };
    let Guard::Condition(guard) = catalog_condition(lowering, condition)? else {
        return Err(refuse(lowering));
    };
    let (selector, count) =
        if let EffectCondition::ObjectSetCountAtLeast { selector, count } = guard {
            (selector, count)
        } else if let EffectCondition::ObjectSetNonEmpty(selector) = guard {
            (selector, 1)
        } else {
            return Err(refuse(lowering));
        };
    let expected = crate::compiler_case::type_count(count, selector.permanent_types.clone());
    if selector.permanent_types.is_empty()
        || expected != (EffectCondition::ObjectSetCountAtLeast { selector, count })
    {
        return Err(refuse(lowering));
    }
    Ok(expected)
}

fn stack_count(condition: &ir::Condition) -> Option<(crate::CharacteristicCount, u32)> {
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(minimum @ 1..),
            },
    } = condition
    else {
        return None;
    };
    let vizier_content_magic::CharacteristicExpression::Count(
        count @ crate::CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
    ) = super::characteristic::expression(left)?
    else {
        return None;
    };
    Some((count, u32::try_from(*minimum).ok()?))
}

#[cfg(test)]
mod operand_tests {
    use super::*;

    fn condition(json: serde_json::Value) -> ir::Condition {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn opponent_existence_preserves_the_binding_and_both_thresholds() {
        let opponents = || ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController);
        let matches = |bound, minimum| ir::PlayerSet::Matching {
            binding: ir::LoopBinding(3),
            condition: Box::new(ir::Condition::Compare {
                left: ir::Expr::CountObjects(Box::new(ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Players {
                        zone: ir::EventZone::Battlefield,
                        players: ir::PlayerSet::One(ir::PlayerRef::Bound(ir::LoopBinding(bound))),
                    },
                    kind: ir::ObjectKind::Permanent,
                    filter: ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature,
                    ),
                })),
                test: ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(minimum),
                },
            }),
        };
        let count = |players, comparison, n| {
            let expr = ir::Expr::CountPlayers(ir::PlayerSet::Intersection(players));
            compare(&mut Lowering::default(), &expr, &comparison, n).unwrap()
        };
        let none = |players| count(players, ir::Comparison::Equal, 0);
        let positive = count(vec![opponents(), matches(3, 1)], ir::Comparison::Greater, 0).unwrap();
        assert!(
            matches!(&positive, EffectCondition::ObjectSetNonEmpty(selector)
            if selector.controller == Some(EffectRecipient::TargetController)
                && selector.permanent_types == [PermanentType::Creature])
        );
        assert_eq!(
            none(vec![matches(3, 1), opponents()]),
            Some(EffectCondition::Not(Box::new(positive)))
        );
        assert_eq!(
            count(
                vec![opponents(), matches(3, 1)],
                ir::Comparison::GreaterOrEqual,
                2
            ),
            None
        );
        for players in [
            vec![opponents(), matches(3, 2)],
            vec![opponents(), matches(4, 1)],
            vec![ir::PlayerSet::All, matches(3, 1)],
            vec![opponents(), matches(3, 1), matches(3, 1)],
        ] {
            assert_eq!(none(players), None);
        }
    }

    #[test]
    fn count_comparisons_preserve_thresholds_and_refuse_unrepresentable_bounds() {
        let left: ir::Expr = serde_json::from_value(serde_json::json!({
            "kind":"CountObjects", "args":{"kind":"Zone", "args":{
                "scope":{"Players":{
                    "players":{"kind":"One", "args":{"kind":"AbilityController"}},
                    "zone":"Graveyard"}},
                "kind":"Card", "filter":{"kind":"Any"}
            }}
        }))
        .unwrap();
        let mut lowering = Lowering::default();
        let at_least = |n| EffectCondition::SourceControllerGraveyardCardCountAtLeast(n);
        let check = |lowering: &mut Lowering, cmp, n| compare(lowering, &left, &cmp, n).unwrap();
        assert_eq!(
            check(&mut lowering, ir::Comparison::Greater, 2),
            Some(at_least(3))
        );
        assert_eq!(
            check(&mut lowering, ir::Comparison::LessOrEqual, 2),
            Some(EffectCondition::Not(Box::new(at_least(3))))
        );
        assert_eq!(
            check(&mut lowering, ir::Comparison::Equal, 0),
            Some(EffectCondition::Not(Box::new(at_least(1))))
        );
        assert_eq!(
            check(&mut lowering, ir::Comparison::NotEqual, 0),
            Some(at_least(1))
        );
        assert_eq!(check(&mut lowering, ir::Comparison::Equal, 2), None);
        assert_eq!(
            check(&mut lowering, ir::Comparison::Greater, i64::MAX),
            None
        );
        assert_eq!(check(&mut lowering, ir::Comparison::Less, 0), None);
    }

    #[test]
    fn other_subtypes_do_not_imply_a_creature_card_type() {
        let mut lowering = Lowering::default();
        for filters in [
            serde_json::json!([{"kind":"Subtype", "args":"Vampire"}, {"kind":"CardType", "args":"Creature"}]),
            serde_json::json!([{"kind":"CardType", "args":"Creature"}, {"kind":"Subtype", "args":"Vampire"}]),
        ] {
            let filter: ir::ObjectFilter = serde_json::from_value(serde_json::json!({
                "kind":"AllOf", "args":filters
            }))
            .unwrap();
            let result = controls(
                &mut lowering,
                &filter,
                false,
                2,
                EffectRecipient::AbilityController,
            )
            .unwrap()
            .unwrap();
            let EffectCondition::ObjectSetCountAtLeast { selector, count } = result else {
                panic!("expected count condition");
            };
            assert_eq!(count, 2);
            assert_eq!(selector.required_subtypes, ["Vampire"]);
            assert_eq!(selector.permanent_types, [PermanentType::Creature]);
        }
        let other = ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Vampire),
            ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::SameObject(
                ir::ObjectRef::Source,
            ))),
        ]);
        let result = controls(
            &mut lowering,
            &other,
            false,
            1,
            EffectRecipient::AbilityController,
        )
        .unwrap()
        .unwrap();
        let EffectCondition::ObjectSetNonEmpty(selector) = result else {
            panic!("expected existence guard")
        };
        assert!(selector.permanent_types.is_empty());
        assert_eq!(selector.required_subtypes, ["Vampire"]);
        assert!(selector.exclude_source);
    }

    #[test]
    fn quantified_player_operand_checks_binding_and_threshold() {
        let mut ast = serde_json::json!({"kind":"ExistsPlayer","args":{
            "binding": 7, "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
            "condition":{"kind":"Compare","args":{
                "left":{"kind":"CountCounters","args":{
                    "information":"CurrentOrLastKnown", "kind":{"Named":"PoisonCounter"},
                    "recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"Bound","args":7}}}}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":3}}}}}}});
        let check = |ast: serde_json::Value| {
            if let ir::Condition::ExistsPlayer {
                players,
                binding,
                condition,
            } = condition(ast)
            {
                player_operand(&players, &binding, &condition)
            } else {
                panic!("quantifier")
            }
        };
        assert_eq!(
            check(ast.clone()),
            Some(EffectCondition::OpponentCountersAtLeast(
                vizier_content_magic::OpponentCounterThreshold {
                    counter: crate::CounterKind::Poison,
                    count: 3
                }
            ))
        );
        ast["args"]["condition"]["args"]["left"]["args"]["recipients"]["args"]["args"]["args"] =
            8.into();
        assert_eq!(check(ast.clone()), None);
        ast["args"]["condition"]["args"]["left"]["args"]["recipients"]["args"]["args"]["args"] =
            7.into();
        ast["args"]["condition"]["args"]["test"]["args"]["value"]["args"] = 0.into();
        assert_eq!(check(ast), None);
    }

    #[test]
    fn other_turn_operand_rejects_wrong_bound_player() {
        let mut ast = serde_json::json!({"kind":"ExistsPlayer","args":{
            "binding": 0, "players":{"kind":"OthersThan","args":{"kind":"AbilityController"}},
            "condition":{"kind":"PlayerIsActive","args":{"kind":"Bound","args":0}}}});
        let check = |ast: serde_json::Value| {
            if let ir::Condition::ExistsPlayer {
                players,
                binding,
                condition,
            } = condition(ast)
            {
                player_operand(&players, &binding, &condition)
            } else {
                panic!("quantifier")
            }
        };
        assert_eq!(
            check(ast.clone()),
            Some(EffectCondition::Not(Box::new(
                EffectCondition::SourceControllerIsActivePlayer
            )))
        );
        ast["args"]["condition"]["args"]["args"] = 1.into();
        assert_eq!(check(ast), None);
    }
}

#[cfg(test)]
mod conjunction_tests {
    use super::*;

    #[test]
    fn conjunction_refuses_empty_and_unsupported_operands() {
        let mut lowering = Lowering::default();
        let empty = ir::Condition::AllOf(vec![]);
        assert!(lower_condition(&mut lowering, &empty).is_err());
        let mixed: ir::Condition = serde_json::from_value(serde_json::json!({
            "kind":"AllOf", "args":[
                {"kind":"PlayerIsActive","args":{"kind":"AbilityController"}},
                {"kind":"ObjectMatches","args":{"object":{"kind":"Source"},"filter":{"kind":"HasReminderText"}}}
            ]
        })).unwrap();
        assert!(lower_condition(&mut lowering, &mixed).is_err());
    }
}

fn combat_characteristic(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &[ir::Ability],
    otherwise: &[ir::Ability],
) -> Option<NodeAbility> {
    if otherwise.is_empty()
        && lowering.origin == super::context::AbilityOrigin::Printed
        && lowering.zones.is_none()
        && let Some(role) = super::conditional_stats::combat_role(condition)
    {
        // Trial lowering is isolated: other attacking guards still use their
        // ordinary owner and retain its diagnostics.
        let mut trial = Lowering::default();
        trial.forest_guard.replace(role);
        if let Ok(children) = trial.each("then", then, frame::lower_ability)
            && let Some(definition) = trial.forest_definition
            && let [NodeAbility::Static(node)] = children.as_slice()
        {
            lowering.forest_definition = Some(definition);
            return Some(NodeAbility::Static(node.clone()));
        }
    }
    None
}

#[test]
fn static_draw_history_needs_the_current_controller_and_a_representable_threshold() {
    use ir::{HistoryMeasure, HistoryWindow, PlayerEvent, PlayerRef, PlayerSet};
    let expr = |players, measure| ir::Expr::EventHistory {
        event: Box::new(ir::EventSpec::Player {
            event: PlayerEvent::Draws,
            players,
            objects: None,
        }),
        measure,
        window: HistoryWindow::ThisTurn,
    };
    let own = PlayerSet::One(PlayerRef::AbilityController);
    let lower = |e: &ir::Expr, cmp, n| compare(&mut Lowering::default(), e, &cmp, n).ok().flatten();
    let drawn = expr(own.clone(), HistoryMeasure::Occurrences);
    let two = EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(2);
    assert_eq!(lower(&drawn, ir::Comparison::Greater, 1), Some(two.clone()));
    assert_eq!(
        lower(&drawn, ir::Comparison::Less, 2),
        Some(EffectCondition::Not(Box::new(two)))
    );
    for other in [
        expr(PlayerSet::All, HistoryMeasure::Occurrences),
        expr(own, HistoryMeasure::TotalAmount),
    ] {
        assert!(lower(&other, ir::Comparison::GreaterOrEqual, 2).is_none());
    }
    assert!(lower(&drawn, ir::Comparison::Greater, i64::MAX).is_none());
    assert!(lower(&drawn, ir::Comparison::Equal, 2).is_none());
}

#[test]
fn static_spell_counts_keep_the_cast_filter_and_reject_untracked_events() {
    use ir::{HistoryMeasure, HistoryWindow, ObjectFilter, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::SpellCastQualifier;
    let own = PlayerSet::One(PlayerRef::AbilityController);
    let guard = |players, spells, measure| {
        let history = ir::Expr::EventHistory {
            event: Box::new(ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players,
                spells,
            }),
            measure,
            window: HistoryWindow::ThisTurn,
        };
        compare(
            &mut Lowering::default(),
            &history,
            &ir::Comparison::GreaterOrEqual,
            1,
        )
        .unwrap()
    };
    assert_eq!(
        guard(own.clone(), ObjectFilter::Any, HistoryMeasure::Occurrences),
        Some(EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(
            None, 1
        ))
    );
    assert_eq!(
        guard(
            own.clone(),
            ObjectFilter::CardType(CardType::Instant),
            HistoryMeasure::Occurrences
        ),
        Some(EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(
            Some(SpellCastQualifier::Instant),
            1
        ))
    );
    assert!(
        guard(
            own.clone(),
            ObjectFilter::CardType(CardType::Creature),
            HistoryMeasure::Occurrences
        )
        .is_none()
    );
    assert!(
        guard(
            PlayerSet::All,
            ObjectFilter::Any,
            HistoryMeasure::Occurrences
        )
        .is_none()
    );
    assert!(guard(own, ObjectFilter::Any, HistoryMeasure::TotalAmount).is_none());
}
