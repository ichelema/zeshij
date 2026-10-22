//! `list --format` and `list --json` (decisioni.md D23): port of sesh `formatter/formatter.go`,
//! `json/json.go` and the JSON half of `lister/format.go` (`resolve`, `applyFallbacks`,
//! `windowConfigs`).

use crate::config::{self, SessionConfig, WildcardConfig};
use crate::paths;
use crate::sources::{self, Entry, ListInput, SessionData, Source};

/// sesh `renderColors`: `{fg:COLOR}` becomes an SGR foreground code and `{/fg}` the default
/// foreground; with `no_color` (`list -n`) both go, but the colors are still checked. Runs
/// before the placeholders, so a session name never adds a color.
pub fn render_colors(format: &str, no_color: bool) -> Result<String, String> {
    const PREFIX: &str = "{fg:";
    let mut out = String::new();
    let mut rest = format;
    while let Some(start) = rest.find(PREFIX) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find('}').ok_or("unterminated foreground color token in format")?;
        let color = rest[PREFIX.len()..end].trim();
        let code = config::color_code(color).ok_or_else(|| {
            format!(
                "unsupported format color {color:?} (use black, red, green, yellow, blue, magenta, \
                 cyan, white, or a bright-* variant)"
            )
        })?;
        if !no_color {
            out.push_str(&format!("\x1b[{code}m"));
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out.replace("{/fg}", if no_color { "" } else { "\x1b[39m" }))
}

/// One `list --format` row (sesh `Formatter.Format`) from a template already through
/// [`render_colors`]. `name` is the shown name (with the source glyph under `-i`). Every
/// placeholder is replaced in one pass, as Go `strings.NewReplacer`: a value that contains a
/// placeholder stays as it is.
pub fn format_row(template: &str, e: &Entry, name: &str, input: &ListInput) -> String {
    let active = live_session(e, input).and_then(|s| s.tabs.get(s.active_tab?)).map_or("", String::as_str);
    let prefix = if active.is_empty() { String::new() } else { format!("{active} ") };
    let values = [
        ("{name}", name),
        ("{session}", e.name.as_str()),
        ("{source}", e.source.tag()),
        ("{path}", e.path.as_deref().unwrap_or("")),
        ("{active_window_name}", active),
        ("{active_window_name_prefix}", prefix.as_str()),
    ];
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match values.iter().find(|(k, _)| rest.starts_with(k)) {
            Some((k, v)) => {
                out.push_str(v);
                rest = &rest[k.len()..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `list --json`: sesh `json.Marshal` of `[]model.SeshSession` after `lister.resolve`, on one
/// line. The keys are Go's field names in struct order, plus `Layout` after `Tmuxinator`.
pub fn json(entries: &[Entry], input: &ListInput) -> String {
    let rows: Vec<String> = entries.iter().map(|e| json_row(e, input)).collect();
    format!("[{}]", rows.join(","))
}

/// The live session of a Zellij row.
fn live_session<'a>(e: &Entry, input: &ListInput<'a>) -> Option<&'a SessionData> {
    (e.source == Source::Zellij).then(|| input.live.iter().find(|s| s.name == e.name)).flatten()
}

fn json_row(e: &Entry, input: &ListInput) -> String {
    let cfg = input.config;
    let path = e.path.as_deref().unwrap_or("");
    let wildcard = (!path.is_empty()).then(|| sources::find_wildcard(cfg, path, input.home, input.env)).flatten();
    let session = e.config_index.filter(|_| e.source == Source::Config).and_then(|i| cfg.sessions.get(i));
    let layout = if e.source == Source::Layout { e.name.as_str() } else { session.map_or("", |s| s.layout.as_str()) };

    // sesh `applyFallbacks`, for config and zoxide rows only; a layout skips the startup
    // fallback as a tmuxinator project does.
    let (none, no_wildcard) = (SessionConfig::default(), WildcardConfig::default());
    let fallbacks = matches!(e.source, Source::Config | Source::Zoxide);
    let own = session.unwrap_or(&none);
    let w = wildcard.unwrap_or(&no_wildcard);
    let d = &cfg.default_session;
    let first = |values: [&str; 3]| values.into_iter().find(|v| !v.is_empty()).unwrap_or("").to_string();
    let mut startup = own.startup_command.clone();
    let mut disabled = own.disable_startup_command;
    let (mut preview, mut windows) = (own.preview_command.clone(), own.windows.clone());
    if fallbacks {
        if startup.is_empty() && layout.is_empty() && !disabled {
            disabled = w.disable_startup_command;
            if !disabled {
                startup = first([&w.startup_command, &d.startup_command, ""]);
            }
        }
        preview = first([&own.preview_command, &w.preview_command, &d.preview_command]);
        windows = [&own.windows, &w.windows, &d.windows].into_iter().find(|v| !v.is_empty()).cloned().unwrap_or_default();
    }
    // sesh `windowConfigs`: the known `[[window]]`s, the path falling back to the session's.
    let configs: Vec<String> = windows
        .iter()
        .filter_map(|name| cfg.windows.iter().rfind(|w| w.name == *name))
        .map(|w| {
            let p = paths::expand_path(if w.path.is_empty() { path } else { &w.path }, input.home, input.env);
            format!(r#"{{"Name":{},"StartupScript":{},"Path":{}}}"#, s(&w.name), s(&w.startup_script), s(&p))
        })
        .collect();
    let live = live_session(e, input);
    // sesh `attachWindowNames` (`lister/tmux.go:87-103`): with `[tui] show_windows` a live
    // session reports its windows, here its tabs; no `[[window]]` lookup for them.
    if let Some(l) = live.filter(|_| cfg.tui.show_windows) {
        windows = l.tabs.clone();
    }
    // sesh `resolve` gives aliases to tmux and config rows (`lister/format.go:109-114`), never
    // to tmuxinator projects; the picker still shows them on layout rows (D22.5).
    let alias = if e.source == Source::Layout { "" } else { e.alias.as_deref().unwrap_or("") };
    let auto_connect = e.alias_auto_connect && e.source != Source::Layout;
    let tabs: Vec<String> = live.map_or(&[][..], |l| &l.tabs[..])
        .iter()
        .enumerate()
        .map(|(i, t)| format!(r#"{{"Name":{},"Path":"","Index":{i},"Active":{}}}"#, s(t), live.is_some_and(|l| l.active_tab == Some(i))))
        .collect();
    let score = if e.score.is_finite() { e.score.to_string() } else { "null".into() };

    let fields = [
        ("Src", s(e.source.tag())),
        ("Name", s(&e.name)),
        ("Path", s(path)),
        ("StartupCommand", s(&startup)),
        ("PreviewCommand", s(&preview)),
        ("DisableStartupCommand", disabled.to_string()),
        ("Tmuxinator", s("")),
        ("Layout", s(layout)),
        ("Attached", live.map_or(0, |l| l.clients).to_string()),
        ("Windows", live.map_or(0, |l| l.tabs.len()).to_string()),
        ("WindowConfigs", array(&configs)),
        ("WindowNames", array(&windows.iter().map(|n| s(n)).collect::<Vec<_>>())),
        ("Score", score),
        ("Icon", s(e.icon.as_deref().unwrap_or(""))),
        ("Alias", s(alias)),
        ("AliasAutoConnect", auto_connect.to_string()),
        ("Tmuxp", s("")),
        ("Wildcard", s(wildcard.map_or("", |w| w.pattern.as_str()))),
        ("TmuxWindows", array(&tabs)),
        ("Worktree", "null".into()),
        ("Created", "null".into()),
        ("LastAttached", "null".into()),
        ("Activity", "null".into()),
        ("Alerts", "null".into()),
    ];
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
    format!("{{{}}}", body.join(","))
}

/// A Go slice: `null` when empty (sesh leaves these nil), else the JSON values.
fn array(values: &[String]) -> String {
    if values.is_empty() { "null".into() } else { format!("[{}]", values.join(",")) }
}

/// A JSON string as Go `encoding/json` writes it: `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`,
/// other control characters and the HTML-unsafe `<`, `>`, `&`, U+2028, U+2029 as `\u00xx`.
fn s(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' || matches!(c, '<' | '>' | '&' | '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{parse, Config, Sources, DEFAULT_SESSION_SEPARATOR};
    use crate::sources::{build_entries, LayoutData, ZoxideItem};
    use std::collections::HashMap;

    const HOME: &str = "/home/user";

    fn no_env(_: &str) -> Option<String> {
        None
    }

    struct Fx {
        config: Config,
        live: Vec<SessionData>,
        zoxide: Vec<ZoxideItem>,
        layouts: Vec<LayoutData>,
        paths: HashMap<String, String>,
    }

    impl Fx {
        fn new(toml: &str) -> Fx {
            Fx { config: parse(toml).unwrap(), live: Vec::new(), zoxide: Vec::new(), layouts: Vec::new(), paths: HashMap::new() }
        }

        fn input(&self) -> ListInput<'_> {
            ListInput {
                config: &self.config,
                blacklist: &[],
                home: HOME,
                env: &no_env,
                sources: Sources::default(),
                live: &self.live,
                dead: &[],
                zoxide: &self.zoxide,
                layouts: &self.layouts,
                history: &[],
                paths: &self.paths,
                hide_attached: false,
                hide_duplicates: false,
                blacklisted: false,
                separator: DEFAULT_SESSION_SEPARATOR,
                name_budget: 50,
            }
        }

        fn entry(&self, key: &str) -> Entry {
            build_entries(&self.input()).into_iter().find(|e| e.key() == key).unwrap()
        }

        fn json_of(&self, key: &str) -> String {
            json_row(&self.entry(key), &self.input())
        }
    }

    // formatter/formatter_test.go TestRenderColors

    #[test]
    fn colors_render_like_sesh() {
        assert_eq!(render_colors("{fg:blue}hello{/fg}", false).unwrap(), "\x1b[34mhello\x1b[39m");
        assert_eq!(
            render_colors("{fg:red}red{/fg} {fg:bright-blue}blue{/fg}", false).unwrap(),
            "\x1b[31mred\x1b[39m \x1b[94mblue\x1b[39m"
        );
        assert_eq!(
            render_colors("{fg:blue}{active_window_name_prefix}{/fg}{name}", false).unwrap(),
            "\x1b[34m{active_window_name_prefix}\x1b[39m{name}",
            "placeholders are kept"
        );
        assert_eq!(render_colors("{fg: Gray }x", false).unwrap(), "\x1b[90mx", "trimmed, any case, gray alias");
        assert!(render_colors("{fg:orange}hello{/fg}", false).unwrap_err().contains(r#"unsupported format color "orange""#));
        assert!(render_colors("{fg:}hello{/fg}", false).unwrap_err().contains(r#"unsupported format color """#));
        assert!(render_colors("{fg:blue", false).unwrap_err().contains("unterminated foreground color token"));
        // `list -n`: the tokens go, and a wrong color is still an error.
        assert_eq!(render_colors("{fg:blue}hello{/fg}", true).unwrap(), "hello", "removes color tokens with no color");
        assert_eq!(render_colors("{fg:red}a{/fg} {/fg}b", true).unwrap(), "a b");
        assert!(render_colors("{fg:orange}hello{/fg}", true).unwrap_err().contains(r#"unsupported format color "orange""#));
        assert!(render_colors("{fg:blue", true).unwrap_err().contains("unterminated foreground color token"));
    }

    // TestFormat

    #[test]
    fn rows_fill_every_placeholder_in_one_pass() {
        let mut fx = Fx::new("");
        fx.live = vec![SessionData {
            name: "work".into(),
            tabs: vec!["shell".into(), "\u{f135}".into()],
            active_tab: Some(1),
            ..SessionData::default()
        }];
        fx.paths = HashMap::from([("work".to_string(), "/home/user/work".to_string())]);
        let work = fx.entry("zellij:work");
        let row = |t: &str, name: &str| format_row(&render_colors(t, false).unwrap(), &work, name, &fx.input());
        assert_eq!(
            row("{source}|{session}|{path}|{active_window_name}|{active_window_name_prefix}{name}", "\u{ebc8} work"),
            "zellij|work|/home/user/work|\u{f135}|\u{f135} \u{ebc8} work"
        );
        assert_eq!(row("{active_window_name}:{name}", "work"), "\u{f135}:work", "no implicit spacing");
        assert_eq!(row("{fg:blue}{active_window_name_prefix}{/fg}{name}", "work"), "\x1b[34m\u{f135} \x1b[39mwork");
        assert_eq!(row("{nope} {name", "work"), "{nope} {name", "unknown braces stay");
        assert_eq!(row("{name}", "{path}"), "{path}", "a value is not replaced again");
    }

    #[test]
    fn the_prefix_disappears_without_an_active_tab() {
        let mut fx = Fx::new("[[session]]\nname = \"cfg\"\npath = \"~/c\"");
        fx.live = vec![SessionData { name: "work".into(), tabs: vec!["a".into()], ..SessionData::default() }];
        let row = |key: &str| format_row("{active_window_name_prefix}{name}", &fx.entry(key), "x", &fx.input());
        assert_eq!(row("zellij:work"), "x", "no client: no active tab (P16)");
        assert_eq!(row("config:cfg"), "x", "not a live session");
        let cfg = fx.entry("config:cfg");
        assert_eq!(format_row("{path}|{source}", &cfg, "cfg", &fx.input()), "/home/user/c|config");
    }

    // lister/format_test.go TestFormatJsonResolvesSessions

    const SESH_JSON_CONFIG: &str = r#"
        [default_session]
        startup_command = "default-start"
        preview_command = "default-preview {}"
        windows = ["shell"]

        [[session]]
        name = "notes"
        path = "~/notes"
        icon = "📓"
        alias = "n"
        alias_auto_connect = true
        windows = ["editor"]

        [[session]]
        name = "work"
        path = "~/elsewhere"
        alias = "w"
        alias_auto_connect = true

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
        icon = "🏠"
    "#;

    fn sesh_fx() -> Fx {
        let mut fx = Fx::new(SESH_JSON_CONFIG);
        fx.zoxide = ["/home/user/c/app", "/home/user/c/quiet", "/home/user/other"]
            .map(|p| ZoxideItem { score: 0.0, path: p.into() })
            .to_vec();
        fx.live = vec![SessionData {
            name: "work".into(),
            tabs: vec!["nvim".into(), "shell".into()],
            active_tab: Some(0),
            clients: 1,
            ..SessionData::default()
        }];
        fx.paths = HashMap::from([("work".to_string(), "/home/user/c/work".to_string())]);
        fx
    }

    #[test]
    fn json_resolves_like_sesh() {
        let fx = sesh_fx();
        assert_eq!(
            fx.json_of("config:notes"),
            r#"{"Src":"config","Name":"notes","Path":"/home/user/notes","StartupCommand":"default-start","PreviewCommand":"default-preview {}","DisableStartupCommand":false,"Tmuxinator":"","Layout":"","Attached":0,"Windows":0,"WindowConfigs":[{"Name":"editor","StartupScript":"nvim","Path":"/home/user/notes"}],"WindowNames":["editor"],"Score":0,"Icon":"📓","Alias":"n","AliasAutoConnect":true,"Tmuxp":"","Wildcard":"","TmuxWindows":null,"Worktree":null,"Created":null,"LastAttached":null,"Activity":null,"Alerts":null}"#
        );
        let app = fx.json_of("zoxide:~/c/app");
        for part in [
            r#""Name":"~/c/app","Path":"/home/user/c/app","StartupCommand":"nvim","PreviewCommand":"glow {}""#,
            r#""WindowConfigs":[{"Name":"editor","StartupScript":"nvim","Path":"/home/user/c/app"}],"WindowNames":["editor"]"#,
            r#""Icon":"🏠","Alias":"","AliasAutoConnect":false,"Tmuxp":"","Wildcard":"~/c/*""#,
        ] {
            assert!(app.contains(part), "{app}\nmissing {part}");
        }
        let quiet = fx.json_of("zoxide:~/c/quiet");
        assert!(quiet.contains(r#""StartupCommand":"","PreviewCommand":"default-preview {}","DisableStartupCommand":true"#), "{quiet}");
        assert!(quiet.contains(r#""Wildcard":"~/c/quiet*""#), "{quiet}");
        let other = fx.json_of("zoxide:~/other");
        assert!(other.contains(r#""StartupCommand":"default-start""#), "{other}");
        assert!(other.contains(r#""WindowConfigs":[{"Name":"shell","StartupScript":"","Path":"/home/user/scratch"}]"#), "{other}");
        assert!(other.contains(r#""Wildcard":"""#), "{other}");
        assert_eq!(
            fx.json_of("zellij:work"),
            r#"{"Src":"zellij","Name":"work","Path":"/home/user/c/work","StartupCommand":"","PreviewCommand":"","DisableStartupCommand":false,"Tmuxinator":"","Layout":"","Attached":1,"Windows":2,"WindowConfigs":null,"WindowNames":null,"Score":0,"Icon":"🏠","Alias":"w","AliasAutoConnect":true,"Tmuxp":"","Wildcard":"~/c/*","TmuxWindows":[{"Name":"nvim","Path":"","Index":0,"Active":true},{"Name":"shell","Path":"","Index":1,"Active":false}],"Worktree":null,"Created":null,"LastAttached":null,"Activity":null,"Alerts":null}"#,
            "a running session starts nothing on connect and keeps the alias of its [[session]]"
        );
        let all = json(&build_entries(&fx.input()), &fx.input());
        assert!(all.starts_with(r#"[{"Src":"zellij","Name":"work""#) && all.ends_with("}]") && !all.contains('\n'), "{all}");
        assert_eq!(json(&[], &fx.input()), "[]");
    }

    #[test]
    fn json_layouts_skip_the_startup_fallback() {
        let mut fx = Fx::new(
            "[default_session]\nstartup_command = \"start\"\nwindows = [\"w\"]\n\
             [[session]]\nname = \"dev\"\npath = \"/p\"\nlayout = \"devlayout\"\n[[window]]\nname = \"w\"",
        );
        fx.layouts = vec![LayoutData { name: "lay".into(), tabs: vec!["one".into()], builtin: false }];
        let dev = fx.json_of("config:dev");
        assert!(dev.contains(r#""StartupCommand":"","PreviewCommand":"","DisableStartupCommand":false,"Tmuxinator":"","Layout":"devlayout""#), "{dev}");
        assert!(dev.contains(r#""WindowNames":["w"]"#), "windows still fall back, as in sesh: {dev}");
        let lay = fx.json_of("layout:lay");
        assert!(lay.contains(r#""Src":"layout","Name":"lay","Path":"","StartupCommand":"","PreviewCommand":"""#), "{lay}");
        assert!(lay.contains(r#""Layout":"lay""#) && lay.contains(r#""WindowNames":null"#), "{lay}");
    }

    #[test]
    fn json_live_rows_list_their_tabs_with_show_windows() {
        // R6-1: sesh `attachWindowNames` (lister/tmux.go:87-103), TestList_ShowWindows.
        let mut fx = Fx::new("[tui]\nshow_windows = true\n[[window]]\nname = \"editor\"\nstartup_script = \"nvim\"");
        fx.live = vec![SessionData { name: "work".into(), tabs: vec!["editor".into(), "logs".into()], ..SessionData::default() }];
        let work = fx.json_of("zellij:work");
        assert!(work.contains(r#""WindowConfigs":null,"WindowNames":["editor","logs"]"#), "{work}");
        fx.config.tui.show_windows = false;
        assert!(fx.json_of("zellij:work").contains(r#""WindowNames":null"#));
    }

    #[test]
    fn json_layout_rows_have_no_alias() {
        // R6-2: sesh `resolve` gives aliases to tmux and config rows only (lister/format.go:109-114).
        let mut fx = Fx::new("[[session]]\nname = \"dev\"\npath = \"/p\"\nalias = \"d\"\nalias_auto_connect = true");
        fx.layouts = vec![LayoutData { name: "dev".into(), tabs: Vec::new(), builtin: false }];
        fx.live = vec![SessionData { name: "dev".into(), ..SessionData::default() }];
        assert!(fx.json_of("layout:dev").contains(r#""Alias":"","AliasAutoConnect":false"#), "{}", fx.json_of("layout:dev"));
        assert!(fx.json_of("config:dev").contains(r#""Alias":"d","AliasAutoConnect":true"#));
        assert!(fx.json_of("zellij:dev").contains(r#""Alias":"d","AliasAutoConnect":true"#));
    }

    #[test]
    fn json_strings_are_escaped_like_go() {
        assert_eq!(s("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(s("\u{8}\u{c}\n\r\t\u{1}\u{1f}\u{7f}"), "\"\\b\\f\\n\\r\\t\\u0001\\u001f\u{7f}\"");
        assert_eq!(s("<a>&\u{2028}\u{2029}"), "\"\\u003ca\\u003e\\u0026\\u2028\\u2029\"");
        assert_eq!(s("∕ é 🏠"), "\"∕ é 🏠\"");
    }

    #[test]
    fn json_scores() {
        let mut fx = Fx::new("");
        fx.zoxide = vec![ZoxideItem { score: 12.5, path: "/a".into() }, ZoxideItem { score: f64::INFINITY, path: "/b".into() }];
        assert!(fx.json_of("zoxide:/a").contains(r#""Score":12.5"#));
        assert!(fx.json_of("zoxide:/b").contains(r#""Score":null"#), "Go cannot encode it: null");
    }
}
