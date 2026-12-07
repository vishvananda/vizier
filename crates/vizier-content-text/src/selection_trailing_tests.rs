use super::*;

struct ValueDialect {
    base: Dialect,
    stalled: bool,
}
impl SelectorDialect for ValueDialect {
    type Vocabulary = Toy;
    fn trailing(&self) -> &[Row<Sel>] {
        self.base.trailing()
    }
    fn alternative(&self) -> Option<&str> {
        self.base.alternative()
    }
    fn head(&self, words: &str, number: Number) -> Option<Sel> {
        self.base.head(words, number)
    }
    fn qualifier(&self, words: &str) -> Option<Sel> {
        self.base.qualifier(words)
    }
    fn trailing_predicate<'a>(&self, text: &'a str) -> Option<(&'a str, Sel)> {
        if self.stalled {
            return Some((text, Sel::Extension(Extra::Resting)));
        }
        let (before, value) = text.rsplit_once(" at most ")?;
        let value = value.parse().ok()?;
        Some((before, Sel::Extension(Extra::AtMost(value))))
    }
}

pub(super) fn value_predicates_compose_and_require_progress() {
    let mut dialect = ValueDialect {
        base: Dialect::new(),
        stalled: false,
    };
    assert_eq!(
        parse(
            &dialect,
            "golden units at most 3 you control",
            Number::Plural
        ),
        Ok(Sel::all([
            Sel::Has(Trait::Golden),
            Sel::Has(Trait::Unit),
            Sel::Extension(Extra::AtMost(3)),
            Sel::ControlledBy(PlayerRelation::SourceController),
        ]))
    );
    assert_eq!(
        parse(&dialect, "units you control at most 0", Number::Plural),
        Ok(Sel::all([
            Sel::Has(Trait::Unit),
            Sel::ControlledBy(PlayerRelation::SourceController),
            Sel::Extension(Extra::AtMost(0)),
        ]))
    );
    for bad in [
        "units at most -1",
        "units at most 4294967296",
        "units at most few",
        " at most 3",
    ] {
        assert!(parse(&dialect, bad, Number::Plural).is_err(), "{bad}");
    }
    dialect
        .base
        .trailing
        .push(Row::new(" 3", Sel::Extension(Extra::Resting)));
    assert_eq!(
        parse(&dialect, "units at most 3", Number::Plural),
        Ok(Sel::all([
            Sel::Has(Trait::Unit),
            Sel::Extension(Extra::AtMost(3))
        ]))
    );
    dialect.base.trailing.push(Row::new(
        " in your hand at most 3",
        Sel::Extension(Extra::Resting),
    ));
    assert_eq!(
        parse(&dialect, "units in your hand at most 3", Number::Plural),
        Ok(Sel::all([
            Sel::Has(Trait::Unit),
            Sel::Extension(Extra::Resting)
        ]))
    );
    dialect.stalled = true;
    assert_eq!(
        parse(&dialect, "units", Number::Plural),
        Ok(Sel::Has(Trait::Unit))
    );
    assert!(parse(&dialect, "units at most few", Number::Plural).is_err());
}
