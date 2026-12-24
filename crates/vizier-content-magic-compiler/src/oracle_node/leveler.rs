//! Owner of counter stages (CR 711, 721 and 702.87). Level counters select a band of printed abilities.
//! The counter change, base values, keyword grants and nested abilities
//! use the same IR as their ordinary counterparts.

use super::bindings::{Bindings, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility, NodeActivated, NodeBody};
use super::group::{self, GroupKind, NodeGroup, NodePart, PartRole};
use super::{activation, keyword, operation, static_ability, vocabulary};
use crate::gather::Gather as _;
use oracle_ir::counter::CounterKind as OracleCounter;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, CounterKind, ProgramKind, ProposalKind};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    counter: &OracleCounter,
    level_up: Option<&ir::Cost>,
    stages: &[ir::CounterStage],
) -> Lowered<NodeAbility> {
    let kind = lowering.field("counter", |lowering| {
        vocabulary::counter_kind(lowering, counter)
    })?;
    let Some(cost) = level_up else {
        if kind == CounterKind::Charge {
            return super::station::symbol(lowering, ability, stages);
        }
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("counter stages without level up"),
        ));
    };
    if kind != CounterKind::Level || stages.is_empty() {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("level counter stages"),
        ));
    }
    let activation = lowering.field("level_up", |lowering| level_activation(lowering, cost))?;
    let mut previous = None;
    let levels = lowering.each("stages", stages, |lowering, stage| {
        let Some((minimum, maximum, stats)) = range(stage) else {
            return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("level symbol")));
        };
        if previous.is_some_and(|last: Option<u32>| last.is_none_or(|end| end >= minimum)) {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Slot("overlapping level bands"),
            ));
        }
        previous = Some(maximum);
        let role = PartRole::LevelBand {
            minimum,
            maximum,
            stats: None,
        };
        let mut parts = vec![group::part(
            NodeAbility::Static(static_ability::level_contribution(Some(stats), Vec::new())),
            PartRole::LevelBand {
                minimum,
                maximum,
                stats: Some(stats),
            },
        )];
        let abilities = lowering.each("abilities", &stage.abilities, level_child)?;
        let mut flags = Vec::new();
        for child in abilities {
            let child = match child {
                LevelChild::Child(child) => child,
                LevelChild::Protection(granted) => {
                    flush(&mut parts, role, &mut flags);
                    parts.extend(granted.into_iter().map(|mut part| {
                        part.role = role;
                        part
                    }));
                    continue;
                }
            };
            match child {
                Child::Keyword(flag) => flags.push(flag),
                Child::Ability(node) => {
                    flush(&mut parts, role, &mut flags);
                    parts.push(group::part(*node, role));
                }
            }
        }
        flush(&mut parts, role, &mut flags);
        Ok(parts)
    })?;
    let mut first = group::part(activation, PartRole::Printed);
    first.syntax_form = Some("keyword.level_up");
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Leveler,
        keyword: "",
        listed: false,
        parts: std::iter::once(first)
            .chain(levels.into_iter().flatten())
            .gather(),
        declaration: None,
        catalog: None,
    })))
}

type Band = (u32, Option<u32>, (i32, i32));

fn range(stage: &ir::CounterStage) -> Option<Band> {
    if stage.animates {
        return None;
    }
    let minimum = u32::try_from(stage.minimum).ok()?;
    let maximum = stage.maximum.map(u32::try_from).transpose().ok()?;
    if maximum.is_some_and(|max| max < minimum) {
        return None;
    }
    Some((minimum, maximum, stage.power_toughness?))
}

pub(super) enum Child {
    Keyword(crate::GrantedKeyword),
    Ability(Box<NodeAbility>),
}

// A level band's catalog role does not yet bind a grant and its companion
// separately. Keep that restriction while station consumes grant-only nodes.
fn level_child(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<LevelChild> {
    if let Some(quality) = protection(ability) {
        // A band's protection is a contribution of the source, as each other
        // change of the band is (rules 702.16a and 702.87a).
        return lowering.field("Keyword", |lowering| {
            lowering.field("Protection", |lowering| {
                keyword::protection(
                    lowering,
                    quality,
                    Some(&static_ability::source_selector(Vec::new())),
                )
                .map(LevelChild::Protection)
            })
        });
    }
    let child = child(lowering, ability)?;
    if matches!(&child, Child::Ability(node)
        if matches!(node.as_ref(), NodeAbility::Static(static_ability) if static_ability.grant.is_some()))
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("level band that grants an ability"),
        ));
    }
    Ok(LevelChild::Child(child))
}

/// One ability of a level band.
enum LevelChild {
    Child(Child),
    Protection(Vec<NodePart>),
}

fn protection(ability: &ir::Ability) -> Option<&ir::Protection> {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return protection(ability);
    }
    let ir::Ability::Keyword(printed) = ability else {
        return None;
    };
    let mut keyword: &ir::Keyword = printed;
    while let ir::Keyword::WithReminder { keyword: inner, .. } = keyword {
        keyword = inner;
    }
    if let ir::Keyword::Protection(quality) = keyword {
        Some(quality.as_ref())
    } else {
        None
    }
}

pub(super) fn child(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<Child> {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return lowering.field("ability", |lowering| child(lowering, ability));
    }
    if let ir::Ability::Keyword(printed) = ability {
        return lowering.field("Keyword", |lowering| {
            keyword::marker(lowering, printed).map(Child::Keyword)
        });
    }
    let node = frame::lower_ability(lowering, ability)?;
    if matches!(&node,NodeAbility::Activated(activated) if activated.keyword.is_none() && !activated.equip)
        || matches!(&node, NodeAbility::Triggered(_))
        || matches!(&node, NodeAbility::Static(ability)
            if ability.grant.is_none()
                || (ability.contribution.is_none()
                    && ability.effects.is_empty()
                    && matches!(ability.program.operations.as_slice(), [vizier_rules::Operation::Return])))
    {
        Ok(Child::Ability(Box::new(node)))
    } else {
        Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("counter stage ability"),
        ))
    }
}

fn flush(parts: &mut Vec<NodePart>, role: PartRole, flags: &mut Vec<crate::GrantedKeyword>) {
    if !flags.is_empty() {
        let node = static_ability::level_contribution(None, std::mem::take(flags));
        parts.push(group::part(NodeAbility::Static(node), role));
    }
}

fn level_activation(lowering: &mut Lowering, cost: &ir::Cost) -> Lowered<NodeAbility> {
    if !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols)] if !symbols.is_empty()) {
        return Err(lowering.refuse("Cost", cost, NodeCapability::Slot("level up mana cost")));
    }
    let mut activation = activation::lower_cost(lowering, cost)?;
    activation.timing = crate::ActivationTiming::Sorcery;
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let source = scope.source().expect("level up binds its source");
    let counter = scope.emitter.constant(CounterKind::Level.runtime_tag());
    let amount = scope.emitter.constant(1);
    operation::propose(
        &mut scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[source, counter, amount],
    );
    Ok(NodeAbility::Activated(NodeActivated {
        activation,
        body: NodeBody::from_program(scope.emitter.finish(ProgramKind::Resolution)),
        mana_ability: false,
        keyword: None,
        equip: false,
    }))
}

#[cfg(test)]
mod tests {
    use super::{Child, Lowering, NodeAbility, child, level_child};
    use oracle_ir_grammar::model::ir;

    fn artifact_mana_grant() -> ir::Ability {
        serde_json::from_value(serde_json::json!({
            "kind":"Static", "args":{
                "kind":"Ordinary",
                "affected":{"Objects":{"kind":"Zone","args":{
                    "filter":{"kind":"CardType","args":"Artifact"},
                    "kind":"Permanent","scope":{"Shared":"Battlefield"}
                }}},
                "changes":[{"kind":"GrantAbility","args":{"kind":"Activated","args":{
                    "announcement":{"modes":null,"targets":[]},
                    "body":{"instructions":[{"kind":"Effect","args":{
                        "operation":{"kind":"AddMana","args":{
                            "mana":{"Amount":{"amount":{"kind":"Constant","args":1},"color":"Green"}},
                            "players":{"kind":"One","args":{"kind":"AbilityController"}},"restriction":null
                        }},"result":u32::MAX
                    }}]},
                    "cost":{"parts":["TapSymbol"]},
                    "limits":{"activators":null,"condition":null,"keyword":null,"modifiers":[],"once":false,"once_each_turn":false,"sorcery":false},
                    "origin":"Ordinary"
                }}}]
            }
        })).unwrap()
    }

    #[test]
    fn stage_child_preserves_the_recipient_and_granted_mana_ability() {
        let ability = artifact_mana_grant();
        let Child::Ability(node) = child(&mut Lowering::default(), &ability).unwrap() else {
            panic!("expected static grant");
        };
        let NodeAbility::Static(node) = *node else {
            panic!("expected static grant");
        };
        let grant = node.grant.unwrap();
        assert_eq!(
            grant.selector.permanent_types,
            [crate::PermanentType::Artifact]
        );
        assert_eq!(
            grant.selector.object_relation,
            crate::StaticObjectRelation::Any
        );
        assert!(matches!(
            grant.granted.ability,
            NodeAbility::Activated(activation) if activation.mana_ability
        ));
        assert!(level_child(&mut Lowering::default(), &ability).is_err());
    }

    #[test]
    fn stage_child_refuses_a_grant_mixed_with_another_change() {
        let mut ability = artifact_mana_grant();
        let ir::Ability::Static { changes, .. } = &mut ability else {
            panic!("expected static ability");
        };
        changes.push(ir::Change::Pump {
            power: ir::Expr::Constant(1),
            toughness: ir::Expr::Constant(1),
        });
        assert!(child(&mut Lowering::default(), &ability).is_err());
    }
}
