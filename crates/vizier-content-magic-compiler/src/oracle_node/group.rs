//! Grouped abilities and their catalog bridge facts.

use vizier_rules::Program;

use super::frame::{NodeAbility, NodeBody, NodeTriggered};
use super::mechanic_cast::NodeDeclaration;
use super::trigger::{self, NodeTrigger};
use crate::AbilityZone;
use crate::EffectSpec;

/// The abilities and any face declaration belonging to one printed ability.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeGroup {
    /// The printed form controls how the source line is attributed.
    pub kind: GroupKind,
    /// The keyword the mechanic declares (rule 702.1).
    pub keyword: &'static str,
    /// The face's keyword list names the keyword. A mechanic whose ability
    /// or face cost stands for the keyword leaves it out.
    pub listed: bool,
    /// The cost the face holds for the card's casting.
    pub declaration: Option<NodeDeclaration>,
    /// The abilities the keyword defines.
    pub parts: Vec<NodePart>,
    /// The syntax form and mechanic the catalog names a casting rule by,
    /// for a rule that is no keyword.
    pub catalog: Option<(&'static str, &'static str)>,
}

/// One ability in a group, with its catalog facts and printed role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodePart {
    /// Catalog names supplied by the printed mechanic, if any.
    pub syntax_form: Option<&'static str>,
    pub mechanic_id: Option<&'static str>,
    /// Effects committed before offering a resolution payment.
    pub preparation: Option<Program>,
    /// A read-only program the ability's rule asks before it applies.
    pub condition: Option<Program>,
    pub ability: NodeAbility,
    pub role: PartRole,
    /// The effects the catalog and the engine read for the ability beyond
    /// its program, such as the movement an unearth ability makes.
    pub effects: Vec<EffectSpec>,
    /// The duration recorded for those effects.
    pub duration: Option<crate::EffectDuration>,
    /// How many created abilities stand between the printed ability and the
    /// creator of this one.
    pub depth: u8,
}

impl NodePart {
    /// Whether the ability that creates this one creates another one first.
    fn is_further(&self) -> bool {
        self.role == PartRole::ScheduledFollowup
            || self.created_role().is_some_and(|role| {
                role == vizier_content_magic::SECOND_CREATED_WATCH_LINK_ROLE
                    || role == vizier_content_magic::SECOND_CREATED_NEXT_LINK_ROLE
            })
    }

    /// Whether this part is the child of a created trigger.
    pub(super) fn is_created_watch(&self) -> bool {
        matches!(self.role, PartRole::CreatedWatch(_))
    }

    /// Whether a created ability can create this one: a linked group of its own
    /// holds the two, and this one creates nothing more.
    pub(super) fn can_nest(&self) -> bool {
        let linked = self.role == PartRole::Scheduled
            || self.created_role().is_some_and(|role| {
                role == vizier_content_magic::CREATED_WATCH_LINK_ROLE
                    || role == vizier_content_magic::CREATED_NEXT_LINK_ROLE
                    || role == vizier_content_magic::REFLEXIVE_LINK_ROLE
            });
        linked
            && matches!(&self.ability, NodeAbility::Triggered(trigger)
                if trigger.body.scheduled.is_none())
    }

    /// The link role of a created trigger's child.
    pub(super) fn created_role(&self) -> Option<crate::AbilityLinkRole> {
        if let PartRole::CreatedWatch(role) = self.role {
            Some(role)
        } else {
            None
        }
    }
}

/// How a group relates to the printed ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Keyword,
    Chapters,
    /// Two entry replacements printed as consecutive clauses on one line.
    EntryClauses,
    /// Several contributions or a self-grant share one condition.
    Conditional,
    Case,
    /// Schema 240 may coalesce adjacent player rules. Only an explicitly
    /// compatible set of rights can also be printed in one clause.
    PlayerRules {
        joined: Option<(bool, u32)>,
    },
    Leveler,
    Station,
    StationSymbol {
        minimum: u32,
        stats: Option<(i32, i32)>,
    },
    Class,
    Mechanic,
    Cast,
}

impl NodePart {
    #[must_use]
    pub fn new(ability: NodeAbility, syntax_form: &'static str, mechanic_id: &'static str) -> Self {
        Self {
            ability,
            role: PartRole::Printed,
            effects: Vec::new(),
            duration: None,
            depth: 0,
            preparation: None,
            condition: None,
            syntax_form: Some(syntax_form),
            mechanic_id: Some(mechanic_id),
        }
    }
}

/// How a grouped ability relates to the printed ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartRole {
    /// A triggered ability that the printed ability creates as it resolves
    /// (rule 603.7). The link role says whether it fires once or each time.
    CreatedWatch(crate::AbilityLinkRole),
    /// The keyword's own ability, which the card prints.
    Printed,
    /// A printed trigger that shares the exact set of exiled cards
    /// with its partner (607.2a).
    Linked(crate::AbilityLinkRole),
    /// A designation on the source enables this ability (rule 719.3c).
    Solved,
    /// A Class grants this ability at and above the designated level.
    ClassLevel(u32),
    /// A level counter range applies to the stats and the following grants.
    LevelBand {
        minimum: u32,
        maximum: Option<u32>,
        stats: Option<(i32, i32)>,
    },
    /// The ability a printed part schedules for a later step (rule
    /// 603.7). It is not an ability of the card, and the printed part
    /// names it as its linked ability.
    Scheduled,
    /// A second registration armed by the linked program's outcome.
    ScheduledFollowup,
    /// A sampled result selects one of the internal resolution blocks.
    RandomOutcome,
    /// An ability the rule gives the permanent without printing it.
    Internal,
    /// An ability granted to the successor of a battlefield move.
    ArrivalGrantCompanion,
    /// The host becomes the source of a fight only after successful attachment.
    AttachedFight,
    /// An internal ability the catalog names by mechanic.
    Named(&'static str),
    /// A condition on the source grants one ability at the bound ordinal.
    SourceGrant,
    /// A kicked entry gives the permanent the companion ability.
    EntryGrant,
    /// The activation or trigger granted to the source.
    SourceCompanion,
    /// A static ability granted by a resolving continuous effect.
    ContinuousGrantCompanion,
    /// A Rampage declaration grants its companion at the bound ordinal.
    RampageGrant,
    /// A resolving spell or activation grants its companion to a locked target.
    TargetGrant { only_if_absent: bool },
    /// A resolution tests the exact companion before granting it.
    EquivalentTargetGrant,
    /// The companion of an equivalence-guarded grant.
    EquivalentGrantCompanion,
    /// A separately granted ability between other contributions (rule 613.1f).
    IndependentGrant(usize),
    /// The rules-defined Rampage trigger granted by the declaration.
    RampageCompanion,
}

/// A triggered ability that functions in `zones`.
pub(super) fn triggered(
    spec: crate::TriggerSpec,
    zones: Vec<AbilityZone>,
    program: Program,
) -> NodeAbility {
    NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: NodeTrigger {
            spec,
            alternatives: Vec::new(),
            captures: None,
            optional_resolution: false,
            reads_source: false,
            damage_subject: None,
            attacker_is_active: false,
        },
        body: NodeBody::from_program(program),
        zones: Some(zones),
    }))
}

pub(super) fn part(ability: NodeAbility, role: PartRole) -> NodePart {
    NodePart {
        ability,
        role,
        syntax_form: None,
        mechanic_id: None,
        preparation: None,
        condition: None,
        effects: Vec::new(),
        duration: None,
        depth: 0,
    }
}

/// Independent programs for a single printed ability share its text and ordinal.
pub(super) fn printed_parts(parts: Vec<NodePart>) -> NodeAbility {
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "",
        listed: false,
        declaration: None,
        parts,
        catalog: None,
    }))
}

/// The abilities of one printed ability: the parts of a group that only
/// splits it, or else the node itself. A condition applies to each of them.
pub(super) fn printed_abilities(node: NodeAbility) -> Vec<NodeAbility> {
    if let NodeAbility::Group(group) = &node
        && group.kind == GroupKind::Mechanic
        && group.keyword.is_empty()
        && group.declaration.is_none()
        && group.catalog.is_none()
        && group.parts.iter().all(|part| {
            part.role == PartRole::Printed
                && part.condition.is_none()
                && part.preparation.is_none()
                && part.effects.is_empty()
                && part.duration.is_none()
        })
    {
        return group
            .parts
            .iter()
            .map(|part| part.ability.clone())
            .collect();
    }
    vec![node]
}

/// The primary keeps the printed display. A delayed trigger or a
/// face-down ward ability has its own definition and ordinal.
pub(super) fn with_companion(mut ability: NodeAbility, ordinal: usize) -> NodeAbility {
    // A turn observation supplies the source to this deployed registration.
    // Its paired payload, rather than the Oracle text, identifies the contract.
    let pair_keyword = if let NodeAbility::Triggered(event) = &mut ability {
        let pair = event.body.scheduled.as_ref().is_some_and(|part| {
            if let NodeAbility::Triggered(child) = &part.ability {
                part.role == PartRole::Scheduled
                    && vizier_content_magic::combat_pair_keyword::keyword(&child.body.program)
                        .is_some()
            } else {
                false
            }
        });
        if pair {
            event.trigger.spec.subject = crate::TriggerSubject::Source;
        }
        pair
    } else {
        false
    };
    let body = if let NodeAbility::Spell(body) = &mut ability {
        body
    } else if let NodeAbility::Triggered(event) = &mut ability {
        &mut event.body
    } else if let NodeAbility::Activated(activation) = &mut ability {
        &mut activation.body
    } else {
        return ability;
    };
    let grants = std::mem::take(&mut body.continuous_grants);
    if !grants.is_empty() {
        for program in std::iter::once(&mut body.program)
            .chain(body.payment_alternate.iter_mut())
            .chain(body.payment_branches.iter_mut().flat_map(|branches| {
                let (preparation, alternate) = &mut **branches;
                [preparation, alternate]
            }))
        {
            super::perpetual::bind_companions(&mut program.operations, ordinal);
        }
        let mut in_modes = Vec::new();
        for mode in body.modes.iter_mut().flat_map(|modes| &mut modes.modes) {
            super::perpetual::bind_companions(&mut mode.program.operations, ordinal);
            in_modes.extend(mode.continuous.iter_mut());
        }
        for contribution in body.continuous.iter_mut().chain(in_modes) {
            if let Some(place) = crate::compiler_ability_grant::placeholder_index(contribution)
                && let Some(vizier_rules::Operation::ConstInt { value, .. }) =
                    contribution.operations.first_mut()
            {
                *value = i64::from(crate::compiler_ability_grant::grant_ordinal(ordinal, place));
            }
        }
    }
    if body
        .scheduled
        .as_ref()
        .is_some_and(|part| part.role == PartRole::AttachedFight)
    {
        crate::compiler_role_reflexive::link(
            &mut body.program,
            super::attachment::companion_ordinal(ordinal),
        );
    }
    if body
        .scheduled
        .as_ref()
        .is_some_and(|part| part.role == PartRole::Internal)
        && let Some(payment) = &mut body.payment
        && let crate::ResolutionPaymentCostSpec::FixedReflexive { reflexive, .. }
        | crate::ResolutionPaymentCostSpec::PlayerCounters { reflexive, .. }
        | crate::ResolutionPaymentCostSpec::CollectEvidence {
            reflexive: Some(reflexive),
            ..
        } = &mut payment.cost
    {
        reflexive.ordinal = super::attachment::companion_ordinal(ordinal);
    }
    if body
        .scheduled
        .as_ref()
        .is_some_and(|part| part.role == PartRole::ArrivalGrantCompanion)
    {
        let ordinal_register = body.program.operations.iter().find_map(|op| {
            if let vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CounteredObjectRelocation,
                inputs,
                ..
            } = op
                && inputs.len() == 10
            {
                return Some(inputs[4]);
            }
            None
        });
        if let Some(register) = ordinal_register {
            for op in &mut body.program.operations {
                if let vizier_rules::Operation::ConstInt { out, value } = op
                    && *out == register
                {
                    *value = i64::from(super::attachment::companion_ordinal(ordinal));
                }
            }
        }
    }
    if body
        .scheduled
        .as_ref()
        .is_some_and(|part| part.role == PartRole::ContinuousGrantCompanion)
    {
        for contribution in &mut body.continuous {
            if contribution.operations.iter().any(|op| {
                matches!(
                    op,
                    vizier_rules::Operation::EmitContribution {
                        kind: vizier_rules::ContributionKind::GrantAbility,
                        ..
                    }
                )
            }) && let Some(vizier_rules::Operation::ConstInt { value, .. }) =
                contribution.operations.first_mut()
            {
                *value = i64::from(super::attachment::companion_ordinal(ordinal));
            }
        }
    }
    if body
        .scheduled
        .as_ref()
        .is_some_and(|part| part.role == PartRole::ArrivalGrantCompanion)
        && vizier_content_magic::aura_reincarnation::decode(&body.program).is_some()
    {
        body.program = vizier_content_magic::aura_reincarnation::program(
            super::attachment::companion_ordinal(ordinal),
        );
    }
    // The returns of every earthbent land, also of one that a created ability
    // earthbends, are one ability of the card.
    let mut land_return = super::earthbend::companion(body, ordinal);
    let mut inner = body.scheduled.as_mut();
    while let Some(part) = inner {
        let NodeAbility::Triggered(created) = &mut part.ability else {
            break;
        };
        land_return = super::earthbend::companion(&mut created.body, ordinal).or(land_return);
        inner = created.body.scheduled.as_mut();
    }
    let scheduled = body
        .scheduled
        .take()
        .or_else(|| land_return.take())
        .or_else(|| {
            body.keyword_actions.remove("Cloak").then(|| {
                Box::new(part(
                    super::mechanic_cast::face_down_ward(),
                    PartRole::Named("cloak.ward"),
                ))
            })
        });
    if scheduled.is_none() && grants.is_empty() {
        return ability;
    }
    if scheduled
        .as_ref()
        .is_some_and(|program| matches!(program.ability, NodeAbility::Enchant(_)))
        && let Some((cost, _)) = vizier_content_magic::licid::decode_resolution(&body.program)
    {
        body.program = vizier_content_magic::licid::resolution_program(
            cost,
            super::attachment::companion_ordinal(ordinal),
        );
    }
    // What a created ability creates stands after it, in a group of its own.
    let mut created = Vec::new();
    let mut next = scheduled;
    let mut depth = 0;
    while let Some(mut program) = next {
        next = if let NodeAbility::Triggered(trigger) = &mut program.ability {
            trigger.body.scheduled.take()
        } else {
            None
        };
        program.depth = depth;
        if next.as_ref().is_some_and(|later| !later.is_further()) {
            depth += 1;
        }
        created.push(*program);
    }
    let preparation = body.payment_preparation.take();
    // The renderer validates both programs and the delayed return step.
    let delayed_aura = vizier_content_magic::delayed_aura_return::is_primary(&body.program);
    let role = if created
        .first()
        .is_some_and(|program| program.role == PartRole::EquivalentGrantCompanion)
    {
        PartRole::EquivalentTargetGrant
    } else {
        PartRole::Printed
    };
    let mut printed = part(ability, role);
    if pair_keyword {
        printed.syntax_form = Some("trigger.beginning_combat_delayed_keyword");
        printed.mechanic_id = Some("combat.delayed_related_keyword");
    }
    if delayed_aura {
        printed.mechanic_id = Some("trigger.attached_creature_and_aura_return_next_end_step");
    }
    printed.preparation = preparation.map(|program| *program);
    let mut parts = vec![printed];
    parts.extend(grants);
    parts.extend(created);
    parts.extend(land_return.map(|part| *part));
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "",
        listed: false,
        declaration: None,
        parts,
        catalog: None,
    }))
}

/// Put the child of a created trigger into the payloads of one ability.
/// Creations that make the same child, with the same trigger, program and
/// captures, share a payload. A child that differs takes the second one, which
/// the first child keeps as its follow-up, and there is no third. The answer
/// says whether the creation arms the second.
pub(super) fn share(held: &mut Option<Box<NodePart>>, mut part: NodePart) -> Result<bool, ()> {
    let Some(first) = held.as_mut() else {
        *held = Some(Box::new(part));
        return Ok(false);
    };
    if **first == part {
        return Ok(false);
    }
    let (Some(role), Some(other)) = (first.created_role(), second_role(&part)) else {
        return Err(());
    };
    let is_watch = role == vizier_content_magic::CREATED_WATCH_LINK_ROLE
        || role == vizier_content_magic::CREATED_NEXT_LINK_ROLE;
    let childless = matches!(&part.ability,
        NodeAbility::Triggered(trigger) if trigger.body.scheduled.is_none());
    let NodeAbility::Triggered(trigger) = &mut first.ability else {
        return Err(());
    };
    part.role = PartRole::CreatedWatch(other);
    match &trigger.body.scheduled {
        None if is_watch && childless => trigger.body.scheduled = Some(Box::new(part)),
        Some(second) if **second == part => {}
        None | Some(_) => return Err(()),
    }
    Ok(true)
}

/// The role of a created trigger's child as the second payload.
fn second_role(part: &NodePart) -> Option<crate::AbilityLinkRole> {
    let role = part.created_role()?;
    if role == vizier_content_magic::CREATED_WATCH_LINK_ROLE {
        Some(vizier_content_magic::SECOND_CREATED_WATCH_LINK_ROLE)
    } else if role == vizier_content_magic::CREATED_NEXT_LINK_ROLE {
        Some(vizier_content_magic::SECOND_CREATED_NEXT_LINK_ROLE)
    } else {
        None
    }
}

/// A linked resolution must name the step its primary actually schedules.
pub(super) fn scheduled_part(step: crate::TriggerStep, program: Program) -> NodePart {
    let mut spec = trigger::spec(
        crate::TriggerEventKind::StepOrPhase,
        crate::TriggerSubject::Any,
    );
    spec.step = Some(step);
    let later = triggered(spec, vec![AbilityZone::Battlefield], program);
    part(later, PartRole::Scheduled)
}
