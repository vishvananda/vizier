fn colors(value: vizier_content_magic::ColorSet) -> Vec<vizier_content_magic::ManaColor> {
    [
        vizier_content_magic::ManaColor::White,
        vizier_content_magic::ManaColor::Blue,
        vizier_content_magic::ManaColor::Black,
        vizier_content_magic::ManaColor::Red,
        vizier_content_magic::ManaColor::Green,
    ]
    .into_iter()
    .filter(|color| value.contains(*color))
    .collect()
}
