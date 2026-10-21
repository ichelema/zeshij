//! The picker list: port of sesh `lister/` (memorie/reference/sesh-liste-ui.md §3–§4) over live
//! and EXITED Zellij sessions, `[[session]]` entries of sesh.toml and zoxide directories.
//! Deviations from sesh are listed in architettura.md §12 and decisioni.md D11.

use crate::config::{Config, Sources, WildcardConfig};
use crate::paths::Env;
use regex::Regex;
use std::collections::HashMap;

/// Where an entry comes from. `Zellij` and `Dead` form one source for `sort_order`
/// (`"zellij"` or `"tmux"`), live sessions first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Zellij,
    Dead,
    Config,
    Zoxide,
}

impl Source {
    /// Prefix of [`Entry::key`].
    pub fn tag(self) -> &'static str {
        match self {
            Source::Zellij => "zellij",
            Source::Dead => "dead",
            Source::Config => "config",
            Source::Zoxide => "zoxide",
        }
    }
}

/// A live Zellij session (from `SessionInfo`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SessionData {
    pub name: String,
    /// The session this plugin instance runs in.
    pub is_current: bool,
    /// Tab names, in tab order.
    pub tabs: Vec<String>,
    /// Seconds since the session was created (`SessionInfo.creation_time`, an age).
    pub age_secs: u64,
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
    /// Shown and matched: the session name, the `[[session]]` name, or the zoxide path with the
    /// home shortened to `~` (`paths::shorten_home`).
    pub name: String,
    /// Absolute path when known: expanded `[[session]].path` (None when empty), zoxide path,
    /// `ListInput::paths` for live and EXITED sessions.
    pub path: Option<String>,
    /// zoxide score; 0 for the other sources.
    pub score: f64,
    /// `[[session]].alias` of a config entry, or of the `[[session]]` whose Zellij name
    /// (`naming::zellij_session_name`) equals a live or EXITED session's name.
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
    /// Session names left with zesh, most recent first (`history.rs`).
    pub history: &'a [String],
    /// Session name → working directory of the sessions zesh created (`history::load_paths`):
    /// the only path a live or EXITED session can have (Zellij does not expose one).
    pub paths: &'a HashMap<String, String>,
    pub hide_attached: bool,
    pub hide_duplicates: bool,
    /// Arguments of `naming::zellij_session_name`, to compare `[[session]]` names with
    /// Zellij session names.
    pub separator: &'a str,
    pub name_budget: usize,
}

/// sesh `zoxide.ListResults` + `parseResult` (`zoxide/list.go`): one entry per non-empty
/// trimmed line; a leading number followed by a space is the score, otherwise score 0 and the
/// whole line is the path.
pub fn parse_zoxide(stdout: &str) -> Vec<ZoxideItem> {
    let _ = stdout;
    todo!("A2")
}

/// sesh `Lister.List` (`lister/list.go:46-157`, sesh-liste-ui.md §3.4), adapted:
///
/// 1. Entries per enabled source. Zellij: live sessions ordered current first, then by
///    position in `history`, then by age ascending; EXITED sessions after them, by age
///    ascending. Config: `[[session]]` in file order, skipping empty names and repeated names
///    (first wins). Zoxide: list order.
/// 2. Groups (sesh `groupSources`, `lister/srcs.go:24-68`): `config.sort_groups()`, names
///    compared case-insensitively, `"tmux"` and `"zellij"` = the Zellij source, sesh-only
///    sources (`tmuxinator`, `tmux-pane`) and unknown names ignored, enabled sources not named
///    appended as their own groups in the default order zellij, config, zoxide. No groups
///    configured = one group per source in that order. Groups with two or more sources are
///    stable-sorted by score descending (own score, else the zoxide score of the same path,
///    else 0; `lister/list.go:163-200`).
/// 3. Blacklist on the name (`config::is_blacklisted`).
/// 4. `hide_attached`: drop the current live session (before dedup, as sesh).
/// 5. `hide_duplicates` (`lister/dedup.go`): level 0 Zellij and EXITED never dropped; level 1
///    config dropped when a kept level-0 entry has its Zellij name (`[[session]] name = "a/b"`
///    vs live `a∕b`); level 2 zoxide dropped when a kept level-0 or config entry has the same
///    path. Empty keys never match. Order preserved.
/// 6. `alias`, `alias_auto_connect`, `icon` filled in.
pub fn build_entries(input: &ListInput) -> Vec<Entry> {
    let _ = input;
    todo!("A2")
}

/// sesh wildcard match (`lister/config_wildcard.go:63-77`) for a pattern already expanded with
/// `paths::expand_path`: a trailing `/**` matches any path strictly below the prefix; anything
/// else is Go `path.Match` (`*`, `?`, `[...]`, `\` escapes; `*` never crosses `/`).
pub fn wildcard_matches(pattern: &str, path: &str) -> bool {
    let _ = (pattern, path);
    todo!("A2")
}

/// First `[[wildcard]]` whose expanded pattern matches `path` (sesh `FindConfigWildcard`).
pub fn find_wildcard<'a>(cfg: &'a Config, path: &str, home: &str, env: Env) -> Option<&'a WildcardConfig> {
    let _ = (cfg, path, home, env);
    todo!("A2")
}

/// Custom icon of an entry, sesh `IconResolver` (`lister/icon.go:28-94`, sesh-liste-ui.md §4.3)
/// without the worktree step: `[[session]]` by name (for live sessions: by Zellij name), then
/// `[[session]]` by expanded path, then the first matching `[[wildcard]]`. When an entry with
/// an empty icon stops the search follows `lister/icon.go` exactly (the first matching
/// wildcard wins even without an icon). An empty icon = `None` (source glyph).
pub fn resolve_icon(input: &ListInput, entry: &Entry) -> Option<String> {
    let _ = (input, entry);
    todo!("A2")
}
