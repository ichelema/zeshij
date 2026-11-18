//! sesh.toml model (sesh `model/config.go`), loading rules (sesh `configurator/`) and the
//! plugin's own KDL options. Keys zeshij does not support are ignored (decisioni.md D13).

use crate::paths::{self, Env};
use crate::sources::Source;
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

pub const DEFAULT_ALIAS_AUTO_CONNECT_DELAY: &str = "150ms";
pub const DEFAULT_ALIAS_FILTER_PREFIX: &str = "/";
/// U+2215 DIVISION SLASH: looks like `/`, which Zellij forbids in session names (D10).
pub const DEFAULT_SESSION_SEPARATOR: &str = "\u{2215}";
/// Exit code of [`read_file_argv`] when the file does not exist.
pub const MISSING_FILE_EXIT: i32 = 3;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(rename = "import")]
    pub import_paths: Vec<String>,
    pub default_session: DefaultSessionConfig,
    pub blacklist: Vec<String>,
    #[serde(rename = "session")]
    pub sessions: Vec<SessionConfig>,
    /// Raw `sort_order`: source names or nested lists of them, see [`Config::sort_groups`].
    pub sort_order: Vec<toml::Value>,
    #[serde(rename = "window")]
    pub windows: Vec<WindowConfig>,
    #[serde(rename = "wildcard")]
    pub wildcards: Vec<WildcardConfig>,
    pub dir_length: i64,
    #[serde(rename = "name_substitution")]
    pub name_substitutions: Vec<NameSubstitution>,
    pub git_namer_use_worktree_root: bool,
    pub git_dir_length: i64,
    pub separator_aware: bool,
    pub frecency: FrecencyConfig,
    pub tui: TuiConfig,
    pub icons: BTreeMap<String, SourceIcon>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct DefaultSessionConfig {
    pub startup_command: String,
    pub preview_command: String,
    pub windows: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SessionConfig {
    pub name: String,
    pub path: String,
    pub startup_command: String,
    pub preview_command: String,
    pub windows: Vec<String>,
    pub disable_startup_command: bool,
    pub alias: String,
    pub alias_auto_connect: bool,
    pub icon: String,
    /// Zellij layout (name in the layout dir or path) the session is created from (D21).
    pub layout: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct WindowConfig {
    pub name: String,
    pub startup_script: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct WildcardConfig {
    pub pattern: String,
    pub startup_command: String,
    pub disable_startup_command: bool,
    pub preview_command: String,
    pub windows: Vec<String>,
    pub icon: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct NameSubstitution {
    pub find: String,
    pub replace: String,
    pub regex: bool,
}

/// Commands of the frecency backend; empty = the zoxide default. They run without a shell,
/// split like sesh `PrepareCmd` ([`paths::prepare_cmd`]).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct FrecencyConfig {
    pub list_command: String,
    pub query_command: String,
    pub add_command: String,
    pub remove_command: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TuiConfig {
    pub show_icons: bool,
    pub show_windows: bool,
    pub prompt: String,
    pub placeholder: String,
    pub alias_auto_connect_delay: String,
    /// `None` = key absent (default `/`), `Some("")` = alias mode disabled.
    pub alias_filter_prefix: Option<String>,
    pub preview: bool,
    pub preview_width: i64,
    pub preview_min_width: i64,
    pub preview_border: String,
    pub group_separator: bool,
    /// Size of the floating picker pane: cells (`130`) or a percentage (`"80%"`), see
    /// [`TuiConfig::pane_size`]; absent = Zellij's default (D32, D33).
    pub width: Option<toml::Value>,
    pub height: Option<toml::Value>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SourceIcon {
    pub icon: String,
    pub color: String,
}

/// Icon and ANSI SGR color code (30–37, 90–97) of a source.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub icon: String,
    pub color: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Glyphs {
    pub zellij: Glyph,
    pub dead: Glyph,
    pub config: Glyph,
    pub zoxide: Glyph,
    pub layout: Glyph,
}

impl Default for Glyphs {
    fn default() -> Self {
        let g = |icon: &str, color| Glyph { icon: icon.to_string(), color };
        Glyphs {
            zellij: g("\u{EBC8}", 34),
            dead: g("\u{EBC8}", 90),
            config: g("\u{E615}", 90),
            zoxide: g("\u{F114}", 36),
            layout: g("\u{EBEB}", 33),
        }
    }
}

impl Glyphs {
    pub fn get(&self, src: Source) -> &Glyph {
        match src {
            Source::Zellij => &self.zellij,
            Source::Dead => &self.dead,
            Source::Config => &self.config,
            Source::Zoxide => &self.zoxide,
            Source::Layout => &self.layout,
        }
    }
}

impl Config {
    /// sesh `SortOrder.SortGroups`: unusable entries are dropped, never the sessions.
    pub fn sort_groups(&self) -> Vec<Vec<String>> {
        self.sort_order
            .iter()
            .filter_map(|v| match v {
                toml::Value::String(s) => Some(vec![s.clone()]),
                toml::Value::Array(a) => {
                    let g: Vec<String> =
                        a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                    (!g.is_empty()).then_some(g)
                }
                _ => None,
            })
            .collect()
    }

    /// Absolute paths of the `import` entries: env and `~` expanded like sesh, relative paths
    /// resolved against the folder of the config file (sesh uses its own cwd).
    pub fn resolved_imports(&self, config_path: &str, home: &str, env: Env) -> Vec<String> {
        let dir = paths::parent_dir(config_path);
        self.import_paths
            .iter()
            .map(|p| paths::join(dir, &paths::expand_path(p, home, env)))
            .collect()
    }

    /// sesh `resolveImports`: only sessions, windows and wildcards are taken from an import.
    pub fn merge_import(&mut self, imported: Config) {
        self.sessions.extend(imported.sessions);
        self.windows.extend(imported.windows);
        self.wildcards.extend(imported.wildcards);
    }

    /// sesh `applyDefaults` followed by its validations.
    pub fn finalize(&mut self) -> Result<(), String> {
        self.apply_defaults();
        self.validate()?;
        // sesh keys sessions and windows by name in maps (`lister/config.go`, `startup.go`):
        // a block without a name is skipped and, for a repeated name, the last block wins. Here
        // the last block takes the place of the first, so every lookup sees the same block.
        self.sessions.retain(|s| !s.name.is_empty());
        self.sessions = last_wins(std::mem::take(&mut self.sessions), |s| s.name.clone());
        self.windows = last_wins(std::mem::take(&mut self.windows), |w| w.name.clone());
        Ok(())
    }

    /// The config used when zeshij.toml is absent or invalid.
    pub fn fallback() -> Config {
        let mut c = Config::default();
        c.apply_defaults();
        c
    }

    fn apply_defaults(&mut self) {
        self.dir_length = self.dir_length.max(1);
        self.git_dir_length = self.git_dir_length.max(1);
        let t = &mut self.tui;
        if t.prompt.is_empty() {
            t.prompt = "> ".into();
        }
        if t.placeholder.is_empty() {
            t.placeholder = "Filter Sessions...".into();
        }
        if t.alias_auto_connect_delay.is_empty() {
            t.alias_auto_connect_delay = DEFAULT_ALIAS_AUTO_CONNECT_DELAY.into();
        }
        if t.alias_filter_prefix.is_none() {
            t.alias_filter_prefix = Some(DEFAULT_ALIAS_FILTER_PREFIX.into());
        }
    }

    fn validate(&self) -> Result<(), String> {
        let delay = &self.tui.alias_auto_connect_delay;
        if parse_duration(delay).is_none() {
            return Err(format!("invalid alias_auto_connect_delay {delay:?}"));
        }
        if let Some(p) = self.tui.alias_filter_prefix.as_deref().filter(|p| !p.is_empty()) {
            if p.chars().count() > 1 {
                return Err(format!("invalid alias_filter_prefix {p:?}: must be a single character"));
            }
            if p.trim().is_empty() {
                return Err(format!("invalid alias_filter_prefix {p:?}: must not be whitespace"));
            }
        }
        self.tui.pane_size()?;
        if let Some(s) = self
            .sessions
            .iter()
            .find(|s| !s.startup_command.is_empty() && s.disable_startup_command)
        {
            return Err(format!(
                "session {:?}: startup_command and disable_startup_command are mutually exclusive",
                s.name
            ));
        }
        let mut seen: HashMap<String, &str> = HashMap::new();
        for s in self.sessions.iter().filter(|s| !s.alias.is_empty()) {
            if let Some(owner) = seen.insert(s.alias.to_lowercase(), &s.name) {
                return Err(format!(
                    "duplicate alias {:?} used by both {owner:?} and {:?}",
                    s.alias, s.name
                ));
            }
        }
        for (i, rule) in self.name_substitutions.iter().enumerate() {
            if rule.find.is_empty() {
                return Err(format!("name_substitution rule {} has an empty find", i + 1));
            }
            if rule.regex {
                Regex::new(&rule.find).map_err(|e| {
                    format!("invalid name_substitution regex {:?}: {e}", rule.find)
                })?;
            }
        }
        self.glyphs().map(|_| ())
    }

    /// sesh `icon.SourceGlyphs`: defaults plus `[icons]` overrides. `tmux` and `zellij` both
    /// name live Zellij sessions (`zellij` wins: it sorts after `tmux`); sesh-only sources are
    /// accepted and unused, so an existing sesh.toml keeps loading.
    pub fn glyphs(&self) -> Result<Glyphs, String> {
        let mut g = Glyphs::default();
        let mut errs = Vec::new();
        for (src, o) in &self.icons {
            let slot = match src.as_str() {
                "tmux" | "zellij" => Some(&mut g.zellij),
                "dead" => Some(&mut g.dead),
                "config" => Some(&mut g.config),
                "zoxide" => Some(&mut g.zoxide),
                // sesh's tmuxinator projects are Zellij layouts here (D21); `layout` wins.
                "tmuxinator" if self.icons.contains_key("layout") => None,
                "layout" | "tmuxinator" => Some(&mut g.layout),
                "tmux-pane" => None,
                _ => {
                    errs.push(format!(
                        "icons: unknown source {src:?} (use zellij, tmux, config, layout, tmuxinator, zoxide, or dead)"
                    ));
                    continue;
                }
            };
            let color = match o.color.as_str() {
                "" => None,
                c => match color_code(c) {
                    Some(code) => Some(code),
                    None => {
                        errs.push(format!(
                            "icons.{src}.color: unknown color {c:?} (use black, red, green, \
                             yellow, blue, magenta, cyan, white, or a bright-* variant)"
                        ));
                        continue;
                    }
                },
            };
            if let Some(slot) = slot {
                if let Some(code) = color {
                    slot.color = code;
                }
                if !o.icon.is_empty() {
                    slot.icon = o.icon.clone();
                }
            }
        }
        if errs.is_empty() { Ok(g) } else { Err(errs.join("; ")) }
    }

    /// `[[session]]` with this exact name.
    pub fn find_session(&self, name: &str) -> Option<(usize, &SessionConfig)> {
        self.sessions.iter().enumerate().find(|(_, s)| s.name == name)
    }
}

impl TuiConfig {
    /// sesh `previewWidth`: percent of the pane, default 60, bounded to 10..=90.
    pub fn preview_width_pct(&self) -> usize {
        if self.preview_width <= 0 { 60 } else { self.preview_width.clamp(10, 90) as usize }
    }

    /// sesh `previewMinWidth`: narrowest pane that still gets a preview, default 100.
    pub fn preview_min_cols(&self) -> usize {
        if self.preview_min_width <= 0 { 100 } else { self.preview_min_width as usize }
    }

    /// `(width, height)` of the floating picker pane in Zellij's syntax (`"130"` cells, `"80%"`);
    /// `None` keeps Zellij's default.
    pub fn pane_size(&self) -> Result<(Option<String>, Option<String>), String> {
        Ok((zellij_size("width", &self.width)?, zellij_size("height", &self.height)?))
    }

    /// sesh `previewBorder`: `none`, `line`, `thick` or `double`; anything else is `line`.
    pub fn preview_border_kind(&self) -> &str {
        match self.preview_border.as_str() {
            b @ ("none" | "line" | "thick" | "double") => b,
            _ => "line",
        }
    }

    /// Sigil of the alias filter mode; `None` when disabled.
    pub fn alias_prefix(&self) -> Option<char> {
        self.alias_filter_prefix.as_deref().and_then(|p| p.chars().next())
    }

    /// Validated by [`Config::finalize`]; the fallback only covers an unfinalized config.
    pub fn auto_connect_delay_secs(&self) -> f64 {
        parse_duration(&self.alias_auto_connect_delay).unwrap_or(0.15)
    }
}

/// Parses sesh.toml text. Unknown keys are ignored; wrong types are errors.
pub fn parse(text: &str) -> Result<Config, String> {
    toml::from_str(text).map_err(|e| e.to_string().trim_end().to_string())
}

/// One item per key: a later item replaces the earlier one in its place.
fn last_wins<T>(items: Vec<T>, key: impl Fn(&T) -> String) -> Vec<T> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    for item in items {
        match at.get(&key(&item)) {
            Some(&i) => out[i] = item,
            None => {
                at.insert(key(&item), out.len());
                out.push(item);
            }
        }
    }
    out
}

/// Merges the imports (in `import` order, already read: `(path, Ok(text) | Err(reason))`),
/// then applies defaults and validation. A broken import is skipped with a message; an invalid
/// result is replaced by [`Config::fallback`] with a message (sesh would refuse to run).
pub fn assemble(mut main: Config, imports: Vec<(String, Result<String, String>)>) -> (Config, Vec<String>) {
    let mut errors = Vec::new();
    for (path, read) in imports {
        match read.and_then(|text| parse(&text)) {
            Ok(imported) => main.merge_import(imported),
            Err(e) => errors.push(format!("couldn't load import file {path}: {e}")),
        }
    }
    match main.finalize() {
        Ok(()) => (main, errors),
        Err(e) => {
            errors.push(format!("invalid config: {e}"));
            (Config::fallback(), errors)
        }
    }
}

/// A positive integer of cells, or `"N%"` with N in 1..=100: what `PercentOrFixed` accepts.
fn zellij_size(key: &str, value: &Option<toml::Value>) -> Result<Option<String>, String> {
    let percent = |s: &str| s.strip_suffix('%').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=100).contains(&n));
    match value {
        None => Ok(None),
        Some(toml::Value::Integer(n)) if *n > 0 => Ok(Some(n.to_string())),
        Some(toml::Value::String(s)) if percent(s) => Ok(Some(s.clone())),
        Some(v) => Err(format!("invalid [tui] {key} {v}: use a number of cells or a percentage like \"80%\"")),
    }
}

/// argv that prints a file of the host (the plugin cannot read it through WASI);
/// exits with [`MISSING_FILE_EXIT`] when the file does not exist.
pub fn read_file_argv(path: &str) -> Vec<String> {
    ["sh", "-c", r#"[ -e "$1" ] || exit 3; exec cat -- "$1""#, "sh", path]
        .map(String::from)
        .to_vec()
}

/// sesh `ansi.ColorCode`: color name → SGR foreground code.
pub fn color_code(name: &str) -> Option<u8> {
    Some(match name.trim().to_lowercase().as_str() {
        "black" => 30,
        "red" => 31,
        "green" => 32,
        "yellow" => 33,
        "blue" => 34,
        "magenta" => 35,
        "cyan" => 36,
        "white" => 37,
        "bright-black" | "gray" | "grey" => 90,
        "bright-red" => 91,
        "bright-green" => 92,
        "bright-yellow" => 93,
        "bright-blue" => 94,
        "bright-magenta" => 95,
        "bright-cyan" => 96,
        "bright-white" => 97,
        _ => return None,
    })
}

/// sesh `compileBlacklist`: invalid patterns are skipped silently, as in sesh.
pub fn compile_blacklist(patterns: &[String]) -> Vec<Regex> {
    patterns.iter().filter_map(|p| Regex::new(p).ok()).collect()
}

/// sesh `isBlacklisted`. sesh sees tmux names, which keep `/`: a Zellij name is also tried with
/// `separator` back to `/`, so `^work/scratch$` hides the live `work∕scratch` too.
pub fn is_blacklisted(blacklist: &[Regex], name: &str, separator: &str) -> bool {
    let slashed = name.replace(separator, "/");
    blacklist.iter().any(|re| re.is_match(name) || re.is_match(&slashed))
}

/// Go `time.ParseDuration`, in seconds (`150ms`, `1.5s`, `1m30s`, `0`).
pub fn parse_duration(s: &str) -> Option<f64> {
    let (neg, mut rest) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if rest == "0" {
        return Some(0.0);
    }
    if rest.is_empty() {
        return None;
    }
    let mut total = 0.0;
    while !rest.is_empty() {
        let n = rest.bytes().take_while(|c| c.is_ascii_digit() || *c == b'.').count();
        let num = &rest[..n];
        if !num.bytes().any(|c| c.is_ascii_digit()) || num.matches('.').count() > 1 {
            return None;
        }
        let value: f64 = num.parse().ok()?;
        rest = &rest[n..];
        let u = rest.find(|c: char| c == '.' || c.is_ascii_digit()).unwrap_or(rest.len());
        let scale = match &rest[..u] {
            "ns" => 1e-9,
            "us" | "µs" | "μs" => 1e-6,
            "ms" => 1e-3,
            "s" => 1.0,
            "m" => 60.0,
            "h" => 3600.0,
            _ => return None,
        };
        total += value * scale;
        rest = &rest[u..];
    }
    Some(if neg { -total } else { total })
}

/// Tab bar and status bar template of generated layouts (architettura.md §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Template {
    #[default]
    Default,
    Compact,
    None,
}

/// Sources shown in the picker (sesh `-t -c -z`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sources {
    pub zellij: bool,
    pub config: bool,
    pub layout: bool,
    pub zoxide: bool,
}

impl Sources {
    pub const NONE: Sources = Sources { zellij: false, config: false, layout: false, zoxide: false };
}

impl Default for Sources {
    fn default() -> Self {
        Sources { zellij: true, config: true, layout: true, zoxide: true }
    }
}

/// Options from the plugin's KDL configuration block (architettura.md §6.2).
#[derive(Debug, Clone, PartialEq)]
pub struct PluginOptions {
    pub config: Option<String>,
    pub sources: Sources,
    pub hide_attached: bool,
    pub hide_duplicates: bool,
    /// `None` = `[tui] show_icons`.
    pub icons: Option<bool>,
    /// `None` = `[tui] preview`.
    pub preview: Option<bool>,
    pub query: String,
    pub session_separator: String,
    pub template: Template,
    /// Invalid values, shown in the picker; the default is used instead.
    pub warnings: Vec<String>,
}

impl Default for PluginOptions {
    fn default() -> Self {
        PluginOptions {
            config: None,
            sources: Sources::default(),
            hide_attached: false,
            hide_duplicates: false,
            icons: None,
            preview: None,
            query: String::new(),
            session_separator: DEFAULT_SESSION_SEPARATOR.into(),
            template: Template::Default,
            warnings: Vec::new(),
        }
    }
}

impl PluginOptions {
    /// Unknown keys are ignored: Zellij hands over the whole configuration block.
    pub fn from_map(map: &BTreeMap<String, String>) -> Self {
        let mut o = PluginOptions::default();
        let warn = |k: &str, v: &str, hint: &str| {
            format!("invalid value {v:?} for option {k} (use {hint})")
        };
        for (k, v) in map {
            let v = v.trim();
            let bool_of = match v {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            match k.as_str() {
                "config" => o.config = (!v.is_empty()).then(|| v.to_string()),
                "query" => o.query = v.to_string(),
                "hide_attached" | "hide_duplicates" | "icons" | "preview" => match bool_of {
                    Some(b) => match k.as_str() {
                        "hide_attached" => o.hide_attached = b,
                        "hide_duplicates" => o.hide_duplicates = b,
                        "icons" => o.icons = Some(b),
                        _ => o.preview = Some(b),
                    },
                    None => o.warnings.push(warn(k, v, "true or false")),
                },
                "sources" => {
                    let mut s = Sources::NONE;
                    let mut ok = true;
                    for name in v.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                        match name {
                            "zellij" | "tmux" => s.zellij = true,
                            "config" => s.config = true,
                            "layout" | "tmuxinator" => s.layout = true,
                            "zoxide" => s.zoxide = true,
                            _ => ok = false,
                        }
                    }
                    if ok && s != Sources::NONE {
                        o.sources = s;
                    } else {
                        o.warnings.push(warn(k, v, "a comma-separated list of zellij, config, layout, zoxide"));
                    }
                }
                "session_separator" => {
                    if v.is_empty() || v.contains('/') {
                        o.warnings.push(warn(k, v, "a non-empty string without '/'"));
                    } else {
                        o.session_separator = v.to_string();
                    }
                }
                "template" => match v {
                    "default" => o.template = Template::Default,
                    "compact" => o.template = Template::Compact,
                    "none" => o.template = Template::None,
                    _ => o.warnings.push(warn(k, v, "default, compact or none")),
                },
                _ => {}
            }
        }
        o
    }
}

/// Path of zeshij.toml and whether the user chose it (a chosen file must exist, as
/// `sesh --config`). Relative paths are taken from the home directory: the plugin has no useful
/// cwd. The default is sesh's path with zeshij's name, with no fallback to sesh/sesh.toml
/// (decisioni.md D30).
pub fn config_path(opts: &PluginOptions, home: &str, env: Env) -> (String, bool) {
    if let Some(p) = &opts.config {
        return (paths::join(home, &paths::expand_path(p, home, env)), true);
    }
    let base = env("XDG_CONFIG_HOME")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{home}/.config"));
    (format!("{base}/zeshij/zeshij.toml"), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_toml(text: &str) -> Result<Config, String> {
        let mut c = parse(text)?;
        c.finalize()?;
        Ok(c)
    }

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn defaults() {
        let c = from_toml("").unwrap();
        assert_eq!(c.tui.alias_auto_connect_delay, "150ms");
        assert_eq!(c.tui.alias_filter_prefix.as_deref(), Some("/"));
        assert_eq!(c.tui.prompt, "> ");
        assert_eq!(c.tui.placeholder, "Filter Sessions...");
        assert_eq!((c.dir_length, c.git_dir_length), (1, 1));
        assert!(!c.tui.group_separator, "opt-in");
        assert_eq!(c.tui.preview_width_pct(), 60);
        assert_eq!(c.tui.preview_min_cols(), 100);
        assert_eq!(c.tui.preview_border_kind(), "line");
        assert_eq!(c.tui.alias_prefix(), Some('/'));
        assert_eq!(c.tui.auto_connect_delay_secs(), 0.15);
        assert_eq!(c.tui.pane_size(), Ok((None, None)), "Zellij's default size");
    }

    #[test]
    fn picker_pane_size() {
        let size = |toml: &str| from_toml(toml).unwrap().tui.pane_size().unwrap();
        let s = |v: &str| Some(v.to_string());
        assert_eq!(size("[tui]\nwidth = 130\n"), (s("130"), None), "columns");
        assert_eq!(size("[tui]\nheight = \"80%\"\n"), (None, s("80%")), "percent");
        assert_eq!(size("[tui]\nwidth = \"100%\"\nheight = 1\n"), (s("100%"), s("1")));
        for bad in ["0", "-5", "\"0%\"", "\"150%\"", "\"130\"", "\"wide\"", "\"80 %\"", "80.5", "true"] {
            let e = from_toml(&format!("[tui]\nwidth = {bad}\n")).unwrap_err();
            assert!(e.contains("invalid [tui] width"), "{bad}: {e}");
        }
        let e = from_toml("[tui]\nheight = \"%\"\n").unwrap_err();
        assert!(e.contains("invalid [tui] height \"%\""), "{e}");
    }

    #[test]
    fn sesh_testdata_and_ignored_keys() {
        let c = from_toml(
            "strict_mode = true\ntmux_command = \"psmux\"\ncache = true\n\
             [default_session]\nstartup_command = \"echo test\"\ntmuxinator = \"x\"\n\
             [[session]]\nname = \"test-session\"\npath = \"/tmp/test\"\ntmuxinator = \"y\"\n\
             [[worktree]]\nrepo = \"a/b\"\n[browser]\napplication = \"x\"\n",
        )
        .unwrap();
        assert_eq!(c.default_session.startup_command, "echo test");
        assert_eq!(c.sessions.len(), 1);
        assert_eq!(c.sessions[0].name, "test-session");
        assert!(parse("[this is not valid toml").is_err());
        assert!(parse("dir_length = \"two\"").is_err());
    }

    #[test]
    fn alias_delay_and_prefix() {
        let c = from_toml("[tui]\nalias_auto_connect_delay = \"300ms\"\n").unwrap();
        assert_eq!(c.tui.alias_auto_connect_delay, "300ms");
        let e = from_toml("[tui]\nalias_auto_connect_delay = \"soon\"\n").unwrap_err();
        assert!(e.contains("invalid alias_auto_connect_delay"), "{e}");

        let c = from_toml("[tui]\nalias_filter_prefix = \"@\"\n").unwrap();
        assert_eq!(c.tui.alias_filter_prefix.as_deref(), Some("@"));
        let c = from_toml("[tui]\nalias_filter_prefix = \"\"\n").unwrap();
        assert_eq!(c.tui.alias_filter_prefix.as_deref(), Some(""), "empty survives defaults");
        assert_eq!(c.tui.alias_prefix(), None);
        let e = from_toml("[tui]\nalias_filter_prefix = \"//\"\n").unwrap_err();
        assert!(e.contains("must be a single character"), "{e}");
        let e = from_toml("[tui]\nalias_filter_prefix = \" \"\n").unwrap_err();
        assert!(e.contains("must not be whitespace"), "{e}");
    }

    #[test]
    fn sessions_aliases_icons() {
        let c = from_toml(
            r#"
[[session]]
name = "wallpaper"
path = "~/c/wallpaper"
alias = "wp"
alias_auto_connect = true
icon = "📓"
windows = ["git"]
startup_command = "nvim"
layout = "dev"

[[session]]
name = "dotfiles"
path = "~/.config"
alias = "dot"
"#,
        )
        .unwrap();
        assert_eq!(c.sessions[0].alias, "wp");
        assert!(c.sessions[0].alias_auto_connect);
        assert_eq!(c.sessions[0].icon, "📓");
        assert_eq!(c.sessions[0].windows, ["git"]);
        assert_eq!((c.sessions[0].layout.as_str(), c.sessions[1].layout.as_str()), ("dev", ""));
        assert!(!c.sessions[1].alias_auto_connect, "opt-in per session");
        assert_eq!(c.sessions[1].icon, "");
        assert_eq!(c.find_session("dotfiles").map(|(i, _)| i), Some(1));
        assert!(c.find_session("nope").is_none());
    }

    #[test]
    fn duplicate_and_overlapping_aliases() {
        let e = from_toml(
            "[[session]]\nname = \"wallpaper\"\nalias = \"wp\"\n\
             [[session]]\nname = \"wordpress\"\nalias = \"WP\"\n",
        )
        .unwrap_err();
        assert!(e.contains("duplicate alias") && e.contains("wordpress"), "{e}");
        let c = from_toml(
            "[[session]]\nname = \"wallpaper\"\nalias = \"wp\"\n\
             [[session]]\nname = \"work\"\nalias = \"w\"\n",
        )
        .unwrap();
        assert_eq!(c.sessions.len(), 2);
    }

    #[test]
    fn source_icons() {
        let c = from_toml(
            "[icons]\ntmux = { icon = \"T\", color = \"magenta\" }\n[icons.zoxide]\nicon = \"📁\"\n",
        )
        .unwrap();
        let g = c.glyphs().unwrap();
        assert_eq!(g.zellij, Glyph { icon: "T".into(), color: 35 });
        assert_eq!(g.zoxide, Glyph { icon: "📁".into(), color: 36 });
        assert_eq!(g.get(Source::Config), &Glyphs::default().config);

        let c = from_toml(
            "[icons]\ntmux = { icon = \"T\" }\nzellij = { icon = \"Z\" }\n\
             dead = { color = \"Red\" }\ntmuxinator = { icon = \"x\" }\n",
        )
        .unwrap();
        let g = c.glyphs().unwrap();
        assert_eq!(g.zellij.icon, "Z", "zellij wins over tmux");
        assert_eq!(g.dead, Glyph { icon: "\u{EBC8}".into(), color: 31 });
        assert_eq!(g.get(Source::Layout).icon, "x", "tmuxinator names the layout source");
        let g = from_toml("[icons]\nlayout = { icon = \"L\" }\ntmuxinator = { icon = \"x\" }\n").unwrap().glyphs().unwrap();
        assert_eq!(g.layout, Glyph { icon: "L".into(), color: 33 }, "layout wins over tmuxinator");

        let e = from_toml("[icons]\ntmux = { color = \"purple\" }\n").unwrap_err();
        assert!(e.contains(r#"icons.tmux.color: unknown color "purple""#), "{e}");
        let e = from_toml("[icons]\nzoxdie = { icon = \"Z\" }\n").unwrap_err();
        assert!(e.contains(r#"icons: unknown source "zoxdie""#), "{e}");
    }

    #[test]
    fn name_substitutions() {
        let ok = [
            "",
            "[[name_substitution]]\nfind = \"~/c/dotfiles/.config/\"\nreplace = \"\"\n",
            "[[name_substitution]]\nfind = '.*/workspace/(.*)'\nreplace = \"ws-$1\"\nregex = true\n",
            "[[name_substitution]]\nfind = \"(unterminated\"\nreplace = \"x\"\n",
        ];
        for t in ok {
            assert!(from_toml(t).is_ok(), "{t}");
        }
        let e = from_toml(
            "[[session]]\nname = \"a\"\nstartup_command = \"x\"\ndisable_startup_command = true\n",
        )
        .unwrap_err();
        assert!(e.contains("mutually exclusive"), "{e}");
        let e = from_toml("[[name_substitution]]\nfind = \"\"\nreplace = \"x\"\n").unwrap_err();
        assert!(e.contains("name_substitution rule 1 has an empty find"), "{e}");
        let e = from_toml("[[name_substitution]]\nfind = \"(unterminated\"\nregex = true\n")
            .unwrap_err();
        assert!(e.contains("invalid name_substitution regex"), "{e}");
    }

    #[test]
    fn sort_order() {
        let g = |t: &str| from_toml(t).unwrap().sort_groups();
        assert_eq!(g("sort_order = [\"tmux\", \"config\", \"zoxide\"]"), [vec!["tmux"], vec!["config"], vec!["zoxide"]]);
        assert_eq!(g("sort_order = [\"tmux\", [\"config\", \"zoxide\"]]"), [vec!["tmux"], vec!["config", "zoxide"]]);
        assert_eq!(g("strict_mode = true\nsort_order = [\"tmux\", [\"config\", \"zoxide\"]]"), [vec!["tmux"], vec!["config", "zoxide"]]);
        assert_eq!(g("sort_order = [\"tmux\", 7, [], [\"config\", 3]]"), [vec!["tmux"], vec!["config"]]);
        assert!(g("").is_empty());
    }

    #[test]
    fn wildcards_parse() {
        let c = from_toml(
            r#"
[[wildcard]]
pattern = "~/projects/*"
startup_command = "nvim"

[[wildcard]]
pattern = "~/work/*"
startup_command = "make dev"
preview_command = "ls -la"
disable_startup_command = true
icon = "🏠"
"#,
        )
        .unwrap();
        assert_eq!(c.wildcards.len(), 2);
        assert_eq!(c.wildcards[1].preview_command, "ls -la");
        assert!(c.wildcards[1].disable_startup_command);
        assert_eq!(c.wildcards[1].icon, "🏠");
        assert_eq!(c.wildcards[0].icon, "");
    }

    #[test]
    fn imports_resolve_and_merge() {
        let env = |k: &str| (k == "CFG").then(|| "/opt/cfg".to_string());
        let c = parse("import = [\"$CFG/a.toml\", \"~/b.toml\", \"c.toml\", \"/abs/d.toml\"]").unwrap();
        assert_eq!(
            c.resolved_imports("/home/u/.config/sesh/sesh.toml", "/home/u", &env),
            ["/opt/cfg/a.toml", "/home/u/b.toml", "/home/u/.config/sesh/c.toml", "/abs/d.toml"]
        );

        let main = parse("[[session]]\nname = \"main\"\n[[wildcard]]\npattern = \"~/p/*\"").unwrap();
        let (c, errors) = assemble(
            main,
            vec![
                ("/a.toml".into(), Ok("blacklist = [\"x\"]\n[[session]]\nname = \"a\"\n[[window]]\nname = \"w\"\n[[wildcard]]\npattern = \"~/i/*\"".into())),
                ("/missing.toml".into(), Err("No such file".into())),
                ("/bad.toml".into(), Ok("[[session".into())),
                ("/b.toml".into(), Ok("[[session]]\nname = \"b\"".into())),
            ],
        );
        let names: Vec<_> = c.sessions.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["main", "a", "b"]);
        assert_eq!(c.windows.len(), 1);
        assert_eq!(c.wildcards[1].pattern, "~/i/*");
        assert!(c.blacklist.is_empty(), "only sessions, windows and wildcards are imported");
        assert_eq!(errors.len(), 2);
        assert!(errors[0].contains("/missing.toml") && errors[1].contains("/bad.toml"));
    }

    #[test]
    fn invalid_config_falls_back() {
        let main = parse("[[session]]\nname = \"a\"\nalias = \"x\"").unwrap();
        let (c, errors) = assemble(main, vec![("/i.toml".into(), Ok("[[session]]\nname = \"b\"\nalias = \"X\"".into()))]);
        assert!(c.sessions.is_empty());
        assert_eq!(c.tui.prompt, "> ");
        assert!(errors[0].starts_with("invalid config: duplicate alias"), "{errors:?}");
    }

    #[test]
    fn durations() {
        for (s, v) in [("150ms", 0.15), ("1.5s", 1.5), ("1m30s", 90.0), ("0", 0.0), ("0s", 0.0), ("-1s", -1.0), ("2h", 7200.0), ("5us", 5e-6), (".5s", 0.5)] {
            let got = parse_duration(s).unwrap_or_else(|| panic!("{s}"));
            assert!((got - v).abs() < 1e-12, "{s}: {got}");
        }
        for s in ["soon", "", "1", "-", "s", ".s", "1.2.3s", "1x", "1s2"] {
            assert_eq!(parse_duration(s), None, "{s}");
        }
    }

    #[test]
    fn colors_and_blacklist() {
        assert_eq!(color_code(" Bright-Cyan "), Some(96));
        assert_eq!(color_code("grey"), Some(90));
        assert_eq!(color_code("purple"), None);
        let bl = compile_blacklist(&["^scratch$".into(), "(bad".into(), "tmp".into()]);
        assert_eq!(bl.len(), 2, "invalid patterns are skipped");
        assert!(is_blacklisted(&bl, "scratch", "\u{2215}") && is_blacklisted(&bl, "my-tmp-x", "\u{2215}"));
        assert!(!is_blacklisted(&bl, "scratch2", "\u{2215}"));
    }

    #[test]
    fn the_blacklist_reads_the_session_separator_as_slash() {
        let bl = compile_blacklist(&["^work/scratch$".into(), "^my_app$".into()]);
        assert!(is_blacklisted(&bl, "work\u{2215}scratch", "\u{2215}"), "a Zellij name, as sesh sees it");
        assert!(is_blacklisted(&bl, "work/scratch", "\u{2215}"), "a [[session]] name");
        assert!(!is_blacklisted(&bl, "work\u{2215}scratch2", "\u{2215}"));
        assert!(is_blacklisted(&bl, "my_app", "_"), "the raw name still counts");
        assert!(is_blacklisted(&bl, "work::scratch", "::"));
    }

    #[test]
    fn plugin_options() {
        let m = |pairs: &[(&str, &str)]| {
            PluginOptions::from_map(&pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
        };
        assert_eq!(m(&[]), PluginOptions::default());
        let o = m(&[
            ("config", "~/x.toml"),
            ("sources", "tmux, zoxide"),
            ("hide_attached", "true"),
            ("hide_duplicates", "false"),
            ("icons", "false"),
            ("preview", "true"),
            ("query", "proj"),
            ("session_separator", "_"),
            ("template", "compact"),
            ("floating", "true"),
        ]);
        assert_eq!(o.config.as_deref(), Some("~/x.toml"));
        assert_eq!(o.sources, Sources { zellij: true, config: false, layout: false, zoxide: true });
        let only_layouts = Sources { zellij: false, config: false, layout: true, zoxide: false };
        assert_eq!(m(&[("sources", "layout")]).sources, only_layouts);
        assert_eq!(m(&[("sources", "tmuxinator")]).sources, only_layouts);
        assert_eq!(m(&[]).sources, Sources::default());
        assert!(Sources::default().layout, "on by default, as tmuxinator in sesh");
        assert!(o.hide_attached && !o.hide_duplicates);
        assert_eq!((o.icons, o.preview), (Some(false), Some(true)));
        assert_eq!((o.query.as_str(), o.session_separator.as_str()), ("proj", "_"));
        assert_eq!(o.template, Template::Compact);
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);

        let o = m(&[("hide_attached", "yes"), ("sources", "tmux,nope"), ("session_separator", "a/b"), ("template", "big")]);
        assert_eq!(o.warnings.len(), 4, "{:?}", o.warnings);
        assert_eq!(m(&[("sources", " , ")]).warnings.len(), 1, "no source left");
        assert_eq!(o.sources, Sources::default());
        assert_eq!(o.session_separator, DEFAULT_SESSION_SEPARATOR);
        assert_eq!(o.template, Template::Default);
    }

    #[test]
    fn config_paths() {
        let mut o = PluginOptions::default();
        assert_eq!(config_path(&o, "/h", &no_env), ("/h/.config/zeshij/zeshij.toml".into(), false));
        let xdg = |k: &str| (k == "XDG_CONFIG_HOME").then(|| "/x".to_string());
        assert_eq!(config_path(&o, "/h", &xdg), ("/x/zeshij/zeshij.toml".into(), false));
        let empty = |k: &str| (k == "XDG_CONFIG_HOME").then(String::new);
        assert_eq!(config_path(&o, "/h", &empty).0, "/h/.config/zeshij/zeshij.toml");
        o.config = Some("~/s.toml".into());
        assert_eq!(config_path(&o, "/h", &no_env), ("/h/s.toml".into(), true));
        o.config = Some("rel/s.toml".into());
        assert_eq!(config_path(&o, "/h", &no_env).0, "/h/rel/s.toml");
    }

    #[test]
    fn read_argv_shape() {
        let a = read_file_argv("/a b/it's.toml");
        assert_eq!(a[0], "sh");
        assert_eq!(a[4], "/a b/it's.toml", "path passed as an argument, never in the script");
    }

    /// sesh keys `[[session]]` and `[[window]]` by name (`lister/config.go`, `startup.go`).
    #[test]
    fn repeated_names_keep_the_last_block_and_nameless_sessions_go() {
        let c = from_toml(
            "[[session]]\nname = \"work\"\npath = \"/first\"\n\
             [[session]]\nname = \"other\"\npath = \"/o\"\n\
             [[session]]\nalias = \"x\"\npath = \"/nameless\"\n\
             [[session]]\nname = \"work\"\npath = \"/second\"\nalias = \"w\"\n\
             [[window]]\nname = \"git\"\nstartup_script = \"one\"\n\
             [[window]]\nname = \"git\"\nstartup_script = \"two\"\n",
        )
        .unwrap();
        let s: Vec<(&str, &str)> = c.sessions.iter().map(|s| (s.name.as_str(), s.path.as_str())).collect();
        assert_eq!(s, [("work", "/second"), ("other", "/o")], "last block, in the first block's place");
        assert_eq!(c.sessions[0].alias, "w");
        let w: Vec<&str> = c.windows.iter().map(|w| w.startup_script.as_str()).collect();
        assert_eq!(w, ["two"]);
        // Validation sees every block, as sesh `validateAliases` before `listConfig`.
        let dup = "[[session]]\nname = \"a\"\nalias = \"x\"\n[[session]]\nname = \"a\"\nalias = \"x\"\n";
        assert!(from_toml(dup).unwrap_err().contains("duplicate alias"));
    }
}
