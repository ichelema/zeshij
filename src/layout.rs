//! New sessions: what a session resolves to (startup command, windows, preview) and how it is
//! created — `switch_session_with_cwd` or a generated KDL layout (architettura.md §8, decisioni.md
//! D7 and D12, memorie/reference/sesh-connect.md §5–§6).

use crate::config::{Config, SessionConfig, Template, WildcardConfig};
use crate::paths::Env;

/// What connecting to a path or a `[[session]]` uses, sesh `applyFallbacks`
/// (`lister/format.go:115-132`). zesh uses this one rule everywhere (list, preview, connect),
/// where sesh's connect code differs in corner cases (architettura.md §12).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Resolved {
    /// Startup command with every `{}` replaced by the path (plain replacement, no quoting:
    /// sesh `replacer`). `None` = no command.
    pub startup: Option<String>,
    /// Window names to create.
    pub windows: Vec<String>,
    /// Preview command template, `{}` still in it (the caller uses `paths::shell_substitute`).
    pub preview: String,
}

/// Resolution order:
/// - startup: `session.startup_command`; else nothing if `session.disable_startup_command`
///   or `wildcard.disable_startup_command`; else `wildcard.startup_command`; else
///   `default_session.startup_command`; empty strings count as absent.
/// - windows: `session.windows`, else `wildcard.windows`, else `default_session.windows`.
/// - preview: `session.preview_command`, else `wildcard.preview_command`, else
///   `default_session.preview_command`, else `ls {}` (sesh `ls.ListDirectory`).
///
/// `session` is the `[[session]]` found by name, `wildcard` the first `[[wildcard]]` matching
/// the path (`sources::find_wildcard`); both are `None` for plain directories.
pub fn resolve(cfg: &Config, session: Option<&SessionConfig>, wildcard: Option<&WildcardConfig>, path: &str) -> Resolved {
    let _ = (cfg, session, wildcard, path);
    todo!("A3")
}

/// One tab to create for a `[[window]]`.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSpec {
    pub name: String,
    /// `paths::expand_path(window.path)`, or the session path when empty.
    pub path: String,
    /// `startup_script`; empty = a plain shell.
    pub script: String,
}

/// sesh `startup.Exec`, window part (`startup/startup.go:38-81`): each name is looked up among
/// `[[window]]` (first with that name). An unknown name is an error
/// `window <name> is not defined in config`: as in sesh the caller then creates the session
/// without windows and without startup command.
pub fn window_specs(cfg: &Config, names: &[String], session_path: &str, home: &str, env: Env) -> Result<Vec<WindowSpec>, String> {
    let _ = (cfg, names, session_path, home, env);
    todo!("A3")
}

/// A session to create.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSession {
    /// Final Zellij name (`naming::zellij_session_name`).
    pub name: String,
    /// Absolute working directory.
    pub path: String,
    pub startup: Option<String>,
    pub windows: Vec<WindowSpec>,
}

/// `None` when `switch_session_with_cwd(name, path)` is enough: no startup command, no windows
/// and a path that Zellij does not rewrite ([`needs_kdl_cwd`]). Then the new session gets the
/// client's own layout, usually the user's `default_layout` (D12).
///
/// Otherwise the KDL of architettura.md §8: `layout { cwd "<path>"; <template>; tabs }`, where
/// the first tab has `focus=true`, no name, and runs the startup command (or a plain `pane`);
/// then one `tab name=… cwd=…` per window, running its script (or a plain `pane`). Command
/// panes use [`shell_pane`] and `close_on_exit true`. Templates: `Default` = `zellij:tab-bar`
/// (size 1) above and `zellij:status-bar` (size 2) below `children`, both `borderless=true`;
/// `Compact` = `zellij:compact-bar` (size 1) below; `None` = no `default_tab_template`.
pub fn creation_plan(s: &NewSession, shell: &str, template: Template) -> Option<String> {
    let _ = (s, shell, template);
    todo!("A3")
}

/// True when the path is `/host`, `/data`, `/cache`, `/tmp` or below them (by components,
/// like `Path::strip_prefix`: `/tmpx` is false): Zellij rewrites those cwds for plugins
/// (`zellij_exports.rs:142-157`).
pub fn needs_kdl_cwd(path: &str) -> bool {
    let _ = path;
    todo!("A3")
}

/// Command and arguments of a pane that runs `cmd` and then stays in an interactive `shell`
/// (D12), keyed on the shell's file name: `sh`, `bash`, `zsh`, `ksh`, `mksh`, `dash`, `fish` →
/// `<shell> -ic "<cmd>; exec <shell>"`; `nu` → `<shell> -e "<cmd>"`; anything else →
/// `sh -c "<cmd>; exec <shell>"`. `<shell>` inside the string is quoted with
/// `paths::shell_quote` when it contains characters a shell would split or expand.
pub fn shell_pane(shell: &str, cmd: &str) -> (String, Vec<String>) {
    let _ = (shell, cmd);
    todo!("A3")
}

/// A KDL string literal, quotes included, with `\` `"` and control characters escaped so the
/// real parser (`zellij_utils` in tests) reads back exactly `s`.
pub fn kdl_string(s: &str) -> String {
    let _ = s;
    todo!("A3")
}
