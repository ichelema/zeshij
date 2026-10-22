//! New sessions: what a session resolves to (startup command, windows, preview) and how it is
//! created — `switch_session_with_cwd` or a generated KDL layout (architettura.md §8, decisioni.md
//! D7 and D12, memorie/reference/sesh-connect.md §5–§6).

use crate::config::{Config, SessionConfig, Template, WildcardConfig};
use crate::paths::{self, Env};
use std::path::Path;

/// What connecting to a path or a `[[session]]` uses, sesh `applyFallbacks`
/// (`lister/format.go:115-132`). zeshij uses this one rule everywhere (list, preview, connect),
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
    let d = &cfg.default_session;
    let disabled = session.is_some_and(|s| s.disable_startup_command)
        || wildcard.is_some_and(|w| w.disable_startup_command);
    let startup = match session.and_then(|s| non_empty(&s.startup_command)) {
        Some(own) => Some(own),
        None if disabled => None,
        None => wildcard.and_then(|w| non_empty(&w.startup_command)).or(non_empty(&d.startup_command)),
    };
    let windows = [session.map(|s| &s.windows), wildcard.map(|w| &w.windows), Some(&d.windows)]
        .into_iter()
        .flatten()
        .find(|w| !w.is_empty())
        .cloned()
        .unwrap_or_default();
    let preview = session
        .and_then(|s| non_empty(&s.preview_command))
        .or(wildcard.and_then(|w| non_empty(&w.preview_command)))
        .or(non_empty(&d.preview_command))
        .unwrap_or("ls {}");
    Resolved { startup: startup.map(|c| c.replace("{}", path)), windows, preview: preview.to_string() }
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
/// `[[window]]` (sesh keeps them in a map: the last with that name). At an unknown name sesh
/// stops with `window <name> is not defined in config`: the windows before it exist, the
/// startup command is never sent. So: the specs up to the unknown name, and the error.
pub fn window_specs(cfg: &Config, names: &[String], session_path: &str, home: &str, env: Env) -> (Vec<WindowSpec>, Option<String>) {
    let mut specs = Vec::new();
    for name in names {
        let Some(w) = cfg.windows.iter().rfind(|w| w.name == *name) else {
            return (specs, Some(format!("window {name} is not defined in config")));
        };
        // As sesh, a path that expands to nothing (`$UNSET`) also means the session path.
        let path = paths::expand_path(&w.path, home, env);
        specs.push(WindowSpec {
            name: w.name.clone(),
            path: if path.is_empty() { session_path.to_string() } else { path },
            script: w.startup_script.clone(),
        });
    }
    (specs, None)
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
    let startup = s.startup.as_deref().unwrap_or("");
    if startup.trim().is_empty() && s.windows.is_empty() && !needs_kdl_cwd(&s.path) {
        return None;
    }
    let mut kdl = format!("layout {{\n    cwd {}\n", kdl_path(&s.path));
    kdl.push_str(match template {
        Template::Default => DEFAULT_TEMPLATE,
        Template::Compact => COMPACT_TEMPLATE,
        Template::None => "",
    });
    let windows = s.windows.iter().map(|w| {
        (format!("tab name={} cwd={}", kdl_string(&w.name), kdl_path(&w.path)), w.script.as_str())
    });
    for (head, cmd) in std::iter::once(("tab focus=true".to_string(), startup)).chain(windows) {
        kdl.push_str(&format!("    {head} {{\n{}    }}\n", pane(shell, cmd)));
    }
    kdl.push_str("}\n");
    Some(kdl)
}

/// True when the path is `/host`, `/data`, `/cache`, `/tmp` or below them (by components,
/// like `Path::strip_prefix`: `/tmpx` is false): Zellij rewrites those cwds for plugins
/// (`zellij_exports.rs:142-157`).
pub fn needs_kdl_cwd(path: &str) -> bool {
    ["/host", "/data", "/cache", "/tmp"].iter().any(|p| Path::new(path).starts_with(p))
}

/// Command and arguments of a pane that runs `cmd` and then stays in an interactive `shell`
/// (D12), keyed on the shell's file name: `sh`, `bash`, `zsh`, `ksh`, `mksh`, `dash`, `fish` →
/// `<shell> -ic "<cmd>⏎exec <shell>"`; `nu` → `<shell> -e "<cmd>"`; anything else →
/// `sh -c "<cmd>⏎exec <shell>"`. A newline, not `;`, ends `<cmd>`: `cmd &`, a trailing
/// `# comment`, a trailing newline or a heredoc stay valid. `<shell>` inside the string is
/// quoted with `paths::shell_quote` when it contains characters a shell would split or expand.
pub fn shell_pane(shell: &str, cmd: &str) -> (String, Vec<String>) {
    let shell = if shell.is_empty() { "sh" } else { shell };
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"/._-+,:@".contains(&b);
    let exec = if shell.bytes().all(safe) { shell.to_string() } else { paths::shell_quote(shell) };
    match shell.rsplit('/').next().unwrap_or(shell) {
        "sh" | "bash" | "zsh" | "ksh" | "mksh" | "dash" | "fish" => {
            (shell.to_string(), vec!["-ic".into(), format!("{cmd}\nexec {exec}")])
        }
        "nu" => (shell.to_string(), vec!["-e".into(), cmd.to_string()]),
        _ => ("sh".into(), vec!["-c".into(), format!("{cmd}\nexec {exec}")]),
    }
}

/// A KDL string literal, quotes included, with `\` `"` and control characters escaped so the
/// real parser (`zellij_utils` in tests) reads back exactly `s`.
pub fn kdl_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn non_empty(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}

const DEFAULT_TEMPLATE: &str = r#"    default_tab_template {
        pane size=1 borderless=true {
            plugin location="zellij:tab-bar"
        }
        children
        pane size=2 borderless=true {
            plugin location="zellij:status-bar"
        }
    }
"#;

const COMPACT_TEMPLATE: &str = r#"    default_tab_template {
        children
        pane size=1 borderless=true {
            plugin location="zellij:compact-bar"
        }
    }
"#;

/// A blank command is a plain shell pane, where sesh just types an empty line.
fn pane(shell: &str, cmd: &str) -> String {
    if cmd.trim().is_empty() {
        return "        pane\n".into();
    }
    let (command, args) = shell_pane(shell, cmd);
    let args: Vec<String> = args.iter().map(|a| kdl_string(a)).collect();
    format!(
        "        pane command={} {{\n            args {}\n            close_on_exit true\n        }}\n",
        kdl_path(&command),
        args.join(" ")
    )
}

/// Zellij runs `shellexpand` on `cwd` and `command` values (V5), where `$$` is one literal `$`.
fn kdl_path(p: &str) -> String {
    kdl_string(&p.replace('$', "$$"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{self, DefaultSessionConfig, WindowConfig};
    use std::path::PathBuf;
    use zellij_utils::input::layout::{Layout, Run, SplitSize, TiledPaneLayout};

    const SHELL: &str = "/bin/zsh";

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    fn parse(kdl: &str) -> Layout {
        Layout::from_kdl(kdl, Some("zeshij".into()), None, None).unwrap_or_else(|e| panic!("{e:?}\n{kdl}"))
    }

    fn leaves(p: &TiledPaneLayout) -> Vec<&TiledPaneLayout> {
        if p.children.is_empty() { vec![p] } else { p.children.iter().flat_map(leaves).collect() }
    }

    /// The panes the tab itself declares, after checking the bars the template put around them.
    fn content(tab: &TiledPaneLayout, template: Template) -> &TiledPaneLayout {
        let bar = |p: &TiledPaneLayout, location: &str, size: usize| {
            match &p.run {
                Some(Run::Plugin(plugin)) => assert_eq!(plugin.location_string(), location),
                other => panic!("expected {location}, got {other:?}"),
            }
            assert_eq!(p.split_size, Some(SplitSize::Fixed(size)));
            assert_eq!(p.borderless, Some(true));
        };
        match template {
            Template::Default => {
                assert_eq!(tab.children.len(), 3);
                bar(&tab.children[0], "zellij:tab-bar", 1);
                bar(&tab.children[2], "zellij:status-bar", 2);
                &tab.children[1]
            }
            Template::Compact => {
                assert_eq!(tab.children.len(), 2);
                bar(&tab.children[1], "zellij:compact-bar", 1);
                &tab.children[0]
            }
            Template::None => tab,
        }
    }

    /// A parsed tab: its single pane's cwd and, for a command pane, command and args.
    #[derive(Debug, PartialEq)]
    struct Tab {
        name: Option<String>,
        cwd: PathBuf,
        run: Option<(String, Vec<String>)>,
    }

    fn tabs(kdl: &str, template: Template) -> Vec<Tab> {
        let layout = parse(kdl);
        assert_eq!(layout.focused_tab_index, Some(0), "focus on the first tab");
        layout
            .tabs
            .iter()
            .map(|(name, tab, floating)| {
                assert!(floating.is_empty());
                let panes = leaves(content(tab, template));
                assert_eq!(panes.len(), 1, "{panes:?}");
                let (cwd, run) = match &panes[0].run {
                    Some(Run::Command(c)) => {
                        assert!(!c.hold_on_close, "close_on_exit");
                        let command = c.command.to_string_lossy().into_owned();
                        (c.cwd.clone().unwrap(), Some((command, c.args.clone())))
                    }
                    Some(Run::Cwd(cwd)) => (cwd.clone(), None),
                    other => panic!("unexpected pane {other:?}"),
                };
                Tab { name: name.clone(), cwd, run }
            })
            .collect()
    }

    fn runs(script: &str) -> Option<(String, Vec<String>)> {
        Some((SHELL.into(), names(&["-ic", &format!("{script}\nexec {SHELL}")])))
    }

    fn session(path: &str, startup: Option<&str>, windows: Vec<WindowSpec>) -> NewSession {
        NewSession { name: "s".into(), path: path.into(), startup: startup.map(String::from), windows }
    }

    fn window(name: &str, path: &str, script: &str) -> WindowSpec {
        WindowSpec { name: name.into(), path: path.into(), script: script.into() }
    }

    #[test]
    fn resolve_startup_precedence() {
        let full = Config {
            default_session: DefaultSessionConfig {
                startup_command: "dflt {}".into(),
                preview_command: "dprev {}".into(),
                windows: names(&["dwin"]),
            },
            ..Default::default()
        };
        let empty = Config::default();
        let s = |cmd: &str, disable| SessionConfig {
            startup_command: cmd.into(),
            disable_startup_command: disable,
            ..Default::default()
        };
        let w = |cmd: &str, disable| WildcardConfig {
            startup_command: cmd.into(),
            disable_startup_command: disable,
            ..Default::default()
        };
        let cases = [
            ("session command first", &full, Some(s("sess {}", false)), Some(w("wild", false)), Some("sess /p q")),
            ("own command beats a wildcard disable", &full, Some(s("sess", false)), Some(w("wild", true)), Some("sess")),
            ("session disable", &full, Some(s("", true)), Some(w("wild", false)), None),
            ("wildcard disable on a session", &full, Some(s("", false)), Some(w("wild", true)), None),
            ("wildcard disable skips the default", &full, None, Some(w("", true)), None),
            ("empty session command is absent", &full, Some(s("", false)), Some(w("wild {}", false)), Some("wild /p q")),
            ("empty wildcard command is absent", &full, None, Some(w("", false)), Some("dflt /p q")),
            ("default for a session", &full, Some(s("", false)), None, Some("dflt /p q")),
            ("default for a plain directory", &full, None, None, Some("dflt /p q")),
            ("nothing configured", &empty, Some(s("", false)), Some(w("", false)), None),
            ("every {} replaced, no quoting", &empty, Some(s("cd {} && ls {}{}", false)), None, Some("cd /p q && ls /p q/p q")),
        ];
        for (what, cfg, sess, wild, want) in cases {
            let r = resolve(cfg, sess.as_ref(), wild.as_ref(), "/p q");
            assert_eq!(r.startup.as_deref(), want, "{what}");
        }
    }

    #[test]
    fn resolve_windows_and_preview_fallbacks() {
        let cfg = Config {
            default_session: DefaultSessionConfig {
                preview_command: "dprev {}".into(),
                windows: names(&["dwin"]),
                ..Default::default()
            },
            ..Default::default()
        };
        let s = SessionConfig { preview_command: "sprev {}".into(), windows: names(&["swin"]), ..Default::default() };
        let w = WildcardConfig { preview_command: "wprev".into(), windows: names(&["wwin"]), ..Default::default() };
        let (bare_s, bare_w) = (SessionConfig::default(), WildcardConfig::default());
        let r = |s, w| {
            let r = resolve(&cfg, s, w, "/p");
            (r.windows, r.preview)
        };
        assert_eq!(r(Some(&s), Some(&w)), (names(&["swin"]), "sprev {}".into()), "{{}} stays in the preview");
        assert_eq!(r(Some(&bare_s), Some(&w)), (names(&["wwin"]), "wprev".into()));
        assert_eq!(r(Some(&bare_s), Some(&bare_w)), (names(&["dwin"]), "dprev {}".into()));
        assert_eq!(r(None, None), (names(&["dwin"]), "dprev {}".into()));
        assert_eq!(
            resolve(&Config::default(), None, None, "/p"),
            Resolved { startup: None, windows: vec![], preview: "ls {}".into() }
        );
    }

    /// sesh `startup/config_wildcard_test.go`.
    #[test]
    fn config_wildcard_startup_strategy() {
        let cfg = Config::default();
        let wc = WildcardConfig { pattern: "~/projects/*".into(), startup_command: "nvim".into(), ..Default::default() };
        let r = |wc: Option<&WildcardConfig>, path| resolve(&cfg, None, wc, path).startup;
        assert_eq!(r(Some(&wc), "/Users/test/projects/myapp").as_deref(), Some("nvim"), "matching wildcard");
        assert_eq!(r(None, "/Users/test/other"), None, "no wildcard matches");
        let disabled = WildcardConfig { disable_startup_command: true, ..wc };
        assert_eq!(r(Some(&disabled), "/Users/test/projects/disabled"), None, "disable_startup_command");
    }

    /// sesh `lister/format_test.go` `TestFormatJsonResolvesSessions`, the `applyFallbacks` cases.
    #[test]
    fn apply_fallbacks_like_sesh() {
        let cfg = config::parse(
            r#"
[default_session]
startup_command = "default-start"
preview_command = "default-preview {}"
windows = ["shell"]

[[session]]
name = "notes"
path = "~/notes"
windows = ["editor"]

[[window]]
name = "editor"
startup_script = "nvim"

[[window]]
name = "shell"
path = "~/scratch"

[[wildcard]]
pattern = "~/c/quiet*"
disable_startup_command = true

[[wildcard]]
pattern = "~/c/*"
startup_command = "nvim"
preview_command = "glow {}"
windows = ["editor"]
"#,
        )
        .unwrap();
        let specs = |r: &Resolved, path| window_specs(&cfg, &r.windows, path, "/home/user", &no_env).0;
        let resolved = |startup: &str, windows: &[&str], preview: &str| Resolved {
            startup: Some(startup.into()),
            windows: names(windows),
            preview: preview.into(),
        };

        let notes = resolve(&cfg, cfg.find_session("notes").map(|(_, s)| s), None, "/home/user/notes");
        assert_eq!(notes, resolved("default-start", &["editor"], "default-preview {}"));
        assert_eq!(specs(&notes, "/home/user/notes"), [window("editor", "/home/user/notes", "nvim")]);

        let app = resolve(&cfg, None, Some(&cfg.wildcards[1]), "/home/user/c/app");
        assert_eq!(app, resolved("nvim", &["editor"], "glow {}"));
        assert_eq!(specs(&app, "/home/user/c/app"), [window("editor", "/home/user/c/app", "nvim")]);

        let quiet = resolve(&cfg, None, Some(&cfg.wildcards[0]), "/home/user/c/quiet");
        assert_eq!(quiet.startup, None, "a wildcard that disables the startup command skips the default too");

        let other = resolve(&cfg, None, None, "/home/user/other");
        assert_eq!(other.startup.as_deref(), Some("default-start"));
        assert_eq!(specs(&other, "/home/user/other"), [window("shell", "/home/user/scratch", "")]);
    }

    #[test]
    fn window_specs_lookup_and_paths() {
        let cfg = config::parse(
            r#"
[[window]]
name = "git"
startup_script = "lazygit"

[[window]]
name = "logs"
path = "~/logs"
startup_script = "tail -f app.log"

[[window]]
name = "env"
path = "${WORK}/app"

[[window]]
name = "unset"
path = "$NOPE"

[[window]]
name = "git"
startup_script = "second definition"
"#,
        )
        .unwrap();
        let env = |k: &str| (k == "WORK").then(|| "/opt/work".to_string());
        let got = window_specs(&cfg, &names(&["logs", "git", "env", "unset"]), "/s p", "/home/u", &env);
        assert_eq!(
            got,
            (
                vec![
                    window("logs", "/home/u/logs", "tail -f app.log"),
                    window("git", "/s p", "second definition"),
                    window("env", "/opt/work/app", ""),
                    window("unset", "/s p", ""),
                ],
                None
            )
        );
        // sesh creates the windows before the unknown one, then stops.
        let partial = window_specs(&cfg, &names(&["git", "nope", "logs"]), "/s", "/home/u", &env);
        assert_eq!(
            partial,
            (vec![window("git", "/s", "second definition")], Some("window nope is not defined in config".into()))
        );
        assert_eq!(window_specs(&cfg, &[], "/s", "/home/u", &env), (vec![], None));
    }

    /// sesh `startup/startup_test.go`: new-window `myapp-logs` + `echo ready`, next-window, then
    /// `nvim` in the first window, which is where the user lands.
    #[test]
    fn startup_sequence_becomes_tabs() {
        let cfg = Config {
            windows: vec![WindowConfig { name: "myapp-logs".into(), startup_script: "echo ready".into(), path: "".into() }],
            default_session: DefaultSessionConfig { startup_command: "nvim".into(), ..Default::default() },
            ..Default::default()
        };
        let path = "/repo/myapp";
        let startup = resolve(&cfg, None, None, path).startup;
        let windows = window_specs(&cfg, &names(&["myapp-logs"]), path, "/home/u", &no_env).0;
        let s = NewSession { name: "myapp".into(), path: path.into(), startup, windows };
        assert_eq!(
            tabs(&creation_plan(&s, SHELL, Template::Default).unwrap(), Template::Default),
            [
                Tab { name: None, cwd: path.into(), run: runs("nvim") },
                Tab { name: Some("myapp-logs".into()), cwd: path.into(), run: runs("echo ready") },
            ]
        );
    }

    #[test]
    fn plain_sessions_need_no_layout() {
        for (path, startup) in [
            ("/home/u/p", None),
            ("/home/u/p", Some("")),
            ("/home/u/p", Some(" \n\t")),
            ("/tmpx/p", None),
            ("/var/tmp/p", None),
        ] {
            for template in [Template::Default, Template::Compact, Template::None] {
                assert_eq!(creation_plan(&session(path, startup, vec![]), SHELL, template), None, "{path} {startup:?}");
            }
        }
    }

    #[test]
    fn plugin_folder_paths_get_a_layout() {
        for path in ["/tmp", "/tmp/x y", "/host/p", "/data", "/cache/x"] {
            let kdl = creation_plan(&session(path, None, vec![]), SHELL, Template::Default).unwrap();
            assert_eq!(tabs(&kdl, Template::Default), [Tab { name: None, cwd: path.into(), run: None }], "{path}");
        }
    }

    #[test]
    fn startup_and_windows_in_every_template() {
        let path = "/home/u/project x";
        let windows = vec![
            window("git \"main\"", "/home/u/project x/sub", "lazygit"),
            window("shell", path, ""),
            window("rel", "rel dir", " "),
        ];
        for template in [Template::Default, Template::Compact, Template::None] {
            let kdl = creation_plan(&session(path, Some("nvim \"{}\""), windows.clone()), SHELL, template).unwrap();
            assert_eq!(
                tabs(&kdl, template),
                [
                    Tab { name: None, cwd: path.into(), run: runs("nvim \"{}\"") },
                    Tab { name: Some("git \"main\"".into()), cwd: "/home/u/project x/sub".into(), run: runs("lazygit") },
                    Tab { name: Some("shell".into()), cwd: path.into(), run: None },
                    Tab { name: Some("rel".into()), cwd: "/home/u/project x/rel dir".into(), run: None },
                ],
                "{template:?}\n{kdl}"
            );
            assert_eq!(kdl.contains("default_tab_template"), template != Template::None);
        }
    }

    #[test]
    fn startup_only_and_windows_only() {
        let kdl = creation_plan(&session("/p", Some("htop"), vec![]), SHELL, Template::Compact).unwrap();
        assert_eq!(tabs(&kdl, Template::Compact), [Tab { name: None, cwd: "/p".into(), run: runs("htop") }]);

        let kdl = creation_plan(&session("/p", None, vec![window("w", "/q", "make")]), SHELL, Template::None).unwrap();
        assert_eq!(
            tabs(&kdl, Template::None),
            [
                Tab { name: None, cwd: "/p".into(), run: None },
                Tab { name: Some("w".into()), cwd: "/q".into(), run: runs("make") },
            ]
        );
    }

    #[test]
    fn paths_and_shells_survive_the_parser() {
        // Without the `$$` escape the parser expands `$HOME` and rejects the unset variable.
        let path = "/srv/$HOME/${ZESHIJ_UNSET_VAR}/~/a\\b \"c\"";
        let shell = "/opt/my $shells/zsh";
        let kdl = creation_plan(&session(path, Some("echo $HOME"), vec![]), shell, Template::None).unwrap();
        let exec = "echo $HOME\nexec '/opt/my $shells/zsh'";
        assert_eq!(
            tabs(&kdl, Template::None),
            [Tab { name: None, cwd: path.into(), run: Some((shell.into(), names(&["-ic", exec]))) }]
        );
    }

    #[test]
    fn needs_kdl_cwd_by_component() {
        for p in ["/tmp", "/tmp/", "/tmp/x", "/host", "/host/a b", "/data/x", "/cache", "//tmp/x", "/tmp/../home"] {
            assert!(needs_kdl_cwd(p), "{p}");
        }
        for p in ["/tmpx", "/hostile", "/database", "/cached/x", "/home/u", "/var/tmp", "/", "", "tmp"] {
            assert!(!needs_kdl_cwd(p), "{p}");
        }
    }

    #[test]
    fn shell_families() {
        for shell in ["/usr/bin/zsh", "bash", "/bin/sh", "/usr/bin/ksh", "mksh", "/usr/bin/dash", "/usr/bin/fish"] {
            let want = (shell.to_string(), names(&["-ic", &format!("nvim .\nexec {shell}")]));
            assert_eq!(shell_pane(shell, "nvim ."), want, "{shell}");
        }
        assert_eq!(shell_pane("/usr/bin/nu", "nvim ."), ("/usr/bin/nu".into(), names(&["-e", "nvim ."])));
        for shell in ["/usr/bin/xonsh", "elvish", "/usr/bin/pwsh", "/usr/bin/zsh5", "/usr/bin/nushell"] {
            let want = ("sh".to_string(), names(&["-c", &format!("nvim .\nexec {shell}")]));
            assert_eq!(shell_pane(shell, "nvim ."), want, "{shell}");
        }
        assert_eq!(shell_pane("", "ls"), ("sh".into(), names(&["-ic", "ls\nexec sh"])), "no shell: sh");
    }

    #[test]
    fn exec_survives_commands_that_break_with_a_semicolon() {
        // `false` is not a known shell, so the pane is `sh -c "<cmd>⏎exec /bin/false"`: exit
        // status 1 proves that `exec` ran. With `; exec` these exit 2 (syntax) or 0 (exec lost).
        for cmd in ["echo a &", "echo a # comment", "echo a\n", "cat <<EOF\na\nEOF"] {
            let (prog, args) = shell_pane("/bin/false", cmd);
            let out = std::process::Command::new(prog)
                .args(&args)
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{cmd:?}: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    #[test]
    fn shell_path_with_space_is_quoted_inside_the_command() {
        let zsh = "/opt/my shells/zsh";
        assert_eq!(shell_pane(zsh, "ls"), (zsh.into(), names(&["-ic", "ls\nexec '/opt/my shells/zsh'"])));
        let fish = "/opt/it's/fish";
        assert_eq!(shell_pane(fish, "ls"), (fish.into(), names(&["-ic", "ls\nexec '/opt/it'\\''s/fish'"])));
        assert_eq!(shell_pane("/opt/a b/xonsh", "ls"), ("sh".into(), names(&["-c", "ls\nexec '/opt/a b/xonsh'"])));
        assert_eq!(shell_pane("/opt/a b/nu", "ls"), ("/opt/a b/nu".into(), names(&["-e", "ls"])));
        assert_eq!(shell_pane("/opt/~x/bash", "ls").1[1], "ls\nexec '/opt/~x/bash'");
        assert_eq!(shell_pane("/usr/local/bin/zsh-5.9", "ls").1[1], "ls\nexec /usr/local/bin/zsh-5.9");
    }

    #[test]
    fn kdl_string_escapes() {
        assert_eq!(kdl_string(r#"a "b" \c"#), r#""a \"b\" \\c""#);
        assert_eq!(kdl_string("l1\nl2\tx\r"), r#""l1\nl2\tx\r""#);
        assert_eq!(kdl_string("\u{1}\u{7f}\u{85}"), r#""\u{1}\u{7f}\u{85}""#);
        assert_eq!(kdl_string("∕ é 🦀"), "\"∕ é 🦀\"");
    }

    #[test]
    fn kdl_string_round_trip() {
        let samples = [
            "plain",
            "with \"quotes\"",
            "back\\slash\\",
            "new\nline\r\n",
            "tab\there",
            "unicode ∕ é 🦀 日本語",
            "/home/u/project x/sub dir",
            "\u{0}\u{1b}[31m\u{7f}\u{85}\u{2028}\u{feff}",
            "",
            "{}",
            "r#\"raw\"#",
            "// not a comment /* nor this */",
            "#;-= ,",
            "$HOME ~ ${X}",
        ];
        for s in samples {
            // Tab names and args are read verbatim (only cwd and command are shell-expanded).
            let q = kdl_string(s);
            let kdl = format!("layout {{\n    tab name={q} {{\n        pane command=\"x\" {{\n            args {q} {q}\n        }}\n    }}\n}}\n");
            let layout = parse(&kdl);
            assert_eq!(layout.tabs[0].0.as_deref(), Some(s), "{kdl}");
            match &leaves(&layout.tabs[0].1)[0].run {
                Some(Run::Command(c)) => assert_eq!(c.args, [s, s], "{kdl}"),
                other => panic!("{other:?}"),
            }
        }
    }
}
