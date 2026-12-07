//! Printed keyword flags and presentation bindings from the Oracle Grammar AST.

use std::borrow::Cow;

use oracle_ir_grammar::model::{ir, mtg_types::SubType};

use super::super::frame_syntax;
use super::lowering;
use crate::{
    CompiledAbility, EffectSpec, FrameSyntax, FrameSyntaxSubject, GrantedKeyword,
    LandwalkLandQuality, Layout, NormalizedCard,
};

type KeywordOrigin = (usize, FrameSyntax);
type BindingError = (usize, &'static str);

enum PrintedKeyword<'a> {
    Flag(FrameSyntax),
    Program(Cow<'a, str>),
}

pub(super) fn bind(
    face: usize,
    clauses: Option<&[(usize, &str)]>,
    abilities: &[ir::Ability],
    spell_cost_bodies: &[bool],
    shared_printed_nodes: &mut [bool],
    extra_clauses_before: impl Fn(usize) -> usize,
) -> Result<Vec<KeywordOrigin>, BindingError> {
    let flags = abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| Some((index, printed_name(ability)?)))
        .collect::<Vec<_>>();
    let Some((first, _)) = flags.first() else {
        return Ok(Vec::new());
    };
    let clauses = clauses.ok_or((*first, "cannot locate printed Oracle keyword"))?;
    let names = flags
        .iter()
        .map(|(_, name)| (*name).to_owned())
        .collect::<Vec<_>>();
    let programs = abilities
        .iter()
        .map(lowering::compound_keyword_text)
        .collect::<Vec<_>>();
    let mut pending = flags.as_slice();
    let mut origins = Vec::with_capacity(flags.len());
    for (clause_index, &(start, clause)) in clauses.iter().enumerate() {
        let Some(&(first, _)) = pending.first() else {
            break;
        };
        let Some(parts) = printed_keywords(clause, &names, &programs, (face, clause_index, start))
        else {
            continue;
        };
        let Some(first_flag) = parts
            .iter()
            .position(|part| matches!(part, PrintedKeyword::Flag(_)))
        else {
            continue;
        };
        let disagreement = (first, "printed keyword list disagrees with the Oracle AST");
        let node_start = first.checked_sub(first_flag).ok_or(disagreement)?;
        let node_end = node_start + parts.len();
        let nodes = abilities.get(node_start..node_end).ok_or(disagreement)?;
        let preceding_shared = shared_printed_nodes[..node_start]
            .iter()
            .zip(&spell_cost_bodies[..node_start])
            .filter(|(shared, cost)| **shared || **cost)
            .count();
        if node_start + extra_clauses_before(node_start) != clause_index + preceding_shared
            || !nodes.iter().zip(&programs[node_start..node_end]).zip(&parts).all(
                |((node, text), part)| match part {
                    PrintedKeyword::Flag(origin) => matches!(
                        &origin.value().subject,
                        FrameSyntaxSubject::Keyword(name) if printed_name(node) == Some(name.as_str())
                    ),
                    PrintedKeyword::Program(fragment) => text
                        .as_deref()
                        .is_some_and(|text| matches_keyword_text(fragment, text)),
                },
            )
        {
            return Err(disagreement);
        }
        for (offset, part) in parts.into_iter().enumerate() {
            if let PrintedKeyword::Flag(origin) = part {
                origins.push((node_start + offset, origin));
            }
        }
        shared_printed_nodes[node_start + 1..node_end].fill(true);
        pending = &pending[pending.partition_point(|(index, _)| *index < node_end)..];
    }
    if let Some(&(index, _)) = pending.first() {
        return Err((index, "cannot bind the printed Oracle keyword"));
    }
    Ok(origins)
}

fn printed_keywords<'a>(
    clause: &'a str,
    names: &[String],
    programs: &[Option<String>],
    position: (usize, usize, usize),
) -> Option<Vec<PrintedKeyword<'a>>> {
    use crate::compiler_keywords::registered_keyword_flags;

    if let Some(registered) = registered_keyword_flags(clause, names) {
        return Some(
            frame_syntax::keyword_flags(registered, clause, position)
                .into_iter()
                .map(PrintedKeyword::Flag)
                .collect(),
        );
    }
    if !clause.contains([',', ';']) {
        return None;
    }
    // Use the source clause to bind its presentation. Every program and
    // intrinsic flag is checked against the ordered typed nodes in bind.
    let mut parts = Vec::new();
    for part in clause.split([',', ';']).map(str::trim) {
        if let Some(registered) = registered_keyword_flags(part, names) {
            parts.extend(
                frame_syntax::keyword_flags(registered, clause, position)
                    .into_iter()
                    .map(PrintedKeyword::Flag),
            );
        } else {
            for fragment in protection_fragments(part) {
                if !programs
                    .iter()
                    .flatten()
                    .any(|text| matches_keyword_text(&fragment, text))
                {
                    return None;
                }
                parts.push(PrintedKeyword::Program(fragment));
            }
        }
    }
    Some(parts)
}

fn matches_keyword_text(fragment: &str, text: &str) -> bool {
    fragment
        .strip_suffix('.')
        .unwrap_or(fragment)
        .eq_ignore_ascii_case(text)
}

fn protection_fragments(part: &str) -> impl Iterator<Item = Cow<'_, str>> {
    let limit = if part.starts_with("Protection from ") || part.starts_with("protection from ") {
        usize::MAX
    } else {
        1
    };
    part.splitn(limit, " and from ")
        .enumerate()
        .map(|(index, quality)| {
            if index == 0 {
                Cow::Borrowed(quality)
            } else {
                Cow::Owned(format!("protection from {quality}"))
            }
        })
}

pub(super) fn shared_printed_nodes(
    clauses: &[(usize, &str)],
    abilities: &[ir::Ability],
) -> Vec<bool> {
    let mut shared = vec![false; abilities.len()];
    let keywords = abilities
        .iter()
        .map(lowering::compound_keyword_text)
        .collect::<Vec<_>>();
    for &(_, clause) in clauses {
        if clause.starts_with("This ")
            && clause.ends_with(" enters tapped and doesn't untap during your untap step.")
        {
            let mut matching = abilities.windows(2).enumerate().filter(|(_, nodes)| {
                lowering::static_rules::source_entry_and_untap(&nodes[0], &nodes[1])
            });
            if let Some((start, _)) = matching.next()
                && matching.next().is_none()
            {
                shared[start + 1] = true;
            }
            continue;
        }
        if !clause.contains([',', ';']) && !clause.contains(" and from ") {
            continue;
        }
        let fragments = clause
            .split([',', ';'])
            .flat_map(|part| protection_fragments(part.trim()))
            .collect::<Vec<_>>();
        if fragments.len() < 2 {
            continue;
        }
        // Match every semantic node before sharing a printed ordinal. Distinct
        // clauses that could both explain a run keep independent ordinals.
        let mut matching = keywords
            .windows(fragments.len())
            .enumerate()
            .filter(|(_, nodes)| {
                nodes.iter().zip(&fragments).all(|(text, fragment)| {
                    text.as_deref()
                        .is_some_and(|text| matches_keyword_text(fragment, text))
                })
            });
        if let Some((start, _)) = matching.next()
            && matching.next().is_none()
        {
            shared[start + 1..start + fragments.len()].fill(true);
        }
    }
    shared
}

pub(super) fn finish(
    card: &mut NormalizedCard,
    origins: &[FrameSyntax],
    faces: &[super::input::AstFace],
    abilities: &[CompiledAbility],
    kicker_costs: &[Option<crate::KickerCost<crate::ManaCostExpr>>],
) -> Result<(), &'static str> {
    let flags = origins.iter().filter_map(|origin| {
        let source = origin.value();
        if let FrameSyntaxSubject::Keyword(name) = &source.subject {
            Some((source.face_index, name.as_str()))
        } else {
            None
        }
    });
    let fuse_faces = flags
        .clone()
        .filter_map(|(face, name)| (name == "Fuse").then_some(face))
        .collect::<Vec<_>>();
    let fuse_hint = card.keywords.iter().any(|keyword| keyword == "Fuse");
    match (card.layout, fuse_faces.as_slice(), fuse_hint) {
        (_, [], false) | (Layout::Split, [0, 1], _) => {}
        _ => return Err("Fuse requires a declaration on each split face"),
    }
    if flags.clone().any(|(face, name)| {
        name == "Aftermath"
            && (card.layout != Layout::Split
                || !card.faces[face]
                    .type_line
                    .card_types
                    .iter()
                    .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery")))
    }) {
        return Err("Aftermath requires a split spell face");
    }
    let day_faces = flags
        .clone()
        .filter_map(|(face, name)| (name == "Daybound").then_some(face))
        .collect::<Vec<_>>();
    let night_faces = flags
        .clone()
        .filter_map(|(face, name)| (name == "Nightbound").then_some(face))
        .collect::<Vec<_>>();
    match (card.layout, day_faces.as_slice(), night_faces.as_slice()) {
        (_, [], [])
        | (Layout::Transform, [0], [1])
        // Single-faced sources can establish the designation in a scenario.
        | (Layout::Normal, [0], [] | [0])
        | (Layout::Normal, [], [0]) => {}
        _ => return Err("Daybound and Nightbound require paired transform faces"),
    }
    let disturb = card
        .faces
        .first()
        .is_some_and(|face| face.disturb_cost.is_some());
    if disturb && card.layout != Layout::Transform {
        return Err("Disturb requires the front face of a transforming double-faced card");
    }
    if card
        .faces
        .first()
        .is_some_and(|face| face.converted_cast_cost.is_some())
        && (card.layout != Layout::Transform || card.faces.len() != 2)
    {
        return Err(
            "More Than Meets the Eye requires the front face of a transforming double-faced card",
        );
    }
    let intrinsic_transform =
        card.layout == Layout::Transform && (!day_faces.is_empty() || disturb);
    for (_, name) in flags {
        if !card.keywords.iter().any(|keyword| name == keyword) {
            card.keywords.push(name.to_owned());
        }
    }
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "cost.teamwork")
        && !card.keywords.iter().any(|keyword| keyword == "Teamwork")
    {
        card.keywords.push("Teamwork".to_owned());
    }
    for keyword in &card.keywords {
        let repeatable = match keyword.as_str() {
            "Kicker" => false,
            "Multikicker" => true,
            "Meld" if card.layout == Layout::Meld => continue,
            _ => {
                validate_keyword(keyword, origins, faces, abilities, intrinsic_transform)?;
                continue;
            }
        };
        if !kicker_costs
            .iter()
            .flatten()
            .any(|cost| cost.repeatable == repeatable)
        {
            return Err("Kicker metadata has no matching AST cost");
        }
    }
    Ok(())
}

fn validate_keyword(
    keyword: &str,
    origins: &[FrameSyntax],
    faces: &[super::input::AstFace],
    abilities: &[CompiledAbility],
    intrinsic_transform: bool,
) -> Result<(), &'static str> {
    if abilities
        .iter()
        .any(|ability| executable_keyword(keyword, ability))
        || (keyword == "Landwalk"
            && [
                "Plainswalk",
                "Islandwalk",
                "Swampwalk",
                "Mountainwalk",
                "Forestwalk",
            ]
            .iter()
            .any(|name| crate::compiler_keywords::has_intrinsic_origin(origins, name, None)))
    {
        return Ok(());
    }
    let effects = || abilities.iter().flat_map(|ability| &ability.spec.effects);
    let has_program = || {
        abilities
            .iter()
            .any(|ability| program_matches_keyword(keyword, ability))
    };
    let has_label = |ability: &CompiledAbility| {
        usize::try_from(ability.face_index)
            .ok()
            .and_then(|index| faces.get(index))
            .is_some_and(|face| face.has_keyword_at(keyword, ability.ordinal))
    };
    let (validated, error) = match keyword {
        "Equip" => (
            abilities
                .iter()
                .any(|ability| crate::compiler_equip::is_equip_spec(&ability.spec)),
            "Equip has no admitted AST ability",
        ),
        "Crew" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "continuous.crew"),
            "Crew has no admitted AST ability",
        ),
        "Exhaust" | "Power-up" => (
            has_program(),
            "activation keyword has no matching AST limit",
        ),
        "Cohort" => (
            abilities
                .iter()
                .any(|ability| has_label(ability) && cohort_activation(ability)),
            "Cohort has no admitted source and Ally tap costs",
        ),
        "Coven" => (
            abilities
                .iter()
                .filter_map(|ability| ability.spec.activation.as_ref())
                .flat_map(|activation| &activation.conditions)
                .any(|condition| {
                    condition.value
                        == crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount
                        && condition.comparison
                            == vizier_rules::IntegerComparison::GreaterThanOrEqual
                        && condition.operand == 3
                })
                || abilities.iter().any(|ability| {
                    ability.mechanic_id == "coven.trigger"
                        || ability.syntax_form == "spell.coven_draw"
                }),
            "Coven has no admitted distinct creature power condition",
        ),
        "Formidable" => (
            abilities
                .iter()
                .filter_map(|ability| ability.spec.activation.as_ref())
                .flat_map(|activation| &activation.conditions)
                .any(|condition| {
                    condition.value == crate::ActivationConditionValue::ActivatorCreatureTotalPower
                }),
            "Formidable has no admitted AST power condition",
        ),
        "Time Travel" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "counter.time_travel"),
            "Time Travel has no admitted AST action",
        ),
        "Airbend" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "airbend"),
            "Airbend has no admitted AST action",
        ),
        "Waterbend" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "card_flow.discard_unless_waterbend"),
            "Waterbend has no admitted AST payment",
        ),
        "Clash" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "clash"),
            "Clash has no admitted AST action",
        ),
        "Parley" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "parley"),
            "Parley has no admitted AST reveal receipt",
        ),
        "Paradox" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "paradox.draw" | "paradox.effect" | "paradox.counters" | "paradox.damage"
                )
            }),
            "Paradox has no admitted AST cast history",
        ),
        "Cipher" => (
            abilities
                .iter()
                .any(|ability| ability.spec.effects.contains(&EffectSpec::CipherEncode)),
            "Cipher has no admitted AST action",
        ),
        "Imprint" => (
            effects().any(|effect| {
                matches!(
                    effect,
                    EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
                        kind: vizier_rules::LinkedExileProcedureKind::ImprintTarget,
                        ..
                    })
                )
            }),
            "Imprint has no admitted AST linked exile",
        ),
        "Collect evidence" => (
            abilities.iter().any(|ability| {
                ability.spec.additional_costs.iter().any(|cost| {
                    matches!(
                        cost,
                        crate::AdditionalCostSpec::Extension(
                            crate::AdditionalCostExtension::CollectEvidence(_)
                        )
                    )
                })
            }),
            "Collect evidence has no admitted AST announcement cost",
        ),
        "Infusion" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "infusion.static" | "infusion.trigger" | "infusion.destroy_rider"
                )
            }),
            "Infusion has no admitted AST life-gain history",
        ),
        "Opus" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "trigger.opus"),
            "Opus has no admitted AST cast payment",
        ),
        "Corrupted" => (
            abilities.iter().any(|ability| {
                ability.syntax_form == "trigger.corrupted_sacrifice"
                    || matches!(
                        ability.mechanic_id.as_str(),
                        "cost.reduction.self_if_opponent_counters" | "continuous.corrupted"
                    )
            }),
            "Corrupted has no admitted AST condition",
        ),
        "Void" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "void.trigger"),
            "Void has no admitted AST turn-history trigger",
        ),
        "Escalate" => (
            abilities.iter().any(|ability| {
                ability
                    .spec
                    .mode_choice
                    .as_ref()
                    .is_some_and(|choice| choice.extension.escalate.is_some())
            }),
            "Escalate has no admitted AST mode surcharge",
        ),
        "Enchant" => (has_program(), "Enchant has no admitted AST ability"),
        "Cycling" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "card_flow.cycling" | "card_flow.typecycling"
                )
            }),
            "Cycling has no admitted AST ability",
        ),
        "Forecast" => (
            has_program(),
            "Forecast has no admitted source reveal payment",
        ),
        "Teamwork" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "cost.teamwork"),
            "Teamwork has no admitted AST cost",
        ),
        "Strive" => (
            abilities
                .iter()
                .any(|ability| ability.spec.target_count_cost_increase.is_some()),
            "Strive has no admitted AST target-count cost",
        ),
        "Ferocious" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "ferocious.instead"),
            "Ferocious has no admitted AST condition",
        ),
        "Fateful hour" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "fateful_hour.spell"),
            "Fateful hour has no admitted AST condition",
        ),
        "Adamant" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "adamant.entry"
                        | "adamant.spell"
                        | "adamant.trigger"
                        | "adamant.draw_then_scry"
                )
            }),
            "Adamant has no admitted AST casting payment",
        ),
        "Addendum" => (
            abilities
                .iter()
                .any(|ability| ability.mechanic_id == "addendum.spell"),
            "Addendum has no admitted AST condition",
        ),
        "Spell mastery" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "spell_mastery.static" | "spell_mastery.composed"
                )
            }),
            "Spell mastery has no admitted AST condition",
        ),
        "Adapt" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "object.adapt" | "object.adapt.reminder"
                )
            }),
            "Adapt has no admitted AST ability",
        ),
        "Monstrosity" => (
            effects().any(|effect| matches!(effect, EffectSpec::Monstrosity { .. })),
            "Monstrosity has no admitted AST ability",
        ),
        "Bloodrush" | "Channel" => (
            abilities.iter().any(|ability| {
                has_label(ability)
                    && has_source_disposition(ability, crate::ActivationSourceDisposition::Discard)
            }),
            "hand ability word has no matching source discard activation",
        ),
        "Renew" => (
            abilities.iter().any(|ability| {
                has_label(ability)
                    && has_source_disposition(ability, crate::ActivationSourceDisposition::Exile)
            }),
            "Renew has no matching source exile activation",
        ),
        keyword if crate::compiler_activated::typecycling::source_keyword(keyword) => (
            abilities
                .iter()
                .any(|ability| typecycling_keyword(keyword, ability)),
            "Typecycling metadata has no matching AST search",
        ),
        // Scryfall may attach Heal to the reminder about removing damage.
        "Regenerate" | "Heal" => (
            has_program(),
            "Regeneration metadata has no admitted AST effect",
        ),
        _ => validate_effect_keyword(keyword, origins, abilities, intrinsic_transform),
    };
    validated.then_some(()).ok_or(error)
}

fn validate_effect_keyword(
    keyword: &str,
    origins: &[FrameSyntax],
    abilities: &[CompiledAbility],
    intrinsic_transform: bool,
) -> (bool, &'static str) {
    let effects = || abilities.iter().flat_map(|ability| &ability.spec.effects);
    let has_program = || {
        abilities
            .iter()
            .any(|ability| program_matches_keyword(keyword, ability))
    };
    match keyword {
        "Scry" => (
            effects().any(effect_has_scry),
            "Scry has no admitted AST effect",
        ),
        "Role token" => (
            effects().any(|effect| {
                matches!(effect,
                EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached { token, .. })
                if token.subtypes == ["Aura", "Role"])
            }),
            "Role token has no admitted AST creation",
        ),
        "Domain" => (
            effects().any(|effect| {
                matches!(
                    effect,
                    EffectSpec::BasicLandTypeScaled { .. }
                        | EffectSpec::DistinctLandTypePowerToughness { .. }
                        | EffectSpec::Pump {
                            power: crate::NumberExpr::Extension(
                                crate::NumberQuery::ControlledBasicLandTypeCount
                            ),
                            toughness: crate::NumberExpr::Extension(
                                crate::NumberQuery::ControlledBasicLandTypeCount
                            ),
                            ..
                        }
                )
            }),
            "Domain has no admitted AST basic land type count",
        ),
        "Surveil" => (
            effects().any(effect_has_surveil),
            "Surveil has no admitted AST effect",
        ),
        "Mill" => (
            effects().any(effect_has_mill)
                || abilities.iter().any(|ability| {
                    ability
                        .spec
                        .resolution_payment
                        .as_ref()
                        .is_some_and(|payment| {
                            matches!(
                                payment.cost,
                                crate::ResolutionPaymentCostSpec::MillCards { .. }
                            )
                        })
                        || ability.spec.mode_choice.as_ref().is_some_and(|choice| {
                            choice
                                .modes
                                .iter()
                                .flat_map(|mode| &mode.effects)
                                .any(effect_has_mill)
                        })
                }),
            "Mill has no admitted AST effect or payment",
        ),
        "Double" => (
            effects().any(|effect| {
                matches!(
                    effect,
                    EffectSpec::BinaryBranch {
                        kind: crate::BinaryBranchKind::RepeatingLifeStakes,
                        ..
                    } | EffectSpec::Primitive(
                        crate::EffectPrimitive::ChangeObjectCounters {
                            counter: Some(_),
                            amount: crate::CounterChangeAmount::SourceCount,
                            recipient: crate::EffectRecipient::Source,
                            optional: false,
                        } | crate::EffectPrimitive::ChangeObjectCounters {
                            counter: Some(_),
                            amount: crate::CounterChangeAmount::RecipientCount,
                            recipient: crate::EffectRecipient::Target,
                            optional: false,
                        }
                    ) | EffectSpec::TriggerPlayerChange {
                        effect: crate::TriggerEffect::DoubleSubjectControllerLife,
                    } | EffectSpec::StaticEffectDiscardMayTopdeck(
                        crate::StaticRuleEffect::DoubleDamageFromControlledOddManaSources
                    )
                )
            }) || abilities.iter().any(|ability| {
                ability.mechanic_id == "trigger.source_attacks_double_counters_power_draw"
                    || matches!(
                        &ability.ast,
                        crate::AbilityAst::StaticGrantAbility {
                            granted_mechanic: "trigger.source_attacks_double_counters_power_draw",
                            ..
                        },
                    )
            }),
            "Double has no admitted AST doubling effect",
        ),
        "Proliferate" => (
            effects().any(|effect| matches!(effect, EffectSpec::Proliferate { .. })),
            "Proliferate has no admitted AST effect",
        ),
        "Amass" => (has_program(), "Amass has no admitted AST effect"),
        "Explore" => (
            effects().any(|effect| {
                let token = match effect {
                    EffectSpec::Explore => return true,
                    EffectSpec::CreateToken { token, .. } => token,
                    EffectSpec::Primitive(crate::EffectPrimitive::CountedTopReveal {
                        reward: crate::compiler_parley::RevealReward::Token(token),
                        ..
                    }) => token.as_ref(),
                    _ => return false,
                };
                token.abilities.iter().any(|ability| {
                    matches!(ability, crate::AbilityAst::ActivatedEffects { effects, .. }
                        if matches!(effects.as_slice(), [EffectSpec::Explore]))
                })
            }),
            "Explore has no admitted AST action",
        ),
        "Connive" => (
            effects().any(|effect| matches!(effect, EffectSpec::Connive { .. })),
            "Connive has no admitted AST action",
        ),
        "Companion" => (
            has_program(),
            "Companion has no admitted AST deck condition",
        ),
        "Treasure" => (
            effects().any(|effect| {
                matches!(effect, EffectSpec::CreateToken { token, .. }
                if token == &crate::compiler_token::treasure::token())
            }),
            "Treasure has no admitted AST token",
        ),
        "Populate" => (
            effects().any(|effect| matches!(effect, EffectSpec::Populate { .. })),
            "Populate has no admitted AST effect",
        ),
        "Plot" => (
            crate::compiler_keywords::has_intrinsic_origin(origins, keyword, None)
                || effects().any(|effect| {
                    matches!(
                        effect,
                        EffectSpec::LibraryTop(
                            crate::LibraryTopAction::PlotNonlandRestToHand { .. }
                        )
                    )
                }),
            "Plot has no admitted AST casting action or plotted-card effect",
        ),
        "Transform" => (
            intrinsic_transform
                || effects().any(|effect| {
                    matches!(
                    effect,
                    EffectSpec::Incubate { .. }
                        | EffectSpec::CraftReturnTransformed
                        | EffectSpec::Transform { .. }
                        | EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
                            kind: vizier_rules::LinkedExileProcedureKind::ExileAndReturnTransformed,
                            ..
                        })
                )
                }),
            "Transform has no admitted AST action or transforming mechanic",
        ),
        "Convert" => (
            abilities.iter().any(|ability| {
                matches!(
                    ability.mechanic_id.as_str(),
                    "layout.convert"
                        | "layout.convert_then_adapt"
                        | "mana.target_counter_cost_convert"
                )
            }) || effects().any(|effect| {
                matches!(
                    effect,
                    EffectSpec::ConvertThenCreateToken { .. }
                        | EffectSpec::CopiedCardCastThenConvertSource
                )
            }),
            "Convert has no admitted AST face change",
        ),
        "Manifest" => (has_program(), "Manifest has no admitted AST effect"),
        "Manifest dread" => (has_program(), "Manifest dread has no admitted AST effect"),
        "Learn" => (
            effects().any(|effect| matches!(effect, EffectSpec::Learn)),
            "Learn has no admitted AST effect",
        ),
        "Sunburst" => (
            has_program(),
            "Sunburst has no admitted AST entry replacement",
        ),
        _ => (
            crate::compiler_keywords::has_intrinsic_origin(origins, keyword, None)
                // The finalizer strips imported grantable hints without an
                // intrinsic origin on a printed face.
                || crate::compiler_static::parse_granted_keyword(&keyword.to_ascii_lowercase()).is_some(),
            "unsupported keyword data",
        ),
    }
}

fn effect_has_mill(effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::MillUntilAndReanimate
        | EffectSpec::MillAllThenReturnEvenCreature { .. }
        | EffectSpec::Primitive(crate::EffectPrimitive::Mill { .. })
        | EffectSpec::CountedObjects {
            consumer: crate::ability_spec::ObjectCountConsumer::MillTarget,
            ..
        }
        | EffectSpec::ReplacementEffect(crate::ReplacementEffectSpec::Dredge { .. }) => true,
        EffectSpec::Kinship { effects } => effects.iter().any(effect_has_mill),
        EffectSpec::Conditional {
            effect, otherwise, ..
        } => effect_has_mill(effect) || otherwise.as_deref().is_some_and(effect_has_mill),
        _ => false,
    }
}

fn effect_has_surveil(effect: &EffectSpec) -> bool {
    matches!(effect, EffectSpec::ReorderRegionTop { count, .. }
        if *effect == crate::compiler_ordered_zones::surveil::effect(*count))
        || matches!(effect, EffectSpec::Conditional { effect, otherwise, .. }
            if effect_has_surveil(effect) || otherwise.as_deref().is_some_and(effect_has_surveil))
}

fn effect_has_scry(effect: &EffectSpec) -> bool {
    crate::compiler_ordered_zones::scry_count(effect).is_some()
        || role_token_ability_has_scry(effect)
        || matches!(effect, EffectSpec::Conditional { effect, otherwise, .. }
            if effect_has_scry(effect) || otherwise.as_deref().is_some_and(effect_has_scry))
}

fn role_token_ability_has_scry(effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(crate::EffectPrimitive::TokenCreationAttached { token, .. }) = effect
    else {
        return false;
    };
    token.abilities.iter().any(|ability| {
        let crate::AbilityAst::StaticGrantAbility { granted, .. } = ability else {
            return false;
        };
        let crate::AbilityAst::TriggeredEffects { effects, .. } = granted.as_ref() else {
            return false;
        };
        effects
            .iter()
            .any(|effect| crate::compiler_ordered_zones::scry_count(effect).is_some())
    })
}

fn cohort_activation(ability: &CompiledAbility) -> bool {
    ability.spec.activation.as_ref().is_some_and(|activation| activation.taps_source)
        && ability.spec.additional_costs.iter().any(|cost| matches!(cost,
            crate::AdditionalCostSpec::Exhaust(crate::TargetSpecPredicate::PermanentCharacteristics {
                controller: crate::TargetSpecControllerRelation::SourceController,
                required_subtypes, ..
            }) if required_subtypes == &["Ally"]
        ))
}

fn has_source_disposition(
    ability: &CompiledAbility,
    disposition: crate::ActivationSourceDisposition,
) -> bool {
    ability
        .spec
        .activation
        .as_ref()
        .is_some_and(|activation| activation.source_disposition == disposition)
}

fn typecycling_keyword(keyword: &str, ability: &CompiledAbility) -> bool {
    if ability.mechanic_id != "card_flow.typecycling" {
        return false;
    }
    if keyword == "Typecycling" {
        return true;
    }
    let choice = ability
        .spec
        .activation
        .as_ref()
        .and_then(|activation| activation.resolution_object_choice.as_ref());
    let Some(choice) = choice else {
        return false;
    };
    if keyword == "Landcycling" {
        use crate::{PermanentType, TargetSpecPredicate};
        return matches!(&choice.predicate, TargetSpecPredicate::ZoneCards {
            card_types, required_subtypes, ..
        } if card_types.as_slice() == [PermanentType::Land]
            || matches!(required_subtypes.as_slice(), [subtype] if matches!(
                subtype.as_str(), "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
            )));
    }
    keyword
        .strip_suffix("cycling")
        .and_then(crate::compiler_activated::typecycling::predicate)
        .is_some_and(|predicate| choice.predicate == predicate)
}

pub(super) fn program_matches_keyword(keyword: &str, ability: &CompiledAbility) -> bool {
    let spec = &ability.spec;
    match keyword {
        "Enchant" => spec.effects.as_slice() == [EffectSpec::AuraAttachment],
        "Forecast" => spec.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ForecastReveal { .. }
                )
            )
        }),
        "Power-up" | "Exhaust" => spec.activation.as_ref().is_some_and(|activation| {
            matches!(
                (keyword, activation.tracking),
                ("Power-up", crate::ActivationTracking::PowerUp)
                    | ("Exhaust", crate::ActivationTracking::Exhaust)
            )
        }),
        "Regenerate" | "Heal" => spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::Regenerate { .. })),
        "Amass" => spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::Amass { .. })),
        "Companion" => spec.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::StaticEffectDiscardMayTopdeck(crate::StaticRuleEffect::Companion(_))
            )
        }),
        "Manifest" => spec
            .effects
            .iter()
            .any(|effect| matches!(effect, EffectSpec::Manifest { .. })),
        "Manifest dread" => spec.effects.iter().any(|effect| {
            matches!(
                effect,
                EffectSpec::Manifest {
                    source: crate::ability_spec::ManifestSource::Dread,
                    ..
                }
            )
        }),
        "Sunburst" => crate::compiler_sunburst::is_sunburst(ability),
        _ => false,
    }
}

pub(super) fn executable_keyword(keyword: &str, ability: &CompiledAbility) -> bool {
    if crate::compiler_activation_word::is_count_word(keyword, &ability.mechanic_id) {
        return true;
    }
    let name = match ability.mechanic_id.as_str() {
        "continuous.threshold_static_modifier"
        | "continuous.threshold_static_modifier_leading"
        | "continuous.threshold_static_modifier_leading_all_color" => "Threshold",
        "continuous.descend_static_modifier" | "continuous.descend_additional_blocker_limit" => {
            "Descend"
        }
        "protection.from_color" | "protection.from_artifacts" | "protection.from_instants" => {
            "Protection"
        }
        "ward.counter_unless_paid" => "Ward",
        "craft.return_transformed" => "Craft",
        "echo.pay_or_sacrifice" => "Echo",
        "cost.reduction.affinity" => "Affinity",
        "upkeep.cumulative_payment"
        | "upkeep.cumulative_life_payment"
        | "upkeep.cumulative_sacrifice_land_payment" => "Cumulative upkeep",
        "bloodthirst.entry_counters" => "Bloodthirst",
        "keyword.fading.upkeep" => "Fading",
        "trigger.upkeep_remove_time_counter" => "Vanishing",
        "toxic.combat_damage_poison" => "Toxic",
        "explore" => "Explore",
        "keyword.attack_other_power" => "Battle cry",
        "keyword.afterlife" => "Afterlife",
        "keyword.annihilator" => "Annihilator",
        "amplify.entry" => "Amplify",
        "keyword.blocked_defender_life_loss" => "Afflict",
        "keyword.bushido" => "Bushido",
        "keyword.champion_entry" => "Champion",
        "keyword.evolve" => "Evolve",
        "keyword.exploit" => "Exploit",
        "keyword.enlist" => "Enlist",
        "keyword.exalted" => "Exalted",
        "keyword.extort" => "Extort",
        "keyword.fabricate" | "keyword.fabricate.reminder" => "Fabricate",
        "keyword.flanking" => "Flanking",
        "keyword.graft.move" => "Graft",
        "keyword.ingest" => "Ingest",
        "keyword.living_weapon" => "Living weapon",
        "keyword.job_select" => "Job select",
        "keyword.for_mirrodin" => "For Mirrodin!",
        "hideaway" => "Hideaway",
        "keyword.haunt" => "Haunt",
        "keyword.ravenous.draw" => "Ravenous",
        "continuous.living_metal" => "Living metal",
        "keyword.mentor" => "Mentor",
        "keyword.modular.death" => "Modular",
        "combat.ninjutsu" => "Ninjutsu",
        "keyword.opponents_attacked_pump" => "Melee",
        "keyword.persist" => "Persist",
        "keyword.soulshift" => "Soulshift",
        "keyword.soulbond" => "Soulbond",
        "keyword.dethrone" => "Dethrone",
        "keyword.training" => "Training",
        "keyword.casualty" => "Casualty",
        "keyword.conspire" => "Conspire",
        "card_flow.transmute" => "Transmute",
        "keyword.prowess" => "Prowess",
        "keyword.provoke" => "Provoke",
        "keyword.firebending" => "Firebending",
        "keyword.increment" => "Increment",
        "tribute.entry" => "Tribute",
        "squad" => "Squad",
        "web-slinging" => "Web-slinging",
        "keyword.rampage" => "Rampage",
        "keyword.reinforce" => "Reinforce",
        "keyword.renown" | "keyword.renown.reminder" => "Renown",
        "keyword.undying" => "Undying",
        "riot.entry" => "Riot",
        "devour.entry" => "Devour",
        "dredge.draw_replacement" => "Dredge",
        "attachment.reconfigure_attach" => "Reconfigure",
        "offspring" => "Offspring",
        "casting.cascade" => "Cascade",
        "keyword.myriad" => "Myriad",
        "trigger.attacking_token_batch_delayed_sacrifice" => "Mobilize",
        "card_flow.recruit" => "Recruit",
        "support" | "continuous.temporary_control_untap_haste"
            if ability.syntax_form.starts_with("keyword.support.")
                || ability.syntax_form == "spell.support_temporary_control" =>
        {
            "Support"
        }
        "trigger.alliance" => "Alliance",
        "trigger.flurry" => "Flurry",
        "trigger.valiant" => "Valiant",
        "morbid.trigger" => "Morbid",
        "counter.bolster" | "counter.bolster.reminder" => "Bolster",
        "object.amass" | "object.amass.reminder" => "Amass",
        "layout.saga_read_ahead" => "Read ahead",
        "object.endure" | "object.endure.reminder" => "Endure",
        "object.incubate" => "Incubate",
        "object.saddle" | "object.saddle.reminder" => "Saddle",
        "casting.discover" => "Discover",
        "trigger.survival" => "Survival",
        "trigger.repartee" => "Repartee",
        "lieutenant.trigger" | "continuous.lieutenant" => "Lieutenant",
        "keyword.storm" => "Storm",
        "keyword.replicate" => "Replicate",
        "casting.rebound" => "Rebound",
        "casting.plot" => "Plot",
        "casting.split_second" => "Split second",
        "foretell" => "Foretell",
        "card_flow.unearth" => "Unearth",
        "keyword.scavenge" => "Scavenge",
        "card_flow.embalm" => "Embalm",
        "card_flow.eternalize" => "Eternalize",
        "dash" => "Dash",
        "blitz" => "Blitz",
        "warp" => "Warp",
        "emerge" => "Emerge",
        "keyword.outlast" => "Outlast",
        "keyword.backup" => "Backup",
        "surge" => "Surge",
        "morph" => "Morph",
        "megamorph" => "Megamorph",
        "disguise" => "Disguise",
        "combat.landwalk_land_quality"
        | "combat.landwalk_subtype"
        | "combat.snow_landwalk_subtype" => {
            if keyword == "Landwalk" {
                return true;
            }
            return match ability.spec.effects.as_slice() {
                [EffectSpec::LandwalkLandQuality(quality)] => {
                    keyword
                        == match quality {
                            LandwalkLandQuality::Legendary => "Legendary landwalk",
                            LandwalkLandQuality::Nonbasic => "Nonbasic landwalk",
                            LandwalkLandQuality::Snow => "Snow landwalk",
                        }
                }
                [EffectSpec::StaticLandwalkSubtype { subtype }] => {
                    keyword == format!("{subtype}walk")
                }
                [EffectSpec::SnowLandwalkSubtype { subtype }] => {
                    keyword == format!("Snow {subtype}walk")
                }
                _ => false,
            };
        }
        _ => return false,
    };
    name.eq_ignore_ascii_case(keyword)
}

pub(super) fn printed_name(ability: &ir::Ability) -> Option<&'static str> {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => printed_name(ability),
        ir::Ability::Keyword(keyword) => match keyword_leaf(keyword) {
            ir::Keyword::Flash => Some("Flash"),
            ir::Keyword::Landwalk(filter)
                if matches!(filter.as_ref(), ir::ObjectFilter::Subtype(SubType::Plains)) =>
            {
                Some("Plainswalk")
            }
            flag => granted_flag(flag).map(GrantedKeyword::oracle_name),
        },
        ir::Ability::Static {
            kind:
                ir::StaticKind::CharacteristicDefining {
                    keyword: Some(keyword),
                    contributes_to_color_identity: true,
                },
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes,
        } if matches!(keyword_leaf(keyword), ir::Keyword::Devoid)
            && matches!(
                changes.as_slice(),
                [ir::Change::Colors {
                    mode: ir::ChangeMode::Set,
                    colors,
                }] if colors.is_empty()
            ) =>
        {
            Some("Devoid")
        }
        ir::Ability::Static {
            kind:
                ir::StaticKind::CharacteristicDefining {
                    keyword: Some(keyword),
                    contributes_to_color_identity: true,
                },
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes,
        } if matches!(keyword_leaf(keyword), ir::Keyword::Changeling)
            && matches!(changes.as_slice(), [ir::Change::AllCreatureTypes]) =>
        {
            Some("Changeling")
        }
        ir::Ability::Mechanic {
            mechanic,
            cost: None,
            amount: None,
            filter: None,
        } => match mechanic {
            ir::Mechanic::Aftermath => Some("Aftermath"),
            ir::Mechanic::Assist => Some("Assist"),
            ir::Mechanic::Ascend => Some("Ascend"),
            ir::Mechanic::Bargain => Some("Bargain"),
            ir::Mechanic::Banding => Some("Banding"),
            ir::Mechanic::Fuse => Some("Fuse"),
            ir::Mechanic::Convoke => Some("Convoke"),
            ir::Mechanic::Daybound => Some("Daybound"),
            ir::Mechanic::Delve => Some("Delve"),
            ir::Mechanic::Improvise => Some("Improvise"),
            ir::Mechanic::JumpStart => Some("Jump-start"),
            ir::Mechanic::Nightbound => Some("Nightbound"),
            ir::Mechanic::Phasing => Some("Phasing"),
            ir::Mechanic::Retrace => Some("Retrace"),
            ir::Mechanic::StartYourEngines => Some("Start your engines!"),
            ir::Mechanic::Storied => Some("Storied"),
            ir::Mechanic::UmbraArmor => Some("Umbra armor"),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn backup(
    ability: &ir::Ability,
    following: &[ir::Ability],
    printed: &[(usize, &str)],
    printed_index: usize,
    source: super::lowering::Source<'_>,
) -> Option<super::lowering::Lowered> {
    fn grant(ability: &ir::Ability) -> Option<GrantedKeyword> {
        match ability {
            ir::Ability::WithPresentation { ability, .. } => grant(ability),
            ir::Ability::Keyword(keyword) => granted_flag(keyword),
            _ => None,
        }
    }
    let ir::Ability::Backup { amount, abilities } = super::lowering::without_presentation(ability)
    else {
        return None;
    };
    let following: Vec<_> = following
        .iter()
        .enumerate()
        .filter(|(_, ability)| {
            !matches!(
                super::lowering::without_presentation(ability),
                ir::Ability::Backup { .. }
            )
        })
        .collect();
    if *amount < 0 || abilities.len() != following.len() {
        return None;
    }
    let mut grants = Vec::new();
    let mut ability_ordinals = Vec::new();
    for (nested, (offset, following)) in abilities.iter().zip(following) {
        if let Some(keyword) = grant(nested) {
            (grant(following) == Some(keyword)).then_some(())?;
            grants.push(keyword);
            continue;
        }
        let index = printed_index.checked_add(offset)?.checked_add(1)?;
        let (_, clause) = printed.get(index)?;
        let source = super::lowering::Source {
            clause: Some(clause),
            ..source
        };
        let single = |ability| {
            use ir::Ability::{Activated, Static, Triggered};
            if !matches!(
                super::lowering::without_presentation(ability),
                Activated { .. } | Static { .. } | Triggered { .. }
            ) {
                return None;
            }
            let [(ast, _, _)] = <[_; 1]>::try_from(super::lowering::ability(
                ability,
                false,
                None,
                Some(crate::PermanentType::Creature),
                source,
            )?)
            .ok()?;
            Some(ast)
        };
        (single(nested)? == single(following)?).then_some(())?;
        ability_ordinals.push(u32::try_from(index).ok()?);
    }
    Some((
        crate::compiler_backup::ability(*amount, grants, ability_ordinals),
        "keyword.backup",
        "keyword.backup",
    ))
}

pub(super) fn keyword_leaf(mut keyword: &ir::Keyword) -> &ir::Keyword {
    while let ir::Keyword::WithReminder { keyword: inner, .. } = keyword {
        keyword = inner;
    }
    keyword
}

pub(super) fn removed_flag(operand: &ir::Operand) -> Option<GrantedKeyword> {
    match operand {
        ir::Operand::Term {
            family,
            form,
            operands,
        } if family == "CheckHasable" && form == "Flying" && operands.is_empty() => {
            Some(GrantedKeyword::Flying)
        }
        _ => None,
    }
}

pub(super) fn granted_flag(keyword: &ir::Keyword) -> Option<GrantedKeyword> {
    use ir::Keyword;
    Some(match keyword_leaf(keyword) {
        Keyword::Flying => GrantedKeyword::Flying,
        Keyword::Trample => GrantedKeyword::Trample,
        Keyword::Lifelink => GrantedKeyword::Lifelink,
        Keyword::Deathtouch => GrantedKeyword::Deathtouch,
        Keyword::Vigilance => GrantedKeyword::Vigilance,
        Keyword::Haste => GrantedKeyword::Haste,
        Keyword::Reach => GrantedKeyword::Reach,
        Keyword::FirstStrike => GrantedKeyword::FirstStrike,
        Keyword::DoubleStrike => GrantedKeyword::DoubleStrike,
        Keyword::Indestructible => GrantedKeyword::Indestructible,
        Keyword::Hexproof => GrantedKeyword::Hexproof,
        Keyword::HexproofFrom(quality) => {
            use ir::{Comparison, Expr, ManaColor, NumberTest, ObjectFilter, Property};
            use vizier_content_magic::HexproofFromQuality;

            let ir::Protection::Objects {
                kind: ir::ObjectKind::Any,
                filter,
            } = quality.as_ref()
            else {
                return None;
            };
            GrantedKeyword::HexproofFrom(match filter {
                ObjectFilter::Color(ManaColor::White) => HexproofFromQuality::White,
                ObjectFilter::Color(ManaColor::Blue) => HexproofFromQuality::Blue,
                ObjectFilter::Color(ManaColor::Black) => HexproofFromQuality::Black,
                ObjectFilter::Color(ManaColor::Red) => HexproofFromQuality::Red,
                ObjectFilter::Color(ManaColor::Green) => HexproofFromQuality::Green,
                ObjectFilter::Property {
                    property: Property::ColorCount,
                    test:
                        NumberTest::Compare {
                            comparison: Comparison::Equal,
                            value: Expr::Constant(1),
                        },
                } => HexproofFromQuality::Monocolored,
                _ => return None,
            })
        }
        Keyword::Shroud => GrantedKeyword::Shroud,
        Keyword::Menace => GrantedKeyword::Menace,
        Keyword::Defender => GrantedKeyword::Defender,
        Keyword::Fear => GrantedKeyword::Fear,
        Keyword::Intimidate => GrantedKeyword::Intimidate,
        Keyword::Infect => GrantedKeyword::Infect,
        Keyword::Wither => GrantedKeyword::Wither,
        Keyword::Horsemanship => GrantedKeyword::Horsemanship,
        Keyword::Shadow => GrantedKeyword::Shadow,
        Keyword::Skulk => GrantedKeyword::Skulk,
        Keyword::Landwalk(filter) => match filter.as_ref() {
            ir::ObjectFilter::Subtype(SubType::Forest) => GrantedKeyword::Forestwalk,
            ir::ObjectFilter::Subtype(SubType::Island) => GrantedKeyword::Islandwalk,
            ir::ObjectFilter::Subtype(SubType::Mountain) => GrantedKeyword::Mountainwalk,
            ir::ObjectFilter::Subtype(SubType::Swamp) => GrantedKeyword::Swampwalk,
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soulshift(amount: i64) -> ir::Ability {
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Soulshift,
            cost: None,
            amount: Some(ir::Expr::Constant(amount)),
            filter: None,
        }
    }

    #[test]
    fn compound_keyword_binding_preserves_duplicates_values_and_order() {
        let repeated = [soulshift(2), soulshift(2), soulshift(3)];
        assert_eq!(
            shared_printed_nodes(&[(0, "Soulshift 2, soulshift 2, soulshift 3")], &repeated),
            [false, true, true]
        );
        for printed in [
            "Soulshift 2, soulshift 3, soulshift 2",
            "Soulshift 2, soulshift 2, soulshift 4",
        ] {
            assert_eq!(shared_printed_nodes(&[(0, printed)], &repeated), [false; 3]);
        }

        let abilities = [
            ir::Ability::Keyword(ir::Keyword::Flying),
            soulshift(2),
            soulshift(3),
        ];
        let printed = "Flying, soulshift 2, soulshift 3";
        let mut shared = [false; 3];
        let flags = bind(
            0,
            Some(&[(0, printed)]),
            &abilities,
            &[false; 3],
            &mut shared,
            |_| 0,
        )
        .unwrap();
        assert_eq!(shared, [false, true, true]);
        let [(node, flag)] = flags.as_slice() else {
            panic!("one printed flag")
        };
        assert_eq!(*node, 0);
        assert_eq!(flag.value().clause, printed);

        let mut shared = [false; 3];
        let swapped = "Flying, soulshift 3, soulshift 2";
        assert!(
            bind(
                0,
                Some(&[(0, swapped)]),
                &abilities,
                &[false; 3],
                &mut shared,
                |_| 0
            )
            .is_err()
        );
        assert_eq!(shared, [false; 3]);
    }
}
