//! Capture bounded top windows across ordered owners before applying effects.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopWindowError<E> {
    Access(E),
    BoundExceeded,
}

/// Collect each owner's top window in owner order, omitting empty windows.
/// The adapter supplies visibility-aware top access and the order within a window.
/// No partially collected set is returned on missing knowledge or overflow.
///
/// # Errors
/// Propagates unavailable access and refuses a window or aggregate beyond its bound.
pub fn collect_top_windows<O, T, E>(
    owners: &[O],
    count: usize,
    maximum: usize,
    mut top: impl FnMut(&O, usize) -> Result<Vec<T>, E>,
) -> Result<Vec<T>, TopWindowError<E>> {
    if count > maximum {
        return Err(TopWindowError::BoundExceeded);
    }
    let mut result = Vec::new();
    for owner in owners {
        let window = top(owner, count).map_err(TopWindowError::Access)?;
        if window.len() > count || window.len() > maximum.saturating_sub(result.len()) {
            return Err(TopWindowError::BoundExceeded);
        }
        result.extend(window);
    }
    Ok(result)
}
