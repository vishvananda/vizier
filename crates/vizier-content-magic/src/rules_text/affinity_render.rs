use super::RulesTextToken;
use super::fragments::TokenBuilder;

pub(super) fn render(quality: &crate::AffinityQuality) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text("Affinity for ");
    output.text(quality.printed_plural());
    output.text(" (This spell costs ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(1)));
    output.text(" less to cast for each ");
    output.text(quality.printed_singular());
    output.text(" you control.)");
    output.finish()
}
