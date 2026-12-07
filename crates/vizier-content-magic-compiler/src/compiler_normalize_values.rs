pub(super) fn normalize_destroy_values<T: Copy + Ord>(
    values: &[T],
) -> Result<Vec<T>, &'static str> {
    if values.is_empty() {
        return Err("destroy operation selector must be nonempty");
    }
    let mut normalized = values.to_vec();
    normalized.sort_unstable();
    if normalized.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("destroy operation selector values must be unique");
    }
    Ok(normalized)
}

pub(super) fn normalize_optional_values<T: Copy + Ord>(
    values: &[T],
) -> Result<Vec<T>, &'static str> {
    let mut normalized = values.to_vec();
    normalized.sort_unstable();
    if normalized.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err("operation selector values must be unique");
    }
    Ok(normalized)
}
