//! Combine the printed changes to a source or a selected group of permanents.
use super::super::{
    NodeAbility,
    group::{self, PartRole, part},
};
use super::group_rule;
use super::selection;
use super::{
    Affected, Atoms, Change, Emitter, GrantedKeyword, Lowered, Lowering, NodeCapability,
    NodeStatic, NodeStaticContribution, PermanentType, ProgramKind, Rule, StaticControllerScope,
    StaticObjectRelation, StaticPermanentSelector, TYPE, attached_subtypes, bare_creatures,
    bind_spell_grant, check_graveyard_grants, combine, contributions, ir, restriction_width,
};
use crate::gather::Gather as _;
use oracle_ir_grammar::model::mtg_types::CardType;

pub(super) fn controller(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
) -> Lowered<StaticControllerScope> {
    let scope = match players {
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => {
            StaticControllerScope::SourceController
        }
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) => {
            StaticControllerScope::OpponentOfSourceController
        }
        ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source))
            if let Some(controller) = lowering.enchanted_controller
                && matches!(source.as_ref(), ir::ObjectRef::Source) =>
        {
            controller
        }
        ir::PlayerSet::All
        | ir::PlayerSet::One(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::OpponentsOf(..)
        | ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
            return Err(lowering.field("ControlledBy", |lowering| {
                lowering.refuse("PlayerSet", players, NodeCapability::Slot("controller"))
            }));
        }
    };
    Ok(scope)
}

pub(super) fn finish(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    affected: Affected,
    mut changes: Vec<Change>,
) -> Lowered<NodeAbility> {
    // Rules that no one effect states together are separate restrictions
    // on the source (rule 604.1), so each takes its own contribution. The
    // two halves of a minimum of blockers are one restriction.
    if matches!(affected, Affected::Source) && independent_rules(&changes) {
        let mut parts = Vec::new();
        let mut remaining = changes.as_slice();
        while !remaining.is_empty() {
            let (current, rest) = remaining.split_at(restriction_width(remaining));
            let node = super::combine(lowering, ability, Affected::Source, current)?;
            parts.push(crate::oracle_node::group::part(
                NodeAbility::Static(node),
                crate::oracle_node::group::PartRole::Printed,
            ));
            remaining = rest;
        }
        return Ok(crate::oracle_node::group::printed_parts(parts));
    }
    // A single printed ability can supply both adjustments. Keep the two
    // operands distinct from a power modifier and from other tap costs.
    if changes
        .iter()
        .any(|c| matches!(c, Change::Rule(Rule::TapPowerBonus { .. })))
    {
        if !matches!(affected, Affected::Source) {
            return Err(lowering.refuse(TYPE, ability, NodeCapability::Slot("tap power source")));
        }
        match changes.as_slice() {
            [Change::Rule(Rule::TapPowerBonus { .. })] => (),
            [
                Change::Rule(Rule::TapPowerBonus { crew, saddle: 0 }),
                Change::Rule(Rule::TapPowerBonus { crew: 0, saddle }),
            ]
            | [
                Change::Rule(Rule::TapPowerBonus { crew: 0, saddle }),
                Change::Rule(Rule::TapPowerBonus { crew, saddle: 0 }),
            ] if crew == saddle => {
                changes = vec![Change::Rule(Rule::TapPowerBonus {
                    crew: *crew,
                    saddle: *saddle,
                })];
            }
            _ => {
                return Err(lowering.refuse(
                    TYPE,
                    ability,
                    NodeCapability::Slot("tap power combination"),
                ));
            }
        }
    }
    // The closed form of "all creatures able to block it do so" is stated of
    // the source or its host. Any other described set takes one requirement
    // for each of its creatures (rule 509.1c).
    if matches!(&affected, Affected::Selector(selector) if !selector.attached_to_source()) {
        for change in &mut changes {
            if matches!(change, Change::Rule(Rule::MustBeBlockedByAllAble))
                && let Some(program) = selection::described(
                    lowering,
                    &ir::ObjectFilter::CardType(CardType::Creature),
                    vizier_rules::ProhibitedAct::RequireBlockBy { each: true },
                )?
            {
                *change = Change::BlockedBy(Box::new(program));
            }
        }
    }
    drop_implied_losses(&mut changes);
    let affected = bind_spell_grant(lowering, ability, affected, &changes)?;
    check_graveyard_grants(lowering, ability, &affected, &changes)?;
    if let Affected::Selector(selector) = &affected
        && let Some(steps) = group_rule::plan(selector, &changes)
    {
        return group_rule::lower(lowering, ability, selector, steps);
    }
    // A restriction is a contribution of its own beside a change of another
    // kind or another restriction (rule 611.3a).
    let restricts = |change: &Change| matches!(change, Change::Rule(_) | Change::BlockedBy(_));
    // Changes to power or control and restrictions on turn-based actions
    // are independent contributions with a common attachment and origin.
    let split_source = matches!(affected, Affected::Source)
        && changes.len() > 1
        && changes.iter().all(restricts)
        && changes.iter().filter(|change| matches!(change,
            Change::Rule(Rule::AdditionalBlockCapacity(_) | Rule::UnlimitedBlockCapacity)
        )).count() <= 1
        // These pairs have a single catalog representation.
        && !changes.iter().all(|change| matches!(change, Change::Rule(Rule::TargetingByColor(..))))
        && !matches!(changes.as_slice(),
            [Change::Rule(Rule::BlockersMustBeCreatures), Change::Rule(Rule::AtLeastThreeBlockers)]
            | [Change::Rule(Rule::AtLeastThreeBlockers), Change::Rule(Rule::BlockersMustBeCreatures)]
            | [Change::Rule(Rule::Participation(crate::CombatParticipationRole::Attacker, 1)),
               Change::Rule(Rule::Participation(crate::CombatParticipationRole::Blocker, 1))]);
    // Separate modifiers on the same selector each contribute once. Keep
    // their order and signs, including modifiers whose net sum is zero.
    let split_modifiers = matches!(affected, Affected::Selector(_))
        && changes.len() > 1
        && changes
            .iter()
            .all(|change| matches!(change, Change::Pump(..)));
    // The list splits when it has no joint form.
    let split_rules = matches!(affected, Affected::Source | Affected::Selector(_))
        && changes.iter().any(restricts)
        && !changes.iter().all(restricts)
        && lowering
            .trial(|lowering| combine(lowering, ability, affected.clone(), &changes))
            .is_none();
    // A counted modifier and a type change are separate contributions, each
    // in its own layer (rule 613.1).
    let split_counted = changes.len() == 2
        && changes
            .iter()
            .any(|change| matches!(change, Change::CountPump(..)))
        && changes
            .iter()
            .any(|change| matches!(change, Change::Subtypes(..)));
    // "+1/+1 for each creature and +1/+1 for each Aura" counts twice, and
    // "lose flying and islandwalk" removes twice. Each is its own
    // contribution.
    let split_each = changes.len() > 1
        && (changes
            .iter()
            .all(|change| matches!(change, Change::CountPump(..)))
            || changes
                .iter()
                .all(|change| matches!(change, Change::RemoveKeyword(..))));
    // "Gets +2/+0" and "has flying as long as a card has flying" apply in
    // their own layers (rule 613.1).
    let split_gain = matches!(affected, Affected::Source | Affected::Selector(_))
        && changes.len() == 2
        && changes
            .iter()
            .any(|change| matches!(change, Change::Pump(..) | Change::CountPump(..)))
        && changes
            .iter()
            .any(|change| matches!(change, Change::Gain(_)));
    if split_source || split_modifiers || split_counted || split_each || split_rules || split_gain {
        let mut parts = Vec::new();
        let mut remaining = changes.as_slice();
        while !remaining.is_empty() {
            // The grammar can coalesce multiple restrictions on the source.
            // Preserve the two operands of a minimum-blocker restriction.
            // The other changes beside a rule stay together.
            let unrestricted = remaining
                .iter()
                .take_while(|change| !restricts(change))
                .count();
            let width = if split_rules && unrestricted > 0 {
                unrestricted
            } else {
                restriction_width(remaining)
            };
            let (current, rest) = remaining.split_at(width);
            let node = combine(lowering, ability, affected.clone(), current)?;
            parts.push(part(NodeAbility::Static(node), PartRole::Printed));
            remaining = rest;
        }
        return Ok(group::printed_parts(parts));
    }
    combine(lowering, ability, affected, &changes).map(NodeAbility::Static)
}

/// "Loses flying and can't have or gain flying": the rule removes the
/// keyword itself (rule 613.1f), so the loss beside it changes nothing more.
/// A prohibition on hexproof covers every "hexproof from" variant (rule
/// 702.11e).
fn drop_implied_losses(changes: &mut Vec<Change>) {
    let banned: Vec<i64> = changes
        .iter()
        .filter_map(|change| {
            if let Change::Rule(Rule::Prohibit(vizier_rules::ProhibitedAct::HaveKeyword(tag))) =
                change
            {
                Some(i64::from(*tag))
            } else {
                None
            }
        })
        .collect();
    let bans_hexproof = banned.contains(&GrantedKeyword::Hexproof.runtime_tag());
    changes.retain(|change| {
        !matches!(change, Change::RemoveKeyword(keyword)
        if banned.contains(&keyword.runtime_tag())
            || (bans_hexproof
                && matches!(
                    keyword,
                    GrantedKeyword::HexproofFrom(_) | GrantedKeyword::HexproofFromDescribed
                )))
    });
}

pub(super) fn selected(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    selector: StaticPermanentSelector,
    changes: &[Change],
) -> Lowered<NodeStatic> {
    let mut emitter = Emitter::default();
    let refuse = |lowering: &mut Lowering, slot: &'static str| {
        lowering.refuse(TYPE, ability, NodeCapability::Slot(slot))
    };
    // Only an enchanted creature can receive this power and
    // toughness change.
    if selector.object_relation == StaticObjectRelation::AttachedToSource
        && selector.permanent_types != [PermanentType::Creature]
        && changes
            .iter()
            .any(|change| matches!(change, Change::Pump(..)))
    {
        return Err(refuse(lowering, "attached noncreature pump"));
    }
    // One optional pump precedes any number of keyword grants.
    let (pump, rest) = if let [Change::Pump(power, toughness), rest @ ..] = changes {
        (Some((*power, *toughness)), rest)
    } else {
        (None, changes)
    };
    let (edit, rest) = match rest.split_last() {
        Some((Change::Subtypes(edit), rest)) => (Some(edit), rest),
        _ => (None, rest),
    };
    let keywords: Option<Vec<GrantedKeyword>> = rest
        .iter()
        .map(|change| match change {
            Change::Keyword(keyword) => Some(*keyword),
            Change::Pump(..)
            | Change::CountPump(..)
            | Change::CountBase(_)
            | Change::ManaValueBase
            | Change::CounterBase(_)
            | Change::RemoveKeyword(..)
            | Change::Rule(..)
            | Change::ExemptProtection(..)
            | Change::ProtectionMulticolored
            | Change::Characteristic(_)
            | Change::Grant(..)
            | Change::Subtypes(..)
            | Change::EntryColor
            | Change::SecondLandType
            | Change::EntryLandType
            | Change::Colors(_)
            | Change::Replace(_)
            | Change::Gain(_)
            | Change::Control(_)
            | Change::BlockedBy(_) => None,
        })
        .collect();
    let Some(keywords) = keywords else {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("changes that one contribution cannot hold"),
        ));
    };
    if let Some(edit) = edit {
        return attached_subtypes(selector, pump, &keywords, edit)
            .ok_or_else(|| refuse(lowering, "attached subtype edit"));
    }
    if (pump.is_none() && keywords.is_empty())
        || keywords.len() + usize::from(pump.is_some())
            > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("changes that one contribution cannot hold"),
        ));
    }
    // Emit a direct keyword grant for the supported selectors.
    // The remaining sets use a zero change of power and toughness.
    let countered_permanents = keywords.len() == 1
        && selector.object_filter.is_some()
        && selector
            == super::selector(
                Vec::new(),
                Atoms {
                    object_filter: selector.object_filter,
                    ..Atoms::default()
                },
            );
    let other_controlled_permanents = selector
        == super::selector(
            Vec::new(),
            Atoms {
                controller: Some(StaticControllerScope::SourceController),
                relation: Some(StaticObjectRelation::OtherThanSource),
                supertype: selector.supertype,
                ..Atoms::default()
            },
        );
    // "Commanders you control have menace" selects by a state alone, so
    // only keywords can follow.
    let by_state = matches!(
        selector.object_filter,
        Some(vizier_content_magic::StaticObjectFilter::State(_))
    ) && selector.permanent_types.is_empty()
        && selector.subtypes.is_empty();
    let state_permanents = by_state
        && matches!(
            selector.controller,
            StaticControllerScope::Any | StaticControllerScope::SourceController
        )
        && matches!(
            selector.object_relation,
            StaticObjectRelation::Any | StaticObjectRelation::OtherThanSource
        )
        && selector
            == super::selector(
                Vec::new(),
                Atoms {
                    controller: Some(selector.controller),
                    relation: Some(selector.object_relation),
                    object_filter: selector.object_filter,
                    ..Atoms::default()
                },
            );
    // Being a commander is no characteristic (rule 903.3), so power and
    // toughness can follow that state.
    let commanders = selector.object_filter
        == Some(vizier_content_magic::StaticObjectFilter::State(
            vizier_rules::ObjectStateFact::Commander,
        ));
    if by_state && (pump.is_some() && !commanders || !state_permanents) {
        let gap = "pump or nonpermanent group that is selected by state";
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(gap)));
    }
    // A source of any type gets its keywords alone.
    let own_permanent = selector.object_relation == StaticObjectRelation::Source
        && selector.permanent_types.is_empty();
    let bare = pump.is_none()
        && (own_permanent
            || (selector == bare_creatures(selector.controller)
                && matches!(
                    selector.controller,
                    StaticControllerScope::Any | StaticControllerScope::SourceController
                ))
            || selector.object_relation == StaticObjectRelation::ChosenCreatureType
            || selector.object_relation == StaticObjectRelation::ChosenColor
            || other_controlled_permanents
            || countered_permanents
            || state_permanents && pump.is_none());
    let keyword_only = pump.is_none();
    let pump = if bare { None } else { pump.or(Some((0, 0))) };
    contributions(&mut emitter, pump, &keywords);
    Ok(NodeStatic {
        contribution: Some(NodeStaticContribution {
            value: None,
            material: None,
            selector,
            condition: None,
            keywords,
            keyword_only,
        }),
        effects: Vec::new(),
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

/// Whether the changes are several rules that no one effect states together.
/// The two halves of a tap power adjustment form one rule, as do the spell
/// and ability halves of a color targeting rule, and a prohibition on every
/// blocker is read from its program as a whole.
fn independent_rules(changes: &[Change]) -> bool {
    let rules: Vec<Rule> = changes
        .iter()
        .filter_map(|change| {
            if let Change::Rule(rule) = change {
                Some(*rule)
            } else {
                None
            }
        })
        .gather();
    let tap = |rule: &Rule| matches!(rule, Rule::TapPowerBonus { .. });
    let color = |rule: &Rule| matches!(rule, Rule::TargetingByColor(..));
    if rules.len() < 2
        || rules.len() != changes.len()
        || rules.iter().any(tap)
        || rules.iter().all(color)
    {
        return false;
    }
    let creature = super::source_selector(vec![super::PermanentType::Creature]);
    let bare = super::source_selector(Vec::new());
    crate::oracle_node::rule_change::source_effects(&rules, &creature, &bare).is_none()
}
