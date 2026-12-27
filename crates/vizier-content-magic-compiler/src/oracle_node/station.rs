//! CR 702.184, 721. The activated ability is always present. Each
//! station symbol independently gates the contributions in its striation.

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{NodeAbility, NodeActivated, NodeBody};
use super::group::{self, GroupKind, NodeGroup, NodePart, PartRole};
use super::{activation, cost, leveler, mechanic, static_ability};
use crate::{CounterKind, EffectCondition, GrantedKeyword};
use oracle_ir_grammar::model::ir;
use vizier_rules::ContributionKind;

/// Identify the layout marker in a parsed face before attributing text.
pub(crate) fn is_declaration(mut ability: &ir::Ability) -> bool {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    matches!(
        ability,
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Station,
            cost: None,
            amount: None,
            filter: None,
        }
    )
}

pub(super) fn declaration(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: mechanic::Parameters<'_>,
) -> Lowered<NodeAbility> {
    if !parameters.is_empty() {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("station parameter"),
        ));
    }
    let mut activation = activation::empty();
    activation.mana_cost = Some(crate::ManaCostExpr {
        symbols: Vec::new(),
    });
    activation.timing = crate::ActivationTiming::Sorcery;
    activation
        .additional_costs
        .push(cost::tap_another_creature());
    // The cost object is an identity. Its power is read at resolution
    // (CR 608.2h), with negative power contributing zero counters.
    let program = crate::compiler_station_counters::lower(CounterKind::Charge);
    let mut part = group::part(
        NodeAbility::Activated(NodeActivated {
            activation,
            body: NodeBody::from_program(program),
            mana_ability: false,
            keyword: None,
            equip: false,
        }),
        PartRole::Printed,
    );
    part.syntax_form = Some("keyword.station");
    part.mechanic_id = Some("keyword.station");
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Station,
        keyword: "Station",
        listed: false,
        parts: vec![part],
        declaration: None,
        catalog: None,
    })))
}

pub(super) fn symbol(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    stages: &[ir::CounterStage],
) -> Lowered<NodeAbility> {
    let [stage] = stages else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("one station symbol"),
        ));
    };
    let Ok(minimum) = u32::try_from(stage.minimum) else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("station threshold"),
        ));
    };
    let stats = stage.power_toughness;
    if stage.maximum.is_some()
        || stage.animates != stats.is_some()
        || (stats.is_none() && stage.abilities.is_empty())
    {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Slot("station striation"),
        ));
    }
    let mut parts = Vec::new();
    if let Some((power, toughness)) = stats {
        let program = crate::compiler_effects::constant_contribution_program(
            vec![i64::from(power), i64::from(toughness), -1],
            ContributionKind::Animate,
        );
        let node = static_ability::source_contribution(program, Vec::new(), false);
        parts.push(gated(node, minimum, "station.creature"));
    }
    // A symbol with power and toughness makes the source a creature at its
    // threshold (rule 721.2b), so a change in it can read the source as one.
    let had_power = lowering.source_has_power;
    lowering.source_has_power |= stats.is_some();
    let children = lowering.field("stages", |lowering| {
        lowering.at(super::PathStep::Index(0), |lowering| {
            lowering.each("abilities", &stage.abilities, stage_child)
        })
    });
    lowering.source_has_power = had_power;
    let children = children?;
    let mut flags = Vec::new();
    for child in children {
        match child {
            leveler::Child::Keyword(word) => flags.push(word),
            leveler::Child::Ability(node) => {
                flush_keywords(&mut parts, minimum, &mut flags);
                if let NodeAbility::Static(contribution) = node.as_ref()
                    && contribution.contribution.is_some()
                {
                    parts.push(gated(contribution.clone(), minimum, "station.static"));
                } else {
                    let mut axis = static_ability::source_contribution(
                        super::attachment::grant_program(0),
                        Vec::new(),
                        false,
                    );
                    // A grant printed in a striation retains its recipients.
                    // Gate the granting contribution, never the activation.
                    let companion = if let NodeAbility::Static(rule) = node.as_ref()
                        && let Some(grant) = &rule.grant
                    {
                        axis.contribution
                            .as_mut()
                            .expect("grant contribution")
                            .selector = grant.selector.clone();
                        grant.granted.ability.clone()
                    } else {
                        *node
                    };
                    let mut grant = gated(axis, minimum, "station.grant");
                    grant.role = PartRole::SourceGrant;
                    parts.push(grant);
                    parts.push(group::part(companion, PartRole::SourceCompanion));
                }
            }
        }
    }
    flush_keywords(&mut parts, minimum, &mut flags);
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::StationSymbol { minimum, stats },
        keyword: "",
        listed: false,
        parts,
        declaration: None,
        catalog: None,
    })))
}

/// Preserve the child's ordinary recipient selector. A second guard needs
/// a conjunction, and a separately granted ability needs its own binding.
fn stage_child(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<leveler::Child> {
    let mut child = leveler::child(lowering, ability)?;
    if let leveler::Child::Ability(node) = &mut child {
        let supported = match node.as_mut() {
            NodeAbility::Static(node) => {
                node.zones.is_none()
                    && node.effects.is_empty()
                    && match (&node.contribution, &node.grant) {
                        (Some(axis), None) => axis.condition.is_none(),
                        (Some(_), Some(_)) => false,
                        (None, Some(grant)) => {
                            grant.preceding.is_empty()
                                // The stage gate takes the place of no
                                // other condition.
                                && grant.condition.is_none()
                                && grant.granted.needs_quotation()
                                && matches!(&grant.granted.ability, NodeAbility::Activated(activation)
                                if activation.activation.zones.is_none() && activation.body.scheduled.is_none())
                        }
                        // A player permission belongs to the granted
                        // ability. The threshold gates its source grant.
                        (None, None) => {
                            matches!(
                                vizier_content_magic::decode_static_land_play_permission(
                                    &node.program
                                ),
                                Ok(vizier_content_magic::StaticLandPlayPermission::Additional(
                                    _
                                ))
                            ) || vizier_content_magic::decode_static_play_permissions(&node.program)
                                .is_some()
                        }
                    }
            }
            NodeAbility::Activated(node) => {
                node.activation.zones.is_none() && node.body.scheduled.is_none()
            }
            NodeAbility::Triggered(node) => {
                // The source is declared as an attacker by its controller
                // (508.1a). Keep the scope explicit on the granted trigger.
                if node.trigger.spec.event == crate::TriggerEventKind::AttackersDeclared
                    && node.trigger.spec.subject == crate::TriggerSubject::Source
                {
                    node.trigger.spec.controller_scope =
                        crate::TriggerControllerScope::SourceController;
                }
                node.zones.is_none()
                    && node.trigger.alternatives.is_empty()
                    && node.body.scheduled.is_none()
            }
            NodeAbility::Spell(_)
            | NodeAbility::Enchant(_)
            | NodeAbility::Keyword(_)
            | NodeAbility::Group(_)
            | NodeAbility::DeckRule(_)
            | NodeAbility::Prototype
            | NodeAbility::Replacement(_) => false,
        };
        if !supported {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("a Station ability that no charge threshold can hold"),
            ));
        }
    }
    Ok(child)
}

fn flush_keywords(parts: &mut Vec<NodePart>, minimum: u32, flags: &mut Vec<GrantedKeyword>) {
    if !flags.is_empty() {
        let node = static_ability::level_contribution(None, std::mem::take(flags));
        parts.push(gated(node, minimum, "station.abilities"));
    }
}

fn gated(mut node: super::NodeStatic, count: u32, syntax: &'static str) -> NodePart {
    let contribution = node.contribution.as_mut().expect("source contribution");
    contribution.condition = Some(EffectCondition::SourceCounterCountAtLeast {
        counter: CounterKind::Charge,
        count,
    });
    let mut part = group::part(NodeAbility::Static(node), PartRole::Printed);
    part.syntax_form = Some(syntax);
    part
}

/// The mill program reads one player. The trigger's capture is what
/// distinguishes the defender from the controller, including after load.
pub(super) fn bind_companion_renderer(ability: &mut crate::CompiledAbility) {
    if let Some(trigger) = &ability.spec.trigger
        && trigger.event == crate::TriggerEventKind::AttackersDeclared
        && trigger.subject == crate::TriggerSubject::Source
        && !ability.trigger_optional
        && ability.condition_program.is_none()
        && matches!(
            ability.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::DefendingPlayer])
        )
        && matches!(
            vizier_content_magic::decode_entry_mill(&ability.program),
            Ok((_, false))
        )
    {
        "trigger.source_attacks_defending_player_mill".clone_into(&mut ability.mechanic_id);
        ability.display = None;
    }
}

/// The granting symbol owns the threshold. Only the words after it
/// belong to the companion. Continuation lines have no symbol.
pub(super) fn companion_display(display: &mut crate::SourceDisplay) {
    if let Some(crate::SourceToken::Fixed(vizier_content_magic::RulesTextToken::Text(text))) =
        display.tokens.first_mut()
        && let Some((_, body)) = crate::compiler_station::symbol(text)
    {
        if body.is_empty() {
            display.tokens.remove(0);
        } else {
            *text = body.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::CompilePath;
    use crate::{CounterKind, EffectCondition, GrantedKeyword};

    #[test]
    fn station_is_intrinsic_and_only_the_threshold_grants_stats_and_keywords() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let mut source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000184", "name":"Generic Station",
            "layout":"normal", "type_line":"Artifact — Spacecraft", "mana_cost":"{2}",
            "oracle_text":"Station\n3+ | Flying, haste", "power":"4", "toughness":"5",
            "keywords":["Station","Flying","Haste"],
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert!(card.card.faces[0].power.is_none());
        assert!(card.card.faces[0].toughness.is_none());
        assert!(card.card.keywords.is_empty());
        let [station, animation, grants] = card.abilities.as_slice() else {
            panic!("expected station and two contributions");
        };
        assert!(station.static_condition.is_none());
        assert!(
            card.abilities
                .iter()
                .all(|ability| ability.spec.effects.is_empty())
        );
        assert_eq!(
            grants.keywords.as_slice(),
            &[GrantedKeyword::Flying, GrantedKeyword::Haste]
        );
        for stage in [animation, grants] {
            assert_eq!(
                stage.static_condition,
                Some(EffectCondition::SourceCounterCountAtLeast {
                    counter: CounterKind::Charge,
                    count: 3,
                })
            );
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Station\n3+ | Flying, haste"
        );
        source.type_line = Some("Land — Forest".into());
        assert!(compiler.compile(&source, &rules).is_err());
    }

    #[test]
    fn station_binds_each_granted_ability_to_its_own_printed_line() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        for (text, threshold, line) in [
            ("Station\n2+ | {T}: Draw a card.\n8+ | Flying", 2, 1),
            (
                "Station\n3+ | Flying\n{1}{R}: This Spacecraft gets +2/+0 until end of turn.",
                3,
                2,
            ),
            (
                "Station\n3+ | Flying\nWhenever this Spacecraft attacks, draw a card.",
                3,
                2,
            ),
        ] {
            // A face with two thresholds needs an explicit animation box.
            let animation = if line == 1 { 8 } else { 3 };
            let printed = text.replacen("Station", &format!("Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery. It's an artifact creature at {animation}+.)"), 1);
            let source: crate::CardSource = serde_json::from_value(serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-000000000185", "name":"Generic Striation",
                "layout":"normal", "type_line":"Artifact — Spacecraft", "mana_cost":"{2}",
                "oracle_text":printed, "power":"4", "toughness":"5", "keywords":["Station","Flying"],
            }))
            .unwrap();
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{text}: {:?}",
                result.as_ref().err()
            );
            let card = result.unwrap();
            let grant = card
                .abilities
                .iter()
                .find(|a| a.syntax_form == "station.grant")
                .unwrap();
            assert_eq!(grant.ordinal, line);
            assert_eq!(
                grant.static_condition,
                Some(EffectCondition::SourceCounterCountAtLeast {
                    counter: CounterKind::Charge,
                    count: threshold,
                })
            );
            let companion = card.abilities.iter().find(|a| !a.intrinsic).unwrap();
            assert_eq!(companion.ordinal, u32::MAX - line);
            assert!(companion.static_condition.is_none());
            assert!(card.abilities.iter().all(|a| a.spec.effects.is_empty()));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}
