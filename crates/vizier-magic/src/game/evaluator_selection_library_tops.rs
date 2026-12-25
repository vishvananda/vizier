//! Magic binds the shared top-window collector to visibility-aware library queries.
use super::super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value, player_set_value,
};
use vizier_rules::{RegionKind, Register, SelectorKind};

pub(super) fn select(
    queries: &dyn RuntimeQueries,
    inputs: &[Register],
    maximum: u16,
    registers: &RegisterFile,
) -> Result<RuntimeValue, EvaluationError> {
    let selector = SelectorKind::TopLibraryCardsOfPlayers;
    let [players, count, mill @ ..] = inputs else {
        return Err(EvaluationError::MissingSelectorQuery(selector));
    };
    let players = player_set_value(registers, players.index)?;
    let value = int_value(registers, count.index)?;
    let asked = usize::try_from(value).map_err(|_| EvaluationError::InvalidActionCount(value))?;
    let maximum = usize::from(maximum);
    let mut objects = Vec::new();
    for player in players {
        // A mill asks the rules that replace its number, for each player.
        let count = if mill.is_empty() {
            asked
        } else {
            let milled = queries
                .milled_number(*player, value)
                .ok_or(EvaluationError::UnavailableSelectorQuery(selector))?;
            usize::try_from(milled).map_err(|_| EvaluationError::InvalidActionCount(milled))?
        };
        objects.extend(
            vizier_engine::region_top::collect_top_windows(
                std::slice::from_ref(player),
                count,
                maximum.saturating_sub(objects.len()),
                |player, count| {
                    let region = queries
                        .region(RegionKind::Library, Some(*player))
                        .ok_or(EvaluationError::MissingSelectorQuery(selector))?;
                    queries
                        .objects_in_region(region)
                        .ok_or(EvaluationError::MissingSelectorQuery(selector))?
                        .top(count)
                        .ok_or(EvaluationError::UnavailableSelectorQuery(selector))
                },
            )
            .map_err(|error| match error {
                vizier_engine::region_top::TopWindowError::Access(error) => error,
                vizier_engine::region_top::TopWindowError::BoundExceeded => {
                    EvaluationError::InvalidActionCount(value)
                }
            })?,
        );
    }
    Ok(RuntimeValue::ObjectSet(objects))
}
