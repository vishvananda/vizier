//! Backup grants only the printed non-backup abilities below its own
//! declaration, and only to another target (rule 702.165).
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility, NodeBody, NodeTriggered};
use super::group::{GroupKind, NodeGroup, NodePart};
use super::{NodeDeclaration, NodeKeyword, keyword, trigger};
use crate::{AbilityZone, PermanentType, TargetSpecPredicate, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::ir;

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    amount: i64,
    abilities: &[ir::Ability],
) -> Lowered<NodeAbility> {
    if amount < 0 {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("nonnegative Backup amount"),
        ));
    }
    let mut body = NodeBody::from_program(vizier_content_magic::backup::resolution_program(
        amount,
        !abilities.is_empty(),
    ));
    body.targets.push(crate::ability_spec::one(
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
    ));
    let declarations = lowering.each("abilities", abilities, |lowering, child| {
        declared(lowering, child, &mut body)
    })?;
    let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    spec.to_zone = Some(AbilityZone::Battlefield);
    let entry = NodeAbility::Triggered(Box::new(NodeTriggered {
        trigger: trigger::NodeTrigger::single(spec, true),
        condition: None,
        body,
        zones: None,
    }));
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Keyword,
        keyword: "Backup",
        listed: true,
        declaration: Some(NodeDeclaration::Backup {
            amount,
            abilities: declarations,
        }),
        parts: vec![NodePart::new(entry, "keyword.backup", "keyword.backup")],
        catalog: None,
    })))
}

/// Plain keywords have no independent ability ordinal. For every other
/// declaration the face must bind the exact lowered ability it prints.
fn declared(
    lowering: &mut Lowering,
    child: &ir::Ability,
    body: &mut NodeBody,
) -> Lowered<NodeAbility> {
    if let ir::Ability::WithPresentation { ability, .. } = child {
        return lowering.field("ability", |lowering| declared(lowering, ability, body));
    }
    if let ir::Ability::Keyword(word) = child {
        let keyword = keyword::marker(lowering, word)?;
        body.keywords.push(keyword);
        body.continuous.push(
            crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                keyword,
                vizier_content_magic::backup::target_capture(),
            ),
        );
        return Ok(NodeAbility::Keyword(NodeKeyword {
            name: keyword.oracle_name(),
        }));
    }
    let lowered = frame::lower_ability(lowering, child)?;
    if matches!(&lowered, NodeAbility::Activated(a) if a.keyword.is_none() && !a.equip)
        // A scheduled payload is linked to the printed trigger. Grant
        // just that trigger's ordinal, retaining its own link (603.7).
        || matches!(&lowered, NodeAbility::Triggered(t)
            if t.body.scheduled.as_ref().is_none_or(|part| {
                    // Each event of a trigger links its own payload, which
                    // one ordinal cannot name.
                    t.trigger.alternatives.is_empty()
                        && part.role == super::group::PartRole::Scheduled
                        && matches!(&part.ability, NodeAbility::Triggered(child)
                            if child.body.scheduled.is_none())
                }))
        || matches!(&lowered, NodeAbility::Static(s) if s.grant.is_none() && s.zones.is_none())
    {
        return Ok(lowered);
    }
    Err(lowering.refuse(
        "Ability",
        child,
        NodeCapability::Engine("Backup grant of an ability with a companion"),
    ))
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::CompilePath;
    use crate::{GrantedKeyword, ReminderPolicy, RulesTextRenderer};

    #[test]
    fn each_instance_grants_only_the_abilities_printed_below_it() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let text = "Haste\nBackup 2\nFlying\nBackup 1\nLifelink\n{T}: Draw a card.\nWhen this creature enters, draw a card.";
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000c165", "name":"Backup Team",
            "layout":"normal","type_line":"Creature","mana_cost":"{3}{W}",
            "power":"2","toughness":"3","oracle_text":text,
            "keywords":["Haste","Backup","Flying","Lifelink"],
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let [first, second, activated, triggered] = card.abilities.as_slice() else {
            panic!("four abilities")
        };
        assert_eq!((activated.ordinal, triggered.ordinal), (5, 6));
        for (ability, amount, expected) in [
            (
                first,
                2,
                vec![GrantedKeyword::Flying, GrantedKeyword::Lifelink],
            ),
            (second, 1, vec![GrantedKeyword::Lifelink]),
        ] {
            assert!(ability.spec.effects.is_empty());
            assert_eq!(
                vizier_content_magic::backup::decode_resolution(&ability.program),
                Some((amount, true))
            );
            assert_eq!(ability.keywords, expected);
            assert_eq!(ability.continuous_programs.len(), expected.len() + 2);
            for (grant, ordinal) in ability.continuous_programs[expected.len()..]
                .iter()
                .zip([5, 6])
            {
                assert_eq!(
                    grant,
                    &crate::compiler_ability_grant::independent_contribution(ordinal)
                );
            }
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}
