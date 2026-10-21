//! Picker filter: port of sesh `picker/tui.go:640-937` (memorie/reference/sesh-liste-ui.md §6.4)
//! on top of `fuzzy_matcher::skim::SkimMatcherV2`, the matcher of Zellij's session-manager.
//! The ranking cannot equal sahilm/fuzzy's: the sesh ranking tests are the requirement.

/// A listed row the filter can return.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate<'a> {
    /// The text matched and highlighted (`Entry::name`).
    pub name: &'a str,
    /// The row's alias, shown as a chip.
    pub alias: Option<&'a str>,
}

/// A configured alias (`[[session]].alias`), listed or not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AliasDef<'a> {
    pub alias: &'a str,
    /// `[[session]].name` it points at.
    pub target: &'a str,
    pub auto_connect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Normal,
    /// Input starts with the alias sigil (`[tui] alias_filter_prefix`, default `/`).
    Alias,
    /// Input starts with `#` (unless `#` is the alias sigil): rows numbered 1–9.
    Index,
}

/// What a result row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Index into the candidates.
    Item(usize),
    /// Index into the aliases: a target that is not listed (sesh `configItem`).
    Alias(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub row: Row,
    /// Character indices of `name` to highlight.
    pub positions: Vec<usize>,
    /// Leading characters of the alias chip to highlight (sesh `chipMatchLen`).
    pub chip_len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilterOptions {
    pub alias_prefix: Option<char>,
    pub separator_aware: bool,
}

/// sesh `aliasFilterQuery` / `indexFilterQuery`: the mode and the query after the sigil.
pub fn mode<'a>(raw: &'a str, opts: &FilterOptions) -> (Mode, &'a str) {
    let _ = (raw, opts);
    todo!("A4")
}

/// sesh `filterFor`. Normal and index mode: empty query = every candidate in list order; a query
/// that is exactly an alias (case-insensitive, raw, never separator-normalized) = that one row
/// (first listed candidate with that alias, else `Row::Alias`); otherwise fuzzy matches
/// (case-insensitive; with `separator_aware` `-` `_` `/` `\` count as spaces on both sides),
/// best first, ties in list order. Alias mode = sesh `filterAliases`: candidates with an alias
/// in list order plus unlisted aliases sorted by alias; first those whose alias the query
/// prefixes, then those whose name contains the query.
pub fn filter(items: &[Candidate], aliases: &[AliasDef], raw: &str, opts: &FilterOptions) -> Vec<Hit> {
    let _ = (items, aliases, raw, opts);
    todo!("A4")
}

/// sesh `exactAlias`: the alias that should auto-connect for this input. In alias mode any
/// alias typed exactly after the sigil; in normal mode only one with `auto_connect`.
pub fn exact_alias<'a>(aliases: &'a [AliasDef<'a>], raw: &str, opts: &FilterOptions) -> Option<&'a AliasDef<'a>> {
    let _ = (aliases, raw, opts);
    todo!("A4")
}
