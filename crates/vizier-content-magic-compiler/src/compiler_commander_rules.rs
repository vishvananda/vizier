//! Printed deck construction rules of commanders (rules 702.124 and 903) and
//! printed copy limits (rule 100.2a).
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

#[cfg(feature = "oracle-grammar")]
use crate::{CommanderAllowance, CommanderCardGroup, CommanderPairing};

/// "[NAME can be your commander. If she is,] a [character] card can also be
/// your commander." The clause can start with the label of the pair.
#[cfg(feature = "oracle-grammar")]
pub(super) fn matches_pair(pairing: CommanderPairing, clause: &str) -> bool {
    clause.ends_with(&format!(
        "a {} card can also be your commander.",
        pairing.character.name()
    )) && pairing.eligible == clause.contains(" can be your commander. If ")
}

/// One permission of a "Rulebreaker" line. One line can state two of them.
#[cfg(feature = "oracle-grammar")]
pub(super) fn matches_allowance(allowance: CommanderAllowance, clause: &str) -> bool {
    let Some(rule) = clause.strip_prefix("Rulebreaker \u{2014} ") else {
        return false;
    };
    match allowance {
        CommanderAllowance::AnyBasicLands => rule.ends_with(" any basic land cards."),
        CommanderAllowance::NoMaximumDeckSize => {
            rule == "A deck with this commander has no maximum deck size."
        }
        CommanderAllowance::AnyColorIdentity(CommanderCardGroup::Lands) => {
            rule == "A deck with this commander can have any land cards."
        }
        CommanderAllowance::AnyColorIdentity(group) => {
            rule.contains(&format!("{} of any color identity", group.words()))
        }
        CommanderAllowance::OneAdditionalColor(group) => rule.contains(&format!(
            "color identity of {} in your deck can include one color of your choice",
            group.words()
        )),
    }
}

/// "A deck can have up to seven cards named Seven Dwarves."
#[cfg(feature = "oracle-grammar")]
pub(super) fn matches_copy_limit(limit: u8, clause: &str) -> bool {
    const WORDS: [&str; 13] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    WORDS.get(usize::from(limit)).is_some_and(|word| {
        clause.starts_with(&format!("A deck can have up to {word} cards named "))
    })
}

fn one_form(
    id: &'static str,
    mechanic: &'static str,
    fixtures: &'static [&'static str],
) -> SyntaxFormRegistry<()> {
    SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
        id,
        mechanic,
        recognizer: (),
        fixtures,
    }])
    .expect("deck rule has a source case")
}

/// The pair permissions and the deck permissions of a commander.
pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        one_form(
            "mtg.frame.deck-permission.commander-rule",
            "deck.commander-rule",
            &["compliance/cases/foundation/ability-kinds/commander-deck.mtg"],
        )
    })
}

pub(super) fn copy_limit_registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        one_form(
            "mtg.frame.deck-permission.copy-limit",
            "deck.copy-limit",
            &["compliance/cases/foundation/ability-kinds/copy-limit.mtg"],
        )
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    let mut forms = vizier_content_text::syntax_evidence::descriptors(registry());
    forms.extend(vizier_content_text::syntax_evidence::descriptors(
        copy_limit_registry(),
    ));
    forms
}
