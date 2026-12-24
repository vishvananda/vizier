//! Typed pieces of global color effects. The catalog binds pieces that share
//! one attributed printed ability before installing the global runtime program.
use oracle_ir_grammar::model::ir;
use vizier_rules::{ContributionKind, Operation, ProgramKind, RestrictionKind};

use super::context::Lowering;
use super::emit::Emitter;
use super::static_ability::{NodeStatic, NodeStaticContribution};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Region {
    OutsideBattlefield,
    Stack,
    Battlefield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    AddChosen,
    ColorlessDamage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fact {
    pub region: Region,
    pub change: Change,
    pub colors: Option<u8>,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    DirectStatic,
    #[default]
    Other,
}

pub(super) fn placement(ability: &ir::Ability) -> Placement {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        placement(ability)
    } else if matches!(ability, ir::Ability::Static { .. }) {
        Placement::DirectStatic
    } else {
        Placement::Other
    }
}

fn mask(filter: &ir::ObjectFilter) -> Option<u8> {
    if let ir::ObjectFilter::Color(color) = filter {
        let bit = super::vocabulary::fixed_color(color)?.runtime_bit();
        return (bit != 0).then_some(bit);
    }
    if let ir::ObjectFilter::AnyOf(filters) = filter {
        if filters.is_empty() {
            return None;
        }
        return filters.iter().try_fold(0, |bits, filter| {
            let bit = mask(filter)?;
            (bits & bit == 0).then_some(bits | bit)
        });
    }
    None
}

fn subject(subject: &ir::EffectSubjects) -> Option<(Region, Option<u8>)> {
    use ir::{EffectSubjects, EventZone, ObjectFilter, ObjectKind, ObjectSet, ZoneScope};
    if let EffectSubjects::Objects(ObjectSet::AnyZone(ObjectFilter::Not(filter))) = subject
        && matches!(
            filter.as_ref(),
            ObjectFilter::InZone(ZoneScope::Shared(EventZone::Battlefield))
        )
    {
        return Some((Region::OutsideBattlefield, None));
    }
    if let EffectSubjects::Objects(ObjectSet::Zone {
        scope,
        kind,
        filter,
    }) = subject
    {
        let region = if matches!(
            (scope, kind),
            (ZoneScope::Shared(EventZone::Stack), ObjectKind::Spell)
        ) {
            Region::Stack
        } else if matches!(
            (scope, kind),
            (
                ZoneScope::Shared(EventZone::Battlefield),
                ObjectKind::Permanent
            )
        ) {
            Region::Battlefield
        } else {
            return None;
        };
        return if matches!(filter, ObjectFilter::Any) {
            Some((region, None))
        } else {
            Some((region, Some(mask(filter)?)))
        };
    }
    None
}

fn change(changes: &[ir::Change]) -> Option<Change> {
    if let [
        ir::Change::ChosenColor {
            mode: ir::ChangeMode::Add,
        },
    ] = changes
    {
        return Some(Change::AddChosen);
    }
    if let [
        ir::Change::Rule(ir::RuleChange::Unique(ir::UniqueObjectRule::ColorlessSourceOfDamage))
        | ir::Change::ColorlessDamageSource,
    ] = changes
    {
        return Some(Change::ColorlessDamage);
    }
    None
}

pub(super) fn lower(lowering: &Lowering, ability: &ir::Ability) -> Option<Fact> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected,
        changes,
    } = ability
    else {
        return None;
    };
    if lowering.placement != Placement::DirectStatic || !lowering.battlefield_only() {
        return None;
    }
    let (region, colors) = subject(affected)?;
    let change = change(changes)?;
    match change {
        Change::AddChosen if colors.is_none() => {}
        Change::ColorlessDamage if colors.is_some() && region != Region::OutsideBattlefield => {
            // The two grammar variants denote the same rule in their respective domains.
            if !matches!(
                (region, changes.as_slice()),
                (
                    Region::Battlefield,
                    [ir::Change::Rule(ir::RuleChange::Unique(
                        ir::UniqueObjectRule::ColorlessSourceOfDamage
                    ))]
                ) | (Region::Stack, [ir::Change::ColorlessDamageSource])
            ) {
                return None;
            }
        }
        Change::AddChosen | Change::ColorlessDamage => return None,
    }
    Some(Fact {
        region,
        change,
        colors,
    })
}

pub(super) fn pending() -> NodeStatic {
    NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program: Emitter::default().finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }
}

pub(crate) fn program(change: Change, colors: Option<u8>) -> NodeStatic {
    let mut emitter = Emitter::default();
    let contribution = match change {
        Change::AddChosen => {
            emitter.push(Operation::EmitContribution {
                kind: ContributionKind::AddSourceChosenColor,
                inputs: Vec::new(),
            });
            Some(NodeStaticContribution {
                value: None,
                selector: super::static_ability::global_color_selector(),
                condition: None,
                keywords: Vec::new(),
                keyword_only: false,
                material: None,
            })
        }
        Change::ColorlessDamage => {
            let value = emitter.constant(i64::from(colors.expect("bound color mask")));
            emitter.push(Operation::EmitRestriction {
                kind: RestrictionKind::DamageSourceColorOverride,
                inputs: vec![value],
            });
            None
        }
    };
    NodeStatic {
        contribution,
        effects: Vec::new(),
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }
}
