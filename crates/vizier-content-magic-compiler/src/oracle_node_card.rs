//! Compile every face from its typed abilities and their attributed text.
//! A missing binding or an unsupported ability refuses the entire card.

use crate::gather::Gather as _;
use oracle_ir_grammar::engine::{CardNote, Engine};
use oracle_ir_grammar::export::SourceFace;
use oracle_ir_grammar::model::ir;
use vizier_rules::Ruleset;

use crate::oracle_node::{self, FaceRefusal, NodeAbility};
use crate::{
    CardCoverage, CardDeckRestriction, CompiledCard, Layout, NormalizedCard, SourceDisplay,
    SourceToken,
};
use vizier_content_magic::RulesTextToken;

use super::{
    super::basic_land_mana, FaceReading, finish, finish_keywords, finish_oracle_source, input,
    keyword_metadata, keyword_presentation, refuse,
};

#[path = "oracle_node_attribution.rs"]
mod attribution;
#[path = "oracle_node_bands.rs"]
mod bands;
#[path = "oracle_node_chapters.rs"]
mod chapters;
#[path = "oracle_node_card_siege.rs"]
mod siege_face;
use siege_face::append_siege_defeat;
pub(super) use siege_face::siege_front;
#[path = "oracle_node_display.rs"]
mod display;
#[path = "oracle_node_card_global_colors.rs"]
mod global_colors;

/// A quoted ability must see the same attributed display as it would
/// during compilation. Most nodes need no display, so attribute lazily.
pub(super) fn audit_printed_face(
    face: usize,
    source: &SourceFace,
    read: &FaceReading,
) -> Vec<oracle_node::AbilityAudit> {
    static RULES: std::sync::LazyLock<Option<Ruleset>> =
        std::sync::LazyLock::new(|| crate::default_ruleset().ok());
    let displays = std::cell::OnceCell::new();
    let attribute = || {
        let grammar = super::OracleGrammarCompiler::shared().ok()?;
        display::attribute(&grammar.0, source, read, read.card.abilities.len()).ok()
    };
    let mut links = oracle_node::LinkInputs::default();
    links.read_face(&read.card.abilities);
    read.card
        .abilities
        .iter()
        .enumerate()
        .map(|(ordinal, ability)| {
            let display = || displays.get_or_init(attribute).as_ref()?.get(ordinal);
            let (lowered, refusals) = match oracle_node::lower_printed(
                ordinal,
                ability,
                &read.card,
                RULES.as_ref(),
                Some(&display),
                &mut links,
            ) {
                Ok(node) => (Some(node), Vec::new()),
                Err(errors) => (None, errors),
            };
            oracle_node::AbilityAudit {
                face,
                ordinal,
                refusals,
                lowered,
            }
        })
        .collect()
}

/// A node-lowered ability of a face, where it is printed and its text.
#[derive(Clone)]
struct NodeLine {
    ability: NodeAbility,
    /// The index of its printed line. A line of keywords holds more than
    /// one ability.
    line: usize,
    source: String,
    display: SourceDisplay,
    companion_of: Option<usize>,
    following_lines: Vec<NodeLine>,
}

/// Resolve each permission to the unique procedure that owns its cost.
fn bind_alternative_permissions(
    card: &NormalizedCard,
    abilities: &mut [NodeAbility],
) -> Result<Vec<Option<usize>>, FaceRefusal> {
    let mut links = vec![None; abilities.len()];
    let declarations: Vec<_> = abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| {
            if let NodeAbility::Group(group) = ability
                && let Some(oracle_node::NodeDeclaration::AlternativeCast(kind)) = group.declaration
            {
                Some((index, kind, group.parts.is_empty()))
            } else {
                None
            }
        })
        .gather();
    for &(permission, kind, is_permission) in &declarations {
        if !is_permission {
            continue;
        }
        if card.layout != Layout::Normal || card.faces.len() != 1 {
            return Err(FaceRefusal::Declaration);
        }
        let mut owners = declarations
            .iter()
            .filter(|(_, candidate, empty)| *candidate == kind && !empty);
        let &(owner, _, _) = owners.next().ok_or(FaceRefusal::Declaration)?;
        if owners.next().is_some() || links.contains(&Some(owner)) {
            return Err(FaceRefusal::Declaration);
        }
        let NodeAbility::Group(group) = &mut abilities[owner] else {
            return Err(FaceRefusal::Declaration);
        };
        let Some(part) = group.parts.first_mut() else {
            return Err(FaceRefusal::Declaration);
        };
        let NodeAbility::Activated(activation) = &mut part.ability else {
            return Err(FaceRefusal::Declaration);
        };
        if activation.activation.zones.as_deref() != Some(&[crate::AbilityZone::Hand]) {
            return Err(FaceRefusal::Declaration);
        }
        activation.activation.zones = Some(vec![
            crate::AbilityZone::Hand,
            crate::AbilityZone::Graveyard,
        ]);
        links[permission] = Some(owner);
    }
    for (index, _, _) in declarations {
        if let NodeAbility::Group(group) = &mut abilities[index] {
            group.declaration = None;
        }
    }
    Ok(links)
}

/// The node-lowered abilities of a face.
#[derive(Clone)]
pub(super) struct NodeFace {
    exile_link: Option<oracle_node::acquired::Link>,
    maximum: Option<(usize, crate::compiler_variable_x::syntax::FaceConstraints)>,
    abilities: Vec<NodeLine>,
    link_inputs: oracle_node::LinkInputs,
    /// The face's printed clauses, which a declared cost binds to.
    printed: String,
}

/// Use the same face
/// order for text attribution, frame declarations and program ownership.
pub(super) fn lower<'e>(
    card: &NormalizedCard,
    readings: &[FaceReading],
    sources: &[SourceFace],
    ruleset: &vizier_rules::Ruleset,
    engine: &dyn Fn() -> Result<&'e Engine, String>,
) -> Result<Vec<NodeFace>, FaceRefusal> {
    if !matches!(
        card.layout,
        Layout::Normal
            | Layout::Mutate
            | Layout::Saga
            | Layout::Class
            | Layout::Case
            | Layout::Leveler
            | Layout::Prototype
            | Layout::Prepare
            | Layout::Adventure
            | Layout::Split
            | Layout::ModalDfc
            | Layout::Flip
            | Layout::Transform
            | Layout::Meld
            | Layout::Scheme
            | Layout::Planar
    ) || card.dungeon.is_some()
    {
        return Err(FaceRefusal::Layout);
    }
    if card.layout == Layout::Meld && !meld_declarations(card, readings) {
        return Err(FaceRefusal::Declaration);
    }
    if card.layout != Layout::Meld
        && readings.iter().any(|read| {
            read.notes
                .iter()
                .any(|note| matches!(note, CardNote::MeldWith(_)))
        })
    {
        return Err(FaceRefusal::Declaration);
    }
    let crafted = card.layout == Layout::Transform
        && readings
            .first()
            .is_some_and(|front| oracle_node::acquired::crafts(&front.card));
    let faces: Vec<NodeFace> = readings
        .iter()
        .zip(sources)
        .enumerate()
        .map(|(index, (read, source))| {
            lower_face(
                card,
                index,
                read,
                source,
                ruleset,
                engine,
                crafted && index == 1,
            )
        })
        .gather::<Result<_, _>>()?;
    if faces.iter().any(|face| face.link_inputs.crafted_materials) {
        let Some(front) = faces.first() else {
            return Err(FaceRefusal::Declaration);
        };
        let producers = front
            .abilities
            .iter()
            .filter(|line| {
                if let NodeAbility::Group(group) = &line.ability {
                    group.parts.iter().any(|part| {
                        if let NodeAbility::Activated(activated) = &part.ability {
                            activated.body.program
                                == vizier_content_magic::craft::return_transformed()
                                && activated.activation.additional_costs.iter().any(|cost| {
                                    matches!(
                                        cost,
                                        crate::AdditionalCostSpec::Extension(
                                            crate::AdditionalCostExtension::CraftMaterials(_)
                                        )
                                    )
                                })
                        } else {
                            false
                        }
                    })
                } else {
                    false
                }
            })
            .count();
        if producers != 1 {
            return Err(FaceRefusal::Declaration);
        }
    }
    Ok(faces)
}

/// The relationship is catalog metadata, while the optional reminder is a
/// parsed face declaration. It may only name the other physical part.
fn meld_declarations(card: &NormalizedCard, readings: &[FaceReading]) -> bool {
    if crate::compiler_meld::validate_layout(card).is_err() || readings.len() != 1 {
        return false;
    }
    let mut parts = card
        .components
        .iter()
        .filter(|part| part.kind == crate::ComponentKind::MeldPart);
    let (Some(first), Some(second), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let partner = if first.name == card.name {
        Some(second.name.as_str())
    } else if second.name == card.name {
        Some(first.name.as_str())
    } else if card
        .components
        .iter()
        .any(|part| part.kind == crate::ComponentKind::MeldResult && part.name == card.name)
    {
        None
    } else {
        return false;
    };
    let mut declaration = None;
    for note in &readings[0].notes {
        if let CardNote::MeldWith(name) = note
            && declaration.replace(name.as_str()).is_some()
        {
            return false;
        }
    }
    declaration.is_none() || declaration == partner
}

#[cfg(test)]
mod meld_tests {
    use super::*;

    fn reading(name: &str) -> (NormalizedCard, FaceReading) {
        let source: crate::CardSource =
            include_str!("../../../fixtures/cards/foundation-meld-exemplars.jsonl")
                .lines()
                .map(|line| serde_json::from_str::<crate::CardSource>(line).unwrap())
                .find(|source| source.name == name)
                .unwrap();
        let (card, _) = super::super::prepare::prepare_grammar_card(source.clone()).unwrap();
        let face = super::super::source_faces(&source, card.layout)
            .unwrap()
            .remove(0);
        let read = super::super::OracleGrammarCompiler::shared()
            .unwrap()
            .read(&face)
            .unwrap();
        (card, read)
    }

    #[test]
    fn meld_declaration_binds_the_other_part_and_rejects_inconsistency() {
        let (card, mut read) = reading("Hanweir Garrison");
        read.notes
            .retain(|note| !matches!(note, CardNote::MeldWith(_)));
        assert!(meld_declarations(&card, &[read.clone()]));
        read.notes
            .push(CardNote::MeldWith("Hanweir Battlements".into()));
        assert!(meld_declarations(&card, &[read.clone()]));
        read.notes
            .push(CardNote::MeldWith("Hanweir Battlements".into()));
        assert!(!meld_declarations(&card, &[read.clone()]));
        read.notes.pop();
        read.notes
            .push(CardNote::MeldWith("Hanweir, the Writhing Township".into()));
        read.notes.remove(read.notes.len() - 2);
        assert!(!meld_declarations(&card, &[read.clone()]));
        read.notes
            .retain(|note| !matches!(note, CardNote::MeldWith(_)));
        let mut invalid = card.clone();
        invalid
            .components
            .retain(|part| part.name != "Hanweir, the Writhing Township");
        assert!(!meld_declarations(&invalid, &[read]));

        let (result, mut read) = reading("Hanweir, the Writhing Township");
        assert!(meld_declarations(&result, &[read.clone()]));
        read.notes
            .push(CardNote::MeldWith("Hanweir Garrison".into()));
        assert!(!meld_declarations(&result, &[read]));
    }
}

fn shared_quality(first: &NodeAbility, next: &NodeAbility) -> bool {
    match (first, next) {
        (NodeAbility::Group(a), NodeAbility::Group(b)) => [a, b].iter().all(|group| {
            group.kind == oracle_node::GroupKind::Keyword && group.keyword == "Protection"
        }),
        _ => false,
    }
}

fn holds_spell(group: &oracle_node::NodeGroup) -> bool {
    group
        .parts
        .iter()
        .any(|part| matches!(part.ability, NodeAbility::Spell(_)))
}

fn is_keyword(ability: &NodeAbility) -> bool {
    match ability {
        NodeAbility::Keyword(_) => true,
        NodeAbility::Group(group) => match group.kind {
            oracle_node::GroupKind::Keyword => true,
            oracle_node::GroupKind::Chapters
            | oracle_node::GroupKind::EntryClauses
            | oracle_node::GroupKind::Conditional
            | oracle_node::GroupKind::Class
            | oracle_node::GroupKind::PlayerRules { .. }
            | oracle_node::GroupKind::Case
            | oracle_node::GroupKind::Station
            | oracle_node::GroupKind::StationSymbol { .. }
            | oracle_node::GroupKind::Leveler => false,
            // "Rampage 2" prints as a keyword line, but the face's keyword
            // list does not repeat it. A keyword that owns the spell below its
            // line prints more than that line.
            oracle_node::GroupKind::Mechanic => {
                group.listed && !holds_spell(group)
                    || group
                        .parts
                        .iter()
                        .any(|part| part.role == oracle_node::PartRole::RampageGrant)
            }
            oracle_node::GroupKind::Cast => !group.keyword.is_empty() && !holds_spell(group),
        },
        NodeAbility::DeckRule(_)
        | NodeAbility::Prototype
        | NodeAbility::Spell(_)
        | NodeAbility::Activated(_)
        | NodeAbility::Triggered(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Static(_)
        | NodeAbility::Replacement(_) => false,
    }
}

/// A resolution keyword is compatible with the casting declaration only
/// if the independently lowered spell has actually emitted its action.
fn spell_action(lowered: &[NodeAbility], keyword: &str) -> bool {
    lowered.iter().any(|ability| {
        matches!(ability, NodeAbility::Spell(body) if body.keyword_actions.contains(keyword))
    })
}

fn validate_splice(
    card: &NormalizedCard,
    index: usize,
    lowered: &[NodeAbility],
    ordinary_spell: bool,
) -> Result<(), FaceRefusal> {
    use oracle_node::NodeDeclaration as D;
    let face = &card.faces[index];
    // The copied program is independent of the cost used to cast this
    // card. Each splice choice is bound by its printed ordinal. The
    // face binder rejects duplicate qualification and cost pairs.
    let mut splices = 0;
    let mut other_prices = 0;
    for node in lowered {
        if let NodeAbility::Group(group) = node {
            match &group.declaration {
                Some(D::Splice(..)) => splices += 1,
                Some(D::Escape { .. } | D::Sneak(_)) => other_prices += 1,
                _ => {}
            }
        }
    }
    if splices > 0
        && (card.layout != Layout::Normal
            || card.faces.len() != 1
            || lowered.len() != 1 + splices + other_prices
            || !ordinary_spell
            || lowered.iter().any(|ability| {
                matches!(ability, NodeAbility::Spell(body)
                if body.keyword_actions.contains("Cipher")
                    || body.object_choice.is_some() || body.payment.is_some())
            })
            || face.mana_symbols.iter().any(|symbol| symbol == "X")
            || card.keywords.iter().any(|keyword| {
                !matches!(keyword.as_str(), "Splice" | "Escape" | "Sneak")
                    && !spell_action(lowered, keyword)
            })
            || !face
                .type_line
                .card_types
                .iter()
                .any(|kind| kind == "Instant" || kind == "Sorcery"))
    {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

/// A declaration that holds both costs of "Kicker A and/or B".
fn holds_two_kickers(ability: &NodeAbility) -> bool {
    matches!(ability, NodeAbility::Group(group)
        if matches!(&group.declaration, Some(oracle_node::NodeDeclaration::Kicker(cost, _))
            if cost.second.is_some()))
}

/// A group with no cost and no ability of its own.
fn holds_nothing(ability: &NodeAbility) -> bool {
    matches!(ability, NodeAbility::Group(group)
        if group.declaration.is_none() && group.parts.is_empty())
}

/// "Kicker A and/or B" prints two costs, each paid or not (rule 702.33b).
/// One declaration of the face holds both. Both are mana paid once, and
/// neither selects a spell body; any other pair stays two declarations and
/// refuses. The work is linear in the abilities.
fn join_kickers(lowered: &mut [NodeAbility]) {
    let mut kickers = lowered.iter_mut().filter_map(|ability| match ability {
        NodeAbility::Group(group)
            if matches!(
                group.declaration,
                Some(oracle_node::NodeDeclaration::Kicker(..))
            ) =>
        {
            Some(group)
        }
        _ => None,
    });
    let (Some(first), Some(second), None) = (kickers.next(), kickers.next(), kickers.next()) else {
        return;
    };
    if !first.parts.is_empty() || !second.parts.is_empty() {
        return;
    }
    let paid_once = |cost: &crate::KickerCost<crate::ManaCostExpr>,
                     components: &[crate::AdditionalCostSpec]| {
        !cost.repeatable
            && components.is_empty()
            && !cost.mana_cost.symbols.is_empty()
            && !cost
                .mana_cost
                .symbols
                .iter()
                .any(|symbol| matches!(symbol, crate::ManaSymbol::Variable))
    };
    let joined = match (&first.declaration, &second.declaration) {
        (
            Some(oracle_node::NodeDeclaration::Kicker(one, one_components)),
            Some(oracle_node::NodeDeclaration::Kicker(other, other_components)),
        ) if paid_once(one, one_components) && paid_once(other, other_components) => {
            crate::KickerCost {
                mana_cost: one.mana_cost.clone(),
                repeatable: false,
                second: Some(other.mana_cost.clone()),
            }
        }
        _ => return,
    };
    first.declaration = Some(oracle_node::NodeDeclaration::Kicker(joined, Vec::new()));
    second.declaration = None;
}

fn validate_kicker(
    card: &NormalizedCard,
    index: usize,
    lowered: &[NodeAbility],
) -> Result<(), FaceRefusal> {
    let face = &card.faces[index];
    // A spell branch owns its complete announcement. A permanent instead
    // declares one kicker cost on the face, read by its entry replacements
    // and triggers across the zone change (400.7d, 702.33).
    let mut kickers = lowered.iter().filter_map(|ability| match ability {
        NodeAbility::Group(group)
            if matches!(
                group.declaration,
                Some(oracle_node::NodeDeclaration::Kicker(..))
            ) =>
        {
            Some(group)
        }
        _ => None,
    });
    if let Some(group) = kickers.next() {
        // Both are chosen as the spell is announced (601.2b), and no owner
        // here pays the two together.
        if lowered.iter().any(chooses_between_costs) {
            return Err(FaceRefusal::KickerAlternative);
        }
        let spell = face
            .type_line
            .card_types
            .iter()
            .any(|kind| kind == "Instant" || kind == "Sorcery");
        // A standalone kicker declaration can accompany an ordinary
        // spell. Paying it need not change that spell's instructions.
        if kickers.next().is_some() {
            return Err(FaceRefusal::SecondKickerCost);
        }
        if spell
            && !group.parts.is_empty()
            && lowered
                .iter()
                .any(|other| matches!(other, NodeAbility::Spell(_)))
        {
            return Err(FaceRefusal::SpellBesideCostBranch);
        }
        // The second line of "and/or" holds nothing after the join, and
        // "can't be countered" announces nothing (rule 701.6a).
        let announced = lowered
            .iter()
            .filter(|other| {
                !holds_nothing(other) && !oracle_node::face_gates::uncounterable_declaration(other)
            })
            .collect::<Vec<_>>();
        let standalone = spell
            && group.parts.is_empty()
            && (matches!(
                announced.as_slice(),
                [NodeAbility::Group(_), NodeAbility::Spell(_)]
            ) || standalone_kicker_with_replicate(lowered));
        if !(card.layout == Layout::Normal && card.faces.len() == 1
            || standalone
                && announced.len() == 2
                && card.layout == Layout::Split
                && card.faces.len() == 2)
            // One payment pool: a kicker's components are the only
            // additional cost of the face.
            || matches!(&group.declaration, Some(oracle_node::NodeDeclaration::Kicker(_, components))
                if !components.is_empty() && lowered.iter().any(|ability| matches!(ability,
                    NodeAbility::Group(other) if matches!(
                        other.declaration,
                        Some(oracle_node::NodeDeclaration::AdditionalCosts(_))
                    ))))
            || if spell {
                !standalone
                    && (group.parts.is_empty()
                        || lowered.len() != 1
                        // Scryfall also lists a keyword action that
                        // a branch of the spell performs.
                        || card.keywords.iter().any(|keyword| {
                            keyword != "Kicker"
                                && !group.parts.iter().any(|part| {
                                    part.ability.keyword_actions().contains(keyword.as_str())
                                })
                        }))
            } else {
                // The engine records the kicker count of every permanent
                // spell (rule 702.33d).
                !group.parts.is_empty()
                    || !face.type_line.card_types.iter().any(|kind| {
                        matches!(
                            kind.as_str(),
                            "Artifact" | "Creature" | "Enchantment" | "Planeswalker"
                        )
                    })
            }
        {
            return Err(FaceRefusal::Declaration);
        }
    }
    // The entry trigger reads the actual number of kicker payments. A face
    // without a kicker cost can still read that count, including zero.
    Ok(())
}

/// Whether a line holds an additional cost with alternatives, on its
/// declaration or on the spell that the cost was bound to. A permanent holds
/// that spell as a part of its cost line.
fn chooses_between_costs(ability: &NodeAbility) -> bool {
    fn alternative(cost: &crate::AdditionalCostSpec) -> bool {
        use crate::{AdditionalCostExtension as Cost, AdditionalCostSpec};
        matches!(
            cost,
            AdditionalCostSpec::Extension(
                Cost::SacrificePermanentOrPay { .. }
                    | Cost::SacrificePermanentOrPayMana { .. }
                    | Cost::Alternatives { .. }
                    | Cost::Behold {
                        or_pay: Some(_),
                        ..
                    }
            )
        )
    }
    if let NodeAbility::Spell(body) = ability {
        return body.additional_costs.iter().any(alternative);
    }
    let NodeAbility::Group(group) = ability else {
        return false;
    };
    matches!(&group.declaration,
        Some(oracle_node::NodeDeclaration::AdditionalCosts(costs))
            if costs.iter().any(alternative))
        || group
            .parts
            .iter()
            .any(|part| chooses_between_costs(&part.ability))
}

/// These independent casting elections use the face cost and the cast
/// trigger's payment capture respectively. No other announcement is bundled.
fn standalone_kicker_with_replicate(lowered: &[NodeAbility]) -> bool {
    use crate::compiler::keyword_procedures::PaymentCapture;

    let [
        NodeAbility::Group(kicker),
        NodeAbility::Group(replicate),
        NodeAbility::Spell(body),
    ] = lowered
    else {
        return false;
    };
    matches!(
        kicker.declaration,
        Some(oracle_node::NodeDeclaration::Kicker(..))
    ) && kicker.parts.is_empty()
        && replicate.kind == oracle_node::GroupKind::Mechanic
        && replicate.declaration.is_none()
        && matches!(replicate.parts.as_slice(), [part]
            if matches!(&part.ability, NodeAbility::Triggered(trigger)
                if matches!(&trigger.body.payment_capture, Some(PaymentCapture::Replicate(_)))))
        && body.modes.is_none()
        && body.additional_costs.is_empty()
        && body.target_count_cost_increase.is_none()
        && body.resolution_keyword.is_none()
        && body.keyword_actions.is_empty()
        && body.payment.is_none()
}

/// Check declarations that constrain the other abilities on the face.
fn validate_declarations(
    card: &NormalizedCard,
    index: usize,
    lowered: &[NodeAbility],
) -> Result<(), FaceRefusal> {
    let face = &card.faces[index];
    let ordinary_spell = || {
        let mut spells = lowered.iter().filter_map(|ability| {
            if let NodeAbility::Spell(body) = ability {
                Some(body)
            } else {
                None
            }
        });
        spells.next().is_some_and(|body| body.modes.is_none()) && spells.next().is_none()
    };
    // The resolving event checks the keyword on the instant or sorcery
    // face. A second spell body cannot share its resolution-start action.
    if lowered.iter().any(|node| {
        matches!(node,
        NodeAbility::Spell(body) if body.resolution_keyword.is_some())
    }) && (!ordinary_spell()
        || !face
            .type_line
            .card_types
            .iter()
            .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery")))
    {
        return Err(FaceRefusal::Declaration);
    }
    // A self-flip is only executable on the unflipped face (rule 710).
    if (card.layout!=Layout::Flip || card.faces.len()!=2 || index!=0)
        && lowered.iter().any(|ability| matches!(ability,NodeAbility::Triggered(trigger) if trigger.body.program.required_capabilities.contains(&vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::FlipObject)))) {
        return Err(FaceRefusal::Declaration);
    }
    // These costs cast the back face of a transforming card (702.146, 702.162).
    if (card.layout != Layout::Transform || card.faces.len() != 2 || index != 0)
        && lowered.iter().any(|ability| matches!(ability,
            NodeAbility::Group(group) if matches!(group.declaration, Some(oracle_node::NodeDeclaration::Disturb(_) | oracle_node::NodeDeclaration::ConvertedCast(_)))
        ))
    {
        return Err(FaceRefusal::Declaration);
    }
    // The catalog stores a casting restriction on the card, and the engine
    // reads a casting condition from the default face. A face-local rule on
    // another face must be neither inherited nor missed.
    if card.faces.len() != 1 && lowered.iter().any(|ability| matches!(ability,
        NodeAbility::Group(group) if matches!(group.declaration, Some(oracle_node::NodeDeclaration::Restriction(_)))
            || group.catalog.is_some_and(|(_, mechanic)| mechanic == oracle_node::casting::CAST_CONDITION_MECHANIC)
            || group.parts.iter().any(|part| part.mechanic_id == Some(oracle_node::HELD_AS_CAST_MECHANIC))
    )) {
        return Err(FaceRefusal::Declaration);
    }
    // Companion ordinals are tied to the printed line; repeated Rampage
    // instances need a separate identity before they can share a line.
    if lowered.iter().filter(|ability| matches!(ability,
        NodeAbility::Group(group) if group.parts.iter().any(|part| part.role == oracle_node::PartRole::RampageGrant)
    )).count() > 1 {
        return Err(FaceRefusal::Declaration);
    }
    // Flashback shares the spell's mandatory additional cost, its reductions
    // and its modes; other casting declarations still need a combined proof.
    let flashbacks = lowered.iter().filter(|ability| matches!(ability,
        NodeAbility::Group(group) if matches!(group.declaration,
            Some(oracle_node::NodeDeclaration::Flashback(..) | oracle_node::NodeDeclaration::BeamMeUp(_)))
    )).count();
    if flashbacks > 0 {
        let other_casting = lowered.iter().any(|ability| matches!(ability,
            NodeAbility::Group(group) if group.kind == oracle_node::GroupKind::Cast
                // Rebound is an independent cast-from-hand trigger. A
                // flashback cast originates in the graveyard.
                && group.keyword != "Rebound"
                && !matches!(group.declaration,
                    Some(oracle_node::NodeDeclaration::Flashback(..) | oracle_node::NodeDeclaration::BeamMeUp(_)))
                && !oracle_node::face_gates::joins_flashback(group)
        ));
        // Variable announcement currently follows the face mana cost for
        // flashback. Do not admit an X that this path cannot announce.
        let variable_flashback = lowered.iter().any(|ability| {
            matches!(ability,
            NodeAbility::Group(group) if matches!(&group.declaration,
                Some(oracle_node::NodeDeclaration::Flashback(cost, _)
                    | oracle_node::NodeDeclaration::BeamMeUp(cost))
                    if cost.symbols.contains(&crate::ManaSymbol::Variable)))
        });
        // A flashback cost with its own parts and a printed additional cost
        // would need one list over both.
        let joined_parts = lowered.iter().any(|ability| {
            matches!(ability,
                NodeAbility::Group(group) if matches!(&group.declaration,
                    Some(oracle_node::NodeDeclaration::Flashback(_, parts)) if !parts.is_empty())
                    || matches!(group.declaration, Some(oracle_node::NodeDeclaration::BeamMeUp(_)))
            )
        }) && lowered.iter().any(|ability| {
            matches!(ability,
                NodeAbility::Group(group) if matches!(group.declaration,
                    Some(oracle_node::NodeDeclaration::AdditionalCosts(_)))
            )
        });
        if joined_parts {
            return Err(FaceRefusal::Declaration);
        }
        if !matches!(
            (card.layout, card.faces.len()),
            (Layout::Normal, 1) | (Layout::Split, 2)
        ) || flashbacks != 1
            || (variable_flashback && !face.mana_symbols.iter().any(|symbol| symbol == "X"))
            // A flashback cast announces its modes like any cast (601.2b).
            || lowered.iter().filter(|ability| matches!(ability, NodeAbility::Spell(_))).count() != 1
            || other_casting
        {
            return Err(FaceRefusal::Declaration);
        }
    }
    // Convoke helps pay the total cost, including the elected buyback.
    // Other casting declarations and modal announcements need their own proof.
    let buybacks = lowered.iter().filter(|ability| matches!(ability,
        NodeAbility::Group(group) if matches!(group.declaration, Some(oracle_node::NodeDeclaration::Buyback(..)))
    )).count();
    if buybacks > 0
        && (card.layout != Layout::Normal
            || card.faces.len() != 1
            || buybacks != 1
            || lowered.iter().any(|ability| match ability {
                NodeAbility::Spell(_) => false,
                NodeAbility::Keyword(keyword) => keyword.name != "Convoke",
                NodeAbility::Group(group) => {
                    !(matches!(
                        group.declaration,
                        Some(oracle_node::NodeDeclaration::Buyback(..))
                    ) || matches!(
                        group.declaration,
                        Some(oracle_node::NodeDeclaration::AdditionalCosts(_))
                    ) || (group.kind == oracle_node::GroupKind::Mechanic
                        && group.keyword == "Storm"))
                }
                NodeAbility::DeckRule(_)
                | NodeAbility::Prototype
                | NodeAbility::Activated(_)
                | NodeAbility::Triggered(_)
                | NodeAbility::Enchant(_)
                | NodeAbility::Static(_)
                | NodeAbility::Replacement(_) => true,
            })
            || card.keywords.iter().any(|keyword| {
                !matches!(keyword.as_str(), "Buyback" | "Convoke" | "Storm")
                    && !spell_action(lowered, keyword)
            })
            || !ordinary_spell())
    {
        return Err(FaceRefusal::Declaration);
    }
    // Each group owns the whole spell, including both casting choices.
    for ability in lowered {
        let NodeAbility::Group(group) = ability else {
            continue;
        };
        // Affinity reduces the total after the chosen modes add their costs.
        let affinity = group.keyword == "Escalate"
            && lowered.len() == 2
            && lowered.iter().any(|other| {
                matches!(other, NodeAbility::Group(other)
                if other.kind == oracle_node::GroupKind::Cast && other.keyword == "Affinity")
            });
        if group.kind == oracle_node::GroupKind::Mechanic
            && matches!(
                group.keyword,
                "Entwine" | "Escalate" | "Overload" | "Awaken" | "Cleave" | "Teamwork"
            )
        {
            if face.mana_symbols.iter().any(|symbol| symbol == "X") {
                return Err(FaceRefusal::VariableBesideCostBranch);
            }
            if !affinity
                && lowered
                    .iter()
                    .any(|other| matches!(other, NodeAbility::Spell(_)))
            {
                return Err(FaceRefusal::SpellBesideCostBranch);
            }
            let announced = lowered
                .iter()
                .filter(|other| {
                    !oracle_node::face_gates::casting_restriction(other)
                        && !oracle_node::face_gates::uncounterable_declaration(other)
                })
                .count();
            if card.layout != Layout::Normal
                || card.faces.len() != 1
                || (announced != 1 && !affinity)
                || card.keywords.iter().any(|keyword| {
                    // The list also names the actions that the text performs.
                    keyword != group.keyword
                        && !(affinity && keyword == "Affinity")
                        && !crate::source::is_keyword_action(keyword)
                })
                || !face
                    .type_line
                    .card_types
                    .iter()
                    .any(|kind| kind == "Instant" || kind == "Sorcery")
            {
                return Err(FaceRefusal::Declaration);
            }
        }
    }
    validate_kicker(card, index, lowered)?;
    validate_splice(card, index, lowered, ordinary_spell())?;
    // Scavenge reads the last known power of the card in the graveyard.
    // Characteristic-defining programs also apply in that zone.
    let scavenges = lowered.iter().filter(|ability| matches!(ability,
        NodeAbility::Group(group) if group.kind == oracle_node::GroupKind::Mechanic && group.keyword == "Scavenge"
    )).count();
    if scavenges > 0
        && (card.layout != Layout::Normal
            || card.faces.len() != 1
            || scavenges != 1
            || !face
                .type_line
                .card_types
                .iter()
                .any(|kind| kind == "Creature")
            || face
                .power
                .as_deref()
                .and_then(|power| power.parse::<i64>().ok())
                .is_none()
                && !lowered.iter().any(defines_power_in_every_zone)
            || lowered.iter().any(|ability| {
                match ability {
                    NodeAbility::Keyword(_) => false,
                    // A battlefield-only static ability cannot change the
                    // card's power while scavenge reads it in the graveyard.
                    NodeAbility::Static(node)
                        if node
                            .zones
                            .as_deref()
                            .is_none_or(|zones| zones == [crate::AbilityZone::Battlefield])
                            || defines_power_in_every_zone(ability) =>
                    {
                        false
                    }
                    NodeAbility::Group(group)
                        if group.kind == oracle_node::GroupKind::Mechanic
                            && matches!(group.keyword, "Scavenge" | "Reinforce") =>
                    {
                        false
                    }
                    NodeAbility::Group(_)
                    | NodeAbility::Prototype
                    | NodeAbility::Spell(_)
                    | NodeAbility::Activated(_)
                    | NodeAbility::Triggered(_)
                    | NodeAbility::Enchant(_)
                    | NodeAbility::Static(_)
                    | NodeAbility::Replacement(_)
                    | NodeAbility::DeckRule(_) => true,
                }
            }))
    {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

/// A characteristic-defining ability, which also applies to the card in a
/// graveyard (rules 604.3 and 613.4a).
fn defines_power_in_every_zone(ability: &NodeAbility) -> bool {
    let NodeAbility::Static(node) = ability else {
        return false;
    };
    node.zones.as_deref() == Some(&[crate::AbilityZone::Any])
        && matches!(
            crate::decode_static_operation(&node.program),
            Ok(crate::StaticOperation::DefinePowerToughness { .. }
                | crate::StaticOperation::DefinePowerToughnessByValue { .. })
        )
}

/// X is announced once. Its printed upper bound belongs to the next
/// spell, including a spell that also defines a delayed trigger.
fn bind_variable(
    lines: &mut [NodeLine],
    has_mana_x: bool,
    printed: &str,
    index: usize,
) -> Result<Option<(usize, crate::compiler_variable_x::syntax::FaceConstraints)>, FaceRefusal> {
    use crate::compiler_variable_x::{VariableConstraints, syntax::FaceConstraints};
    let mut origin = None;
    for i in 0..lines.len() {
        // Identical attributed displays on one line were admitted as shared
        // by printed_lines_with_hexproof. Keep that owner when the source
        // segmenter joins a casting cost to its following spell.
        let shared_cost = i.checked_sub(1).is_some_and(|previous| {
            let cost = &lines[previous];
            let limit = &lines[i];
            matches!(&cost.ability, NodeAbility::Group(group)
                if matches!(group.declaration, Some(oracle_node::NodeDeclaration::AdditionalCosts(_))))
                && cost.line == limit.line
                && cost.source == limit.source
                && cost.display == limit.display
        });
        let (before, rest) = lines.split_at_mut(i + 1);
        let limit = &mut before[i];
        let NodeAbility::Group(group) = &limit.ability else {
            continue;
        };
        let variables = match group.declaration {
            Some(oracle_node::NodeDeclaration::Maximum(maximum)) => VariableConstraints {
                maximum: Some(maximum),
                definition: None,
            },
            Some(oracle_node::NodeDeclaration::Definition(definition)) => VariableConstraints {
                maximum: None,
                definition: Some(definition),
            },
            _ => continue,
        };
        let spell = rest.first_mut().ok_or(FaceRefusal::Declaration)?;
        let ability = if let NodeAbility::Group(group) = &mut spell.ability {
            let Some(primary) = group.parts.first_mut() else {
                return Err(FaceRefusal::Declaration);
            };
            if primary.role != oracle_node::PartRole::Printed {
                return Err(FaceRefusal::Declaration);
            }
            &mut primary.ability
        } else {
            &mut spell.ability
        };
        let NodeAbility::Spell(body) = ability else {
            return Err(FaceRefusal::Declaration);
        };
        let binds_x = if variables.definition.is_some() {
            body.program.operations.iter().any(|op| {
                matches!(
                    op,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::DistributeCounters,
                        ..
                    }
                )
            })
        } else {
            has_mana_x
                || body.reads_announced_x
                || matches!(body.targets.as_slice(), [target] if target.count_binding == crate::TargetCountBinding::ExactlyChosenX)
        };
        if body.variables != VariableConstraints::default() || body.modes.is_some() || !binds_x {
            return Err(FaceRefusal::Declaration);
        }
        if origin.is_some() || spell.line != limit.line + 1 {
            return Err(FaceRefusal::Declaration);
        }
        let clause = *crate::compiler_modal::source_clauses(printed)
            .get(limit.line)
            .ok_or(FaceRefusal::Declaration)?;
        let clause = if shared_cost {
            shared_cost_variable_clause(clause, &limit.source, &spell.source)
                .ok_or(FaceRefusal::Declaration)?
        } else {
            clause
        };
        let context = FaceConstraints::from_oracle(variables, clause, index, limit.line)
            .ok_or(FaceRefusal::Declaration)?;
        body.variables = variables;
        prepend_clause(limit, spell);
        limit.companion_of = Some(i + 1);
        origin = Some((spell.line, context));
    }
    Ok(origin)
}

// The segmenter's cost rule joins the next line. Both complete lines have
// already been consumed by their attributed displays; only select the first
// when the joined source agrees with both owners, including reminder padding.
fn shared_cost_variable_clause<'a>(
    (start, clause): (usize, &'a str),
    declaration: &str,
    spell: &str,
) -> Option<(usize, &'a str)> {
    let (first, second) = clause.split_once('\n')?;
    let first = first.trim_end();
    if first != declaration || second.trim() != spell {
        return None;
    }
    Some((start, first))
}

// The display includes the context line, while the spell and its
// constraint keep their own printed ordinals for evidence.
fn prepend_clause(prefix: &NodeLine, spell: &mut NodeLine) {
    spell.source = format!("{}\n{}", prefix.source, spell.source);
    let mut tokens = prefix.display.tokens.clone();
    crate::catalog_builder::display::push_text("\n", &mut tokens);
    tokens.append(&mut spell.display.tokens);
    spell.display.tokens = tokens;
}

/// The text of a spell's next paragraph, which its program already holds.
fn append_clause(spell: &mut NodeLine, paragraph: NodeLine) {
    spell.source = format!("{}\n{}", spell.source, paragraph.source);
    crate::catalog_builder::display::push_text("\n", &mut spell.display.tokens);
    spell.display.tokens.extend(paragraph.display.tokens);
}

/// Whether a line is a keyword, a static ability or a casting restriction,
/// which announces neither a spell nor a cost.
fn announces_no_spell(ability: &NodeAbility) -> bool {
    match ability {
        NodeAbility::Keyword(_) | NodeAbility::Static(_) => true,
        // A group without a declaration holds a timing rule of the spell.
        NodeAbility::Group(group) => matches!(
            group.declaration,
            None | Some(
                oracle_node::NodeDeclaration::Restriction(_)
                    | oracle_node::NodeDeclaration::Buyback(..)
            )
        ),
        NodeAbility::Prototype
        | NodeAbility::Spell(_)
        | NodeAbility::Activated(_)
        | NodeAbility::Triggered(_)
        | NodeAbility::Enchant(_)
        | NodeAbility::Replacement(_)
        | NodeAbility::DeckRule(_) => false,
    }
}

fn bind_additional_costs(
    card: &NormalizedCard,
    index: usize,
    abilities: &mut [NodeLine],
) -> Result<(), FaceRefusal> {
    let face = &card.faces[index];
    // An additional cost belongs to exactly one spell on this face.
    let cost_indices: Vec<_> = abilities
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let NodeAbility::Group(group) = &line.ability else {
                return None;
            };
            matches!(
                &group.declaration,
                Some(
                    oracle_node::NodeDeclaration::AdditionalCosts(_)
                        | oracle_node::NodeDeclaration::TargetCountCost(_)
                        | oracle_node::NodeDeclaration::ManaForX(_)
                )
            )
            .then_some(index)
        })
        .collect();
    if !cost_indices.is_empty() {
        // Keywords and casting restrictions that stand above the cost state
        // nothing about the spell that pays it.
        // Aftermath reads its own keyword, which stands first.
        let lead = if card.layout == Layout::Split {
            0
        } else {
            abilities
                .iter()
                .take_while(|line| announces_no_spell(&line.ability))
                .count()
        };
        let cost_indices: Vec<_> = if cost_indices.iter().any(|cost| *cost < lead) {
            cost_indices
        } else {
            cost_indices.iter().map(|cost| cost - lead).collect()
        };
        // The front spell of a modal double-faced card pays its own
        // costs. Playing the land face makes no casting choice (712.11).
        let single = (card.layout == Layout::Normal && card.faces.len() == 1)
            || (card.layout == Layout::Transform && card.faces.len() == 2 && index == 0);
        let spell_with_land_back = card.layout == Layout::ModalDfc
            && index == 0
            && card.faces.len() == 2
            && face
                .type_line
                .card_types
                .iter()
                .any(|kind| kind == "Instant" || kind == "Sorcery")
            && card.faces[1].type_line.card_types == ["Land"];
        // Aftermath's back half carries its own spell and cost. The first
        // keyword is a face-local graveyard permission, not a cost on the
        // front half.
        let aftermath = card.layout == Layout::Split
            && card.faces.len() == 2
            && index == 1
            && cost_indices == [1]
            && matches!(&abilities[0].ability, NodeAbility::Keyword(keyword) if keyword.name == "Aftermath");
        // The Adventure is its own spell and pays its own costs (715.3c).
        let adventure = card.layout == Layout::Adventure && card.faces.len() == 2 && index == 1;
        // The back spell of a modal double-faced card pays its own costs too.
        let modal_back = card.layout == Layout::ModalDfc
            && index == 1
            && face
                .type_line
                .card_types
                .iter()
                .any(|kind| kind == "Instant" || kind == "Sorcery");
        if !(aftermath
            || ((single || spell_with_land_back || adventure || modal_back) && cost_indices == [0]))
        {
            return Err(FaceRefusal::Declaration);
        }
        let abilities: &mut [NodeLine] = if aftermath {
            &mut *abilities
        } else {
            &mut abilities[lead..]
        };
        if !face
            .type_line
            .card_types
            .iter()
            .any(|kind| kind == "Instant" || kind == "Sorcery")
        {
            // The enchant frame is the Aura's spell announcement. Bind the
            // sacrifice to that same frame so target selection and payment
            // remain one casting transaction.
            if face.type_line.subtypes.iter().any(|kind| kind == "Aura") {
                let (prefix, rest) = abilities.split_at_mut(1);
                let cost = &mut prefix[0];
                let NodeAbility::Group(group) = &cost.ability else {
                    return Err(FaceRefusal::Declaration);
                };
                let Some(oracle_node::NodeDeclaration::AdditionalCosts(costs)) = &group.declaration
                else {
                    return Err(FaceRefusal::Declaration);
                };
                if !matches!(costs.as_slice(), [crate::AdditionalCostSpec::Sacrifice(_)])
                    || rest.iter().filter(|line| matches!(line.ability, NodeAbility::Enchant(_))).count() != 1
                    || rest.iter().any(|line| matches!(&line.ability, NodeAbility::Spell(_))
                        || matches!(&line.ability, NodeAbility::Group(group) if group.kind == oracle_node::GroupKind::Cast))
                {
                    return Err(FaceRefusal::Declaration);
                }
                let Some(enchant) = rest.first_mut() else {
                    return Err(FaceRefusal::Declaration);
                };
                let NodeAbility::Enchant(body) = &mut enchant.ability else {
                    return Err(FaceRefusal::Declaration);
                };
                body.additional_costs.clone_from(costs);
                enchant.line = cost.line;
                prepend_clause(cost, enchant);
                cost.companion_of = Some(lead + 1);
                return Ok(());
            }
            // A paid timing permission can carry its own permanent spell.
            // An Aura has a separate target, and another casting rule would
            // need a combined announcement.
            if !face.type_line.card_types.iter().any(|kind| kind == "Creature" || kind == "Enchantment" || kind == "Artifact")
                || abilities[1..].iter().any(|line| {
                    matches!(&line.ability, NodeAbility::Spell(_) | NodeAbility::Enchant(_))
                        || matches!(&line.ability, NodeAbility::Group(group) if group.kind == oracle_node::GroupKind::Cast)
                }) {
                return Err(FaceRefusal::Declaration);
            }
            let NodeAbility::Group(group) = &abilities[0].ability else {
                return Err(FaceRefusal::Declaration);
            };
            abilities[0].ability = group
                .declaration
                .as_ref()
                .and_then(oracle_node::NodeDeclaration::permanent_spell)
                .ok_or(FaceRefusal::Declaration)?;
            return Ok(());
        }
        let flashback = abilities.len() == 3
            && matches!(&abilities[2].ability,
                NodeAbility::Group(group) if matches!(group.declaration,
                    Some(oracle_node::NodeDeclaration::Flashback(..))));
        // A limit on X that shares the line of its cost stands between the
        // cost and the spell. The variable binding joins it to the spell.
        let limited = abilities.len() == 3
            && cost_indices == [0]
            && matches!(&abilities[1].ability,
                NodeAbility::Group(group) if matches!(group.declaration,
                    Some(oracle_node::NodeDeclaration::Maximum(_))))
            && abilities[1].line == abilities[0].line;
        // A guarded stack rule between the cost and the spell makes no
        // announcement. The cost still binds to the spell body. Keep the
        // intervening rule and its observation together in printed order.
        let held_rule = abilities.len() == 3
            && cost_indices == [0]
            && matches!(&abilities[1].ability, NodeAbility::Group(group)
                if group.kind == oracle_node::GroupKind::Mechanic
                    && matches!(group.parts.as_slice(), [rule, holder]
                        if rule.condition.is_some()
                            && oracle_node::face_gates::uncounterable_declaration(&rule.ability)
                            && holder.mechanic_id == Some(oracle_node::HELD_AS_CAST_MECHANIC)));
        let valid = if aftermath {
            abilities.len() == 3
        } else {
            abilities.len() == 2 || flashback || limited || held_rule
        };
        if !valid {
            return Err(FaceRefusal::Declaration);
        }
        let cost_index = cost_indices[0];
        let (prefix, rest) = abilities.split_at_mut(cost_index + 1);
        let cost = &mut prefix[cost_index];
        let (limit, rest) = rest.split_at_mut(usize::from(limited || held_rule));
        let Some(spell) = rest.first_mut() else {
            return Err(FaceRefusal::Declaration);
        };
        let Some(body) = oracle_node::spell_body(&mut spell.ability) else {
            return Err(FaceRefusal::Declaration);
        };
        let NodeAbility::Group(group) = &cost.ability else {
            return Err(FaceRefusal::Declaration);
        };
        // A modal spell pays a mandatory cost as it announces its modes
        // (rule 601.2b). Another declaration would change their total.
        if let Some(oracle_node::NodeDeclaration::AdditionalCosts(costs)) = &group.declaration {
            body.additional_costs.clone_from(costs);
        } else if body.modes.is_some() {
            return Err(FaceRefusal::Declaration);
        } else if let Some(oracle_node::NodeDeclaration::TargetCountCost(increase)) =
            &group.declaration
        {
            if body.targets.is_empty() || body.target_count_cost_increase.is_some() {
                return Err(FaceRefusal::Declaration);
            }
            body.target_count_cost_increase = Some(increase.clone());
        } else if let Some(oracle_node::NodeDeclaration::ManaForX(kinds)) = group.declaration {
            // The restriction is a fact of the cost, so it needs no damage
            // result. It names the one X of the mana cost (rule 601.2h).
            if face
                .mana_symbols
                .iter()
                .filter(|symbol| *symbol == "X")
                .count()
                != 1
            {
                return Err(FaceRefusal::Declaration);
            }
            let payment = body
                .damage_payment
                .get_or_insert(oracle_node::damage_payment::Payment {
                    allowed: None,
                    spent_bound: None,
                });
            if payment
                .spent_bound
                .is_some_and(|kind| !kinds.contains(kind))
            {
                return Err(FaceRefusal::Declaration);
            }
            payment.allowed = Some(kinds);
        } else {
            return Err(FaceRefusal::Declaration);
        }
        if let Some(limit) = limit.first_mut() {
            if limit.source != cost.source {
                prepend_clause(cost, limit);
            }
            cost.companion_of = Some(lead + 2);
        } else {
            spell.line = cost.line;
            prepend_clause(cost, spell);
            cost.companion_of = Some(lead + cost_index + 1);
        }
    }
    if abilities.iter().any(|line| {
        matches!(&line.ability, NodeAbility::Spell(body)
        if body.damage_payment.is_some_and(|payment| payment.allowed.is_none()))
    }) {
        return Err(FaceRefusal::Declaration);
    }
    Ok(())
}

fn check_grant_displays(
    lowered: &[NodeAbility],
    displays: &[SourceDisplay],
) -> Result<(), FaceRefusal> {
    // Some static grants share the original unquoted rule.
    for (ability, display) in lowered.iter().zip(displays) {
        if let NodeAbility::Static(node) = ability
            && let Some(grant) = &node.grant
        {
            let grants = grant
                .preceding
                .iter()
                .chain([&grant.granted])
                .filter(|grant| !grant.joined);
            let required = grants
                .clone()
                .filter(|grant| grant.needs_quotation())
                .count();
            // A line can also quote its keyword abilities.
            let quoted = oracle_node::attachment::granted_displays(display).len();
            if required > 0 && quoted != required && quoted != grants.count() {
                return Err(FaceRefusal::GrantedText);
            }
        }
    }
    Ok(())
}

fn backup_displays(
    lowered: &[NodeAbility],
    displays: &mut [SourceDisplay],
    source: &SourceFace,
) -> Result<(), FaceRefusal> {
    // Schema 240 attributes the entire granted suffix to Backup as well
    // as each printed ability. Its own line contains only the declaration.
    for (ability, display) in lowered.iter().zip(displays) {
        if let NodeAbility::Group(group) = ability
            && let Some(oracle_node::NodeDeclaration::Backup { amount, .. }) = &group.declaration
        {
            let header = chapters::split(std::mem::take(&mut display.tokens))
                .into_iter()
                .next()
                .ok_or(FaceRefusal::MissingLine)?;
            // Several instances can share one keyword line. The keyword
            // lines then take one part each.
            let expected = format!("Backup {amount}");
            if !display::plain_text(&header, &source.name)
                .split(", ")
                .all(|part| part.eq_ignore_ascii_case(&expected))
            {
                return Err(FaceRefusal::PrintedLine);
            }
            *display = header;
        }
    }
    Ok(())
}

fn ability_lines(printed: &str) -> Vec<String> {
    // A mode's bullet line belongs to the modal ability above it.
    let mut lines: Vec<String> = Vec::new();
    // Each bullet under an entry choice of an anchor word is an ability of
    // its own (rule 607.2d).
    let mut anchor_words = false;
    for line in printed
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if !line.starts_with('•') {
            anchor_words = line.contains(" enters, choose ") && line.ends_with('.');
        }
        match lines.last_mut() {
            Some(ability) if line.starts_with('•') && !anchor_words => {
                ability.push('\n');
                ability.push_str(line);
            }
            Some(_) | None => lines.push(line.to_owned()),
        }
    }
    lines
}

fn split_additional_cost_display(lowered: &[NodeAbility], displays: &mut [SourceDisplay]) {
    // A reference to a paid object can link both abilities to the same
    // two-line span. Split only identical complete displays. printed_lines
    // still checks each line, and bind_additional_costs rejoins them once.
    if let [NodeAbility::Group(group), NodeAbility::Spell(_)] = lowered
        && matches!(
            group.declaration,
            Some(
                oracle_node::NodeDeclaration::AdditionalCosts(_)
                    | oracle_node::NodeDeclaration::TargetCountCost(_)
                    | oracle_node::NodeDeclaration::ManaForX(_)
            )
        )
        && let [cost, spell] = displays
        && cost == spell
        && let Ok([header, body]) = <[_; 2]>::try_from(chapters::split(cost.tokens.clone()))
    {
        *cost = header;
        *spell = body;
    }
}

/// A cost that a casting mechanic declares belongs to one printed clause of
/// the face, which the catalog's evidence names.
fn check_cast_declarations(
    card: &NormalizedCard,
    index: usize,
    printed: &str,
    abilities: &[NodeLine],
) -> Result<(), FaceRefusal> {
    let mut scratch_face = card.faces[index].clone();
    let mut scratch_coverage = scratch_coverage(card);
    for line in abilities {
        if let NodeAbility::Group(cast) = &line.ability
            && let Some(declaration) = &cast.declaration
            && !matches!(
                declaration,
                oracle_node::NodeDeclaration::AdditionalCosts(_)
                    | oracle_node::NodeDeclaration::TargetCountCost(_)
                    | oracle_node::NodeDeclaration::ManaForX(_)
                    | oracle_node::NodeDeclaration::Maximum(_)
                    | oracle_node::NodeDeclaration::Definition(_)
                    | oracle_node::NodeDeclaration::Backup { .. }
            )
            && bind_declaration(
                declaration,
                &mut scratch_face,
                index,
                printed,
                Some(&line.source),
                &mut scratch_coverage,
            )
            .is_none()
        {
            return Err(FaceRefusal::Declaration);
        }
    }
    Ok(())
}

fn lower_face<'e>(
    card: &NormalizedCard,
    index: usize,
    read: &FaceReading,
    source: &SourceFace,
    ruleset: &vizier_rules::Ruleset,
    engine: &dyn Fn() -> Result<&'e Engine, String>,
    crafted: bool,
) -> Result<NodeFace, FaceRefusal> {
    let parsed = &read.card;
    let face = &card.faces[index];
    let printed = crate::compiler_reminder::strip(&face.oracle_text)
        .map_err(|_| FaceRefusal::ReminderText)?;
    if parsed.abilities.is_empty() {
        return empty_face(face, printed, crate::compiler_room::has_room_faces(card));
    }
    let lines = ability_lines(&display::without_reminder_padding(
        &face.oracle_text,
        &printed,
    ));
    let displays = std::cell::OnceCell::new();
    let attribute = || {
        display::attribute_with_ranges(
            engine().map_err(|_| FaceRefusal::DisplayEngine)?,
            source,
            read,
            parsed.abilities.len(),
        )
        .map_err(|_| FaceRefusal::Attribution)
    };
    let mut link_inputs = oracle_node::LinkInputs::default();
    link_inputs.read_face(&parsed.abilities);
    // Rule 608.2c. A list of modes and the paragraph after it are one spell.
    let (spell, branched) = oracle_node::spell_tail::join_face(&parsed.abilities);
    let mut lowered = parsed
        .abilities
        .iter()
        .enumerate()
        .map(|(ordinal, ability)| {
            let display = || {
                displays
                    .get_or_init(attribute)
                    .as_ref()
                    .ok()?
                    .0
                    .get(ordinal)
            };
            // The joined spell is the first ability. The paragraph keeps
            // its own reading until its text moves there.
            let ability = spell.as_ref().filter(|_| ordinal == 0).unwrap_or(ability);
            oracle_node::lower_printed(
                ordinal,
                ability,
                parsed,
                Some(ruleset),
                Some(&display),
                &mut link_inputs,
            )
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| FaceRefusal::Ability)?;
    // Complementary combat guards form one deployed characteristic program.
    // Each fact came from its own node; incomplete or duplicate pairs refuse.
    let forest_pair = if link_inputs.forest_definitions.is_empty() {
        None
    } else {
        Some(
            oracle_node::conditional_stats::forest_pair(&link_inputs.forest_definitions)
                .ok_or(FaceRefusal::Declaration)?,
        )
    };
    if !link_inputs.remembered_player.complete() {
        return Err(FaceRefusal::Declaration);
    }
    // A last-chosen-number reader uses the source's unique entry slot.
    if !link_inputs.number_binding_complete() {
        return Err(FaceRefusal::Declaration);
    }
    // "A land that a counter was put onto with this artifact" reads the marks
    // of another ability of the face.
    if !link_inputs.land_marks_complete() {
        return Err(FaceRefusal::Declaration);
    }
    if link_inputs.crafted_materials && (!crafted || link_inputs.exile.has_exile_move()) {
        return Err(FaceRefusal::Declaration);
    }
    let unique_entry_color = has_unique_entry_color(&lowered);
    let alternative_links = bind_alternative_permissions(card, &mut lowered)?;
    let imprint = oracle_node::acquired::bind(parsed, &mut lowered, crafted)?;
    let exile_link = link_inputs.exile.bind(&mut lowered, imprint)?;
    if !link_inputs.valid_meld(card) {
        return Err(FaceRefusal::Declaration);
    }
    join_kickers(&mut lowered);
    // A paragraph that joined the casting branches is no spell of its own.
    let declared = lowered.len() - usize::from(branched);
    validate_declarations(card, index, &lowered[..declared])?;
    // The attributed number on the cost line must be the same decimal
    // quantity as the action. This is a source check after AST lowering.
    if let [NodeAbility::Group(group)] = lowered.as_slice()
        && let [part] = group.parts.as_slice()
        && let NodeAbility::Spell(body) = &part.ability
        && let Some(oracle_node::CastingForm::Awaken(spec)) =
            body.modes.as_ref().and_then(|m| m.casting_form.as_ref())
        && !lines.last().is_some_and(|line| {
            super::casting::cost_declaration_matches(
                line,
                &format!("Awaken {}—", spec.amount),
                &spec.mana_cost,
            )
        })
    {
        return Err(FaceRefusal::Declaration);
    }
    // An Aura has an enchant ability, and its spell has one target (rule
    // 303.4a). Multiple instances (rule 702.5c) need a shared target.
    let enchants = lowered
        .iter()
        .filter(|ability| matches!(ability, NodeAbility::Enchant(_)))
        .count();
    let aura = face
        .type_line
        .card_types
        .iter()
        .any(|kind| kind == "Enchantment")
        && face.type_line.subtypes.iter().any(|kind| kind == "Aura");
    if enchants > 1 || (enchants == 1 && !aura) {
        return Err(FaceRefusal::Enchant);
    }
    let (mut displays, mut ranges) = displays.into_inner().unwrap_or_else(attribute)?;
    backup_displays(&lowered, &mut displays, source)?;
    split_additional_cost_display(&lowered, &mut displays);
    let keyword_lines: Vec<bool> = lowered
        .iter()
        .zip(&parsed.abilities)
        .map(|(node, ability)| is_keyword(node) || cycling_line(ability))
        .gather();
    attribution::align(
        source,
        &lowered,
        &lines,
        &mut displays,
        &mut ranges,
        &alternative_links,
    );
    if let Some((first, second)) = forest_pair {
        join_displays(first, second, source, &mut ranges, &mut displays, |gap| {
            gap.chars().all(|ch| ch.is_whitespace() && ch != '\n')
        })?;
        if ranges[first].is_none() {
            return Err(FaceRefusal::Attribution);
        }
    }
    join_prohibition_displays(&lowered, source, &mut ranges, &mut displays)?;
    join_reveal_displays(&lowered, &mut ranges, &mut displays)?;
    split_protection_tail(&lowered, &mut displays);
    let hexproof: Vec<_> = parsed.abilities.iter().map(hexproof_kind).collect();
    split_hexproof_displays(&hexproof, &lines, &source.name, &mut displays, &ranges);
    display::split_keyword_lines(&keyword_lines, &mut displays);
    check_grant_displays(&lowered, &displays)?;
    let mut abilities = printed_lines_with_hexproof(
        lowered,
        displays,
        lines,
        &source.name,
        &keyword_lines,
        &ranges,
        &hexproof,
    )?;
    for (ability, owner) in abilities.iter_mut().zip(alternative_links) {
        if owner.is_some() {
            ability.companion_of = owner;
        }
    }
    bind_cycling_displays(&mut abilities, &parsed.abilities, &source.name)?;
    global_colors::bind(
        &mut abilities,
        &link_inputs.global_colors,
        &ranges,
        unique_entry_color,
    )?;
    if let Some((first, second)) = forest_pair {
        if abilities[first].line != abilities[second].line {
            return Err(FaceRefusal::PrintedLine);
        }
        abilities.remove(second);
    }
    if spell.is_some() {
        let Some(paragraph) = abilities.pop() else {
            return Err(FaceRefusal::MissingLine);
        };
        let [spell] = abilities.as_mut_slice() else {
            return Err(FaceRefusal::Declaration);
        };
        append_clause(spell, paragraph);
    }
    check_cast_declarations(card, index, &printed, &abilities)?;
    chapters::bind_entry_clauses(&mut abilities, &source.name)?;
    let saga = face.type_line.subtypes.iter().any(|kind| kind == "Saga");
    chapters::bind(&mut abilities, saga, &source.name)?;
    let class = face.type_line.subtypes.iter().any(|kind| kind == "Class");
    if card.layout == Layout::Class && !class {
        return Err(FaceRefusal::Declaration);
    }
    chapters::bind_class(&mut abilities, class, &source.name)?;
    let case = face.type_line.subtypes.iter().any(|kind| kind == "Case");
    if (card.layout == Layout::Case) != case {
        return Err(FaceRefusal::Declaration);
    }
    chapters::bind_case(&mut abilities, case, &source.name)?;
    chapters::bind_player_rules(&mut abilities, &source.name)?;
    bands::bind_backup(&mut abilities)?;
    bands::bind(&mut abilities, card.layout, &source.name)?;
    bands::bind_station(&mut abilities, card.layout, face)?;
    bind_spell_headers(&mut abilities)?;
    for part in &abilities {
        if let NodeAbility::DeckRule(rule) = part.ability
            && bind_deck_rule(rule, &face.name, &printed, index, part.line).is_none()
        {
            return Err(FaceRefusal::Declaration);
        }
    }
    bind_additional_costs(card, index, &mut abilities)?;
    append_siege_defeat(card, index, &mut abilities)?;
    let maximum = bind_variable(
        &mut abilities,
        face.mana_symbols.iter().any(|symbol| symbol == "X"),
        &printed,
        index,
    )?;
    // A bare keyword can be shown on its own, even if it appeared
    // lowercased after a comma. Keep one instance per ability. The
    // keyword group orders and punctuates its independent triggers.
    for part in &mut abilities {
        if let NodeAbility::Group(group) = &part.ability
            && part.source.eq_ignore_ascii_case(group.keyword)
            && let [SourceToken::Fixed(RulesTextToken::Text(word))] =
                part.display.tokens.as_mut_slice()
            && word.eq_ignore_ascii_case(group.keyword)
        {
            group.keyword.clone_into(word);
        }
    }
    Ok(NodeFace {
        exile_link,
        maximum,
        abilities,
        link_inputs,
        printed,
    })
}

/// Independent cycling activations on one printed line need distinct
/// programs but one complete, token-attributed display for the catalog.
fn bind_cycling_displays(
    lines: &mut [NodeLine],
    abilities: &[oracle_ir_grammar::model::ir::Ability],
    name: &str,
) -> Result<(), FaceRefusal> {
    let mut start = 0;
    while start < lines.len() {
        let mut end = start + 1;
        while end < lines.len() && lines[end].line == lines[start].line {
            end += 1;
        }
        if end - start > 1 && abilities[start..end].iter().any(cycling_line) {
            if !abilities[start..end].iter().all(cycling_line) {
                return Err(FaceRefusal::PrintedLine);
            }
            let mut display = SourceDisplay { tokens: Vec::new() };
            for (index, line) in lines[start..end].iter().enumerate() {
                if index != 0 {
                    crate::catalog_builder::display::push_text(", ", &mut display.tokens);
                }
                display.tokens.extend(line.display.tokens.iter().cloned());
            }
            let source = display::plain_text(&display, name);
            for line in &mut lines[start..end] {
                line.display = display.clone();
                line.source.clone_from(&source);
            }
        }
        start = end;
    }
    Ok(())
}

/// Keep a spell's resolution display separate from its face declaration.
fn bind_spell_headers(abilities: &mut [NodeLine]) -> Result<(), FaceRefusal> {
    for line in abilities {
        if let NodeAbility::Spell(body) = &line.ability
            && let Some(keyword) = body.resolution_keyword
        {
            // The grammar gives both printed lines to the spell. The face
            // displays the keyword, and the program displays the remainder.
            let (header, text) = line
                .source
                .split_once('\n')
                .ok_or(FaceRefusal::MissingLine)?;
            if header != keyword.name || text.is_empty() || !strip_header(&mut line.display) {
                return Err(FaceRefusal::PrintedLine);
            }
            line.source = text.to_owned();
        }
        if matches!(&line.ability, NodeAbility::Group(group)
            if matches!(group.declaration, Some(oracle_node::NodeDeclaration::Kicker(..))) && !group.parts.is_empty()
                || group.kind == oracle_node::GroupKind::Mechanic && group.listed && holds_spell(group))
            && !strip_header(&mut line.display)
        {
            return Err(FaceRefusal::PrintedLine);
        }
    }
    Ok(())
}

/// The face renders the keyword and the spell display begins on the next line.
fn strip_header(display: &mut SourceDisplay) -> bool {
    for index in 0..display.tokens.len() {
        let SourceToken::Fixed(RulesTextToken::Text(text)) = &mut display.tokens[index] else {
            continue;
        };
        let Some((_, rest)) = text.split_once('\n') else {
            continue;
        };
        let rest = rest.to_owned();
        display.tokens.drain(..index);
        if rest.is_empty() {
            display.tokens.remove(0);
        } else {
            display.tokens[0] = SourceToken::Fixed(RulesTextToken::Text(rest));
        }
        return true;
    }
    false
}

/// Cycling is an activated ability, but its declaration can share a
/// printed keyword line. Follow only the typed presentation and scope edges.
fn cycling_line(ability: &oracle_ir_grammar::model::ir::Ability) -> bool {
    use oracle_ir_grammar::model::ir::{Ability, ActivationOrigin};
    if let Ability::WithPresentation { ability, .. } = ability {
        cycling_line(ability)
    } else if let Ability::Scoped { ability, .. } = ability {
        cycling_line(ability)
    } else {
        matches!(
            ability,
            Ability::Activated {
                origin: ActivationOrigin::Cycling { .. },
                ..
            }
        )
    }
}

// Keep the qualified operand in the lowered keyword; this classification is
// only for attributing source shared by neighboring printed keywords.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HexproofKind {
    Other,
    Plain,
    Qualified,
}

fn hexproof_kind(ability: &oracle_ir_grammar::model::ir::Ability) -> HexproofKind {
    use oracle_ir_grammar::model::ir::{Ability, Keyword};
    let keyword = match ability {
        Ability::WithPresentation { ability, .. } | Ability::Scoped { ability, .. } => {
            return hexproof_kind(ability);
        }
        Ability::Keyword(keyword) => keyword,
        _ => return HexproofKind::Other,
    };
    let mut keyword = keyword;
    while let Keyword::WithReminder { keyword: inner, .. } = keyword {
        keyword = inner.as_ref();
    }
    match keyword {
        Keyword::Hexproof => HexproofKind::Plain,
        Keyword::HexproofFrom(_) => HexproofKind::Qualified,
        _ => HexproofKind::Other,
    }
}

fn split_hexproof_displays(
    kinds: &[HexproofKind],
    lines: &[String],
    name: &str,
    displays: &mut [SourceDisplay],
    ranges: &[Option<std::ops::Range<usize>>],
) {
    // A plain and qualified keyword can both own the same two-line span.
    if kinds == [HexproofKind::Plain, HexproofKind::Qualified]
        && lines.len() == 2
        && displays.len() == 2
        && ranges.len() == 2
        && ranges[0].is_some()
        && ranges[0] == ranges[1]
        && displays[0] == displays[1]
        && let Ok([first, second]) = <[_; 2]>::try_from(chapters::split(displays[0].tokens.clone()))
        && display::plain_text(&first, name) == lines[0]
        && display::plain_text(&second, name) == lines[1]
    {
        displays[0] = first;
        displays[1] = second;
    }
    for (index, pair) in kinds.windows(2).enumerate() {
        if pair != [HexproofKind::Qualified, HexproofKind::Qualified]
            || displays[index] != displays[index + 1]
        {
            continue;
        }
        let tokens = &mut displays[index + 1].tokens;
        if let [
            ..,
            SourceToken::Fixed(RulesTextToken::Text(prefix)),
            word @ SourceToken::Fixed(RulesTextToken::Word(_)),
        ] = tokens.as_slice()
            && prefix == " and from "
        {
            *tokens = vec![
                SourceToken::Fixed(RulesTextToken::Text(prefix.trim_start().to_owned())),
                word.clone(),
            ];
        }
    }
}

#[cfg(test)]
fn printed_lines(
    lowered: Vec<NodeAbility>,
    displays: Vec<SourceDisplay>,
    lines: Vec<String>,
    name: &str,
) -> Result<Vec<NodeLine>, FaceRefusal> {
    let keywords = lowered.iter().map(is_keyword).collect::<Vec<_>>();
    printed_lines_with_keywords(lowered, displays, lines, name, &keywords)
}

/// Repeated protection keywords can all have the full line as their
/// grammar range. Retain the final typed quality as a continuation so
/// the ordinary comma partition can attribute the preceding keywords.
fn split_protection_tail(lowered: &[NodeAbility], displays: &mut [SourceDisplay]) {
    let protection = |node: &NodeAbility| {
        matches!(node,
        NodeAbility::Group(group) if group.kind == oracle_node::GroupKind::Keyword && group.keyword == "Protection")
    };
    for (index, pair) in lowered.windows(2).enumerate() {
        if !pair.iter().all(protection) || displays[index] != displays[index + 1] {
            continue;
        }
        let tokens = &mut displays[index + 1].tokens;
        if let [
            ..,
            SourceToken::Fixed(RulesTextToken::Text(prefix)),
            word @ SourceToken::Fixed(RulesTextToken::Word(_)),
        ] = tokens.as_slice()
            && prefix == " and from "
        {
            *tokens = vec![
                SourceToken::Fixed(RulesTextToken::Text(prefix.trim_start().to_owned())),
                word.clone(),
            ];
        }
    }
}

/// Attribute complete printed lines to their ability, accounting for
/// a keyword list on one line or a single ability across several lines.
#[cfg(test)]
fn printed_lines_with_keywords(
    lowered: Vec<NodeAbility>,
    displays: Vec<SourceDisplay>,
    lines: Vec<String>,
    name: &str,
    keyword_lines: &[bool],
) -> Result<Vec<NodeLine>, FaceRefusal> {
    let ranges = vec![None; lowered.len()];
    printed_lines_with_ranges(lowered, displays, lines, name, keyword_lines, &ranges)
}

#[cfg(test)]
fn printed_lines_with_ranges(
    lowered: Vec<NodeAbility>,
    displays: Vec<SourceDisplay>,
    lines: Vec<String>,
    name: &str,
    keyword_lines: &[bool],
    ranges: &[Option<std::ops::Range<usize>>],
) -> Result<Vec<NodeLine>, FaceRefusal> {
    let hexproof = vec![HexproofKind::Other; lowered.len()];
    printed_lines_with_hexproof(
        lowered,
        displays,
        lines,
        name,
        keyword_lines,
        ranges,
        &hexproof,
    )
}

/// "You may also activate this ability if this card is in your graveyard":
/// the sentence that follows a keyword on its line declares that keyword a
/// second time, for another zone.
fn restates_keyword(ability: &NodeAbility) -> bool {
    matches!(ability, NodeAbility::Group(group)
        if group.kind == oracle_node::GroupKind::Mechanic
            && group.keyword == "Specialize"
            && !group.listed)
}

/// The printed line of a Rulebreaker rule: the line of the rule before it,
/// or the next line with that label.
fn rulebreaker_line(
    previous: Option<&NodeLine>,
    lines: &mut impl Iterator<Item = (usize, String)>,
) -> Result<usize, FaceRefusal> {
    if let Some(previous) = previous
        && matches!(
            previous.ability,
            NodeAbility::DeckRule(CardDeckRestriction::CommanderDeck(_))
        )
    {
        return Ok(previous.line);
    }
    let (line, printed) = lines.next().ok_or(FaceRefusal::MissingLine)?;
    if printed.starts_with("Rulebreaker \u{2014} ") {
        Ok(line)
    } else {
        Err(FaceRefusal::PrintedLine)
    }
}

fn printed_lines_with_hexproof(
    lowered: Vec<NodeAbility>,
    displays: Vec<SourceDisplay>,
    lines: Vec<String>,
    name: &str,
    keyword_lines: &[bool],
    ranges: &[Option<std::ops::Range<usize>>],
    hexproof: &[HexproofKind],
) -> Result<Vec<NodeLine>, FaceRefusal> {
    // Every lowered node must have exactly one attributed display. `zip`
    // alone would silently discard an unmatched node or display.
    if lowered.len() != displays.len()
        || lowered.len() != keyword_lines.len()
        || lowered.len() != ranges.len()
        || lowered.len() != hexproof.len()
    {
        return Err(FaceRefusal::MissingLine);
    }
    let mut lines = lines.into_iter().enumerate();
    // The unread rest of a line of keywords, such as "Flying, vigilance".
    let mut keywords: Option<(usize, String)> = None;
    // The line and text of the last keyword, which a keyword that repeats
    // the tail of its text continues.
    let mut continued: Option<(usize, String)> = None;
    let mut sentences: Option<(usize, String)> = None;
    let mut abilities: Vec<NodeLine> = Vec::with_capacity(lowered.len());
    for (index, ((ability, mut display), keyword_line)) in lowered
        .into_iter()
        .zip(displays)
        .zip(keyword_lines)
        .enumerate()
    {
        let mut text = display::plain_text(&display, name);
        // Only the grammar's identical source range proves shared ownership;
        // equal text alone could be two independently printed abilities.
        if !*keyword_line
            && index > 0
            && (!keyword_lines[index - 1] || restates_keyword(&ability))
            && ranges[index].is_some()
            && ranges[index] == ranges[index - 1]
            && let Some(previous) = abilities.last()
            && previous.display == display
        {
            abilities.push(NodeLine {
                ability,
                line: previous.line,
                source: text,
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
            continue;
        }
        // The card renders its Rulebreaker rules from typed data, and the
        // display spells them without the label. One line can state two.
        if matches!(
            ability,
            NodeAbility::DeckRule(CardDeckRestriction::CommanderDeck(_))
        ) {
            let line = rulebreaker_line(abilities.last(), &mut lines)?;
            abilities.push(NodeLine {
                ability,
                line,
                source: text,
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
            continue;
        }
        // The second cost of "Kicker A and/or B" stands on the line of the
        // first, whose declaration holds both (rule 702.33b).
        if holds_nothing(&ability)
            && let Some(previous) = abilities.last()
            && holds_two_kickers(&previous.ability)
        {
            abilities.push(NodeLine {
                ability,
                line: previous.line,
                source: text,
                display,
                companion_of: None,
                following_lines: Vec::new(),
            });
            continue;
        }
        let line = if *keyword_line {
            // "Protection from red and from green" reads as two keywords,
            // the second of which spells only its own tail of the line
            // (rule 702.16g). It shares the first one's printed text.
            if let Some((line, shared)) = &continued
                && abilities.last().is_some_and(|previous| {
                    shared_quality(&previous.ability, &ability)
                        || (index > 0
                            && hexproof[index - 1..=index]
                                == [HexproofKind::Qualified, HexproofKind::Qualified])
                })
                && shared.ends_with(text.as_str())
                && (text.starts_with("and from ") || text.starts_with("from "))
            {
                // The first keyword's display spells the whole text. Its
                // own tail moves to the continuation, so that each ability
                // spells its part (rule 702.16g).
                let first = abilities
                    .last_mut()
                    .ok_or(FaceRefusal::KeywordContinuation)?;
                let tokens = &mut first.display.tokens;
                let kept = tokens
                    .len()
                    .checked_sub(display.tokens.len())
                    .ok_or(FaceRefusal::KeywordContinuation)?;
                let (
                    Some(SourceToken::Fixed(RulesTextToken::Text(head))),
                    Some(SourceToken::Fixed(RulesTextToken::Text(tail))),
                ) = (tokens.get(kept), display.tokens.first())
                else {
                    return Err(FaceRefusal::KeywordContinuation);
                };
                let head = head
                    .strip_suffix(tail.as_str())
                    .ok_or(FaceRefusal::KeywordContinuation)?
                    .trim_end();
                let head = head.strip_suffix(" and").unwrap_or(head);
                let head = head.trim_end_matches(',').to_owned();
                if tokens[kept + 1..] != display.tokens[1..] {
                    return Err(FaceRefusal::KeywordContinuation);
                }
                tokens.truncate(kept);
                if !head.is_empty() {
                    tokens.push(SourceToken::Fixed(RulesTextToken::Text(head)));
                }
                text.clone_from(shared);
                abilities.push(NodeLine {
                    ability,
                    line: *line,
                    source: text,
                    display,
                    companion_of: None,
                    following_lines: Vec::new(),
                });
                continue;
            }
            let shares_line = keywords.is_some();
            let (line, rest) = keywords
                .take()
                .or_else(|| lines.next())
                .ok_or(FaceRefusal::MissingLine)?;
            let rest = rest
                .strip_prefix(text.as_str())
                .ok_or(FaceRefusal::KeywordPrefix)?;
            // A declared cost needs a clause of its own. A casting
            // trigger with no cost can share a line (e.g. repeated cascade).
            if matches!(&ability, NodeAbility::Group(group) if group.kind == oracle_node::GroupKind::Cast && group.declaration.is_some())
                && (shares_line || !rest.is_empty())
            {
                return Err(FaceRefusal::SharedCastingLine);
            }
            continued = Some((line, text.clone()));
            if rest.starts_with(" and/or ") && holds_two_kickers(&ability) {
                crate::catalog_builder::display::push_text(rest, &mut display.tokens);
            } else if !rest.is_empty() {
                let next = rest
                    .strip_prefix(", ")
                    .or_else(|| rest.strip_prefix("; "))
                    .ok_or(FaceRefusal::KeywordPrefix)?;
                // Each protection quality keeps its typed word. The
                // trailing comma belongs to the preceding fragment.
                if (next.starts_with("from ") || next.starts_with("and from "))
                    && rest.starts_with(", ")
                    && matches!(&ability, NodeAbility::Group(group)
                        if group.kind == oracle_node::GroupKind::Keyword && group.keyword == "Protection")
                {
                    crate::catalog_builder::display::push_text(",", &mut display.tokens);
                }
                keywords = Some((line, next.to_owned()));
            }
            line
        } else {
            continued = None;
            if keywords.is_some() {
                return Err(FaceRefusal::UnconsumedText);
            }
            // The next sentence of a line can be an ability of its own.
            let (line, first) = sentences
                .take()
                .or_else(|| lines.next())
                .ok_or(FaceRefusal::MissingLine)?;
            // Compare each attributed clause independently. Reminder removal
            // leaves padding in the printed source, including before a line
            // break in a mechanic that owns several lines.
            // A modal header and its bullets form one logical line.
            let mut clauses = text.split('\n').peekable();
            let mut append_period = false;
            for actual in std::iter::once(first).chain(lines.by_ref().map(|(_, line)| line)) {
                for part in actual.split('\n') {
                    let clause = clauses.next().ok_or(FaceRefusal::PrintedLine)?;
                    if clauses.peek().is_none()
                        && matches!(ability, NodeAbility::Static(_))
                        && let Some(rest) = next_sentence(part, clause)
                    {
                        sentences = Some((line, rest.to_owned()));
                    } else if part != clause
                        && !part
                            .split(' ')
                            .filter(|word| !word.is_empty())
                            .eq(clause.split(' '))
                    {
                        if clauses.peek().is_some()
                            || part.strip_suffix('.').map(str::trim_end)
                                != Some(clause.strip_suffix('.').unwrap_or(clause))
                        {
                            return Err(FaceRefusal::PrintedLine);
                        }
                        append_period = !clause.ends_with('.');
                    }
                }
                if clauses.peek().is_none() {
                    break;
                }
            }
            if clauses.peek().is_some() {
                return Err(FaceRefusal::MissingLine);
            }
            if append_period {
                crate::catalog_builder::display::push_text(".", &mut display.tokens);
                text.push('.');
            }
            line
        };
        abilities.push(NodeLine {
            ability,
            line,
            source: text,
            display,
            companion_of: None,
            following_lines: Vec::new(),
        });
    }
    if keywords.is_some() || sentences.is_some() || lines.next().is_some() {
        return Err(FaceRefusal::UnconsumedText);
    }
    Ok(abilities)
}

/// What a printed line holds after the sentence `clause`.
fn next_sentence<'a>(part: &'a str, clause: &str) -> Option<&'a str> {
    let rest = part.strip_prefix(clause)?.strip_prefix(' ')?;
    (clause.ends_with('.') && !rest.is_empty()).then_some(rest)
}

/// Coverage that records what a trial binding names.
fn scratch_coverage(card: &NormalizedCard) -> CardCoverage {
    CardCoverage {
        oracle_id: card.oracle_id.clone(),
        local_id: None,
        layout: card.layout,
        status: crate::CoverageStatus::Unsupported,
        syntax_forms: std::collections::BTreeSet::new(),
        mechanic_ids: std::collections::BTreeSet::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        diagnostics: Vec::new(),
    }
}

fn bind_deck_rule(
    rule: crate::CardDeckRestriction,
    name: &str,
    printed: &str,
    index: usize,
    line: usize,
) -> Option<crate::FrameSyntax> {
    let (start, clause) = *crate::compiler_modal::source_clauses(printed).get(line)?;
    crate::compiler::frame_syntax::bind_deck_restriction(rule, name, clause, (index, line, start))
}

/// Bind a cost a casting mechanic declares to the face and to the one
/// printed clause that spells it (rule 118.9). The clause is the evidence
/// the catalog keeps for the cost.
pub(super) fn bind_declaration(
    declaration: &oracle_node::NodeDeclaration,
    face: &mut crate::source::NormalizedFace,
    index: usize,
    printed: &str,
    printed_clause: Option<&str>,
    coverage: &mut CardCoverage,
) -> Option<crate::FrameSyntax> {
    use super::casting::{Declaration, alternative_frames::FrameCost};
    use oracle_node::NodeDeclaration;
    if let NodeDeclaration::GraveyardDiscardPermission(count) = declaration {
        if face.graveyard_discard_permission.is_some() {
            return None;
        }
        let source = printed_clause?;
        let mut clauses = crate::compiler_modal::source_clauses(printed)
            .into_iter()
            .enumerate()
            .filter(|(_, (_, text))| *text == source);
        let (line, (start, text)) = clauses.next()?;
        if clauses.next().is_some() {
            return None;
        }
        let [form] = crate::compiler_graveyard_discard::registry().forms() else {
            return None;
        };
        let frame = crate::compiler::frame_syntax::locate(
            vizier_content_text::syntax::Recognized {
                form,
                value: crate::FrameSyntaxSubject::GraveyardDiscardPermission,
            }
            .into_registered(),
            text,
            (index, line, start),
        );
        face.graveyard_discard_permission = Some(*count);
        crate::compiler_graveyard_discard::record(coverage);
        return Some(frame);
    }
    if let NodeDeclaration::PartnerWith(partner) = declaration {
        let source = printed_clause?;
        let mut clauses = crate::compiler_modal::source_clauses(printed)
            .into_iter()
            .enumerate()
            .filter(|(_, (_, text))| *text == source);
        let (line, (start, text)) = clauses.next()?;
        if clauses.next().is_some() {
            return None;
        }
        return crate::compiler::frame_syntax::bind_partner_with(
            partner,
            text,
            (index, line, start),
        );
    }
    let declaration = match declaration {
        NodeDeclaration::Mutate(cost) => Declaration::Alternative(FrameCost::Mutate(
            crate::compiler_mutate::MutateDeclaration::Cost(cost.clone()),
        )),
        NodeDeclaration::MutateGraveyardPermission => Declaration::Alternative(FrameCost::Mutate(
            crate::compiler_mutate::MutateDeclaration::GraveyardPermission,
        )),
        NodeDeclaration::Kicker(cost, _) => Declaration::Kicker(cost.clone()),
        NodeDeclaration::AlternativeCast(_)
        | NodeDeclaration::GraveyardDiscardPermission(_)
        | NodeDeclaration::AdditionalCosts(_)
        | NodeDeclaration::TargetCountCost(_)
        | NodeDeclaration::ManaForX(_)
        | NodeDeclaration::Maximum(_)
        | NodeDeclaration::Definition(_)
        | NodeDeclaration::Backup { .. }
        | NodeDeclaration::PartnerWith(_) => return None,
        NodeDeclaration::Gift(kind) => {
            if face.gift.is_some() {
                return None;
            }
            let clauses = crate::compiler_modal::source_clauses(printed);
            let mut origins = clauses
                .iter()
                .enumerate()
                .filter_map(|(line, (start, clause))| {
                    crate::compiler_gift::frame(*kind, clause, (index, line, *start))
                });
            let origin = origins.next()?;
            if origins.next().is_some() {
                return None;
            }
            face.gift = Some(*kind);
            return Some(origin);
        }
        NodeDeclaration::Restriction(rule) => Declaration::Restriction(*rule),
        NodeDeclaration::Suspend {
            time_counters,
            mana_cost,
        } => Declaration::Suspend(crate::source::SuspendSpec {
            time_counters: *time_counters,
            mana_cost: mana_cost.clone(),
        }),
        NodeDeclaration::Buyback(cost, additional_costs) => {
            Declaration::Buyback(crate::compiler_buyback::BuybackSpec {
                mana_cost: cost.clone(),
                additional_costs: additional_costs.clone(),
            })
        }
        NodeDeclaration::Splice(qualification, cost, additional_costs) => {
            Declaration::Alternative(FrameCost::Splice(crate::compiler_splice::SpliceSpec {
                qualification: qualification.clone(),
                mana_cost: cost.clone(),
                additional_costs: additional_costs.clone(),
            }))
        }
        NodeDeclaration::Bestow(cost) => Declaration::Alternative(FrameCost::Bestow(cost.clone())),
        NodeDeclaration::Escape {
            mana_cost,
            exile_count,
        } => Declaration::Alternative(FrameCost::Escape(crate::compiler_escape::EscapeSpec {
            mana_cost: mana_cost.clone(),
            exile_count: *exile_count,
        })),
        NodeDeclaration::Mayhem(cost) => {
            Declaration::Alternative(FrameCost::Mayhem(crate::compiler_mayhem::MayhemSpec {
                mana_cost: cost.clone(),
            }))
        }
        NodeDeclaration::Spectacle(cost) => Declaration::Spectacle(cost.clone()),
        NodeDeclaration::Freerunning(cost, additional) => {
            Declaration::Alternative(FrameCost::Freerunning(cost.clone(), additional.clone()))
        }
        NodeDeclaration::Harmonize(cost) => {
            Declaration::Alternative(FrameCost::Harmonize(cost.clone()))
        }
        NodeDeclaration::Prowl(cost) => Declaration::Alternative(FrameCost::Prowl(cost.clone())),
        NodeDeclaration::Sneak(cost) => Declaration::Alternative(FrameCost::Sneak(cost.clone())),
        NodeDeclaration::Disturb(cost) => {
            Declaration::Alternative(FrameCost::Disturb(cost.clone()))
        }
        NodeDeclaration::ConvertedCast(cost) => Declaration::ConvertedCast(cost.clone()),
        NodeDeclaration::Flashback(cost, additional) => {
            Declaration::Flashback(cost.clone(), additional.clone())
        }
        NodeDeclaration::BeamMeUp(cost) => Declaration::BeamMeUp(cost.clone()),
        NodeDeclaration::Madness(cost) => Declaration::Madness(cost.clone()),
        NodeDeclaration::Evoke { mana, exile_color } => {
            Declaration::Evoke(crate::compiler_evoke::EvokeSpec {
                mana_cost: mana.clone(),
                exile_color: *exile_color,
            })
        }
        NodeDeclaration::Miracle(cost) => {
            Declaration::Alternative(FrameCost::Miracle(cost.clone()))
        }
    };
    let clauses = crate::compiler_modal::source_clauses(printed);
    declaration.bind(face, index, &clauses, printed_clause, &mut None, coverage)
}

fn record_cycling_names(
    ability: &NodeAbility,
    card: &NormalizedCard,
    line: usize,
    keyword_positions: &mut Vec<(String, u32)>,
) {
    // An ability that cycles the source functions in the hand and names
    // the cycling keywords the card lists (rule 702.29).
    if let NodeAbility::Activated(activated) = ability
        && activated.activation.zones.as_deref() == Some(&[crate::AbilityZone::Hand])
        && activated.activation.source_disposition == crate::ActivationSourceDisposition::Cycle
    {
        let line = u32::try_from(line).unwrap_or(u32::MAX);
        for name in card
            .keywords
            .iter()
            .filter(|name| name.to_ascii_lowercase().ends_with("cycling"))
        {
            keyword_positions.push((name.clone(), line));
        }
    }
}

/// A face owns its own printed ordinals. Its AST bindings point into
/// the card's shared program and frame arrays.
fn record_ability_word(
    read: &ir::Ability,
    line: usize,
    keyword_positions: &mut Vec<(String, u32)>,
) {
    if let Some(label) = keyword_presentation::presentation_label(read) {
        // An ability word labels its line (rule 207.2c).
        // A numbered word such as "Descend 4" is the word "Descend"
        // the card lists.
        let word = label
            .rsplit_once(' ')
            .filter(|(_, number)| number.chars().all(|digit| digit.is_ascii_digit()))
            .map_or(label, |(word, _)| word);
        keyword_positions.push((word.to_owned(), u32::try_from(line).unwrap_or(u32::MAX)));
    }
}

#[derive(Default)]
struct Assembly {
    emblems: crate::compiler_emblem::Definitions,
    abilities: Vec<crate::CompiledAbility>,
    declared: Vec<crate::FrameSyntax>,
    performed: Vec<&'static str>,
    printed_keywords: Vec<&'static str>,
    grouped: bool,
}

impl Assembly {
    fn bind_face(
        &mut self,
        card: &mut NormalizedCard,
        coverage: &mut CardCoverage,
        index: usize,
        parsed: &ir::Card,
        lowered: NodeFace,
        ruleset: &Ruleset,
    ) -> Result<input::AstFace, Box<CardCoverage>> {
        let abilities = &mut self.abilities;
        let declared = &mut self.declared;
        bands::station_metadata(card, index, &lowered.abilities);
        let mut nodes = Vec::with_capacity(lowered.abilities.len());
        let lowered_printed = lowered.printed;
        let mut keyword_positions = Vec::new();
        let mut inset_lines = 0;
        let mut extra_ordinals = 0;
        let mut exile_link = lowered.exile_link;
        for (ordinal, (mut printed, read)) in lowered
            .abilities
            .into_iter()
            // An intrinsic ability that no text states has no reading.
            .zip(
                parsed
                    .abilities
                    .iter()
                    .map(Some)
                    .chain(std::iter::repeat(None)),
            )
            .enumerate()
        {
            if matches!(printed.ability, NodeAbility::Prototype) {
                nodes.push(input::AstNode {
                    programs: abilities.len()..abilities.len(),
                    frames: declared.len()..declared.len(),
                    companion_of: None,
                    prototype_inset: true,
                    keyword: None,
                });
                inset_lines += 1;
                continue;
            }
            // Materialization removes the inset from both faces' rules
            // text. The physical reading still includes it.
            printed.line -= inset_lines;
            self.performed
                .extend(printed.ability.keyword_actions().iter().copied());
            let frame_start = declared.len();
            if let Some(read) = read {
                record_ability_word(read, printed.line, &mut keyword_positions);
            }
            let NodeLine {
                ability,
                line,
                source,
                display,
                companion_of,
                following_lines,
            } = printed;
            let keyword = match &ability {
                NodeAbility::Keyword(keyword) => Some(keyword.name),
                // The cost a casting mechanic declares belongs to the face.
                NodeAbility::Group(group) => {
                    if let Some(declaration) = &group.declaration
                        && !matches!(
                            declaration,
                            oracle_node::NodeDeclaration::AdditionalCosts(_)
                                | oracle_node::NodeDeclaration::TargetCountCost(_)
                                | oracle_node::NodeDeclaration::ManaForX(_)
                                | oracle_node::NodeDeclaration::Maximum(_)
                                | oracle_node::NodeDeclaration::Definition(_)
                        )
                    {
                        let origin = bind_declaration(
                            declaration,
                            &mut card.faces[index],
                            index,
                            &lowered_printed,
                            Some(&source),
                            coverage,
                        )
                        .ok_or_else(|| {
                            refuse(
                                coverage.clone(),
                                None,
                                Some(line),
                                "declared cost has no unique printed clause",
                            )
                        })?;
                        if let oracle_node::NodeDeclaration::Restriction(rule) = declaration {
                            card.casting_restrictions.insert(*rule);
                        }
                        if let oracle_node::NodeDeclaration::PartnerWith(partner) = declaration
                            && card.partner_with.replace(partner.clone()).is_some()
                        {
                            return Err(refuse(
                                coverage.clone(),
                                None,
                                Some(line),
                                "a second card is named by \"Partner with\"",
                            ));
                        }
                        declared.push(origin);
                    }
                    if group.keyword.is_empty() {
                        None
                    } else if group.listed {
                        Some(group.keyword)
                    } else {
                        // The ability stands for the keyword, which the face's
                        // keyword list does not repeat.
                        card.keywords
                            .retain(|listed| !listed.eq_ignore_ascii_case(group.keyword));
                        None
                    }
                }
                NodeAbility::Activated(activated) => activated.keyword,
                // "Enchant" is the keyword of the enchant ability (rule 702.5a).
                NodeAbility::Enchant(_) => Some("Enchant"),
                NodeAbility::DeckRule(rule) => {
                    let frame = bind_deck_rule(
                        *rule,
                        &card.faces[index].name,
                        &lowered_printed,
                        index,
                        line,
                    )
                    .ok_or_else(|| {
                        refuse(
                            coverage.clone(),
                            None,
                            Some(line),
                            "missing deck rule clause",
                        )
                    })?;
                    card.deck_restrictions.insert(*rule);
                    declared.push(frame);
                    None
                }
                NodeAbility::Prototype => unreachable!("inset bound to both faces"),
                NodeAbility::Spell(body) => body.resolution_keyword.map(|keyword| keyword.name),
                NodeAbility::Triggered(_)
                | NodeAbility::Static(_)
                | NodeAbility::Replacement(_) => None,
            };
            record_cycling_names(&ability, card, line, &mut keyword_positions);
            let spell_header = matches!(&ability, NodeAbility::Spell(body)
                if body.resolution_keyword.is_some());
            let program_line = line + extra_ordinals + usize::from(spell_header);
            // The contributions share the printed line. Reserve their
            // companion slots so a later grant cannot reuse one.
            if let NodeAbility::Static(node) = &ability
                && let Some(grant) = &node.grant
            {
                extra_ordinals += grant.preceding.len();
            }
            let group = super::super::link_group::unused(index, program_line, abilities);
            let template = oracle_node::emblem::compile(&ability, &display, ruleset)
                .map_err(|detail| refuse(coverage.clone(), None, Some(line), detail))?;
            let granted_creators = oracle_node::emblem::granted_creators(&ability);
            let mut compiled = oracle_node::compiled::compiled_ability(
                index,
                program_line,
                group,
                source,
                display,
                ability,
                ruleset,
            )
            .map_err(|error| {
                refuse(
                    coverage.clone(),
                    Some((index, card.faces[index].oracle_text.len())),
                    Some(line),
                    format!("node lowering emitted IR the ruleset refuses: {error}"),
                )
            })?;
            display::bind_corrupted(&card.keywords, &mut keyword_positions, &mut compiled);
            if let Some(link) = &mut exile_link {
                link.assign(ordinal, group, &mut compiled);
            }
            // Reconfigure has an attach and a detach for each alternative.
            // Reserve one command ordinal for every complete activation.
            if compiled
                .first()
                .is_some_and(|part| part.mechanic_id == "attachment.reconfigure_attach")
            {
                for (offset, part) in (0_u32..).zip(&mut compiled) {
                    part.ordinal += offset;
                }
                extra_ordinals += compiled.len() - 1;
            }
            if let Some((owner, context)) = &lowered.maximum
                && *owner == line
            {
                context.record(&mut compiled);
            }
            if !oracle_node::emblem::bind(&mut self.emblems, &compiled, template) {
                return Err(refuse(
                    coverage.clone(),
                    None,
                    Some(line),
                    "ambiguous emblem creator",
                ));
            }
            oracle_node::emblem::bind_granted(
                &mut self.emblems,
                &compiled,
                program_line,
                granted_creators,
                ruleset,
            )
            .map_err(|detail| refuse(coverage.clone(), None, Some(line), detail))?;
            let start = abilities.len();
            for compiled in compiled {
                record(coverage, abilities, compiled);
            }
            for row in following_lines {
                self.performed
                    .extend(row.ability.keyword_actions().iter().copied());
                let compiled = oracle_node::compiled::compiled_ability(
                    index,
                    row.line,
                    super::super::link_group::unused(index, row.line, abilities),
                    row.source,
                    row.display,
                    row.ability,
                    ruleset,
                )
                .map_err(|error| {
                    refuse(
                        coverage.clone(),
                        Some((index, card.faces[index].oracle_text.len())),
                        Some(row.line),
                        format!("unverified staged ability: {error}"),
                    )
                })?;
                for compiled in compiled {
                    record(coverage, abilities, compiled);
                }
            }
            if let Some(name) = keyword {
                // A printed keyword joins the face's keyword list at its line.
                if !card
                    .keywords
                    .iter()
                    .any(|listed| listed.eq_ignore_ascii_case(name))
                {
                    card.keywords.push(name.to_owned());
                }
                self.printed_keywords.push(name);
                keyword_positions.push((name.to_owned(), u32::try_from(line).unwrap_or(u32::MAX)));
            }
            nodes.push(input::AstNode {
                programs: start..abilities.len(),
                frames: frame_start..declared.len(),
                companion_of,
                prototype_inset: false,
                keyword,
            });
        }
        add_intrinsics(card, index, ruleset, coverage, abilities)?;
        // The engine resolves one spell ability of a face. A second one
        // would be lost.
        let spells = abilities.iter().filter(|ability| {
            usize::try_from(ability.face_index) == Ok(index)
                && ability.intrinsic
                && ability.spec.kind == crate::AbilityKind::Spell
                && !ability
                    .spec
                    .effects
                    .contains(&crate::EffectSpec::AuraAttachment)
        });
        if spells.take(2).count() > 1 {
            return Err(refuse(
                coverage.clone(),
                None,
                None,
                "a second spell ability of one face",
            ));
        }
        // Preserve printed order for keywords that share a line.
        self.grouped |= card.faces.len() == 1
            && keyword_positions
                .windows(2)
                .any(|pair| pair[0].1 == pair[1].1);
        let binding = input::AstFace::new(parsed, nodes, keyword_positions).map_err(|_| {
            refuse(
                coverage.clone(),
                None,
                None,
                "cannot bind the Oracle AST face",
            )
        })?;
        Ok(binding)
    }
}

pub(super) fn compile(
    mut card: NormalizedCard,
    mut coverage: CardCoverage,
    readings: &[FaceReading],
    lowered: Vec<NodeFace>,
    ruleset: &Ruleset,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let mut assembly = Assembly::default();
    let mut faces = Vec::with_capacity(card.faces.len());
    // A prototype has a single printed reading. Bind its ordinary
    // abilities separately to the two sets of characteristics.
    let mut lowered = lowered;
    let mut link_inputs = oracle_node::LinkInputs::default();
    for face in &mut lowered {
        link_inputs
            .card_names
            .append(&mut face.link_inputs.card_names);
        link_inputs
            .token_links
            .merge(std::mem::take(&mut face.link_inputs.token_links))
            .map_err(|detail| refuse(coverage.clone(), None, None, detail))?;
    }
    let kicker_costs = lowered
        .iter()
        .map(|face| {
            face.abilities.iter().find_map(|line| match &line.ability {
                NodeAbility::Group(group) => match &group.declaration {
                    Some(oracle_node::NodeDeclaration::Kicker(cost, components)) => {
                        Some((cost.clone(), components.clone()))
                    }
                    _ => None,
                },
                _ => None,
            })
        })
        .collect::<Vec<_>>();
    // Components other than mana are a fact of the face, as its kicker
    // cost is.
    for (face, kicker) in card.faces.iter_mut().zip(&kicker_costs) {
        if let Some((_, components)) = kicker {
            face.kicker_additional_costs.clone_from(components);
        }
    }
    let kicker_costs = kicker_costs
        .into_iter()
        .map(|kicker| kicker.map(|(cost, _)| cost))
        .gather::<Vec<_>>();
    if card.layout == Layout::Prototype {
        lowered.push(lowered[0].clone());
    }
    for (index, face) in lowered.into_iter().enumerate() {
        let read = if card.layout == Layout::Prototype {
            &readings[0]
        } else {
            &readings[index]
        };
        faces.push(assembly.bind_face(
            &mut card,
            &mut coverage,
            index,
            &read.card,
            face,
            ruleset,
        )?);
    }
    if crate::compiler_room::has_room_faces(&card) {
        crate::compiler_room::assign_ordinals(&mut assembly.abilities);
    }
    let Assembly {
        emblems,
        abilities,
        declared,
        performed,
        printed_keywords,
        grouped,
    } = assembly;
    keyword_metadata::normalize(
        &mut card,
        &[],
        &abilities,
        keyword_metadata::has_bare_equip(&readings[0].card),
        readings
            .iter()
            .any(|reading| keyword_metadata::mills(&reading.card)),
    );
    // The metadata drops a few keywords that no frame origin names. A
    // node-lowered keyword is printed, so the face keeps it.
    keyword_metadata::normalize_hexproof(&mut card, printed_keywords.iter().copied());
    for name in printed_keywords {
        if !card
            .keywords
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(name))
        {
            card.keywords.push(name.to_owned());
        }
    }
    if grouped {
        keyword_metadata::order_by_printing(&mut card);
    }
    let kicker_costs = if card.layout == Layout::Prototype {
        vec![None; faces.len()]
    } else {
        kicker_costs
    };
    if let Err(detail) = finish_keywords(
        &mut card,
        &mut coverage,
        &[],
        &faces,
        &abilities,
        &kicker_costs,
        &performed,
    ) {
        return Err(refuse(coverage, None, None, detail));
    }
    let mut compiled = finish::finish_card(
        card,
        abilities,
        kicker_costs,
        input::FrameInput::OracleGrammar {
            frames: declared,
            token_links: link_inputs.token_links,
            faces,
        },
        coverage,
        ruleset,
    )?;
    compiled.selection_names = link_inputs.card_names;
    compiled.emblems = emblems;
    if let Err(detail) = crate::oracle_node::command_card::place(&mut compiled)
        .and_then(|()| crate::oracle_node::attraction::check(&compiled))
    {
        let location = Some((0, compiled.card.faces[0].oracle_text.len()));
        return Err(refuse(compiled.coverage, location, None, detail));
    }
    finish_oracle_source(compiled)
}

pub(super) fn standalone_display(
    engine: &Engine,
    face: &SourceFace,
    read: &FaceReading,
) -> Result<SourceDisplay, String> {
    let mut displays = display::attribute(engine, face, read, 1)?;
    displays
        .pop()
        .ok_or_else(|| "Missing casting declaration display".into())
}

/// The diagram owns the label and exits. Attribute just the instructions
/// to the selected body, retaining the words that text changes may affect.
pub(super) fn room_display(
    engine: &Engine,
    face: &SourceFace,
    read: &FaceReading,
) -> Result<SourceDisplay, String> {
    if read.card.abilities.len() != 1 {
        return Err("Dungeon room needs one bound effect program".into());
    }
    let mut displays = display::attribute(engine, face, read, 1)?;
    let Some(display) = displays.pop() else {
        return Err("Missing dungeon room display".into());
    };
    if display::plain_text(&display, &face.name) != face.text {
        return Err("Dungeon room display differs from its printed effect".into());
    }
    Ok(display)
}

pub(in crate::compiler) fn record(
    coverage: &mut CardCoverage,
    abilities: &mut Vec<crate::CompiledAbility>,
    compiled: crate::CompiledAbility,
) {
    coverage.syntax_forms.insert(compiled.syntax_form.clone());
    coverage.mechanic_ids.insert(compiled.mechanic_id.clone());
    if compiled.resolution_subgame.is_some() {
        coverage
            .required_capabilities
            .insert(vizier_rules::Capability::Subgames);
    }
    coverage.required_capabilities.extend(
        std::iter::once(&compiled.program)
            .chain(compiled.condition_program.iter())
            .chain(
                compiled
                    .activation_cost_adjustment
                    .iter()
                    .map(|adjustment| &adjustment.program),
            )
            .chain(compiled.static_value.iter().map(|value| &value.program))
            .chain(compiled.target_bound_programs())
            .chain(compiled.payment_preparation_program.iter())
            .chain(compiled.payment_alternate_program.iter())
            .chain(compiled.event_body.iter())
            .chain(compiled.modes.iter().map(|mode| &mode.program))
            .chain(
                compiled
                    .spec
                    .mode_choice
                    .iter()
                    .filter_map(|choice| choice.extension.maximum_condition.as_ref())
                    .filter_map(crate::ModeCountSpec::program),
            )
            .flat_map(|program| program.required_capabilities.iter().copied()),
    );
    abilities.push(compiled);
}

fn add_intrinsics(
    card: &NormalizedCard,
    index: usize,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
    abilities: &mut Vec<crate::CompiledAbility>,
) -> Result<(), Box<CardCoverage>> {
    if crate::compiler_room::has_room_faces(card) {
        add_unlock(&card.faces[index], index, ruleset, coverage, abilities)?;
    }
    add_intrinsic_mana(&card.faces[index], index, ruleset, coverage, abilities)
}

fn add_unlock(
    face: &crate::source::NormalizedFace,
    index: usize,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
    abilities: &mut Vec<crate::CompiledAbility>,
) -> Result<(), Box<CardCoverage>> {
    let symbols = face
        .mana_symbols
        .iter()
        .map(|symbol| crate::compiler_activated::parse_mana_symbol(symbol))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            refuse(
                coverage.clone(),
                None,
                None,
                "Unsupported Room unlock mana cost".to_owned(),
            )
        })?;
    let side = if index == 0 {
        crate::RoomDoor::Left
    } else {
        crate::RoomDoor::Right
    };
    let ordinal = basic_land_mana::next_ordinal(abilities, index);
    let compiled = oracle_node::compiled::compiled_ability(
        index,
        ordinal,
        super::super::link_group::unused(index, ordinal, abilities),
        String::new(),
        SourceDisplay { tokens: Vec::new() },
        oracle_node::activation::unlock_door(crate::ManaCostExpr { symbols }, side),
        ruleset,
    )
    .map_err(|error| {
        refuse(
            coverage.clone(),
            None,
            None,
            format!("invalid Room unlock: {error}"),
        )
    })?;
    let [mut unlock] = <[_; 1]>::try_from(compiled).expect("one intrinsic door action");
    unlock.display = None;
    "structured.room_unlock".clone_into(&mut unlock.syntax_form);
    "room.unlock".clone_into(&mut unlock.mechanic_id);
    record(coverage, abilities, unlock);
    Ok(())
}

/// Each basic land type supplies its own unrestricted tap ability (rule
/// 305.6), even if the land has other mana abilities. A printed equivalent
/// supplies it once. Companion programs never replace an intrinsic ability.
fn add_intrinsic_mana(
    face: &crate::source::NormalizedFace,
    index: usize,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
    abilities: &mut Vec<crate::CompiledAbility>,
) -> Result<(), Box<CardCoverage>> {
    if !basic_land_mana::has_intrinsic_mana(face) {
        return Ok(());
    }
    let mut ordinal = basic_land_mana::next_ordinal(abilities, index);
    for color in crate::compiler_numeric::basic_land_colors(&face.type_line.subtypes) {
        let compiled = oracle_node::compiled::compiled_ability(
            index,
            ordinal,
            super::super::link_group::unused(index, ordinal, abilities),
            String::new(),
            SourceDisplay { tokens: Vec::new() },
            oracle_node::mana::intrinsic(color),
            ruleset,
        )
        .map_err(|error| {
            refuse(
                coverage.clone(),
                None,
                None,
                format!("invalid intrinsic mana program: {error}"),
            )
        })?;
        let [mut intrinsic] = <[_; 1]>::try_from(compiled).expect("one intrinsic mana ability");
        if abilities.iter().any(|ability| {
            ability.face_index == intrinsic.face_index
                && ability.intrinsic
                && ability.spec == intrinsic.spec
                && ability.program == intrinsic.program
        }) {
            continue;
        }
        // The ability has no printed clause or source display. The type
        // line provides the rule and the catalog groups the reminder text.
        intrinsic.display = None;
        "structured.basic_land_mana".clone_into(&mut intrinsic.syntax_form);
        "mana.add_one".clone_into(&mut intrinsic.mechanic_id);
        record(coverage, abilities, intrinsic);
        ordinal += 1;
    }
    Ok(())
}

fn empty_face(
    face: &crate::source::NormalizedFace,
    printed: String,
    room: bool,
) -> Result<NodeFace, FaceRefusal> {
    // An empty reading cannot stand for unconsumed rules text. Only
    // vanilla creatures, lands with intrinsic mana and Room doors with
    // an intrinsic unlock ability need no printed clauses.
    if !printed.trim().is_empty() {
        return Err(FaceRefusal::UnconsumedText);
    }
    if !room
        && !basic_land_mana::has_intrinsic_mana(face)
        && !face
            .type_line
            .card_types
            .iter()
            .any(|kind| kind == "Creature")
    {
        return Err(FaceRefusal::EmptyFace);
    }
    Ok(NodeFace {
        maximum: None,
        exile_link: None,
        abilities: Vec::new(),
        link_inputs: oracle_node::LinkInputs::default(),
        printed,
    })
}

fn has_unique_entry_color(lowered: &[NodeAbility]) -> bool {
    let entry_color = lowered
        .iter()
        .filter_map(|ability| {
            let NodeAbility::Replacement(node) = ability else {
                return None;
            };
            let choices = vizier_content_magic::decode_static_operation(&node.program)
                .ok()?
                .entry_value_choices();
            (!choices.is_empty()).then_some(choices)
        })
        .gather::<Vec<_>>();
    // Entry slots are numbered within each value domain. A land type
    // and an opponent do not compete with the single color at slot zero.
    matches!(entry_color.as_slice(), [choices]
        if choices.iter().filter(|kind| **kind == crate::EntryValueKind::Color).count() == 1)
}

/// Two players' prohibitions in one sentence are two abilities of one
/// printed line. Each takes the whole sentence as its text.
fn join_prohibition_displays(
    lowered: &[NodeAbility],
    source: &SourceFace,
    ranges: &mut [Option<std::ops::Range<usize>>],
    displays: &mut [SourceDisplay],
) -> Result<(), FaceRefusal> {
    let prohibition = |ability: &NodeAbility| {
        matches!(ability, NodeAbility::Static(node) if matches!(
            vizier_content_magic::decode_static_restriction(&node.program),
            Ok(vizier_content_magic::StaticRestriction::Prohibition { .. })
        ))
    };
    for second in 1..lowered.len().min(ranges.len()).min(displays.len()) {
        let first = second - 1;
        if prohibition(&lowered[first])
            && prohibition(&lowered[second])
            && let (Some(left), Some(right)) = (&ranges[first], &ranges[second])
            && source.text.get(left.end..right.start) == Some(" and ")
        {
            join_displays(first, second, source, ranges, displays, |_| true)?;
            // The sentence ends after the second clause.
            for index in [first, second] {
                if let Some(range) = &mut ranges[index]
                    && source.text[range.end..].starts_with('.')
                {
                    range.end += 1;
                    crate::catalog_builder::display::push_text(".", &mut displays[index].tokens);
                }
            }
        }
    }
    Ok(())
}

/// "Reveal the first card you draw each turn. Whenever you reveal ..." is one
/// printed line of linked abilities (rule 607.2). Each linked trigger is
/// attributed the whole line, which the reveal rule then shares.
fn join_reveal_displays(
    lowered: &[NodeAbility],
    ranges: &mut [Option<std::ops::Range<usize>>],
    displays: &mut [SourceDisplay],
) -> Result<(), FaceRefusal> {
    let count = lowered.len().min(ranges.len()).min(displays.len());
    let reveals = |ability: &NodeAbility| {
        matches!(ability, NodeAbility::Static(node) if matches!(
            vizier_content_magic::decode_static_restriction(&node.program),
            Ok(vizier_content_magic::StaticRestriction::RevealFirstDraw { .. })
        ))
    };
    let linked = |ability: &NodeAbility| {
        matches!(ability, NodeAbility::Triggered(triggered)
            if triggered.trigger.spec.event
                == crate::TriggerEventKind::PlayerAction(crate::PlayerAction::RevealFirstDraw))
    };
    for first in 0..count {
        if !reveals(&lowered[first]) {
            continue;
        }
        let Some(whole) = ranges.get(first + 1).filter(|_| first + 1 < count) else {
            return Err(FaceRefusal::Attribution);
        };
        let Some(whole) = whole.clone() else {
            return Err(FaceRefusal::Attribution);
        };
        if !linked(&lowered[first + 1])
            || !ranges[first]
                .as_ref()
                .is_some_and(|own| whole.start <= own.start && own.end <= whole.end)
        {
            return Err(FaceRefusal::Attribution);
        }
        ranges[first] = Some(whole);
        displays[first] = displays[first + 1].clone();
    }
    Ok(())
}

/// Give two consecutive abilities of one printed line the joint range and
/// text, which proves that they share the line.
fn join_displays(
    first: usize,
    second: usize,
    source: &SourceFace,
    ranges: &mut [Option<std::ops::Range<usize>>],
    displays: &mut [SourceDisplay],
    joins: impl Fn(&str) -> bool,
) -> Result<(), FaceRefusal> {
    if second != first + 1 {
        return Err(FaceRefusal::Attribution);
    }
    if ranges[first] == ranges[second] && displays[first] == displays[second] {
        return Ok(());
    }
    let (Some(left), Some(right)) = (&ranges[first], &ranges[second]) else {
        return Err(FaceRefusal::Attribution);
    };
    let Some(gap) = source
        .text
        .get(left.end..right.start)
        .filter(|gap| joins(gap))
    else {
        return Err(FaceRefusal::Attribution);
    };
    let combined_range = left.start..right.end;
    let mut combined = displays[first].clone();
    crate::catalog_builder::display::push_text(gap, &mut combined.tokens);
    combined
        .tokens
        .extend(displays[second].tokens.iter().cloned());
    displays[first] = combined.clone();
    displays[second] = combined;
    ranges[first] = Some(combined_range.clone());
    ranges[second] = Some(combined_range);
    Ok(())
}

#[cfg(test)]
#[path = "oracle_node_card_bounded_cost_tests.rs"]
mod bounded_cost_tests;

#[cfg(test)]
#[path = "oracle_node_card_omen_tests.rs"]
mod omen_tests;
