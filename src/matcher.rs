//! Picker filter: port of sesh `picker/tui.go:640-937` (memorie/reference/sesh-liste-ui.md §6.4)
//! on top of `fuzzy_matcher::skim::SkimMatcherV2`, the matcher of Zellij's session-manager.
//! The ranking cannot equal sahilm/fuzzy's: the sesh ranking tests are the requirement.

use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use std::cmp::Reverse;
use std::collections::HashSet;

/// sesh `maxUnmatchedCharPenalty`: past this many unmatched characters length stops counting.
const MAX_UNMATCHED: usize = 5;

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
    /// `session_separator` when it is one character: Zellij names have it where paths have `/`.
    pub separator: Option<char>,
}

/// sesh `aliasFilterQuery` / `indexFilterQuery`: the mode and the query after the sigil.
pub fn mode<'a>(raw: &'a str, opts: &FilterOptions) -> (Mode, &'a str) {
    if let Some(query) = opts.alias_prefix.and_then(|p| raw.strip_prefix(p)) {
        (Mode::Alias, query)
    } else if let Some(query) = raw.strip_prefix('#') {
        (Mode::Index, query)
    } else {
        (Mode::Normal, raw)
    }
}

/// sesh `filterFor`. Normal and index mode: empty query = every candidate in list order; a query
/// that is exactly an alias (case-insensitive, raw, never separator-normalized) = that one row
/// (first listed candidate with that alias, else `Row::Alias`); otherwise fuzzy matches
/// (case-insensitive; the session separator counts as `/`, and with `separator_aware`
/// `-` `_` `/` `\` count as spaces, on both sides),
/// best first, ties in list order. Alias mode = sesh `filterAliases`: candidates with an alias
/// in list order plus unlisted aliases sorted by alias; first those whose alias the query
/// prefixes, then those whose name contains the query (the session separator counts as `/`).
pub fn filter(items: &[Candidate], aliases: &[AliasDef], raw: &str, opts: &FilterOptions) -> Vec<Hit> {
    match mode(raw, opts) {
        (Mode::Alias, query) => filter_aliases(items, aliases, query, opts.separator),
        (_, query) => filter_sessions(items, aliases, query, opts),
    }
}

/// sesh `exactAlias`: the alias that should auto-connect for this input. In alias mode any
/// alias typed exactly after the sigil; in normal mode only one with `auto_connect`.
pub fn exact_alias<'a>(aliases: &'a [AliasDef<'a>], raw: &str, opts: &FilterOptions) -> Option<&'a AliasDef<'a>> {
    let found = match mode(raw, opts) {
        (Mode::Alias, query) => find_alias(aliases, query),
        // The raw input, as sesh: in index mode `#wp` is not the alias `wp`.
        _ => find_alias(aliases, raw).filter(|(_, a)| a.auto_connect),
    };
    found.map(|(_, a)| a)
}

/// sesh `m.aliases[strings.ToLower(query)]`. Empty aliases never match: sesh drops them.
fn find_alias<'a>(aliases: &'a [AliasDef<'a>], query: &str) -> Option<(usize, &'a AliasDef<'a>)> {
    let query = query.to_lowercase();
    aliases.iter().enumerate().find(|(_, a)| !a.alias.is_empty() && a.alias.to_lowercase() == query)
}

/// sesh `filterSessions` + `rankMatches`.
fn filter_sessions(items: &[Candidate], aliases: &[AliasDef], pattern: &str, opts: &FilterOptions) -> Vec<Hit> {
    if pattern.is_empty() {
        return (0..items.len()).map(|i| plain(Row::Item(i), 0)).collect();
    }
    if let Some((j, def)) = find_alias(aliases, pattern) {
        let key = def.alias.to_lowercase();
        let row = items
            .iter()
            .position(|c| c.alias.is_some_and(|a| a.to_lowercase() == key))
            .map_or(Row::Alias(j), Row::Item);
        return vec![plain(row, chip_len(Some(def.alias), pattern))];
    }
    let needle = searchable(pattern, opts);
    let needle_len = needle.chars().count();
    let mut ranked: Vec<_> = items
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            // One matcher per name: a reused one keeps stale matrix cells that can change the
            // next score, and `use_cache(false)` panics in fuzzy-matcher 0.3.7.
            let matcher = SkimMatcherV2::default().ignore_case();
            let (score, positions) = matcher.fuzzy_indices(&searchable(c.name, opts), &needle)?;
            // sesh docks up to 5 points for unmatched characters; on skim's finer scale that
            // would override real differences, so here length only breaks ties.
            let unmatched = c.name.chars().count().saturating_sub(needle_len).min(MAX_UNMATCHED);
            let hit = Hit { row: Row::Item(i), positions, chip_len: chip_len(c.alias, pattern) };
            Some(((Reverse(score), unmatched), hit))
        })
        .collect();
    ranked.sort_by_key(|(key, _)| *key);
    ranked.into_iter().map(|(_, hit)| hit).collect()
}

/// sesh `aliasCandidates` + `filterAliases`. Names read the session separator as `/`, aliases
/// stay raw.
fn filter_aliases(items: &[Candidate], aliases: &[AliasDef], query: &str, separator: Option<char>) -> Vec<Hit> {
    let listed: HashSet<String> = items.iter().filter_map(|c| c.alias).map(str::to_lowercase).collect();
    let mut unlisted: Vec<_> = aliases
        .iter()
        .enumerate()
        .map(|(j, a)| (a.alias.to_lowercase(), j, a))
        .filter(|(key, ..)| !key.is_empty() && !listed.contains(key))
        .collect();
    unlisted.sort_by(|x, y| x.0.cmp(&y.0));
    let candidates = items
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((Row::Item(i), c.alias.filter(|a| !a.is_empty())?, c.name)))
        .chain(unlisted.into_iter().map(|(_, j, a)| (Row::Alias(j), a.alias, a.target)));
    let q = query.to_lowercase();
    let q_name = slashed(query, separator).to_lowercase();
    let (mut by_alias, mut by_name) = (Vec::new(), Vec::new());
    for (row, alias, name) in candidates {
        if alias.to_lowercase().starts_with(&q) {
            by_alias.push(plain(row, query.chars().count()));
        } else if !q.is_empty() && slashed(name, separator).to_lowercase().contains(&q_name) {
            by_name.push(plain(row, 0));
        }
    }
    by_alias.extend(by_name);
    by_alias
}

/// sesh `chipMatchLen`: the alias is highlighted as far as the query prefixes it.
fn chip_len(alias: Option<&str>, query: &str) -> usize {
    match alias {
        Some(a) if !query.is_empty() && a.to_lowercase().starts_with(&query.to_lowercase()) => {
            query.chars().count()
        }
        _ => 0,
    }
}

/// The session separator read as `/`, on both sides: `repo/sub` finds `repo∕sub`, and with
/// `_` as separator `my_app` still finds `my_app`. Then sesh `normalizeSeparators` when
/// `separator_aware`, plus non-ASCII letters lowercased, since skim's `ignore_case` only folds
/// ASCII. Char for char, so positions also index `s`.
fn searchable(s: &str, opts: &FilterOptions) -> String {
    slashed(s, opts.separator)
        .chars()
        .map(|c| match c {
            '-' | '_' | '/' | '\\' if opts.separator_aware => ' ',
            c if c.is_ascii() => c,
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

/// `s` with the session separator back to `/`, char for char.
fn slashed(s: &str, separator: Option<char>) -> String {
    s.chars().map(|c| if Some(c) == separator { '/' } else { c }).collect()
}

fn plain(row: Row, chip_len: usize) -> Hit {
    Hit { row, positions: Vec::new(), chip_len }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// sesh `testSessions`.
    const SESSIONS: [&str; 5] = ["my-project", "dotfiles", "~/code/app", "rails-app", "notes"];
    /// sesh `testAliases`: `wp` on my-project (auto-connect), `dot` on dotfiles.
    const TEST_ALIASES: [(&str, &str, bool); 2] = [("wp", "my-project", true), ("dot", "dotfiles", false)];
    /// sesh `longNameSessions`: a long tmux name starting with the query, short zoxide paths
    /// that only contain it.
    const LONG_NAMES: [&str; 4] =
        ["~/c/sesh", "~/c/re/sesh", "~/c/sesh/w/411", "sesh/w/423 — Add opt-in preview pane to the picker TUI"];
    const OPTS: FilterOptions = FilterOptions { alias_prefix: Some('/'), separator_aware: false, separator: None };
    const AWARE: FilterOptions = FilterOptions { separator_aware: true, ..OPTS };

    /// Candidates tagged with the alias that targets them, like sesh `aliasByName`.
    fn model<'a>(names: &[&'a str], defs: &[(&'a str, &'a str, bool)]) -> (Vec<Candidate<'a>>, Vec<AliasDef<'a>>) {
        let aliases: Vec<AliasDef> =
            defs.iter().map(|&(alias, target, auto_connect)| AliasDef { alias, target, auto_connect }).collect();
        let items = names
            .iter()
            .map(|&name| Candidate { name, alias: aliases.iter().find(|a| a.target == name).map(|a| a.alias) })
            .collect();
        (items, aliases)
    }

    /// The names shown for `raw`, in order; a `Row::Alias` shows its target.
    fn names<'a>(items: &[Candidate<'a>], aliases: &[AliasDef<'a>], raw: &str, opts: &FilterOptions) -> Vec<&'a str> {
        filter(items, aliases, raw, opts)
            .iter()
            .map(|h| match h.row {
                Row::Item(i) => items[i].name,
                Row::Alias(j) => aliases[j].target,
            })
            .collect()
    }

    fn auto<'a>(aliases: &'a [AliasDef<'a>], raw: &str, opts: &FilterOptions) -> Option<&'a str> {
        exact_alias(aliases, raw, opts).map(|a| a.alias)
    }

    #[test]
    fn empty_pattern_lists_everything_in_order() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let all: Vec<Hit> = (0..5).map(|i| plain(Row::Item(i), 0)).collect();
        assert_eq!(filter(&items, &aliases, "", &OPTS), all);
    }

    #[test]
    fn with_pattern() {
        let (items, _) = model(&SESSIONS, &[]);
        let hit = Hit { row: Row::Item(1), positions: vec![0, 1, 2], chip_len: 0 };
        assert_eq!(filter(&items, &[], "dot", &OPTS), [hit]);
    }

    #[test]
    fn fuzzy_match() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(names(&items, &[], "mp", &OPTS).contains(&"my-project"));
    }

    #[test]
    fn no_matches() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(filter(&items, &[], "zzzzzzz", &OPTS).is_empty());
    }

    #[test]
    fn fuzzy_is_case_insensitive() {
        let (items, _) = model(&["Città", "dotfiles"], &[]);
        assert_eq!(names(&items, &[], "DOT", &OPTS), ["dotfiles"]);
        // Non-ASCII too, which skim's `ignore_case` alone would not fold.
        assert_eq!(names(&items, &[], "città", &OPTS), ["Città"]);
        assert_eq!(names(&items, &[], "CITTÀ", &OPTS), ["Città"]);
    }

    #[test]
    fn positions_are_char_indices() {
        let (items, _) = model(&["città-app"], &[]);
        assert_eq!(filter(&items, &[], "app", &OPTS)[0].positions, [6, 7, 8]);
    }

    #[test]
    fn normalize_separators() {
        for (input, expected) in [
            ("my-project", "my project"),
            ("my_project", "my project"),
            ("~/code/app", "~ code app"),
            ("path\\to\\dir", "path to dir"),
            ("a-b_c/d\\e", "a b c d e"),
            ("no separators", "no separators"),
            ("", ""),
        ] {
            assert_eq!(searchable(input, &AWARE), expected);
        }
        assert_eq!(searchable("a-b_c/d\\e", &OPTS), "a-b_c/d\\e");
    }

    #[test]
    fn separator_aware_space_matches_dash() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(names(&items, &[], "my project", &AWARE).contains(&"my-project"));
    }

    #[test]
    fn separator_aware_space_matches_slash() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(names(&items, &[], "code app", &AWARE).contains(&"~/code/app"));
    }

    #[test]
    fn separator_aware_pattern_normalization() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(names(&items, &[], "my-project", &AWARE).contains(&"my-project"));
    }

    #[test]
    fn slash_in_the_query_matches_the_session_separator() {
        let (items, _) = model(&["repo\u{2215}sub", "notes"], &[]);
        for aware in [false, true] {
            let opts = FilterOptions { separator_aware: aware, separator: Some('\u{2215}'), ..OPTS };
            assert_eq!(names(&items, &[], "repo/sub", &opts), ["repo\u{2215}sub"], "aware {aware}");
            assert_eq!(names(&items, &[], "o/s", &opts), ["repo\u{2215}sub"], "aware {aware}");
            let hit = &filter(&items, &[], "o/s", &opts)[0];
            assert_eq!(hit.positions, [3, 4, 5], "aware {aware}: positions index the name");
        }
    }

    #[test]
    fn an_ascii_session_separator_still_matches_itself() {
        let (items, _) = model(&["my_app", "my/app", "notes"], &[]);
        let opts = FilterOptions { separator: Some('_'), ..OPTS };
        assert_eq!(names(&items, &[], "my_app", &opts), ["my_app", "my/app"]);
        assert_eq!(names(&items, &[], "my/app", &opts), ["my_app", "my/app"]);
    }

    #[test]
    fn separator_aware_disabled() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(!names(&items, &[], "my project", &OPTS).contains(&"my-project"));
    }

    #[test]
    fn long_name_matching_at_start_ranks_first() {
        let (items, _) = model(&LONG_NAMES, &[]);
        let shown = names(&items, &[], "sesh", &AWARE);
        assert_eq!(shown.len(), 4);
        assert_eq!(shown[0], LONG_NAMES[3]);
    }

    #[test]
    fn length_still_breaks_comparable_matches() {
        let expected = ["~/c/sesh", "~/c/sesh/w/411", "~/c/re/sesh"];
        let (items, _) = model(&LONG_NAMES, &[]);
        assert_eq!(names(&items, &[], "c sesh", &AWARE), expected);
        // The shorter name wins its tie even when listed last.
        let reversed: Vec<&str> = LONG_NAMES.iter().rev().copied().collect();
        let (items, _) = model(&reversed, &[]);
        assert_eq!(names(&items, &[], "c sesh", &AWARE), expected);
    }

    #[test]
    fn exact_name_still_beats_a_longer_prefix_match() {
        let (items, _) = model(&["sesh plus a very long tail of unmatched characters", "sesh"], &[]);
        assert_eq!(names(&items, &[], "sesh", &OPTS)[0], "sesh");
    }

    #[test]
    fn ties_keep_list_order() {
        let (items, _) = model(&["alpha-two", "alpha-one", "sesh-a-much-longer-name", "sesh-longer"], &[]);
        assert_eq!(names(&items, &[], "alpha", &OPTS), ["alpha-two", "alpha-one"]);
        // Past 5 unmatched characters length is a tie too, as with sesh's capped penalty.
        assert_eq!(names(&items, &[], "sesh", &OPTS), ["sesh-a-much-longer-name", "sesh-longer"]);
    }

    #[test]
    fn hits_do_not_depend_on_list_neighbours() {
        // A matcher reused across names would give `bAaAA` positions [3, 4] after `oAA-A`.
        let (alone, _) = model(&["bAaAA"], &[]);
        let (after, _) = model(&["oAA-A", "bAaAA"], &[]);
        assert_eq!(filter(&alone, &[], "aa", &OPTS)[0].positions, [1, 2]);
        let hits = filter(&after, &[], "aa", &OPTS);
        let hit = hits.iter().find(|h| h.row == Row::Item(1)).map(|h| &h.positions[..]);
        assert_eq!(hit, Some(&[1, 2][..]));
    }

    #[test]
    fn does_not_match_window_names() {
        // A candidate is its name only: a tab name finds nothing.
        let (items, _) = model(&["sesh", "dotfiles", "scratch"], &[]);
        assert!(filter(&items, &[], "editor", &OPTS).is_empty());
    }

    #[test]
    fn non_alias_queries_are_unaffected() {
        let (bare, _) = model(&SESSIONS, &[]);
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(filter(&bare, &[], "o", &OPTS), filter(&items, &aliases, "o", &OPTS));
    }

    #[test]
    fn exact_alias_is_the_only_result() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        // The listed row, with no name positions: the alias matched, not its letters.
        assert_eq!(filter(&items, &aliases, "wp", &OPTS), [plain(Row::Item(0), 2)]);
    }

    #[test]
    fn exact_alias_is_case_insensitive() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(names(&items, &aliases, "WP", &OPTS), ["my-project"]);
    }

    #[test]
    fn exact_alias_picks_the_first_listed_row() {
        // A live session and the [[session]] it came from share the alias.
        let items = [
            Candidate { name: "notes", alias: None },
            Candidate { name: "wall∕paper", alias: Some("wp") },
            Candidate { name: "wall/paper", alias: Some("WP") },
        ];
        let aliases = [AliasDef { alias: "WP", target: "wall/paper", auto_connect: false }];
        assert_eq!(filter(&items, &aliases, "Wp", &OPTS), [plain(Row::Item(1), 2)]);
    }

    #[test]
    fn alias_target_missing_from_list() {
        let (items, aliases) = model(&SESSIONS, &[("wp", "wallpaper", false)]);
        assert_eq!(filter(&items, &aliases, "wp", &OPTS), [plain(Row::Alias(0), 2)]);
    }

    #[test]
    fn partial_alias_falls_back_to_fuzzy() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let hits = filter(&items, &aliases, "do", &OPTS);
        assert_eq!(hits.len(), 1);
        assert!(!hits[0].positions.is_empty());
    }

    #[test]
    fn typing_past_an_alias_falls_back_to_fuzzy() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let hits = filter(&items, &aliases, "dotf", &OPTS);
        assert_eq!(hits.len(), 1);
        assert!(!hits[0].positions.is_empty());
    }

    #[test]
    fn exact_alias_ignores_separator_normalization() {
        let (items, aliases) = model(&SESSIONS, &[("w-p", "my-project", false)]);
        assert_ne!(filter(&items, &aliases, "w p", &AWARE).len(), 1);
        assert_eq!(names(&items, &aliases, "w-p", &AWARE), ["my-project"]);
    }

    #[test]
    fn filter_highlights_chip_in_normal_mode() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let only = |raw| {
            let hits = filter(&items, &aliases, raw, &OPTS);
            assert_eq!(hits.len(), 1, "{raw}");
            (hits[0].row, hits[0].chip_len)
        };
        assert_eq!(only("do"), (Row::Item(1), 2));
        assert_eq!(only("dot"), (Row::Item(1), 3));
        assert_eq!(only("DO"), (Row::Item(1), 2));
        assert_eq!(only("files"), (Row::Item(1), 0));
    }

    #[test]
    fn query_enters_alias_mode() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(mode("/", &OPTS), (Mode::Alias, ""));
        assert_eq!(names(&items, &aliases, "/", &OPTS), ["my-project", "dotfiles"]);
    }

    #[test]
    fn query_enters_index_mode() {
        let (items, _) = model(&SESSIONS, &[]);
        assert_eq!(mode("#", &OPTS), (Mode::Index, ""));
        assert_eq!(names(&items, &[], "#", &OPTS)[1], "dotfiles");
    }

    #[test]
    fn index_mode_counts_the_filtered_list() {
        let (items, _) = model(&SESSIONS, &[]);
        assert_eq!(mode("#a", &OPTS), (Mode::Index, "a"));
        assert_eq!(names(&items, &[], "#a", &OPTS), ["~/code/app", "rails-app"]);
    }

    #[test]
    fn index_mode_sigil_past_the_start_is_a_normal_query() {
        assert_eq!(mode("a#1", &OPTS), (Mode::Normal, "a#1"));
    }

    #[test]
    fn index_mode_alias_sigil_wins() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let hash = FilterOptions { alias_prefix: Some('#'), ..OPTS };
        assert_eq!(names(&items, &aliases, "#", &hash), ["my-project", "dotfiles"]);
        assert_eq!(mode("#1", &hash), (Mode::Alias, "1"));
    }

    #[test]
    fn index_mode_aliases_still_resolve_after_the_sigil() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(names(&items, &aliases, "#dot", &OPTS), ["dotfiles"]);
    }

    #[test]
    fn alias_mode_shows_every_alias() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(filter(&items, &aliases, "/", &OPTS), [plain(Row::Item(0), 0), plain(Row::Item(1), 0)]);
    }

    #[test]
    fn alias_mode_matches_alias_prefix() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(filter(&items, &aliases, "/d", &OPTS), [plain(Row::Item(1), 1)]);
        // `notes` shares no letter with `y`: only the alias tier could match, and only by prefix.
        let (items, aliases) = model(&SESSIONS, &[("xy", "notes", false)]);
        assert!(filter(&items, &aliases, "/y", &OPTS).is_empty());
    }

    #[test]
    fn alias_mode_is_case_insensitive() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(names(&items, &aliases, "/DO", &OPTS), ["dotfiles"]);
    }

    #[test]
    fn alias_mode_falls_back_to_session_name() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(filter(&items, &aliases, "/project", &OPTS), [plain(Row::Item(0), 0)]);
    }

    #[test]
    fn alias_mode_reads_the_session_separator_as_slash_in_names_only() {
        let (items, aliases) = model(&["repo\u{2215}sub", "notes"], &[("rs", "repo\u{2215}sub", false)]);
        let opts = FilterOptions { separator: Some('\u{2215}'), ..OPTS };
        for raw in ["/repo/s", "/o/s"] {
            assert_eq!(names(&items, &aliases, raw, &opts), ["repo\u{2215}sub"], "{raw}");
        }
        let (items, aliases) = model(&["my_app"], &[("a_b", "my_app", false)]);
        let opts = FilterOptions { separator: Some('_'), ..OPTS };
        assert_eq!(filter(&items, &aliases, "/a_b", &opts), [plain(Row::Item(0), 3)], "aliases stay raw");
        assert_eq!(names(&items, &aliases, "/my/app", &opts), ["my_app"]);
    }

    #[test]
    fn alias_mode_ranks_alias_matches_first() {
        let (items, aliases) = model(&SESSIONS, &[("do", "my-project", false), ("z", "dotfiles", false)]);
        assert_eq!(names(&items, &aliases, "/do", &OPTS), ["my-project", "dotfiles"]);
    }

    #[test]
    fn alias_mode_includes_unlisted_aliases() {
        let defs = [("dot", "dotfiles", false), ("wp", "wallpaper", false), ("aa", "archive", false)];
        let (items, aliases) = model(&SESSIONS, &defs);
        let expected = [plain(Row::Item(1), 0), plain(Row::Alias(2), 0), plain(Row::Alias(1), 0)];
        assert_eq!(filter(&items, &aliases, "/", &OPTS), expected);
    }

    #[test]
    fn alias_mode_with_no_matches() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert!(filter(&items, &aliases, "/zzz", &OPTS).is_empty());
    }

    #[test]
    fn alias_mode_with_no_aliases_configured() {
        let (items, _) = model(&SESSIONS, &[]);
        assert!(filter(&items, &[], "/", &OPTS).is_empty());
    }

    #[test]
    fn empty_aliases_are_ignored() {
        let items = [Candidate { name: "notes", alias: Some("") }];
        let aliases = [AliasDef { alias: "", target: "x", auto_connect: true }];
        assert!(filter(&items, &aliases, "/", &OPTS).is_empty());
        assert_eq!(auto(&aliases, "/", &OPTS), None);
        assert_eq!(names(&items, &aliases, "no", &OPTS), ["notes"]);
    }

    #[test]
    fn sigil_past_the_start_is_a_normal_query() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let hits = filter(&items, &aliases, "code/app", &OPTS);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].row, Row::Item(2));
        assert!(!hits[0].positions.is_empty());
    }

    #[test]
    fn custom_alias_filter_prefix() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let at = FilterOptions { alias_prefix: Some('@'), ..OPTS };
        assert_eq!(names(&items, &aliases, "@", &at), ["my-project", "dotfiles"]);
        assert!(!filter(&items, &aliases, "/", &at).is_empty());
    }

    #[test]
    fn alias_filter_prefix_disabled() {
        let (items, aliases) = model(&SESSIONS, &TEST_ALIASES);
        let off = FilterOptions { alias_prefix: None, ..OPTS };
        assert_eq!(names(&items, &aliases, "/", &off), ["~/code/app"]);
    }

    #[test]
    fn alias_auto_connect_fires_on_exact_alias() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(exact_alias(&aliases, "wp", &OPTS), Some(&aliases[0]));
    }

    #[test]
    fn alias_auto_connect_matches_case_insensitively() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "WP", &OPTS), Some("wp"));
    }

    #[test]
    fn alias_auto_connect_skips_aliases_without_auto_connect() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "dot", &OPTS), None);
    }

    #[test]
    fn alias_auto_connect_partial_alias_does_nothing() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "w", &OPTS), None);
    }

    #[test]
    fn alias_auto_connect_trailing_whitespace_does_not_match() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "wp ", &OPTS), None);
    }

    #[test]
    fn alias_auto_connect_separator_aware_does_not_mangle_aliases() {
        let (_, aliases) = model(&SESSIONS, &[("w-p", "my-project", true)]);
        assert_eq!(auto(&aliases, "w p", &AWARE), None);
        assert_eq!(auto(&aliases, "w-p", &AWARE), Some("w-p"));
    }

    #[test]
    fn alias_auto_connect_index_mode_uses_the_raw_input() {
        // As sesh: the sigil stays part of the input, so `#wp` is not the alias `wp`.
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "#wp", &OPTS), None);
    }

    #[test]
    fn alias_auto_connect_alias_mode_fires_without_the_opt_in() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "/dot", &OPTS), Some("dot"));
    }

    #[test]
    fn alias_auto_connect_alias_mode_partial_alias_does_nothing() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "/d", &OPTS), None);
    }

    #[test]
    fn alias_auto_connect_alias_mode_session_name_match_does_nothing() {
        let (_, aliases) = model(&SESSIONS, &TEST_ALIASES);
        assert_eq!(auto(&aliases, "/project", &OPTS), None);
    }

    #[test]
    fn alias_auto_connect_alias_mode_leaves_room_for_a_longer_alias() {
        let (_, aliases) = model(&SESSIONS, &[("w", "my-project", false), ("wp", "dotfiles", false)]);
        assert_eq!(auto(&aliases, "/w", &OPTS), Some("w"));
        assert_eq!(auto(&aliases, "/wp", &OPTS), Some("wp"));
    }
}
