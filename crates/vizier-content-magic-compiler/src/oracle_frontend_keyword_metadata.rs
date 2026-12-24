//! Normalize printing-wide hints after the Oracle AST has been admitted.

use crate::{CompiledAbility, FrameSyntax, FrameSyntaxSubject, ManaSymbol, NormalizedCard};
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};

pub(super) fn normalize_hexproof<'a>(
    card: &mut NormalizedCard,
    printed: impl Iterator<Item = &'a str>,
) {
    let mut plain = false;
    let mut qualified = false;
    for name in printed {
        plain |= name == "Hexproof";
        qualified |= vizier_content_magic::HexproofFromQuality::ALL
            .iter()
            .any(|q| q.oracle_name().eq_ignore_ascii_case(name))
            || vizier_content_magic::GrantedKeyword::HexproofFromDescribed
                .oracle_name()
                .eq_ignore_ascii_case(name);
    }
    if qualified {
        card.keywords
            .retain(|keyword| keyword != "Hexproof from" && (plain || keyword != "Hexproof"));
    }
}

pub(super) fn normalize(
    card: &mut NormalizedCard,
    origins: &[FrameSyntax],
    abilities: &[CompiledAbility],
    bare_equip: bool,
    mills: bool,
) {
    let printed = origins
        .iter()
        .filter_map(|origin| match &origin.value().subject {
            FrameSyntaxSubject::Keyword(name) => Some(name.as_str()),
            _ => None,
        });
    normalize_hexproof(card, printed.clone());
    for name in printed.clone() {
        add(&mut card.keywords, name);
    }
    for ability in abilities.iter().filter(|ability| ability.intrinsic) {
        match ability.mechanic_id.as_str() {
            "ward.counter_unless_paid" => add(&mut card.keywords, "Ward"),
            "keyword.annihilator" => add(&mut card.keywords, "Annihilator"),
            "keyword.enlist" => add(&mut card.keywords, "Enlist"),
            "keyword.opponents_attacked_pump" => add(&mut card.keywords, "Melee"),
            _ => {}
        }
    }
    for name in ["Aftermath", "Beam me up", "Fuse", "Jump-start", "Retrace"] {
        card.keywords.retain(|keyword| keyword != name);
        if printed.clone().any(|keyword| keyword == name) {
            add(&mut card.keywords, name);
        }
    }
    for name in ["Assist", "Improvise", "Ascend"] {
        if !printed.clone().any(|keyword| keyword == name) {
            card.keywords
                .retain(|keyword| !keyword.eq_ignore_ascii_case(name));
        }
    }
    order_compound(card, origins, abilities);
    card.keywords
        .retain(|keyword| keyword != "Start your engines!");
    if printed
        .clone()
        .any(|keyword| keyword == "Start your engines!")
    {
        add(&mut card.keywords, "Start your engines!");
    }
    // "Mill" is a keyword action (rule 701.17) and no ability of a card.
    // Metadata that lists it for a card that mills nothing is noise.
    if !mills {
        card.keywords.retain(|keyword| keyword != "Mill");
    }
    if bare_equip {
        card.keywords.retain(|keyword| keyword != "Equip");
    }
    if abilities.iter().any(|ability| {
        ability.face_index == 0 && ability.mechanic_id == "attachment.reconfigure_attach"
    }) {
        card.keywords.retain(|keyword| keyword != "Reconfigure");
    }
}

fn add(keywords: &mut Vec<String>, name: &str) {
    if !keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case(name))
    {
        keywords.push(name.to_owned());
    }
}

/// Whether an instruction or a cost of the card mills cards (rule 701.17).
pub(super) fn mills(card: &ir::Card) -> bool {
    struct Mills(bool);
    impl Visitor for Mills {
        fn operation(&mut self, operation: &ir::Operation) -> bool {
            self.0 |= matches!(
                operation,
                ir::Operation::Mill { .. } | ir::Operation::MillUntil { .. }
            );
            true
        }

        fn cost_part(&mut self, part: &ir::CostPart) -> bool {
            self.0 |= matches!(part, ir::CostPart::Mill { .. });
            true
        }
    }
    let mut found = Mills(false);
    card.walk(&mut found);
    found.0
}

pub(super) fn has_bare_equip(card: &ir::Card) -> bool {
    card.abilities.iter().any(|ability| {
        let ir::Ability::Activated {
            origin: ir::ActivationOrigin::Equip,
            cost,
            ..
        } = ability
        else {
            return false;
        };
        super::casting::parsed_mana_cost(cost)
            .is_some_and(|cost| matches!(cost.symbols.as_slice(), [ManaSymbol::Generic(_)]))
    })
}

fn order_compound(
    card: &mut NormalizedCard,
    origins: &[FrameSyntax],
    abilities: &[CompiledAbility],
) {
    let has_keyword_group = origins.iter().any(|origin| {
        let source = origin.value();
        source.face_index == 0
            && matches!(source.subject, FrameSyntaxSubject::Keyword(_))
            && source.clause.contains([',', ';'])
    });
    let has_protection = abilities.iter().any(|ability| {
        ability.face_index == 0
            && ability.intrinsic
            && super::keywords::executable_keyword("Protection", ability)
    });
    if has_keyword_group || has_protection {
        order_by_printing(card);
    }
}

/// A bound keyword group or protection declaration supplies the
/// presentation. Order the imported tags by their printed wording.
pub(super) fn order_by_printing(card: &mut NormalizedCard) {
    if let Some(face) = card.faces.first()
        && let Ok(text) = crate::compiler_reminder::strip(&face.oracle_text)
    {
        let text = text.to_ascii_lowercase();
        card.keywords
            .sort_by_key(|name| text.find(&name.to_ascii_lowercase()).unwrap_or(usize::MAX));
    }
}
