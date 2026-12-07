use crate::source::NormalizedCard;

pub(crate) fn apply_declaration(card: &mut NormalizedCard, declared: bool) {
    if declared {
        if !card.keywords.iter().any(|keyword| keyword == "Devoid") {
            card.keywords.insert(0, "Devoid".to_owned());
        }
    } else {
        card.keywords.retain(|keyword| keyword != "Devoid");
    }
}
