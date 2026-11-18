//! The picker list: port of sesh `lister/` (memorie/reference/sesh-liste-ui.md §3–§4) over live
//! and EXITED Zellij sessions, `[[session]]` entries of sesh.toml and zoxide directories.
//! Deviations from sesh are listed in architettura.md §12 and decisioni.md D11.

use crate::config::{is_blacklisted, Config, SessionConfig, Sources, WildcardConfig};
use crate::naming::zellij_session_name;
use crate::paths::{self, Env};
use regex::Regex;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Where an entry comes from. `Zellij` and `Dead` form one source for `sort_order`
/// (`"zellij"` or `"tmux"`), live sessions first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Zellij,
    Dead,
    Config,
    Zoxide,
    /// A Zellij layout: sesh's tmuxinator projects (D21).
    Layout,
}

impl Source {
    /// Prefix of [`Entry::key`].
    pub fn tag(self) -> &'static str {
        match self {
            Source::Zellij => "zellij",
            Source::Dead => "dead",
            Source::Config => "config",
            Source::Zoxide => "zoxide",
            Source::Layout => "layout",
        }
    }
}

/// A layout of the current session's `available_layouts`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutData {
    pub name: String,
    /// Tab names from the layout's metadata.
    pub tabs: Vec<String>,
    /// Zellij's own layouts (`default`, `compact`…): known names, never listed.
    pub builtin: bool,
}

/// A live Zellij session (from `SessionInfo`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionData {
    pub name: String,
    /// The session this plugin instance runs in.
    pub is_current: bool,
    /// Tab names, in tab order: the index is Zellij's tab position (contiguous from 0).
    pub tabs: Vec<String>,
    /// Seconds since the session was created (`SessionInfo.creation_time`, an age).
    pub age_secs: u64,
    /// Tiled terminal panes of each tab, as `tabs`: the preview's thumbnail (D34).
    pub panes: Vec<Vec<crate::ui::PaneBox>>,
    /// `SessionInfo.connected_clients` (sesh `Attached` in `list --json`).
    pub clients: usize,
    /// Index in `tabs` of the active tab; `None` without clients (P16).
    pub active_tab: Option<usize>,
}

/// An EXITED (resurrectable) Zellij session.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeadSession {
    pub name: String,
    /// Seconds since it exited (second field of `SessionUpdate`'s resurrectable list).
    pub age_secs: u64,
}

/// One line of the frecency list command.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ZoxideItem {
    pub score: f64,
    pub path: String,
}

/// One row of the picker.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub source: Source,
    /// Shown and matched: the session name, the `[[session]]` name, the layout name, or the
    /// zoxide path with the home shortened to `~` (`paths::shorten_home`).
    pub name: String,
    /// Absolute path when known: expanded `[[session]].path` (None when empty), zoxide path,
    /// `ListInput::paths` for live and EXITED sessions.
    pub path: Option<String>,
    /// zoxide score; 0 for the other sources.
    pub score: f64,
    /// `[[session]].alias` of a config entry, or of the `[[session]]` whose Zellij name
    /// (`naming::zellij_session_name`) equals a live or EXITED session's or a layout's name.
    pub alias: Option<String>,
    /// `[[session]].alias_auto_connect` of the same `[[session]]`.
    pub alias_auto_connect: bool,
    /// Custom icon ([`resolve_icon`]); `None` = the source glyph (`config::Glyphs`).
    pub icon: Option<String>,
    pub is_current: bool,
    /// Tab names of a live session.
    pub tabs: Vec<String>,
    /// Index in `Config::sessions` of a config entry.
    pub config_index: Option<usize>,
    /// Age of an EXITED session.
    pub dead_age_secs: Option<u64>,
    /// Index of the `sort_order` group the entry belongs to.
    pub group: usize,
}

impl Entry {
    /// Stable identity across list rebuilds: `"<source tag>:<name>"`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.source.tag(), self.name)
    }
}

/// Everything the list is built from.
pub struct ListInput<'a> {
    pub config: &'a Config,
    /// `config::compile_blacklist(&config.blacklist)`, compiled once by the caller.
    pub blacklist: &'a [Regex],
    pub home: &'a str,
    pub env: Env<'a>,
    /// Enabled sources (plugin option `sources`).
    pub sources: Sources,
    pub live: &'a [SessionData],
    pub dead: &'a [DeadSession],
    pub zoxide: &'a [ZoxideItem],
    pub layouts: &'a [LayoutData],
    /// Session names left with zeshij, most recent first (`history.rs`).
    pub history: &'a [String],
    /// Session name → working directory of the sessions zeshij created (`history::load_paths`):
    /// the only path a live or EXITED session can have (Zellij does not expose one).
    pub paths: &'a HashMap<String, String>,
    pub hide_attached: bool,
    pub hide_duplicates: bool,
    /// `list -b`: keep only the blacklisted entries (sesh `ListOptions.Blacklisted`).
    pub blacklisted: bool,
    /// Arguments of `naming::zellij_session_name`, to compare `[[session]]` names with
    /// Zellij session names.
    pub separator: &'a str,
    pub name_budget: usize,
}

/// sesh `zoxide.ListResults` + `parseResult` (`zoxide/list.go`): one entry per non-empty
/// trimmed line; a leading number followed by a space is the score, otherwise score 0 and the
/// whole line is the path.
pub fn parse_zoxide(stdout: &str) -> Vec<ZoxideItem> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            let scored = line.split_once(' ').and_then(|(s, path)| Some((parse_go_float(s)?, path)));
            let (score, path) = scored.unwrap_or((0.0, line));
            ZoxideItem { score, path: path.to_string() }
        })
        .collect()
}

/// Go `strconv.ParseFloat(s, 64)`, which sesh reads the score with: `None` on a syntax error
/// or an overflow (Go's `ErrRange`).
/// ponytail: Go's hexadecimal floats (`0x1p4`) are not read; add them if a frecency backend
/// ever prints one.
fn parse_go_float(s: &str) -> Option<f64> {
    let unsigned = s.strip_prefix(['+', '-']).unwrap_or(s);
    let infinite = ["inf", "infinity"].iter().any(|w| unsigned.eq_ignore_ascii_case(w));
    if infinite || s.eq_ignore_ascii_case("nan") {
        return s.parse().ok();
    }
    // Go takes `_` between two digits only; Rust also reads a signed "nan", Go does not.
    let b = s.as_bytes();
    let separators_ok = b.iter().enumerate().all(|(i, &c)| {
        c != b'_' || (i > 0 && b[i - 1].is_ascii_digit() && b.get(i + 1).is_some_and(u8::is_ascii_digit))
    });
    if !separators_ok || !unsigned.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    s.replace('_', "").parse().ok().filter(|f: &f64| f.is_finite())
}

/// sesh `Lister.List` (`lister/list.go:46-157`, sesh-liste-ui.md §3.4), adapted:
///
/// 1. Entries per enabled source. Zellij: live sessions ordered current first, then by
///    position in `history`, then by age ascending; EXITED sessions after them, by age
///    ascending. Config: `[[session]]` in file order, skipping empty names and repeated names
///    (first wins). Layout: user layouts in Zellij's order. Zoxide: list order.
/// 2. Groups (sesh `groupSources`, `lister/srcs.go:24-68`): `config.sort_groups()`, names
///    compared case-insensitively, `"tmux"` and `"zellij"` = the Zellij source, `"tmuxinator"`
///    and `"layout"` = the layout source, `tmux-pane` and unknown names ignored, enabled
///    sources not named appended as their own groups in the default order zellij, config,
///    layout, zoxide. No groups configured = one group per source in that order. Groups with
///    two or more sources are stable-sorted by score descending (own score, else the zoxide
///    score of the same path, else 0; `lister/list.go:163-200`).
/// 3. Blacklist on the name (`config::is_blacklisted`); with `blacklisted` only the
///    blacklisted entries stay (`lister/list.go:112-125`).
/// 4. `hide_attached`: drop the current live session (before dedup, as sesh).
/// 5. `hide_duplicates` (`lister/dedup.go`): level 0 Zellij and EXITED never dropped; level 1
///    config and layout dropped when a kept level-0 entry has their Zellij name (`[[session]]
///    name = "a/b"` vs live `a∕b`); level 2 zoxide dropped when a kept level-0 or config entry
///    has the same path. Empty keys never match. Order preserved.
/// 6. `alias`, `alias_auto_connect`, `icon` filled in.
pub fn build_entries(input: &ListInput) -> Vec<Entry> {
    let on = input.sources;
    let enabled: Vec<Source> = [
        (Source::Zellij, on.zellij),
        (Source::Config, on.config),
        (Source::Layout, on.layout),
        (Source::Zoxide, on.zoxide),
    ]
    .into_iter()
    .filter_map(|(src, on)| on.then_some(src))
    .collect();
    // Taken before the blacklist, as sesh: a hidden directory still lends its score.
    let scores: HashMap<&str, f64> = if on.zoxide {
        input.zoxide.iter().map(|z| (z.path.as_str(), z.score)).collect()
    } else {
        HashMap::new()
    };
    let rank = |e: &Entry| match e.path.as_deref().and_then(|p| scores.get(p)) {
        Some(&borrowed) if e.score == 0.0 => borrowed,
        _ => e.score,
    };
    let mut entries = Vec::new();
    for (group, sources) in group_sources(&enabled, &input.config.sort_groups()).iter().enumerate() {
        let mut block: Vec<Entry> = sources.iter().flat_map(|&src| source_entries(input, src)).collect();
        if sources.len() > 1 {
            block.sort_by(|a, b| cmp_go(rank(b), rank(a)));
        }
        entries.extend(block.into_iter().map(|e| Entry { group, ..e }));
    }
    entries.retain(|e| {
        is_blacklisted(input.blacklist, &e.name, input.separator) == input.blacklisted && !(input.hide_attached && e.is_current)
    });
    if input.hide_duplicates {
        entries = dedup(input, entries);
    }
    let lookups = Lookups::new(input);
    for e in &mut entries {
        // sesh `aliasByName[item.name]` (`picker/tui.go`): every row named like the [[session]].
        if matches!(e.source, Source::Zellij | Source::Dead | Source::Layout)
            && let Some(s) = lookups.alias_owner(&e.name)
        {
            e.alias = Some(s.alias.clone());
            e.alias_auto_connect = s.alias_auto_connect;
        }
        e.icon = lookups.icon(input, e);
    }
    entries
}

/// `[[session]]` aliases and icons indexed once per [`build_entries`]: expanding every path
/// for every row cost O(rows × sessions), up to a second per rebuild under Wasmi.
struct Lookups<'a> {
    /// Zellij name of each `[[session]]` with an alias or an icon.
    named: Vec<(Option<String>, &'a SessionConfig)>,
    /// Cleaned expanded path and icon of each `[[session]]` with both.
    icon_dirs: Vec<(String, &'a str)>,
}

impl<'a> Lookups<'a> {
    fn new(input: &ListInput<'a>) -> Self {
        let sessions = &input.config.sessions;
        Lookups {
            named: sessions
                .iter()
                .filter(|s| !s.alias.is_empty() || !s.icon.is_empty())
                .map(|s| (zellij_name(input, &s.name), s))
                .collect(),
            icon_dirs: sessions
                .iter()
                .filter(|s| !s.icon.is_empty() && !s.path.is_empty())
                .map(|s| (clean(&paths::expand_path(&s.path, input.home, input.env)), s.icon.as_str()))
                .collect(),
        }
    }

    /// The `[[session]]` with an alias whose Zellij name is `name` (sesh `aliasesByName`).
    fn alias_owner(&self, name: &str) -> Option<&'a SessionConfig> {
        self.named.iter().find(|(z, s)| !s.alias.is_empty() && z.as_deref() == Some(name)).map(|(_, s)| *s)
    }

    /// Custom icon of an entry, sesh `IconResolver` (`lister/icon.go:28-94`, sesh-liste-ui.md
    /// §4.3) without the worktree step: `[[session]]` by name (for live sessions: by Zellij
    /// name), then `[[session]]` by expanded path, then the first matching `[[wildcard]]`. When
    /// an entry with an empty icon stops the search follows `lister/icon.go` exactly (the first
    /// matching wildcard wins even without an icon). An empty icon = `None` (source glyph).
    fn icon(&self, input: &ListInput, entry: &Entry) -> Option<String> {
        let zellij = matches!(entry.source, Source::Zellij | Source::Dead);
        let same_name = |z: &Option<String>, s: &SessionConfig| {
            if zellij { z.as_deref() == Some(entry.name.as_str()) } else { !s.name.is_empty() && s.name == entry.name }
        };
        if let Some((_, s)) = self.named.iter().find(|(z, s)| !s.icon.is_empty() && same_name(z, s)) {
            return Some(s.icon.clone());
        }
        let path = entry.path.as_deref().filter(|p| !p.is_empty())?;
        let dir = clean(path);
        if let Some((_, icon)) = self.icon_dirs.iter().find(|(d, _)| *d == dir) {
            return Some(icon.to_string());
        }
        let cfg = input.config;
        // Same answer, without matching every pattern for every row.
        if cfg.wildcards.iter().all(|w| w.icon.is_empty()) {
            return None;
        }
        find_wildcard(cfg, path, input.home, input.env).and_then(|w| non_empty(&w.icon))
    }
}

fn entry(source: Source, name: String, path: Option<String>) -> Entry {
    Entry {
        source,
        name,
        path,
        score: 0.0,
        alias: None,
        alias_auto_connect: false,
        icon: None,
        is_current: false,
        tabs: Vec::new(),
        config_index: None,
        dead_age_secs: None,
        group: 0,
    }
}

fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

fn zellij_name(input: &ListInput, raw: &str) -> Option<String> {
    zellij_session_name(raw, input.separator, input.name_budget).ok()
}

fn source_entries(input: &ListInput, src: Source) -> Vec<Entry> {
    match src {
        Source::Zellij | Source::Dead => zellij_entries(input),
        Source::Config => config_entries(input),
        Source::Zoxide => zoxide_entries(input),
        Source::Layout => input.layouts.iter().filter(|l| !l.builtin).map(|l| entry(Source::Layout, l.name.clone(), None)).collect(),
    }
}

fn zellij_entries(input: &ListInput) -> Vec<Entry> {
    let path = |name: &str| input.paths.get(name).cloned();
    let left = |name: &str| input.history.iter().position(|h| h == name).unwrap_or(usize::MAX);
    let mut live: Vec<&SessionData> = input.live.iter().collect();
    live.sort_by_key(|s| (!s.is_current, left(&s.name), s.age_secs));
    let mut dead: Vec<&DeadSession> = input.dead.iter().collect();
    dead.sort_by_key(|d| d.age_secs);
    let live = live.into_iter().map(|s| Entry {
        is_current: s.is_current,
        tabs: s.tabs.clone(),
        ..entry(Source::Zellij, s.name.clone(), path(&s.name))
    });
    let dead = dead.into_iter().map(|d| Entry {
        dead_age_secs: Some(d.age_secs),
        ..entry(Source::Dead, d.name.clone(), path(&d.name))
    });
    live.chain(dead).collect()
}

/// `Config::finalize` leaves one block per name (the last, as sesh); a raw config keeps the
/// first here.
fn config_entries(input: &ListInput) -> Vec<Entry> {
    let mut seen = HashSet::new();
    input
        .config
        .sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.name.is_empty() && seen.insert(s.name.as_str()))
        .map(|(i, s)| {
            let path = Some(paths::expand_path(&s.path, input.home, input.env)).filter(|p| !p.is_empty());
            Entry {
                alias: non_empty(&s.alias),
                alias_auto_connect: s.alias_auto_connect,
                config_index: Some(i),
                ..entry(Source::Config, s.name.clone(), path)
            }
        })
        .collect()
}

fn zoxide_entries(input: &ListInput) -> Vec<Entry> {
    input
        .zoxide
        .iter()
        .map(|z| Entry {
            score: z.score,
            ..entry(Source::Zoxide, paths::shorten_home(&z.path, input.home), Some(z.path.clone()))
        })
        .collect()
}

/// A `sort_order` name: `tmux` and `zellij` both name the Zellij source, `tmuxinator` and
/// `layout` the layout source.
fn source_named(name: &str) -> Option<Source> {
    match name.to_lowercase().as_str() {
        "tmux" | "zellij" => Some(Source::Zellij),
        "config" => Some(Source::Config),
        "zoxide" => Some(Source::Zoxide),
        "tmuxinator" | "layout" => Some(Source::Layout),
        _ => None,
    }
}

/// sesh `groupSources` (`lister/srcs.go:24-68`).
fn group_sources(enabled: &[Source], sort_order: &[Vec<String>]) -> Vec<Vec<Source>> {
    // A source named more than once takes the last position it was given.
    let mut pos = HashMap::new();
    for (i, group) in sort_order.iter().enumerate() {
        for (j, name) in group.iter().enumerate() {
            if let Some(src) = source_named(name) {
                pos.insert(src, (i, j));
            }
        }
    }
    let mut sorted = enabled.to_vec();
    sorted.sort_by_key(|src| pos.get(src).copied().unwrap_or((usize::MAX, usize::MAX)));
    let mut groups: Vec<Vec<Source>> = Vec::new();
    let mut prev = None;
    for src in sorted {
        // Sources sort_order does not name never share a group.
        let group = pos.get(&src).map(|&(i, _)| i);
        match groups.last_mut() {
            Some(last) if group.is_some() && group == prev => last.push(src),
            _ => groups.push(vec![src]),
        }
        prev = group;
    }
    groups
}

/// Go `cmp.Compare` on floats: NaN is below every number and equal to NaN. A plain
/// `partial_cmp` is no total order with NaN, and Rust's sort may panic on one.
fn cmp_go(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

/// sesh `applyDedup` (`lister/dedup.go`): only kept entries of a lower level drop an entry, so
/// a dropped `[[session]]` never takes the zoxide entry of its directory with it.
fn dedup(input: &ListInput, entries: Vec<Entry>) -> Vec<Entry> {
    let level0 = |e: &Entry| matches!(e.source, Source::Zellij | Source::Dead);
    let names: HashSet<&str> = entries.iter().filter(|e| level0(e)).map(|e| e.name.as_str()).collect();
    let keep_named =
        |e: &Entry| zellij_name(input, &e.name).is_none_or(|n| !names.contains(n.as_str()));
    let paths: HashSet<&str> = entries
        .iter()
        .filter(|e| level0(e) || (e.source == Source::Config && keep_named(e)))
        .filter_map(|e| e.path.as_deref())
        .collect();
    let keep: Vec<bool> = entries
        .iter()
        .map(|e| match e.source {
            Source::Zellij | Source::Dead => true,
            Source::Config | Source::Layout => keep_named(e),
            Source::Zoxide => e.path.as_deref().is_none_or(|p| p.is_empty() || !paths.contains(p)),
        })
        .collect();
    entries.into_iter().zip(keep).filter_map(|(e, keep)| keep.then_some(e)).collect()
}

/// sesh wildcard match (`lister/config_wildcard.go:63-77`) for a pattern already expanded with
/// `paths::expand_path`: a trailing `/**` matches any path strictly below the prefix; anything
/// else is Go `path.Match` (`*`, `?`, `[...]`, `\` escapes; `*` never crosses `/`).
pub fn wildcard_matches(pattern: &str, path: &str) -> bool {
    let path = clean(path);
    match pattern.strip_suffix("/**") {
        Some(prefix) => path
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|rest| !rest.is_empty()),
        None => path_match(pattern.as_bytes(), path.as_bytes()),
    }
}

/// First `[[wildcard]]` whose expanded pattern matches `path` (sesh `FindConfigWildcard`).
pub fn find_wildcard<'a>(cfg: &'a Config, path: &str, home: &str, env: Env) -> Option<&'a WildcardConfig> {
    let path = paths::expand_path(path, home, env);
    cfg.wildcards
        .iter()
        .find(|w| wildcard_matches(&paths::expand_path(&w.pattern, home, env), &path))
}


/// Go `path.Clean` (`filepath.Clean` on Unix).
fn clean(path: &str) -> String {
    let rooted = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if rooted => {}
            _ => parts.push(part),
        }
    }
    match (rooted, parts.join("/")) {
        (true, p) => format!("/{p}"),
        (false, p) if p.is_empty() => ".".to_string(),
        (false, p) => p,
    }
}

/// Go `path.Match` (`path/match.go`). It works on bytes like Go: `*` retries one byte further
/// each time, so `?` or a class can meet a cut character, which reads as U+FFFD. A malformed
/// pattern matches nothing (Go returns `ErrBadPattern`).
fn path_match(mut pattern: &[u8], mut name: &[u8]) -> bool {
    while !pattern.is_empty() {
        let (star, chunk, rest) = scan_chunk(pattern);
        pattern = rest;
        if star && chunk.is_empty() {
            return !name.contains(&b'/');
        }
        // The last chunk must use up the name.
        let fits = |t: &&[u8]| t.is_empty() || !pattern.is_empty();
        if let Some(t) = match_chunk(chunk, name).filter(fits) {
            name = t;
            continue;
        }
        if star {
            let end = name.iter().position(|&c| c == b'/').unwrap_or(name.len());
            if let Some(t) = (1..=end).find_map(|skip| match_chunk(chunk, &name[skip..]).filter(fits)) {
                name = t;
                continue;
            }
        }
        return false;
    }
    name.is_empty()
}

/// Go `scanChunk`: the leading stars, then the pattern up to the next `*` outside a class.
fn scan_chunk(pattern: &[u8]) -> (bool, &[u8], &[u8]) {
    let stars = pattern.iter().take_while(|&&c| c == b'*').count();
    let p = &pattern[stars..];
    let (mut in_class, mut i) = (false, 0);
    while i < p.len() {
        match p[i] {
            b'\\' => i += 1,
            b'[' => in_class = true,
            b']' => in_class = false,
            b'*' if !in_class => return (stars > 0, &p[..i], &p[i..]),
            _ => {}
        }
        i += 1;
    }
    (stars > 0, p, &[])
}

/// Go `matchChunk`: what is left of `s` after `chunk` (literals, `?`, classes) matched its
/// start; `None` on a mismatch or a malformed chunk.
fn match_chunk<'a>(mut chunk: &[u8], mut s: &'a [u8]) -> Option<&'a [u8]> {
    while let Some(&c) = chunk.first() {
        if s.is_empty() {
            return None;
        }
        match c {
            b'[' => {
                let (r, n) = decode_rune(s).unwrap_or(('\u{FFFD}', 1));
                s = &s[n..];
                chunk = &chunk[1..];
                let negated = chunk.first() == Some(&b'^');
                if negated {
                    chunk = &chunk[1..];
                }
                let (mut matched, mut ranges) = (false, 0);
                loop {
                    if ranges > 0
                        && let Some(rest) = chunk.strip_prefix(b"]")
                    {
                        chunk = rest;
                        break;
                    }
                    let (lo, rest) = get_esc(chunk)?;
                    let (hi, rest) = match rest.strip_prefix(b"-") {
                        Some(rest) => get_esc(rest)?,
                        None => (lo, rest),
                    };
                    chunk = rest;
                    matched |= lo <= r && r <= hi;
                    ranges += 1;
                }
                if matched == negated {
                    return None;
                }
            }
            b'?' => {
                if s[0] == b'/' {
                    return None;
                }
                s = &s[decode_rune(s).map_or(1, |(_, n)| n)..];
                chunk = &chunk[1..];
            }
            _ => {
                let escaped = usize::from(c == b'\\');
                // A trailing `\` is malformed.
                let &literal = chunk.get(escaped)?;
                if literal != s[0] {
                    return None;
                }
                s = &s[1..];
                chunk = &chunk[escaped + 1..];
            }
        }
    }
    Some(s)
}

/// Go `getEsc`: a class character, maybe escaped, and the rest of the chunk, which must go on.
fn get_esc(chunk: &[u8]) -> Option<(char, &[u8])> {
    let chunk = match chunk {
        [] | [b'-' | b']', ..] => return None,
        [b'\\', rest @ ..] => rest,
        _ => chunk,
    };
    let (r, n) = decode_rune(chunk)?;
    let rest = &chunk[n..];
    (!rest.is_empty()).then_some((r, rest))
}

/// Go `utf8.DecodeRune` when `s` starts with a valid character; `None` where Go reads U+FFFD
/// of width 1.
fn decode_rune(s: &[u8]) -> Option<(char, usize)> {
    let n = match s.first()? {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    };
    let c = std::str::from_utf8(s.get(..n)?).ok()?.chars().next()?;
    Some((c, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{compile_blacklist, parse, DEFAULT_SESSION_SEPARATOR};

    const HOME: &str = "/home/user";

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn cfg(toml: &str) -> Config {
        parse(toml).unwrap()
    }

    fn live(name: &str) -> SessionData {
        SessionData { name: name.into(), ..SessionData::default() }
    }

    fn dead(name: &str, age_secs: u64) -> DeadSession {
        DeadSession { name: name.into(), age_secs }
    }

    fn zox(score: f64, path: &str) -> ZoxideItem {
        ZoxideItem { score, path: path.into() }
    }

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    fn keys(entries: &[Entry]) -> Vec<String> {
        entries.iter().map(Entry::key).collect()
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn groups_of(entries: &[Entry]) -> Vec<usize> {
        entries.iter().map(|e| e.group).collect()
    }

    /// The data a `ListInput` borrows.
    #[derive(Default)]
    struct Fx {
        config: Config,
        blacklist: Vec<Regex>,
        sources: Sources,
        live: Vec<SessionData>,
        dead: Vec<DeadSession>,
        zoxide: Vec<ZoxideItem>,
        history: Vec<String>,
        paths: HashMap<String, String>,
        hide_attached: bool,
        hide_duplicates: bool,
        blacklisted: bool,
        layouts: Vec<LayoutData>,
    }

    impl Fx {
        fn input(&self) -> ListInput<'_> {
            ListInput {
                config: &self.config,
                blacklist: &self.blacklist,
                home: HOME,
                env: &no_env,
                sources: self.sources,
                live: &self.live,
                dead: &self.dead,
                zoxide: &self.zoxide,
                layouts: &self.layouts,
                history: &self.history,
                paths: &self.paths,
                hide_attached: self.hide_attached,
                hide_duplicates: self.hide_duplicates,
                blacklisted: self.blacklisted,
                separator: DEFAULT_SESSION_SEPARATOR,
                name_budget: 50,
            }
        }

        fn build(&self) -> Vec<Entry> {
            build_entries(&self.input())
        }
    }

    // zoxide/list_test.go

    #[test]
    fn zoxide_scored_output() {
        let out = "100.0 /Users/joshmedeski/Downloads\n 82.0 /Users/joshmedeski/c/dotfiles/.config/fish\n \
                   73.5 /Users/joshmedeski/c/dotfiles/.config/tmux\n 56.0 /Users/joshmedeski/c/sesh/v2\n \
                   51.5 /Users/joshmedeski/c/dotfiles/.config/sesh\n 48.0 /Users/joshmedeski/c/sesh/main\n\n";
        assert_eq!(
            parse_zoxide(out),
            [
                zox(100.0, "/Users/joshmedeski/Downloads"),
                zox(82.0, "/Users/joshmedeski/c/dotfiles/.config/fish"),
                zox(73.5, "/Users/joshmedeski/c/dotfiles/.config/tmux"),
                zox(56.0, "/Users/joshmedeski/c/sesh/v2"),
                zox(51.5, "/Users/joshmedeski/c/dotfiles/.config/sesh"),
                zox(48.0, "/Users/joshmedeski/c/sesh/main"),
            ]
        );
    }

    #[test]
    fn zoxide_paths_only_and_mixed_output() {
        assert_eq!(
            parse_zoxide("/Users/joshmedeski/c/sesh/v2\n/Users/joshmedeski/Downloads\n"),
            [zox(0.0, "/Users/joshmedeski/c/sesh/v2"), zox(0.0, "/Users/joshmedeski/Downloads")]
        );
        assert_eq!(
            parse_zoxide("42.0 /scored/path\n/unscored/path"),
            [zox(42.0, "/scored/path"), zox(0.0, "/unscored/path")]
        );
    }

    #[test]
    fn zoxide_lines_trimmed_and_split_at_the_first_space() {
        assert_eq!(
            parse_zoxide("\r\n  \t\n  7 /a b/c \r\n12\t/tab\n1  /two\n42\nmy dir/x\n\u{a0}"),
            [zox(7.0, "/a b/c"), zox(0.0, "12\t/tab"), zox(1.0, " /two"), zox(0.0, "42"), zox(0.0, "my dir/x")]
        );
        assert!(parse_zoxide("").is_empty());
    }

    #[test]
    fn zoxide_scores_use_go_float_syntax() {
        // Each case checked against Go 1.27 strconv.ParseFloat.
        let ok = [
            ("1_000", 1000.0),
            ("-inf", f64::NEG_INFINITY),
            ("+Inf", f64::INFINITY),
            ("infinity", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
            ("1e-400", 0.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("1e1_0", 1e10),
            ("+.5", 0.5),
            ("007", 7.0),
            ("1E5", 1e5),
            ("1_0.5_5e1_0", 1.055e11),
            ("0_1", 1.0),
            ("1.7976931348623157e308", f64::MAX),
        ];
        for (s, want) in ok {
            assert_eq!(parse_go_float(s), Some(want), "{s}");
        }
        for s in [
            "", "+nan", "-nan", "infin", "1e400", "-1e400", ".", "1e", "1e+", "1_", "_1", "1__0", "1_e5", "1._5",
            " 1", "1 ", "0x", "0x1", "١", "+-1", "e5", "inf_", "1.7976931348623159e308",
        ] {
            assert_eq!(parse_go_float(s), None, "{s}");
        }
        assert!(parse_go_float("NaN").is_some_and(f64::is_nan));
        assert!(parse_go_float("-0").is_some_and(|f| f == 0.0 && f.is_sign_negative()));
        assert_eq!(parse_go_float("0x1p4"), None, "ponytail: Go reads 16");
        let items = parse_zoxide("nan /n\n1e400 /big\n");
        assert!(items[0].score.is_nan() && items[0].path == "/n");
        assert_eq!(items[1], zox(0.0, "1e400 /big"), "an overflowing score is part of the path");
    }

    // lister/srcs_test.go

    fn groups(sort_order: &str) -> Vec<Vec<Source>> {
        let order = cfg(&format!("sort_order = {sort_order}")).sort_groups();
        group_sources(&[Source::Zellij, Source::Config, Source::Layout, Source::Zoxide], &order)
    }

    // lister/srcs_test.go; L = layout, sesh's tmuxinator.
    #[test]
    fn sort_sources_like_sesh() {
        use Source::{Config as C, Layout as L, Zellij as Z, Zoxide as X};
        let flat = |s: &str| groups(s).concat();
        assert_eq!(flat(r#"["tmuxinator", "zoxide", "config", "tmux"]"#), [L, X, C, Z]);
        assert_eq!(flat("[]"), [Z, C, L, X]);
        assert_eq!(flat(r#"["tmuxinator"]"#), [L, Z, C, X]);
        assert_eq!(flat(r#"["tmuxinator", "apple", "zoxide", "banana", "config", "chocolate", "tmux"]"#), [L, X, C, Z]);
        assert_eq!(flat(r#"["tMuxiNator", "Zoxide", "conFIg", "tmux"]"#), [L, X, C, Z]);
        assert_eq!(
            flat(r#"["tmuxinator", "zoxide", "tmuxinator", "config", "tmuxinator", "tmux", "tmuxinator", "tmuxinator"]"#),
            [X, C, Z, L]
        );
    }

    #[test]
    fn group_sources_like_sesh() {
        use Source::{Config as C, Layout as L, Zellij as Z, Zoxide as X};
        assert_eq!(groups("[]"), [vec![Z], vec![C], vec![L], vec![X]]);
        assert_eq!(groups(r#"["zoxide", "tmux", "config", "tmuxinator"]"#), [vec![X], vec![Z], vec![C], vec![L]]);
        assert_eq!(groups(r#"["tmux", ["config", "zoxide"], "tmuxinator"]"#), [vec![Z], vec![C, X], vec![L]]);
        assert_eq!(groups(r#"[["zoxide", "tmux"]]"#), [vec![X, Z], vec![C], vec![L]]);
        assert_eq!(groups(r#"[["tmux", "zoxide"], ["config", "zoxide"]]"#), [vec![Z], vec![C, X], vec![L]]);
        assert_eq!(groups(r#"[["apple", "banana"], "zoxide"]"#), [vec![X], vec![Z], vec![C], vec![L]]);
    }

    #[test]
    fn group_sources_zeshij_names() {
        use Source::{Config as C, Layout as L, Zellij as Z, Zoxide as X};
        assert_eq!(groups(r#"["zoxide", "ZELLIJ"]"#), [vec![X], vec![Z], vec![C], vec![L]]);
        assert_eq!(groups(r#"["tmux", "config", "zellij"]"#), [vec![C], vec![Z], vec![L], vec![X]], "the last mention wins");
        assert_eq!(groups(r#"[["zellij", "zoxide"], "tmux-pane", "dead"]"#), [vec![Z, X], vec![C], vec![L]]);
        assert_eq!(groups(r#"["Layout"]"#), groups(r#"["tmuxinator"]"#));
        let order = cfg(r#"sort_order = [["config", "zoxide"], "tmux"]"#).sort_groups();
        assert_eq!(group_sources(&[Z, X], &order), [vec![X], vec![Z]], "disabled sources are left out");
    }

    fn layout(name: &str, builtin: bool) -> LayoutData {
        LayoutData { name: name.into(), tabs: vec!["Tab #1".into()], builtin }
    }

    #[test]
    fn layout_rows_get_the_alias_of_their_name() {
        // sesh `aliasByName[item.name]` (picker/tui.go): every row named like the [[session]].
        let fx = Fx {
            config: cfg("[[session]]\nname = \"dev\"\nalias = \"d\"\nalias_auto_connect = true\nicon = \"X\""),
            layouts: vec![layout("dev", false)],
            sources: Sources { layout: true, ..Sources::NONE },
            ..Fx::default()
        };
        let e = fx.build();
        assert_eq!((e[0].alias.as_deref(), e[0].alias_auto_connect, e[0].icon.as_deref()), (Some("d"), true, Some("X")));
    }

    #[test]
    fn user_layouts_are_listed_like_tmuxinator_projects() {
        let mut fx = Fx {
            config: cfg("[[session]]\nname = \"c\""),
            live: vec![live("dev")],
            zoxide: vec![zox(1.0, "/z")],
            layouts: vec![layout("dev", false), layout("compact", true), layout("web", false)],
            ..Fx::default()
        };
        assert_eq!(keys(&fx.build()), ["zellij:dev", "config:c", "layout:dev", "layout:web", "zoxide:/z"]);
        fx.hide_duplicates = true;
        assert_eq!(keys(&fx.build()), ["zellij:dev", "config:c", "layout:web", "zoxide:/z"], "dedup by name against sessions");
        fx.blacklist = compile_blacklist(&["^web$".into()]);
        assert_eq!(keys(&fx.build()), ["zellij:dev", "config:c", "zoxide:/z"]);
        fx.sources = Sources { layout: false, ..Sources::default() };
        assert!(fx.build().iter().all(|e| e.source != Source::Layout));
    }

    #[test]
    fn only_enabled_sources_are_listed() {
        // TestSrcs, adapted: the plugin option replaces sesh's flags.
        let mut fx = Fx {
            config: cfg("[[session]]\nname = \"c\""),
            live: vec![live("s")],
            dead: vec![dead("d", 1)],
            zoxide: vec![zox(1.0, "/z")],
            ..Fx::default()
        };
        let on = |zellij, config, zoxide| Sources { zellij, config, layout: false, zoxide };
        let cases = [
            (on(true, true, true), vec!["zellij:s", "dead:d", "config:c", "zoxide:/z"]),
            (on(true, false, false), vec!["zellij:s", "dead:d"]),
            (on(false, true, false), vec!["config:c"]),
            (on(false, false, true), vec!["zoxide:/z"]),
            (on(true, true, false), vec!["zellij:s", "dead:d", "config:c"]),
            (on(true, false, true), vec!["zellij:s", "dead:d", "zoxide:/z"]),
            (on(false, true, true), vec!["config:c", "zoxide:/z"]),
            (on(false, false, false), vec![]),
        ];
        for (sources, want) in cases {
            fx.sources = sources;
            assert_eq!(keys(&fx.build()), want, "{sources:?}");
        }
    }

    // Sources

    #[test]
    fn zellij_sessions_current_then_history_then_age() {
        let s = |name: &str, age_secs, is_current| SessionData {
            name: name.into(),
            is_current,
            tabs: vec![format!("{name}-tab")],
            age_secs,
            ..SessionData::default()
        };
        let fx = Fx {
            live: vec![s("a", 50, false), s("b", 10, false), s("cur", 100, true), s("h1", 5, false), s("h0", 500, false), s("c", 10, false)],
            dead: vec![dead("d1", 30), dead("d2", 3)],
            history: ["h0", "gone", "h1", "cur"].map(String::from).to_vec(),
            paths: map(&[("h0", "/p/h0"), ("d1", "/p/d1")]),
            ..Fx::default()
        };
        let e = fx.build();
        assert_eq!(
            keys(&e),
            ["zellij:cur", "zellij:h0", "zellij:h1", "zellij:b", "zellij:c", "zellij:a", "dead:d2", "dead:d1"]
        );
        assert!(e[0].is_current && e.iter().skip(1).all(|e| !e.is_current));
        assert_eq!(e[1].tabs, ["h0-tab"]);
        assert_eq!((e[1].path.as_deref(), e[2].path.as_deref()), (Some("/p/h0"), None));
        assert_eq!((e[7].dead_age_secs, e[7].path.as_deref()), (Some(30), Some("/p/d1")));
        assert!(e[6].tabs.is_empty() && e[0].dead_age_secs.is_none());
        assert!(e.iter().all(|e| e.score == 0.0 && e.config_index.is_none() && e.group == 0));
    }

    #[test]
    fn config_sessions_in_file_order() {
        let fx = Fx {
            config: cfg(r#"
[[session]]
name = ""
path = "/nameless"
[[session]]
name = "a"
path = "~/a"
alias = "A"
alias_auto_connect = true
[[session]]
name = "b"
[[session]]
name = "a"
path = "/second"
[[session]]
name = "c"
path = "$WORK/c"
"#),
            ..Fx::default()
        };
        let env = |k: &str| (k == "WORK").then(|| "/opt/work".to_string());
        let e = build_entries(&ListInput { env: &env, ..fx.input() });
        assert_eq!(keys(&e), ["config:a", "config:b", "config:c"]);
        assert_eq!(e.iter().map(|e| e.config_index).collect::<Vec<_>>(), [Some(1), Some(2), Some(4)]);
        assert_eq!(
            e.iter().map(|e| e.path.as_deref()).collect::<Vec<_>>(),
            [Some("/home/user/a"), None, Some("/opt/work/c")]
        );
        assert_eq!((e[0].alias.as_deref(), e[0].alias_auto_connect), (Some("A"), true));
        assert_eq!((e[1].alias.as_deref(), e[1].alias_auto_connect), (None, false));
    }

    #[test]
    fn zoxide_entries_in_list_order_with_home_shortened() {
        let fx = Fx {
            zoxide: vec![zox(3.0, "/home/user/x"), zox(9.0, "/var/y"), zox(0.0, "/home/user2/z")],
            ..Fx::default()
        };
        let e = fx.build();
        assert_eq!(names(&e), ["~/x", "/var/y", "/home/user2/z"]);
        assert_eq!(e[0].path.as_deref(), Some("/home/user/x"));
        assert_eq!(e.iter().map(|e| e.score).collect::<Vec<_>>(), [3.0, 9.0, 0.0]);
        assert_eq!(keys(&e)[0], "zoxide:~/x");
    }

    // lister/list_test.go

    #[test]
    fn merged_sort_order_group() {
        let fx = Fx {
            config: cfg(r#"
sort_order = ["tmux", ["config", "zoxide"]]
[[session]]
name = "notes-cfg"
path = "/notes"
[[session]]
name = "never-cfg"
path = "/never"
"#),
            live: vec![live("live")],
            paths: map(&[("live", "/live")]),
            zoxide: vec![zox(90.0, "/hot"), zox(20.0, "/notes"), zox(1.0, "/cold")],
            ..Fx::default()
        };
        let e = fx.build();
        // tmux stays in its own group; the config session zoxide has never seen trails.
        assert_eq!(names(&e), ["live", "/hot", "notes-cfg", "/notes", "/cold", "never-cfg"]);
        assert_eq!(groups_of(&e), [0, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn merged_group_ties_keep_source_order() {
        // TestListOptionsSortOrderOverridesConfig (zeshij has no per-call sort order).
        let fx = Fx {
            config: cfg("sort_order = [\"tmux\", [\"config\", \"zoxide\"]]\n[[session]]\nname = \"notes-cfg\"\npath = \"/hot\""),
            live: vec![live("live")],
            paths: map(&[("live", "/live")]),
            zoxide: vec![zox(90.0, "/hot"), zox(1.0, "/cold")],
            ..Fx::default()
        };
        let e = fx.build();
        assert_eq!(names(&e), ["live", "notes-cfg", "/hot", "/cold"]);
        assert_eq!(groups_of(&e), [0, 1, 1, 1]);
    }

    #[test]
    fn flat_sort_order_keeps_source_blocks() {
        let fx = Fx {
            config: cfg("sort_order = [\"config\", \"zoxide\"]\n[[session]]\nname = \"never-cfg\"\npath = \"/never\""),
            zoxide: vec![zox(90.0, "/hot")],
            sources: Sources { zellij: false, config: true, layout: false, zoxide: true },
            ..Fx::default()
        };
        let e = fx.build();
        assert_eq!(names(&e), ["never-cfg", "/hot"]);
        assert_eq!(groups_of(&e), [0, 1]);
    }

    #[test]
    fn merged_group_scores_zellij_sessions_by_their_path() {
        let fx = Fx {
            config: cfg("sort_order = [[\"zellij\", \"zoxide\"]]\n[[session]]\nname = \"cfg\"\npath = \"/o\""),
            live: vec![live("plain"), live("work")],
            dead: vec![dead("old", 9)],
            paths: map(&[("work", "/w"), ("old", "/o")]),
            zoxide: vec![zox(5.0, "/w"), zox(50.0, "/o"), zox(7.0, "/z")],
            ..Fx::default()
        };
        let e = fx.build();
        assert_eq!(names(&e), ["old", "/o", "/z", "work", "/w", "plain", "cfg"]);
        assert_eq!(groups_of(&e), [0, 0, 0, 0, 0, 0, 1], "config is not named: its own group, last");
        assert_eq!(e[0].score, 0.0, "a borrowed score only orders the group");
    }

    #[test]
    fn nan_scores_sort_last_in_a_merged_group() {
        let fx = Fx {
            config: cfg("sort_order = [[\"config\", \"zoxide\"]]\n[[session]]\nname = \"cfg\"\npath = \"/n\""),
            zoxide: parse_zoxide("nan /n\n5 /five\n-inf /low\n"),
            ..Fx::default()
        };
        assert_eq!(names(&fx.build()), ["/five", "/low", "cfg", "/n"]);
        assert_eq!(cmp_go(f64::NAN, f64::NEG_INFINITY), Ordering::Less);
        assert_eq!(cmp_go(f64::NAN, f64::NAN), Ordering::Equal);
        assert_eq!(cmp_go(-0.0, 0.0), Ordering::Equal);
    }

    #[test]
    fn blacklist_drops_names() {
        // TestBlacklistedFlag, flag off.
        let fx = Fx {
            blacklist: compile_blacklist(&["^scratch$".into(), "^temp".into()]),
            live: vec![live("scratch"), live("work"), live("temporary")],
            ..Fx::default()
        };
        assert_eq!(names(&fx.build()), ["work"]);
    }

    #[test]
    fn blacklisted_flag_keeps_only_the_blacklisted() {
        // TestBlacklistedFlag (lister/list_test.go), flag on.
        let cases: [(&[&str], &[&str], &[&str]); 3] = [
            (&["^scratch$", "^temp"], &["scratch", "work", "temporary"], &["scratch", "temporary"]),
            (&["^nomatch$"], &["alpha", "beta"], &[]),
            (&[], &["alpha"], &[]),
        ];
        for (patterns, sessions, expected) in cases {
            let fx = Fx {
                blacklist: compile_blacklist(&patterns.iter().map(|p| p.to_string()).collect::<Vec<_>>()),
                live: sessions.iter().map(|s| live(s)).collect(),
                blacklisted: true,
                ..Fx::default()
            };
            assert_eq!(names(&fx.build()), expected, "{patterns:?}");
        }
    }

    #[test]
    fn blacklist_patterns_like_sesh() {
        // TestIsBlacklisted, on the shown names: zoxide paths with the home as `~`.
        let cases: [(&[&str], &str, bool); 8] = [
            (&[r"^~/\.config(?:/.*)?$"], "/home/user/.config/opencode", true),
            (&[r"^/Users/[^/]+/\.config$"], "/Users/username/.config/sesh", false),
            (&["test"], "test", true),
            (&["test"], "other", false),
            (&[], "anything", false),
            (&["test", "other"], "test", true),
            (&["test", "other"], "other", true),
            (&["test", "other"], "different", false),
        ];
        for (patterns, path, dropped) in cases {
            let fx = Fx {
                blacklist: compile_blacklist(&patterns.iter().map(|p| p.to_string()).collect::<Vec<_>>()),
                zoxide: vec![zox(1.0, path)],
                ..Fx::default()
            };
            assert_eq!(fx.build().is_empty(), dropped, "{patterns:?} {path}");
        }
    }

    #[test]
    fn blacklisted_directory_still_lends_its_score() {
        let fx = Fx {
            config: cfg("sort_order = [[\"config\", \"zoxide\"]]\n[[session]]\nname = \"cfg\"\npath = \"/hot\""),
            blacklist: compile_blacklist(&["^/hot$".into()]),
            zoxide: vec![zox(1.0, "/cold"), zox(90.0, "/hot")],
            ..Fx::default()
        };
        assert_eq!(names(&fx.build()), ["cfg", "/cold"]);
    }

    #[test]
    fn hide_attached_drops_the_current_session_only() {
        let mut fx = Fx {
            live: vec![SessionData { is_current: true, ..live("cur") }, live("other")],
            dead: vec![dead("gone", 1)],
            ..Fx::default()
        };
        assert_eq!(keys(&fx.build()), ["zellij:cur", "zellij:other", "dead:gone"]);
        fx.hide_attached = true;
        assert_eq!(keys(&fx.build()), ["zellij:other", "dead:gone"]);
    }

    #[test]
    fn hide_attached_before_hide_duplicates() {
        let fx = Fx {
            config: cfg("[[session]]\nname = \"project\"\npath = \"/p\""),
            live: vec![SessionData { is_current: true, ..live("project") }],
            paths: map(&[("project", "/p")]),
            hide_attached: true,
            hide_duplicates: true,
            ..Fx::default()
        };
        assert_eq!(keys(&fx.build()), ["config:project"]);
    }

    /// Keys kept by `hide_duplicates` for live sessions and `[[session]]` blocks as
    /// `(name, path)` ("" = no path) and zoxide paths.
    fn dedup_keys(sessions: &[(&str, &str)], blocks: &[(&str, &str)], zoxide: &[&str]) -> Vec<String> {
        let mut fx = Fx { hide_duplicates: true, ..Fx::default() };
        for &(name, path) in sessions {
            fx.live.push(live(name));
            if !path.is_empty() {
                fx.paths.insert(name.into(), path.into());
            }
        }
        fx.config.sessions = blocks
            .iter()
            .map(|&(name, path)| SessionConfig { name: name.into(), path: path.into(), ..SessionConfig::default() })
            .collect();
        fx.zoxide = zoxide.iter().map(|p| zox(1.0, p)).collect();
        keys(&fx.build())
    }

    #[test]
    fn hide_duplicates_like_sesh_list() {
        // TestHideDuplicates; the tmuxinator case is dropped.
        assert_eq!(
            dedup_keys(&[("session1", "/path/to/session1")], &[], &["/path/to/session2"]),
            ["zellij:session1", "zoxide:/path/to/session2"]
        );
        // name_collision_kept_when_paths_differ: zoxide entries are compared by path only.
        assert_eq!(dedup_keys(&[("dev", "/path/to/dev1")], &[], &["dev"]), ["zellij:dev", "zoxide:dev"]);
        assert_eq!(dedup_keys(&[("dev1", "/path/to/dev")], &[], &["/path/to/dev"]), ["zellij:dev1"]);
        assert_eq!(
            dedup_keys(&[("a", "/path/to/a")], &[("a", "/path/to/c")], &["/path/to/b"]),
            ["zellij:a", "zoxide:/path/to/b"]
        );
        assert!(dedup_keys(&[], &[], &[]).is_empty());
        assert_eq!(dedup_keys(&[("single", "/path/to/single")], &[], &[]), ["zellij:single"]);
        assert_eq!(
            dedup_keys(&[("dup", "/path/to/dup")], &[("dup", "/path/to/dup")], &["/path/to/dup"]),
            ["zellij:dup"]
        );
    }

    #[test]
    fn apply_dedup_like_sesh() {
        // TestApplyDedup; the tmuxinator cases are dropped.
        assert_eq!(dedup_keys(&[("a", "/p"), ("b", "/p")], &[], &[]), ["zellij:a", "zellij:b"]);
        assert_eq!(dedup_keys(&[("myproj", "/x")], &[("myproj", "/y")], &[]), ["zellij:myproj"]);
        assert_eq!(dedup_keys(&[("t", "/a")], &[], &["/a"]), ["zellij:t"]);
        assert_eq!(dedup_keys(&[("x", "/a")], &[("y", "/a")], &[]), ["zellij:x", "config:y"]);
        assert_eq!(dedup_keys(&[], &[("x", "/x.path")], &["/x.path"]), ["config:x"]);
        assert_eq!(dedup_keys(&[], &[("a", "/p"), ("b", "/p")], &[]), ["config:a", "config:b"]);
        assert!(dedup_keys(&[], &[], &[]).is_empty());
        assert_eq!(
            dedup_keys(&[("a", "/1"), ("b", "/2"), ("c", "/3")], &[], &[]),
            ["zellij:a", "zellij:b", "zellij:c"]
        );
        assert_eq!(
            dedup_keys(&[("ddd-sandbox", "/s"), ("claude c02df2feed", "/s")], &[], &[]),
            ["zellij:ddd-sandbox", "zellij:claude c02df2feed"]
        );
        // zoxide_survives_when_only_dropped_config_owned_path
        assert_eq!(dedup_keys(&[("foo", "/q")], &[("foo", "/p")], &["/p"]), ["zellij:foo", "zoxide:/p"]);
    }

    #[test]
    fn dedup_does_not_depend_on_list_order() {
        // order_independence_zoxide_before_tmux
        let fx = Fx {
            config: cfg("sort_order = [\"zoxide\", \"tmux\"]"),
            live: vec![live("t")],
            paths: map(&[("t", "/a")]),
            zoxide: vec![zox(1.0, "/a"), zox(1.0, "/b")],
            hide_duplicates: true,
            ..Fx::default()
        };
        assert_eq!(keys(&fx.build()), ["zoxide:/b", "zellij:t"]);
    }

    #[test]
    fn dedup_by_zellij_name_with_exited_sessions_and_empty_keys() {
        // `a/b` is the Zellij session a∕b; only the dropped [[session]] owned /p.
        assert_eq!(dedup_keys(&[("a∕b", "")], &[("a/b", "/p")], &["/p"]), ["zellij:a∕b", "zoxide:/p"]);
        let long = "x".repeat(60);
        assert_eq!(dedup_keys(&[(&long[..50], "")], &[(&long, "")], &[]), [format!("zellij:{}", &long[..50])]);
        // `.` is no Zellij name; blocks and sessions without a path drop nothing.
        assert_eq!(
            dedup_keys(&[(".", ""), ("nopath", "")], &[(".", ""), ("cfg", "")], &["/z"]),
            ["zellij:.", "zellij:nopath", "config:.", "config:cfg", "zoxide:/z"]
        );
        let mut fx = Fx {
            config: cfg("[[session]]\nname = \"old\"\npath = \"/x\""),
            dead: vec![dead("old", 5)],
            paths: map(&[("old", "/o")]),
            zoxide: vec![zox(1.0, "/o")],
            ..Fx::default()
        };
        assert_eq!(keys(&fx.build()), ["dead:old", "config:old", "zoxide:/o"]);
        fx.hide_duplicates = true;
        assert_eq!(keys(&fx.build()), ["dead:old"], "EXITED sessions are level 0");
    }

    #[test]
    fn aliases_by_zellij_name() {
        let fx = Fx {
            config: cfg(r#"
[[session]]
name = "a/b"
alias = "ab"
alias_auto_connect = true
[[session]]
name = "plain"
alias_auto_connect = true
[[session]]
name = "dup/x"
[[session]]
name = "dup∕x"
alias = "dx"
[[session]]
name = "old"
alias = "o"
"#),
            live: vec![live("a∕b"), live("plain"), live("dup∕x"), live("none")],
            dead: vec![dead("old", 1)],
            zoxide: vec![zox(1.0, "/z")],
            ..Fx::default()
        };
        let e = fx.build();
        let alias = |key: &str| {
            let e = e.iter().find(|e| e.key() == key).unwrap();
            (e.alias.as_deref(), e.alias_auto_connect)
        };
        assert_eq!(alias("zellij:a∕b"), (Some("ab"), true));
        assert_eq!(alias("config:a/b"), (Some("ab"), true));
        assert_eq!(alias("zellij:plain"), (None, false), "a block without alias lends nothing");
        assert_eq!(alias("config:plain"), (None, true));
        assert_eq!(alias("zellij:dup∕x"), (Some("dx"), false), "the first block with an alias");
        assert_eq!(alias("zellij:none"), (None, false));
        assert_eq!(alias("dead:old"), (Some("o"), false));
        assert_eq!(alias("zoxide:/z"), (None, false));
    }

    #[test]
    fn icons_are_filled_in() {
        let fx = Fx {
            config: cfg("[[session]]\nname = \"a/b\"\nicon = \"📓\"\n[[wildcard]]\npattern = \"~/c/*\"\nicon = \"🏠\""),
            live: vec![live("a∕b"), live("other")],
            dead: vec![dead("a∕b", 1)],
            zoxide: vec![zox(1.0, "/home/user/c/x")],
            ..Fx::default()
        };
        let icons: Vec<String> =
            fx.build().iter().map(|e| format!("{} {}", e.key(), e.icon.as_deref().unwrap_or("-"))).collect();
        assert_eq!(icons, ["zellij:a∕b 📓", "zellij:other -", "dead:a∕b 📓", "config:a/b 📓", "zoxide:~/c/x 🏠"]);
    }

    // lister/icon_test.go (the worktree cases are dropped with the worktree step)

    fn icon_of(config: &str, source: Source, name: &str, path: &str) -> Option<String> {
        let fx = Fx { config: cfg(config), ..Fx::default() };
        let input = fx.input();
        Lookups::new(&input).icon(&input, &entry(source, name.into(), non_empty(path)))
    }

    #[test]
    fn icon_none_without_icons() {
        let c = "[[session]]\nname = \"sesh\"\npath = \"~/c/sesh\"\n[[wildcard]]\npattern = \"~/c/*\"";
        assert_eq!(icon_of(c, Source::Zellij, "sesh", "/home/user/c/sesh"), None);
        assert_eq!(icon_of(c, Source::Zoxide, "~/c/x", "/home/user/c/x"), None);
    }

    #[test]
    fn icon_by_session_name() {
        let c = "[[session]]\nname = \"notes\"\npath = \"~/second-brain\"\nicon = \"📓\"";
        assert_eq!(icon_of(c, Source::Zellij, "notes", "").as_deref(), Some("📓"));
        assert_eq!(icon_of(c, Source::Zellij, "other", ""), None);
        let c = "[[session]]\nname = \"a/b\"\nicon = \"📓\"";
        assert_eq!(icon_of(c, Source::Zellij, "a∕b", "").as_deref(), Some("📓"), "by Zellij name");
        assert_eq!(icon_of(c, Source::Dead, "a∕b", "").as_deref(), Some("📓"));
        assert_eq!(icon_of(c, Source::Config, "a/b", "").as_deref(), Some("📓"));
        assert_eq!(icon_of(c, Source::Config, "a∕b", ""), None, "a config entry has the raw name");
    }

    #[test]
    fn icon_by_session_path() {
        let c = "[[session]]\nname = \"notes\"\npath = \"~/second-brain\"\nicon = \"📓\"";
        assert_eq!(icon_of(c, Source::Zoxide, "~/second-brain", "/home/user/second-brain").as_deref(), Some("📓"));
        assert_eq!(icon_of(c, Source::Zoxide, "brain", "/home/user/second-brain/").as_deref(), Some("📓"));
        assert_eq!(icon_of(c, Source::Zellij, "other", "/home/user/second-brain").as_deref(), Some("📓"));
    }

    #[test]
    fn icon_by_wildcard() {
        let c = "[[wildcard]]\npattern = \"~/c/nu*\"\nicon = \"🏠\"";
        assert_eq!(icon_of(c, Source::Zoxide, "nutiliti", "/home/user/c/nutiliti").as_deref(), Some("🏠"));
        assert_eq!(icon_of(c, Source::Zoxide, "sesh", "/home/user/c/sesh"), None);
        let c = "[[wildcard]]\npattern = \"*\"\nicon = \"🏠\"";
        assert_eq!(icon_of(c, Source::Zellij, "x", ""), None, "no path, no wildcard");
    }

    #[test]
    fn icon_session_beats_wildcard() {
        let c = "[[session]]\nname = \"sesh\"\npath = \"~/c/sesh\"\nicon = \"📔\"\n[[wildcard]]\npattern = \"~/c/*\"\nicon = \"🏠\"";
        assert_eq!(icon_of(c, Source::Zellij, "sesh", "/home/user/c/sesh").as_deref(), Some("📔"));
        assert_eq!(icon_of(c, Source::Zoxide, "other", "/home/user/c/other").as_deref(), Some("🏠"));
    }

    #[test]
    fn icon_session_without_icon_falls_through_and_empty_is_unset() {
        let c = "[[session]]\nname = \"sesh\"\npath = \"~/c/sesh\"\n[[wildcard]]\npattern = \"~/c/*\"\nicon = \"🏠\"";
        assert_eq!(icon_of(c, Source::Zellij, "sesh", "/home/user/c/sesh").as_deref(), Some("🏠"));
        let c = "[[session]]\nname = \"sesh\"\npath = \"~/c/sesh\"\nicon = \"\"";
        assert_eq!(icon_of(c, Source::Zellij, "sesh", "/home/user/c/sesh"), None);
    }

    #[test]
    fn icon_first_wildcard_match_wins_even_without_icon() {
        let c = "[[wildcard]]\npattern = \"~/c/*\"\nicon = \"🏠\"\n[[wildcard]]\npattern = \"~/c/nu*\"\nicon = \"📓\"";
        assert_eq!(icon_of(c, Source::Zoxide, "nutiliti", "/home/user/c/nutiliti").as_deref(), Some("🏠"));
        let c = "[[wildcard]]\npattern = \"~/c/*\"\nstartup_command = \"nvim\"\n[[wildcard]]\npattern = \"~/c/nu*\"\nicon = \"📓\"";
        assert_eq!(icon_of(c, Source::Zoxide, "nutiliti", "/home/user/c/nutiliti"), None);
    }

    #[test]
    fn icon_without_the_worktree_step() {
        // TestIconResolver_Worktree minus [[worktree]]: its 🌳 rows fall to the wildcard.
        let c = "[[session]]\nname = \"nutiliti\"\npath = \"~/c/nu\"\nicon = \"🏠\"\n[[wildcard]]\npattern = \"~/c/**\"\nicon = \"🚀\"";
        assert_eq!(icon_of(c, Source::Zellij, "nu", "/home/user/c/nu").as_deref(), Some("🏠"));
        assert_eq!(icon_of(c, Source::Zoxide, "nu/wiki", "/home/user/c/nu/wiki").as_deref(), Some("🚀"));
        assert_eq!(icon_of(c, Source::Zellij, "nu/w/123", "/home/user/c/nu/w/123").as_deref(), Some("🚀"));
    }

    #[test]
    fn icon_first_block_wins_among_duplicates() {
        let c = "[[session]]\nname = \"a\"\nicon = \"1\"\n[[session]]\nname = \"a\"\nicon = \"2\"\n\
                 [[session]]\nname = \"p\"\npath = \"/p\"\nicon = \"3\"\n[[session]]\nname = \"q\"\npath = \"/p/\"\nicon = \"4\"";
        assert_eq!(icon_of(c, Source::Config, "a", "").as_deref(), Some("1"));
        assert_eq!(icon_of(c, Source::Zoxide, "/p", "/p").as_deref(), Some("3"));
    }

    // lister/config_wildcard_test.go

    #[test]
    fn find_config_wildcard_like_sesh() {
        let c = cfg(r#"
[[wildcard]]
pattern = "~/projects/*"
startup_command = "nvim"
[[wildcard]]
pattern = "~/work/*"
startup_command = "make dev"
preview_command = "ls -la"
[[wildcard]]
pattern = "~/deep/**"
startup_command = "deep-cmd"
"#);
        let find = |p: &str| find_wildcard(&c, p, "/Users/test", &no_env);
        let wc = find("/Users/test/projects/myapp").unwrap();
        assert_eq!((wc.startup_command.as_str(), wc.pattern.as_str()), ("nvim", "~/projects/*"));
        assert!(find("/Users/test/other/myapp").is_none());
        let wc = find("/Users/test/work/project").unwrap();
        assert_eq!((wc.startup_command.as_str(), wc.preview_command.as_str()), ("make dev", "ls -la"));
        assert!(find("/Users/test/projects/foo/bar").is_none(), "single-level glob");
        assert_eq!(find("/Users/test/deep/foo/bar/baz").map(|w| w.startup_command.as_str()), Some("deep-cmd"));
        assert!(find("/Users/test/other/foo").is_none());
        assert!(find("/Users/test/deep").is_none(), "not the prefix itself");
        assert!(find("/Users/test/deep/").is_none(), "not the prefix with a trailing slash");
        assert_eq!(find("~/projects/x").map(|w| w.pattern.as_str()), Some("~/projects/*"), "the path is expanded");
    }

    #[test]
    fn find_wildcard_expands_env_and_takes_the_first_match() {
        let c = cfg("[[wildcard]]\npattern = \"$WORK/*\"\nicon = \"1\"\n[[wildcard]]\npattern = \"/opt/w/a\"\nicon = \"2\"");
        let env = |k: &str| (k == "WORK").then(|| "/opt/w".to_string());
        assert_eq!(find_wildcard(&c, "/opt/w/a", "/h", &env).map(|w| w.icon.as_str()), Some("1"));
        assert!(find_wildcard(&c, "/opt/w/a", "/h", &no_env).is_some_and(|w| w.icon == "2"));
        assert!(find_wildcard(&Config::default(), "/x", "/h", &no_env).is_none());
    }

    #[test]
    fn wildcard_double_star_and_cleaned_paths() {
        let m = wildcard_matches;
        assert!(m("/u/deep/**", "/u/deep/a/b/c") && m("/u/deep/**", "/u/deep/a"));
        assert!(!m("/u/deep/**", "/u/deep") && !m("/u/deep/**", "/u/deep/") && !m("/u/deep/**", "/u/deep//"));
        assert!(!m("/u/deep/**", "/u/deeper/a"));
        assert!(m("/u/deep/**", "/u/deep/./x") && !m("/u/deep/**", "/u/deep/x/.."));
        assert!(m("/u/*/**", "/u/*/x") && !m("/u/*/**", "/u/a/x"), "the prefix of /** is literal");
        assert!(m("/**", "/a") && !m("/**", "/"));
        assert!(m("/u/c/*", "/u/c/x/") && m("/u/c/*", "/u/x/../c/y") && !m("/u/c/*", "/u/c/x/y"));
        assert!(!m("/u/[", "/u/["), "a malformed pattern matches nothing");
    }

    #[test]
    fn path_match_go_table() {
        // Go path/match_test.go; the ErrBadPattern rows are the false ones from "[]a]" on.
        let cases = [
            ("abc", "abc", true),
            ("*", "abc", true),
            ("*c", "abc", true),
            ("a*", "a", true),
            ("a*", "abc", true),
            ("a*", "ab/c", false),
            ("a*/b", "abc/b", true),
            ("a*/b", "a/c/b", false),
            ("a*b*c*d*e*/f", "axbxcxdxe/f", true),
            ("a*b*c*d*e*/f", "axbxcxdxexxx/f", true),
            ("a*b*c*d*e*/f", "axbxcxdxe/xxx/f", false),
            ("a*b*c*d*e*/f", "axbxcxdxexxx/fff", false),
            ("a*b?c*x", "abxbbxdbxebxczzx", true),
            ("a*b?c*x", "abxbbxdbxebxczzy", false),
            ("ab[c]", "abc", true),
            ("ab[b-d]", "abc", true),
            ("ab[e-g]", "abc", false),
            ("ab[^c]", "abc", false),
            ("ab[^b-d]", "abc", false),
            ("ab[^e-g]", "abc", true),
            ("a\\*b", "a*b", true),
            ("a\\*b", "ab", false),
            ("a?b", "a☺b", true),
            ("a[^a]b", "a☺b", true),
            ("a???b", "a☺b", false),
            ("a[^a][^a][^a]b", "a☺b", false),
            ("[a-ζ]*", "α", true),
            ("*[a-ζ]", "A", false),
            ("a?b", "a/b", false),
            ("a*b", "a/b", false),
            ("[\\]a]", "]", true),
            ("[\\-]", "-", true),
            ("[x\\-]", "x", true),
            ("[x\\-]", "-", true),
            ("[x\\-]", "z", false),
            ("[\\-x]", "x", true),
            ("[\\-x]", "-", true),
            ("[\\-x]", "a", false),
            ("[]a]", "]", false),
            ("[-]", "-", false),
            ("[x-]", "x", false),
            ("[x-]", "-", false),
            ("[x-]", "z", false),
            ("[-x]", "x", false),
            ("[-x]", "-", false),
            ("[-x]", "a", false),
            ("\\", "a", false),
            ("[a-b-c]", "a", false),
            ("[", "a", false),
            ("[^", "a", false),
            ("[^bc", "a", false),
            ("a[", "a", false),
            ("a[", "ab", false),
            ("a[", "x", false),
            ("a/b[", "x", false),
            ("*x", "xxx", true),
        ];
        for (pattern, name, want) in cases {
            assert_eq!(path_match(pattern.as_bytes(), name.as_bytes()), want, "{pattern:?} {name:?}");
        }
    }

    #[test]
    fn path_match_edge_cases_checked_against_go() {
        // `*` skips bytes, so `?` and classes can match the pieces of a cut ☺ (U+FFFD).
        let cases = [
            ("*??", "☺", true),
            ("*???", "☺", false),
            ("*[^a][^a]", "☺", true),
            ("*[^a]?", "é", false),
            ("*[\u{FFF0}-\u{FFFF}]", "☺", true),
            ("[^☺]", "☺", false),
            ("\\☺", "☺", true),
            ("*\\☺", "x☺", true),
            ("*?", "/", false),
            ("*", "", true),
            ("", "", true),
            ("", "a", false),
            ("**", "a/b", false),
            ("a**b", "axxb", true),
            ("[*]", "*", true),
            ("a[*", "a*", false),
            ("*[", "a", false),
            ("x*[", "x", false),
            ("a\\", "a", false),
            ("[a\\]", "a", false),
            ("/a/[!b]", "/a/c", false),
            ("/a/[!b]", "/a/!", true),
        ];
        for (pattern, name, want) in cases {
            assert_eq!(path_match(pattern.as_bytes(), name.as_bytes()), want, "{pattern:?} {name:?}");
        }
    }

    #[test]
    fn clean_like_go() {
        // From Go path/path_test.go.
        for (path, want) in [
            ("", "."),
            ("abc/", "abc"),
            ("../../", "../.."),
            ("//abc//", "/abc"),
            ("abc/./def", "abc/def"),
            ("/./abc/def", "/abc/def"),
            ("abc/def/../..", "."),
            ("/abc/def/../..", "/"),
            ("abc/def/../../..", ".."),
            ("/abc/def/../../..", "/"),
            ("abc/def/../../../ghi/jkl/../../../mno", "../../mno"),
            ("abc/./../def", "def"),
            ("/../x", "/x"),
        ] {
            assert_eq!(clean(path), want, "{path}");
        }
    }
}
