use super::super::token::{RulesTextToken, TermCase};
use crate::{AbilitySource, DefinitionCatalog};

pub(super) fn render(catalog: &DefinitionCatalog, face: AbilitySource<'_>) -> Vec<RulesTextToken> {
    // For a permanent that is both an artifact and a land, the entry
    // replacement names the land type, as printed on artifact lands.
    if let Some(land) = catalog.registries.card_types.id_for("Land")
        && face.type_line.card_types.contains(&land)
    {
        return vec![
            RulesTextToken::Text("This ".to_owned()),
            RulesTextToken::CardType(land, TermCase::Lowercase),
            RulesTextToken::Text(" enters tapped.".to_owned()),
        ];
    }
    super::render_source_rule(catalog, face, " enters tapped.")
}

pub(super) fn render_permanent_threshold(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    threshold: crate::EntryPermanentThreshold,
) -> Vec<RulesTextToken> {
    use super::super::fragments::{TokenBuilder, number, object_subject};
    use super::super::token::NumberStyle;

    let singular =
        threshold.bound.is_minimum() && threshold.bound.count() == 1 && !threshold.exclude_source;
    let noun = threshold.card_type.oracle_name().to_ascii_lowercase();
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" enters tapped unless you control ");
    if singular {
        let article = if noun.starts_with(['a', 'e']) && !threshold.basic_only {
            "an "
        } else {
            "a "
        };
        output.text(article);
    } else {
        output.token(number(
            i64::from(threshold.bound.count()),
            NumberStyle::Word,
        ));
        output.text(if threshold.bound.is_minimum() {
            " or more "
        } else {
            " or fewer "
        });
    }
    if threshold.exclude_source {
        output.text("other ");
    }
    if threshold.basic_only {
        output.text("basic ");
    }
    output.text(&noun);
    if !singular {
        output.text("s");
    }
    output.text(".");
    output.finish()
}

/// The questions of an entry program and then its changes, one sentence each.
pub(super) fn render_program(program: &crate::EntryProgram) -> Vec<RulesTextToken> {
    let offers = program
        .questions
        .iter()
        .filter_map(|question| {
            if let crate::EntryQuestion::Offer(cost) = question {
                Some(cost)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let asked = program
        .questions
        .iter()
        .map(|question| match question {
            crate::EntryQuestion::Offer(crate::EntryCost::Life(amount)) => {
                format!("you may pay {amount} life")
            }
            crate::EntryQuestion::Offer(crate::EntryCost::Reveal(subtypes)) => {
                format!("you may reveal {} card from your hand", a_or_an(subtypes))
            }
            crate::EntryQuestion::Offer(crate::EntryCost::Sacrifice {
                count,
                untapped,
                subtype,
            }) => format!(
                "you sacrifice {} or else it goes to its owner's graveyard",
                sacrificed(*count, *untapped, subtype.as_deref())
            ),
            crate::EntryQuestion::Offer(crate::EntryCost::Free) => {
                "you may take this offer".to_owned()
            }
            crate::EntryQuestion::Offer(crate::EntryCost::Objects(objects)) => paid_with(objects),
            crate::EntryQuestion::Choice(kind) => format!("choose {}", domain(*kind)),
        })
        .collect::<Vec<_>>();
    let mut output = TokenList::default();
    output.text(&format!(
        "As this permanent enters, {}.",
        asked.join(", then ")
    ));
    for change in &program.changes {
        output.text(" ");
        render_change(&mut output, &offers, change);
        output.text(".");
    }
    output.tokens
}

/// "you may discard 1 land card".
fn paid_with(objects: &crate::EntryObjects) -> String {
    let number = objects
        .count
        .map_or_else(|| "any number of".to_owned(), |count| count.to_string());
    let kind = described(&objects.predicate, &objects.inputs);
    let noun = if objects.count == Some(1) {
        "card"
    } else {
        "cards"
    };
    let what = match objects.act {
        crate::EntryAct::PutCounter(counter) => {
            let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            return format!(
                "put {}{} on {article} {kind} you control",
                counter.source_article(),
                counter.source_phrase()
            );
        }
        crate::EntryAct::Discard => format!("discard {number} {kind} {noun}"),
        crate::EntryAct::Reveal => format!("reveal {number} {kind} {noun} from your hand"),
        crate::EntryAct::Behold => format!("behold {number} {kind}"),
        crate::EntryAct::ExiledToGraveyard => {
            format!("put {number} {kind} {noun} from exile into their owners' graveyards")
        }
        crate::EntryAct::ReturnToHand => {
            format!("return {number} {kind} permanent you control to its owner's hand")
        }
    };
    if objects.otherwise_graveyard {
        format!("you may {what} or else it goes to its owner's graveyard")
    } else {
        format!("you may {what}")
    }
}

/// The words for the objects of a payment.
fn described(predicate: &vizier_rules::ObjectPredicate, inputs: &[crate::EntryInput]) -> String {
    if let vizier_rules::ObjectPredicate::CardTypes(mask) = predicate {
        return crate::RegionCardType::ALL
            .into_iter()
            .filter(|kind| kind.runtime_bit() & mask != 0)
            .map(|kind| kind.oracle_name().to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(" or ");
    }
    if let vizier_rules::ObjectPredicate::Subtype(input) = predicate
        && let Some(crate::EntryInput::Subtype(name)) = inputs.get(usize::from(*input))
    {
        return name.clone();
    }
    if let vizier_rules::ObjectPredicate::OwnedByOpponentOf(_) = predicate {
        return "opponent-owned".to_owned();
    }
    "matching".to_owned()
}

#[derive(Default)]
struct TokenList {
    tokens: Vec<RulesTextToken>,
}

impl TokenList {
    fn text(&mut self, text: &str) {
        self.tokens.push(RulesTextToken::Text(text.to_owned()));
    }
}

fn render_change(
    output: &mut TokenList,
    offers: &[&crate::EntryCost],
    change: &crate::EntryChange,
) {
    match change {
        crate::EntryChange::Tapped => output.text("it enters tapped"),
        crate::EntryChange::Counters { counter, count } => {
            output.text(&format!("it enters with {count} "));
            output.tokens.push(RulesTextToken::Counter(*counter));
            output.text(if *count == 1 { " on it" } else { "s on it" });
        }
        crate::EntryChange::PlayerCounters { counter, count } => {
            output.text(&format!("you get {count} "));
            output.tokens.push(RulesTextToken::Counter(*counter));
            output.text(if *count == 1 { "" } else { "s" });
        }
        crate::EntryChange::CountersPerPaid { counter, .. } => {
            output.text("it enters with a ");
            output.tokens.push(RulesTextToken::Counter(*counter));
            output.text(" on it for each card named this way");
        }
        crate::EntryChange::If {
            test,
            then,
            otherwise,
        } => {
            let (word, first, second) = if then.is_empty() {
                ("unless", otherwise, then)
            } else {
                ("if", then, otherwise)
            };
            output.text(&format!("{word} {}, ", tested(offers, test)));
            render_changes(output, offers, first);
            if !second.is_empty() {
                output.text(", otherwise ");
                render_changes(output, offers, second);
            }
        }
    }
}

fn render_changes(
    output: &mut TokenList,
    offers: &[&crate::EntryCost],
    changes: &[crate::EntryChange],
) {
    for (index, change) in changes.iter().enumerate() {
        if index > 0 {
            output.text(" and ");
        }
        render_change(output, offers, change);
    }
}

fn tested(offers: &[&crate::EntryCost], test: &crate::EntryTest) -> String {
    match test {
        crate::EntryTest::Paid(offer) => match offers.get(*offer) {
            Some(crate::EntryCost::Life(amount)) => format!("you paid {amount} life"),
            Some(crate::EntryCost::Reveal(subtypes)) => {
                format!("you revealed {} card this way", a_or_an(subtypes))
            }
            Some(
                crate::EntryCost::Sacrifice { .. }
                | crate::EntryCost::Free
                | crate::EntryCost::Objects(_),
            )
            | None => "you did".to_owned(),
        },
        crate::EntryTest::Permanents {
            inputs,
            comparison,
            count,
            ..
        } => {
            let names = inputs
                .iter()
                .filter_map(|input| {
                    if let crate::EntryInput::Subtype(name) = input {
                        Some(name.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            let bound = match comparison {
                vizier_rules::IntegerComparison::GreaterThanOrEqual => "or more",
                vizier_rules::IntegerComparison::LessThanOrEqual => "or fewer",
                vizier_rules::IntegerComparison::Equal => "exactly",
                vizier_rules::IntegerComparison::NotEqual => "but not exactly",
                vizier_rules::IntegerComparison::GreaterThan => "more than",
                vizier_rules::IntegerComparison::LessThan => "fewer than",
            };
            format!("you control {count} {bound} {}", names.join(" or "))
        }
    }
}

/// The lands of an entry sacrifice, as a noun phrase.
fn sacrificed(count: u8, untapped: bool, subtype: Option<&str>) -> String {
    let state = if untapped { "untapped " } else { "" };
    let noun = subtype.unwrap_or("land");
    if count == 1 {
        format!("one {state}{noun}")
    } else {
        format!("{count} {state}{noun}s")
    }
}

fn a_or_an(subtypes: &[String]) -> String {
    let article = if subtypes
        .first()
        .is_some_and(|name| name.starts_with(['A', 'E', 'I', 'O', 'U']))
    {
        "an"
    } else {
        "a"
    };
    format!("{article} {}", subtypes.join(" or "))
}

fn domain(kind: crate::EntryValueKind) -> String {
    let text = match kind {
        crate::EntryValueKind::AnchorWords { first, second } => {
            return format!("{} or {}", first.printed(), second.printed());
        }
        crate::EntryValueKind::Player => "a player",
        crate::EntryValueKind::LookedAtOpponent => "an opponent whose hand you look at",
        crate::EntryValueKind::Color => "a color",
        crate::EntryValueKind::ColorExceptWhite => "a color other than white",
        crate::EntryValueKind::ColorExceptBlue => "a color other than blue",
        crate::EntryValueKind::ColorExceptBlack => "a color other than black",
        crate::EntryValueKind::ColorExceptRed => "a color other than red",
        crate::EntryValueKind::ColorExceptGreen => "a color other than green",
        crate::EntryValueKind::Opponent => "an opponent",
        crate::EntryValueKind::ControllingOpponent => "an opponent of your choice",
        crate::EntryValueKind::Parity => "odd or even",
        crate::EntryValueKind::OtherCreature => "another creature you control",
        crate::EntryValueKind::BasicLandType => "a basic land type",
        crate::EntryValueKind::CreatureType => "a creature type",
        crate::EntryValueKind::CardType => "a card type",
        crate::EntryValueKind::Listed(list) => {
            return super::entry_values::listed(list);
        }
        crate::EntryValueKind::CardName(restriction) => restriction.printed(),
    };
    text.to_owned()
}
