//! The abilities that a creating instruction gives its token (rules 111.3
//! and 111.4). The owner that lowers an ability on a card lowers it here,
//! with the token as its source. This owner adds only what a token lacks:
//! the printed text of the ability, which the creating text quotes or names.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_content_magic::RulesTextToken;
use vizier_core::Hash256;

use super::super::context::{Host, Lowered, Lowering, NodeCapability, PrintedFace};
use super::super::{NodeAbility, frame, keyword, mechanic};
use super::token_links::{self, TokenAbility};
use crate::gather::Gather as _;
use crate::{AbilityAst, GrantedKeyword, PermanentType, SourceDisplay, SourceToken};

/// The hosts of an Aura token that its creation attaches.
#[derive(Clone, Copy)]
pub(in crate::oracle_node) struct Aura<'a> {
    pub types: &'a [PermanentType],
    pub host: Option<Host>,
}

/// The printed facts of the token that has the abilities.
#[derive(Clone, Copy)]
pub(in crate::oracle_node) struct Face<'a> {
    /// The given name, or nothing for a token named by its subtypes.
    pub name: &'a str,
    pub card_types: &'a [CardType],
    pub subtypes: &'a [SubType],
    pub aura: Option<Aura<'a>>,
}

/// The abilities that a creating instruction gives its token.
#[derive(Default)]
pub(in crate::oracle_node) struct Granted {
    pub keywords: Vec<GrantedKeyword>,
    pub abilities: Vec<AbilityAst>,
    pub identities: BTreeMap<usize, Hash256>,
    pub links: Vec<(usize, TokenAbility)>,
    /// The printed abilities followed a separate sentence.
    pub sentence: bool,
}

/// What one printed ability of a token is.
enum Read {
    Marker(GrantedKeyword),
    Node(Box<NodeAbility>, SourceDisplay),
}

/// Lower the printed abilities of a token, or of a copy exception that adds
/// abilities (rule 707.9a). Linear in the abilities.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    face: Face<'_>,
    printed: &[ir::Ability],
) -> Lowered<Granted> {
    let chapter = lowering.quotes.chapter;
    let quotations = lowering
        .display
        .and_then(|get| get())
        .map(|display| {
            // A Saga's text holds the quotations of every chapter.
            chapter
                .map(|number| quotations(&chapter_text(display, number)))
                .filter(|quotes| !quotes.is_empty())
                .unwrap_or_else(|| quotations(display))
        })
        .unwrap_or_default();
    let quoted = printed.iter().filter(|ability| is_quoted(ability)).count();
    let instruction = lowering.quotes;
    let total = instruction.total.unwrap_or(quoted);
    let mut next = if instruction.total.is_some() {
        instruction.next
    } else {
        0
    };
    let mut granted = Granted::default();
    let lowered = lowering.each("abilities", printed, |lowering, ability| {
        let quotation = if is_quoted(ability) {
            next += 1;
            attributed(&quotations, total, next - 1)
        } else {
            None
        };
        let inner = unwrapped(ability);
        if let Some(aura) = face.aura
            && matches!(inner, ir::Ability::Enchant { .. })
        {
            granted.abilities.push(crate::compiler_aura::aura(
                crate::TargetSpecPredicate::PermanentTypes(aura.types.to_vec()),
            ));
            return Ok(());
        }
        match one(lowering, face, ability, inner, quotation)? {
            Read::Marker(marker) => granted.keywords.push(marker),
            Read::Node(node, display) => {
                link(lowering, &mut granted, ability, &node, &display)?;
                // A token with flanking also has the marker that other
                // flanking abilities test (rule 702.25a).
                if let ir::Ability::Keyword(printed) = inner
                    && keyword::has_marker(printed)
                    && !granted.keywords.contains(&GrantedKeyword::Flanking)
                {
                    granted.keywords.push(GrantedKeyword::Flanking);
                }
            }
        }
        Ok(())
    });
    if instruction.total.is_some() {
        lowering.quotes.next = next;
    }
    lowered?;
    Ok(granted)
}

fn one(
    lowering: &mut Lowering,
    face: Face<'_>,
    ability: &ir::Ability,
    inner: &ir::Ability,
    quotation: Option<SourceDisplay>,
) -> Lowered<Read> {
    if let ir::Ability::Keyword(printed) = inner
        && let Some(marker) = lowering.trial(|lowering| keyword::marker(lowering, printed))
    {
        return Ok(Read::Marker(marker));
    }
    if is_changeling(inner) {
        return Ok(Read::Marker(GrantedKeyword::Changeling));
    }
    if let Some(marker) = lowering.trial(|lowering| mechanic::granted_keyword(lowering, inner)) {
        return Ok(Read::Marker(marker));
    }
    let printed_face = PrintedFace {
        name: face.name.to_owned(),
        artifact_creature: face
            .card_types
            .iter()
            .any(|kind| matches!(kind, CardType::Artifact))
            && face
                .card_types
                .iter()
                .any(|kind| matches!(kind, CardType::Creature)),
        modal_spell: false,
        reveals_top: false,
        // The other abilities of the token are not read here.
        devours_other_than_creatures: true,
        optional_cost: None,
        card_types: face.card_types.to_vec(),
    };
    let node = lowering.on_token(
        host(face.subtypes).or_else(|| face.aura.and_then(|aura| aura.host)),
        printed_face,
        quotation.as_ref(),
        |token| {
            let node = frame::lower_ability(token, ability)?;
            let node = super::super::continuous::check_grant_links(token, ability, node)?;
            // No other ability of a token supplies or reads a value of
            // this one.
            if token.reads_card_link() || token.forest_definition.is_some() || token.meld.is_some()
            {
                return Err(token.refuse(
                    "Ability",
                    ability,
                    NodeCapability::Binding("token ability link"),
                ));
            }
            Ok(node)
        },
    )?;
    let display = quotation.or_else(|| keyword_text(inner)).or_else(|| {
        face.name
            .is_empty()
            .then(|| super::rules::predefined_text(face.card_types, face.subtypes, inner))?
    });
    let Some(display) = display else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine(
                "token ability text that no quotation, keyword or rule of the token gives",
            ),
        ));
    };
    Ok(Read::Node(Box::new(node), display))
}

/// Compile one node and give each compiled definition the next ordinal of
/// the token.
fn link(
    lowering: &mut Lowering,
    granted: &mut Granted,
    ability: &ir::Ability,
    node: &NodeAbility,
    display: &SourceDisplay,
) -> Lowered<()> {
    if matches!(
        unwrapped(ability),
        ir::Ability::Spell { .. } | ir::Ability::Enchant { .. }
    ) {
        // An Aura token needs a host as it enters (rule 303.4f).
        let capability = if matches!(unwrapped(ability), ir::Ability::Enchant { .. }) {
            NodeCapability::Engine("host of an Aura token")
        } else {
            NodeCapability::Slot("token ability")
        };
        return Err(lowering.refuse("Ability", ability, capability));
    }
    let first = granted.abilities.len();
    let fallback;
    let ruleset = if let Some(ruleset) = lowering.ruleset {
        ruleset
    } else {
        fallback = crate::default_ruleset().map_err(|_| {
            lowering.refuse("Ability", ability, NodeCapability::Binding("token ruleset"))
        })?;
        &fallback
    };
    let compiled = token_links::compile_node(node, display, 0, first, ruleset)
        .ok()
        .filter(|compiled| {
            !compiled.is_empty()
                && compiled
                    .iter()
                    .all(|ability| ability.spec.kind != crate::AbilityKind::Spell)
        });
    let Some(compiled) = compiled else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("a token ability text that compiles to no permanent ability"),
        ));
    };
    for (index, part) in compiled.into_iter().enumerate() {
        let slot = granted.abilities.len();
        granted.identities.insert(slot, part.evidence_hash());
        granted.links.push((
            slot,
            TokenAbility {
                node: node.clone(),
                display: display.clone(),
                first,
                index,
            },
        ));
        granted.abilities.push(part.ast);
    }
    Ok(())
}

/// Changeling defines the types of the token, which holds it as a marker
/// (rule 702.73a), printed as a keyword or as its static ability.
fn is_changeling(ability: &ir::Ability) -> bool {
    if keyword::characteristic(ability).is_some_and(|intrinsic| intrinsic.name == "Changeling") {
        return true;
    }
    let ir::Ability::Keyword(mut printed) = ability.clone() else {
        return false;
    };
    while let ir::Keyword::WithReminder { keyword, .. } = printed {
        printed = *keyword;
    }
    matches!(printed, ir::Keyword::Changeling)
}

fn unwrapped(ability: &ir::Ability) -> &ir::Ability {
    let mut inner = ability;
    while let ir::Ability::WithPresentation { ability, .. } = inner {
        inner = ability;
    }
    inner
}

/// The creating text prints a keyword by its name and every other ability in
/// quotation marks.
pub(in crate::oracle_node) fn is_quoted(ability: &ir::Ability) -> bool {
    let inner = unwrapped(ability);
    if let ir::Ability::Activated { origin, .. } = inner {
        return matches!(origin, ir::ActivationOrigin::Ordinary);
    }
    !matches!(
        inner,
        ir::Ability::Keyword(_) | ir::Ability::Mechanic { .. }
    )
}

/// The quotations of a creating text, in printed order. A quotation inside a
/// quotation has single quotation marks, which become the outer marks of the
/// ability of the inner token.
fn quotations(display: &SourceDisplay) -> Vec<SourceDisplay> {
    let outer = super::super::attachment::granted_displays(display);
    if !outer.is_empty() {
        return outer;
    }
    let tokens = display
        .tokens
        .iter()
        .map(|token| {
            if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
                SourceToken::Fixed(RulesTextToken::Text(double_marks(text)))
            } else {
                token.clone()
            }
        })
        .gather();
    super::super::attachment::granted_displays(&SourceDisplay { tokens })
}

/// The lines of a Saga's text whose header names the chapter (rule 714.2).
fn chapter_text(display: &SourceDisplay, chapter: u32) -> SourceDisplay {
    const NUMERALS: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    let numeral = usize::try_from(chapter)
        .ok()
        .and_then(|number| NUMERALS.get(number.checked_sub(1)?));
    let mut tokens = Vec::new();
    let mut selected = false;
    let mut line_starts = true;
    for token in &display.tokens {
        if let SourceToken::Fixed(RulesTextToken::Text(text)) = token {
            for (index, part) in text.split('\n').enumerate() {
                if index != 0 {
                    selected = false;
                    line_starts = true;
                }
                if part.is_empty() {
                    continue;
                }
                if line_starts {
                    selected = part.split_once(" \u{2014} ").is_some_and(|(header, _)| {
                        header.split(", ").any(|name| Some(&name) == numeral)
                    });
                    line_starts = false;
                }
                if selected {
                    tokens.push(SourceToken::Fixed(RulesTextToken::Text(part.to_owned())));
                }
            }
        } else {
            line_starts = false;
            if selected {
                tokens.push(token.clone());
            }
        }
    }
    SourceDisplay { tokens }
}

/// An opening mark follows a space. A closing mark follows a period or a
/// comma. An apostrophe has neither.
fn double_marks(text: &str) -> String {
    let mut previous = ' ';
    text.chars()
        .map(|current| {
            let mark = current == '\'' && matches!(previous, ' ' | '.' | ',');
            previous = current;
            if mark { '"' } else { current }
        })
        .collect()
}

/// The quotation of the quoted ability at `index`. Equal quotations need no
/// order.
fn attributed(quotations: &[SourceDisplay], total: usize, index: usize) -> Option<SourceDisplay> {
    if quotations.len() == total {
        return quotations.get(index).cloned();
    }
    let first = quotations.first()?;
    quotations
        .iter()
        .all(|other| other == first)
        .then(|| first.clone())
}

/// The text of a keyword that a creating text names: its name, then its
/// number or its mana cost.
fn keyword_text(ability: &ir::Ability) -> Option<SourceDisplay> {
    let text = |value: String| SourceToken::Fixed(RulesTextToken::Text(value));
    let mut tokens = Vec::new();
    let mut symbols: &[ir::ManaSymbol] = &[];
    if let ir::Ability::Mechanic {
        mechanic,
        cost,
        amount,
        filter: _,
    } = ability
    {
        tokens.push(text(format!("{mechanic:?}")));
        if let Some(ir::Expr::Constant(amount)) = amount {
            tokens.push(text(format!(" {amount}")));
        }
        if let Some(cost) = cost {
            symbols = mana_only(cost)?;
        }
    } else if let ir::Ability::Activated { origin, cost, .. } = ability {
        if matches!(origin, ir::ActivationOrigin::Equip) {
            tokens.push(text("Equip".to_owned()));
            symbols = mana_only(cost)?;
        } else if matches!(origin, ir::ActivationOrigin::Crew) {
            let [ir::CostPart::Constrained { constraints, .. }] = cost.parts.as_slice() else {
                return None;
            };
            let [
                ir::SelectionConstraint::TotalProperty {
                    amount: ir::Expr::Constant(power),
                    ..
                },
            ] = constraints.as_slice()
            else {
                return None;
            };
            tokens.push(text(format!("Crew {power}")));
        } else {
            return None;
        }
    } else if let ir::Ability::Keyword(printed) = ability {
        let mut printed = printed;
        while let ir::Keyword::WithReminder { keyword, .. } = printed {
            printed = keyword;
        }
        if matches!(printed, ir::Keyword::Prowess) {
            tokens.push(text("Prowess".to_owned()));
        } else if matches!(printed, ir::Keyword::Flanking) {
            tokens.push(text("Flanking".to_owned()));
        } else if let ir::Keyword::Ward(cost) = printed {
            tokens.push(text("Ward".to_owned()));
            symbols = mana_only(cost)?;
        } else if let ir::Keyword::Protection(quality) = printed {
            tokens.push(text(format!("Protection from {}", color_names(quality)?)));
        } else {
            return None;
        }
    } else {
        return None;
    }
    if !symbols.is_empty() {
        tokens.push(text(" ".to_owned()));
    }
    for symbol in symbols {
        // Activation lowering drops a zero, which the text prints.
        let symbol = if matches!(symbol, ir::ManaSymbol::Generic(0)) {
            crate::ManaSymbol::Generic(0)
        } else {
            super::super::activation::lower_symbol(&mut Lowering::default(), symbol).ok()??
        };
        tokens.push(SourceToken::Fixed(RulesTextToken::ManaSymbol(symbol)));
    }
    Some(SourceDisplay { tokens })
}

/// The words of a protection quality that names one fixed color.
fn color_names(quality: &ir::Protection) -> Option<&'static str> {
    let ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter: ir::ObjectFilter::Color(color),
    } = quality
    else {
        return None;
    };
    match super::super::vocabulary::fixed_color(color)? {
        crate::ManaColor::White => Some("white"),
        crate::ManaColor::Blue => Some("blue"),
        crate::ManaColor::Black => Some("black"),
        crate::ManaColor::Red => Some("red"),
        crate::ManaColor::Green => Some("green"),
        crate::ManaColor::Colorless => None,
    }
}

fn mana_only(cost: &ir::Cost) -> Option<&[ir::ManaSymbol]> {
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    Some(symbols)
}

/// What the token's static text calls its attachment's host.
fn host(subtypes: &[SubType]) -> Option<Host> {
    if subtypes
        .iter()
        .any(|kind| matches!(kind, SubType::Equipment))
    {
        Some(Host::EquippedCreature)
    } else if subtypes
        .iter()
        .any(|kind| matches!(kind, SubType::Fortification))
    {
        Some(Host::Typed(PermanentType::Land))
    } else {
        None
    }
}
