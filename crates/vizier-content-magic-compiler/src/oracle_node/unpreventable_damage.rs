//! "Damage can't be prevented" as a static ability (rule 615.12). Without
//! sources the rule is about all damage. With sources, each permanent that the
//! set names has the rule about the damage that it deals.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::PermanentType;
use vizier_rules::{Operation, ProgramKind, ProhibitedAct};

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::emit::Emitter;
use super::super::{NodeAbility, NodeStatic, library_access};
use super::{Affected, lower_affected, selected_contribution, source_contribution};

pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    sources: Option<&ir::ObjectSet>,
    combat_only: bool,
    host: Option<PermanentType>,
) -> Lowered<NodeAbility> {
    let mut emitter = Emitter::default();
    emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::DamageUnpreventable {
            combat_only,
            of_recipient: sources.is_some(),
        },
        predicate: None,
        inputs: Vec::new(),
    });
    let program = emitter.finish(ProgramKind::ContinuousContribution);
    let Some(sources) = sources else {
        return Ok(library_access::restriction(program));
    };
    let subjects = ir::EffectSubjects::Objects(sources.clone());
    let node: NodeStatic = match lower_affected(lowering, &subjects, host, &[])? {
        Affected::Source => source_contribution(program, Vec::new(), false),
        Affected::Selector(selector) => {
            selected_contribution(*selector, program, Vec::new(), false)
        }
        Affected::SourceSpell
        | Affected::CastSpell(_)
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("unpreventable damage of these sources"),
            ));
        }
    };
    Ok(NodeAbility::Static(node))
}
