//! The plugin's state machine (architettura.md §3–§5, decisioni.md D9, D15, D16). Every input is
//! a method that returns the [`Effect`]s for `main.rs` to run; nothing here calls the Zellij
//! host, so the whole flow is tested natively.

use crate::commands::{BRIDGE_PREFIX, split_format, without_flags, without_preview_flags};
use crate::config::{self, Config, FrecencyConfig, Glyphs, PluginOptions, Sources};
use crate::format;
use crate::history;
use crate::layout::{self, NewSession};
use crate::matcher::{self, AliasDef, Candidate, FilterOptions, Hit, Mode, Row};
use crate::naming::{self, NamingOptions};
use crate::paths;
use crate::sources::{self, DeadSession, Entry, LayoutData, ListInput, SessionData, Source, ZoxideItem};
use crate::ui;
use regex::Regex;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use zellij_tile::prelude::{BareKey, KeyModifier, KeyWithModifier};

const REFRESH_SECS: f64 = 1.0;
const PREVIEW_DEBOUNCE_SECS: f64 = 0.06;
/// A pipe that finds no permission result yet asks again after this (P24).
const PERM_RETRY_SECS: f64 = 0.25;
/// P18: Zellij lists a new session, with its layouts, about 1 s after it starts, and the
/// binary's bridge is always new. Requests that use the layouts re-read the sessions this
/// often, and after `LISTING_MAX_SECS` answer with what they have.
const LISTING_POLL_SECS: f64 = 0.2;
const LISTING_MAX_SECS: f64 = 2.0;
/// The preview keeps this many lines of the command's output, each cut to
/// `PREVIEW_MAX_LINE_BYTES`: a pane never shows more, and every render sanitizes what is kept.
const PREVIEW_MAX_LINES: usize = 500;
const PREVIEW_MAX_LINE_BYTES: usize = 4096;
const HEADER_ROWS: usize = 2;
/// Zellij 0.45.1's own layouts (`Layout::list_available_layouts`), known before the session's
/// info lists them. ponytail: fixed list, check it when moving to a newer zellij-tile.
const ZELLIJ_BUILTIN_LAYOUTS: [&str; 5] = ["default", "strider", "disable-status-bar", "compact", "classic"];

/// What `main.rs` must do, in order (architettura.md §4).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    RunCommand { argv: Vec<String>, ctx: BTreeMap<String, String> },
    /// `get_session_list()`, then [`App::on_sessions`].
    RefreshSessions,
    /// `tab`: the position of the tab to show (`switch_session_with_focus`), else Zellij picks.
    Switch { name: String, tab: Option<usize> },
    /// `go_to_tab`: a tab of the current session.
    GoToTab(usize),
    /// `kdl: None` = `switch_session_with_cwd`, else `switch_session_with_layout`.
    Create { name: String, cwd: String, kdl: Option<String> },
    /// `switch_session_with_layout` with `LayoutInfo::BuiltIn(layout)` when `builtin`, else
    /// `LayoutInfo::File(layout)`: a name in the layout dir or a path (D21).
    CreateFromLayout { name: String, cwd: String, layout: String, builtin: bool },
    /// `ctrl+n` (D38): as Zellij's session manager, no cwd; `name: None` = a random name,
    /// `layout: None` = Zellij's default layout (`switch_session_with_cwd`).
    NewSession { name: Option<String>, layout: Option<String>, builtin: bool },
    /// `kill_sessions`, then [`App::on_removed`].
    Kill { name: String },
    /// `delete_dead_session`, then [`App::on_removed`].
    DeleteDead { name: String },
    RecordHistory { left: String },
    RecordPath { name: String, path: String },
    SetTimeout(f64),
    CliBlock(String),
    CliOutput { pipe_id: String, text: String },
    CliUnblock(String),
    RenamePane,
    /// `[tui] width`/`height` in Zellij's syntax (`"130"`, `"80%"`): resize the plugin pane
    /// while it floats (D32, D33).
    ResizePane { width: Option<String>, height: Option<String> },
    /// `request_permission` again (P24).
    RequestPermission,
    Close,
}

/// Who asked for an action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Picker,
    /// `zellij pipe` from a shell; the id of its pipe.
    Cli(String),
    /// A keybinding (`MessagePlugin`) or another plugin.
    Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Perm {
    Unknown,
    Granted,
    Denied,
}

enum ConfigLoad {
    Waiting,
    Main,
    Imports { main: Box<Config>, results: Vec<(String, Option<Result<String, String>>)> },
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZoxideLoad {
    Waiting,
    Running,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TimerKind {
    Refresh,
    Alias(u64),
    Preview(u64),
    Permission,
    Listing,
}

struct Request {
    origin: Origin,
    cmd: String,
    arg: String,
    /// `--args command=…`: sesh `connect --command`.
    command: Option<String>,
}

enum Step {
    /// Probe of a directory; when it is not one, `zoxide query <target>` if set.
    Probe { path: String, then_query: Option<String> },
    ZoxideQuery { target: String },
    /// Probe for the `root` pipe: answer with sesh `RootName` of the path.
    Root { path: String },
    /// `mkdir -p` for the `mkdir` pipe; then the `connect` chain on the path.
    Mkdir { path: String },
    /// Probe for `connect --root`: the `connect` chain on the root directory of the path, or on
    /// `target` when there is none.
    ConnectRoot { target: String },
    /// The command of the `preview` pipe; `fallback` and `panes` as in [`Preview`].
    Preview { fallback: Option<String>, panes: Vec<ui::PaneBox> },
    /// Probe for the `preview` pipe of a name that is not an entry: sesh `DirectoryStrategy`,
    /// only a directory has a preview.
    PreviewDir { path: String },
}

struct Pending {
    seq: u64,
    origin: Origin,
    command: Option<String>,
    step: Step,
}

struct Confirm {
    entry: Entry,
    yes: bool,
}

/// The `ctrl+r` prompt: the live session `old` gets the name in `input`.
struct Rename {
    old: String,
    input: String,
}

/// The `ctrl+n` prompt (D38): the name, then, once `filter` is set, the layout list.
#[derive(Default)]
struct NewPrompt {
    name: String,
    filter: Option<String>,
    cursor: usize,
}

impl NewPrompt {
    fn input(&mut self) -> &mut String {
        self.filter.as_mut().unwrap_or(&mut self.name)
    }
}

#[derive(Default)]
struct Preview {
    /// The entry's key and the tab of a sub-row (D40).
    key: Option<(String, Option<usize>)>,
    seq: u64,
    text: Option<String>,
    /// Shown when the screen capture of a live session fails or is empty.
    fallback: Option<String>,
    /// The panes a running screen capture dumps, in order.
    panes: Vec<ui::PaneBox>,
    /// The captured screens, drawn with [`ui::thumbnail`] at each render; replaces `text`.
    tab: Option<Vec<(ui::PaneBox, String)>>,
}

/// The preview of an entry: a ready text, or a command whose output it is, with the text shown
/// when a screen capture fails or is empty. A capture has the `panes` whose screens it prints,
/// each followed by RS (0x1e). Shared by the picker and the `preview` pipe.
enum PreviewJob {
    Text(String),
    Run { argv: Vec<String>, fallback: Option<String>, panes: Vec<ui::PaneBox> },
}

/// The screens of a capture, one per pane, `None` when it failed or printed only blanks.
fn screens(exit: Option<i32>, out: &str, panes: Vec<ui::PaneBox>) -> Option<Vec<(ui::PaneBox, String)>> {
    if exit != Some(0) || out.split('\x1e').all(|s| s.trim().is_empty()) {
        return None;
    }
    let tab: Vec<_> = panes.into_iter().zip(out.split('\x1e')).map(|(p, s)| (p, s.to_string())).collect();
    (!tab.is_empty()).then_some(tab)
}

/// Environment lookup owned by the app: `std::env::var` in the plugin, a map in tests.
pub type EnvFn = Box<dyn Fn(&str) -> Option<String>>;

pub struct App {
    env: EnvFn,
    home: String,
    opts: PluginOptions,
    budget: usize,
    config_path: (String, bool),

    perm: Perm,
    config: Config,
    config_load: ConfigLoad,
    blacklist: Vec<Regex>,
    glyphs: Glyphs,
    /// Persistent problems (config, options), shown when there is no transient status.
    messages: Vec<String>,
    zoxide_load: ZoxideLoad,
    zoxide: Vec<ZoxideItem>,

    shell: Option<String>,
    current: Option<String>,
    live: Vec<SessionData>,
    dead: Vec<DeadSession>,
    /// `available_layouts` of the current session (D21).
    layouts: Vec<LayoutData>,
    sessions_loaded: bool,
    /// `get_session_list` had the current session once (P18).
    listed: bool,
    listing_polls: u32,
    history: Vec<String>,
    paths: HashMap<String, String>,

    entries: Vec<Entry>,
    hits: Vec<Hit>,
    query: String,
    cursor: usize,
    /// The sub-row of `cursor` (D40): the position of one of its tabs, `None` = the entry's row.
    tab: Option<usize>,
    offset: usize,
    status: Option<String>,
    confirm: Option<Confirm>,
    rename: Option<Rename>,
    new_prompt: Option<NewPrompt>,
    preview_on: bool,
    preview: Preview,

    visible: bool,
    timers: Vec<(f64, TimerKind)>,
    refresh_armed: bool,
    alias_seq: u64,
    seq: u64,
    pending: Option<Pending>,
    queue: Vec<Request>,
    blocked: Vec<String>,
    seen_pipes: HashSet<String>,
    /// The first CLI pipe: its `zellij pipe` gave this instance its cwd (D23.1, P20).
    launcher: Option<String>,
    interacted: bool,
    closed: bool,
    cols: usize,
    list_rows: usize,
}

fn cmd(op: &str, argv: Vec<String>, extra: &[(&str, String)]) -> Effect {
    let mut ctx = BTreeMap::from([("zeshij".to_string(), op.to_string())]);
    for (k, v) in extra {
        ctx.insert(k.to_string(), v.clone());
    }
    Effect::RunCommand { argv, ctx }
}

/// Preview without a screen: the name, a dim detail line, the tabs.
fn tabs_card(name: &str, detail: Option<&str>, tabs: &[String]) -> String {
    let mut t = format!("\x1b[1m{name}\x1b[22m\n");
    if let Some(d) = detail {
        t.push_str(&format!("\x1b[2m{d}\x1b[22m\n"));
    }
    t.push_str(&format!("\n{} tab{}\n", tabs.len(), if tabs.len() == 1 { "" } else { "s" }));
    for tab in tabs {
        t.push_str(&format!("  • {tab}\n"));
    }
    t
}

fn first_line(s: &str) -> &str {
    s.trim().lines().next().unwrap_or("")
}

/// A preview from a command's result: its output (at most `PREVIEW_MAX_LINES` lines, each cut
/// to `PREVIEW_MAX_LINE_BYTES`), the fallback when a screen capture fails or is empty, or the
/// first line of the error.
fn preview_text(exit: Option<i32>, out: &str, err: &str, fallback: Option<String>) -> Result<String, String> {
    // RS ends each screen of a capture (`screens`).
    if let Some(card) = fallback.filter(|_| exit != Some(0) || out.trim_matches(|c: char| c.is_whitespace() || c == '\x1e').is_empty()) {
        return Ok(card);
    }
    if exit != Some(0) {
        return Err(first_line(if err.trim().is_empty() { out } else { err }).to_string());
    }
    Ok(out
        .lines()
        .take(PREVIEW_MAX_LINES)
        .map(|l| {
            if l.len() <= PREVIEW_MAX_LINE_BYTES {
                return Cow::Borrowed(l);
            }
            let mut end = PREVIEW_MAX_LINE_BYTES;
            while !l.is_char_boundary(end) {
                end -= 1;
            }
            // The `preview` pipe prints the text raw: no escape cut in two, no style left open.
            // ponytail: only a lone ESC or a CSI is undone; a cut OSC stays (dump-screen has none).
            let Some(esc) = l[..end].rfind('\x1b') else {
                return Cow::Borrowed(&l[..end]);
            };
            let rest = &l.as_bytes()[esc + 1..end];
            if rest.is_empty() || (rest[0] == b'[' && !rest[1..].iter().any(|b| (0x40..=0x7e).contains(b))) {
                end = esc;
            }
            Cow::Owned(format!("{}\x1b[0m", &l[..end]))
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// sesh `sourceIconExcluded` (`formatter/formatter.go:74-81`): trimmed, in any case. The names
/// are those of `[icons]`: `zellij` or `tmux` (also the exited sessions, as `-t`), `dead`,
/// `config`, `zoxide`, `layout` or `tmuxinator`; any other name matches nothing, as in sesh.
fn icon_excluded(excludes: &[&str], src: Source) -> bool {
    let names: &[&str] = match src {
        Source::Zellij => &["zellij", "tmux"],
        Source::Dead => &["zellij", "tmux", "dead"],
        Source::Config => &["config"],
        Source::Zoxide => &["zoxide"],
        Source::Layout => &["layout", "tmuxinator"],
    };
    excludes.iter().any(|x| names.iter().any(|n| x.trim().eq_ignore_ascii_case(n)))
}

fn is_bridge(session: &str) -> bool {
    session.starts_with(BRIDGE_PREFIX)
}

fn alias_defs(config: &Config) -> Vec<AliasDef<'_>> {
    config
        .sessions
        .iter()
        .filter(|s| !s.alias.is_empty())
        .map(|s| AliasDef { alias: &s.alias, target: &s.name, auto_connect: s.alias_auto_connect })
        .collect()
}

fn frecency_argv(
    f: &FrecencyConfig,
    pick: fn(&FrecencyConfig) -> &String,
    default: &str,
    value: &str,
    home: &str,
    env: paths::Env,
) -> Vec<String> {
    let c = pick(f);
    paths::prepare_cmd(if c.is_empty() { default } else { c }, value, home, env)
}

impl App {
    pub fn new(
        options: &BTreeMap<String, String>,
        env: EnvFn,
        history: Vec<String>,
        paths: HashMap<String, String>,
    ) -> Self {
        let opts = PluginOptions::from_map(options);
        let home = env("HOME").unwrap_or_default();
        let config_path = config::config_path(&opts, &home, &*env);
        let budget = naming::name_budget(&*env);
        App {
            home,
            budget,
            config_path,
            perm: Perm::Unknown,
            config: Config::fallback(),
            config_load: ConfigLoad::Waiting,
            blacklist: Vec::new(),
            glyphs: Glyphs::default(),
            messages: opts.warnings.clone(),
            zoxide_load: ZoxideLoad::Waiting,
            zoxide: Vec::new(),
            shell: None,
            current: None,
            live: Vec::new(),
            dead: Vec::new(),
            layouts: Vec::new(),
            sessions_loaded: false,
            listed: false,
            listing_polls: 0,
            history,
            paths,
            entries: Vec::new(),
            hits: Vec::new(),
            query: opts.query.clone(),
            cursor: 0,
            tab: None,
            offset: 0,
            status: None,
            confirm: None,
            rename: None,
            new_prompt: None,
            preview_on: opts.preview.unwrap_or(false),
            preview: Preview::default(),
            visible: true,
            timers: Vec::new(),
            refresh_armed: false,
            alias_seq: 0,
            seq: 0,
            pending: None,
            queue: Vec::new(),
            blocked: Vec::new(),
            seen_pipes: HashSet::new(),
            launcher: None,
            interacted: false,
            closed: false,
            cols: 0,
            list_rows: 10,
            opts,
            env,
        }
    }

    // ---- inputs ----------------------------------------------------------------------------

    pub fn on_permissions(&mut self, granted: bool) -> Vec<Effect> {
        if self.perm != Perm::Unknown {
            return Vec::new();
        }
        if !granted {
            self.perm = Perm::Denied;
            self.messages.push("permissions denied: zeshij cannot list or switch sessions".into());
            let queued: Vec<Request> = std::mem::take(&mut self.queue);
            return queued.into_iter().flat_map(|r| self.fail(&r.origin, "permissions denied".into())).collect();
        }
        self.perm = Perm::Granted;
        self.config_load = ConfigLoad::Main;
        let mut fx = vec![
            Effect::RenamePane,
            Effect::RefreshSessions,
            cmd("config", config::read_file_argv(&self.config_path.0), &[]),
        ];
        fx.extend(self.arm_refresh());
        fx
    }

    pub fn on_mode(&mut self, session_name: Option<String>, shell: Option<String>) -> Vec<Effect> {
        if session_name.is_some() {
            self.current = session_name;
        }
        if shell.is_some() {
            self.shell = shell;
        }
        Vec::new()
    }

    pub fn on_sessions(&mut self, mut live: Vec<SessionData>, mut dead: Vec<DeadSession>, layouts: Vec<LayoutData>) -> Vec<Effect> {
        if let Some(cur) = live.iter().find(|s| s.is_current) {
            self.current = Some(cur.name.clone());
            self.listed = true;
        }
        // The binary's bridges live for one command (P28): never in the list, the picker or `last`.
        live.retain(|s| !is_bridge(&s.name));
        dead.retain(|s| !is_bridge(&s.name));
        // Ages change every second: rebuild only when what the list shows changes.
        let shown = |l: &[SessionData], d: &[DeadSession]| -> Vec<(String, bool, Vec<String>)> {
            l.iter()
                .map(|s| (s.name.clone(), s.is_current, s.tabs.clone()))
                .chain(d.iter().map(|s| (s.name.clone(), false, Vec::new())))
                .collect()
        };
        let changed = !self.sessions_loaded || shown(&self.live, &self.dead) != shown(&live, &dead) || self.layouts != layouts;
        self.live = live;
        self.dead = dead;
        self.layouts = layouts;
        self.sessions_loaded = true;
        if changed {
            self.rebuild();
        }
        let mut fx = self.drain();
        fx.extend(self.sync_preview());
        fx
    }

    pub fn on_command(
        &mut self,
        exit: Option<i32>,
        stdout: &[u8],
        stderr: &[u8],
        ctx: &BTreeMap<String, String>,
    ) -> Vec<Effect> {
        let out = String::from_utf8_lossy(stdout);
        let err = String::from_utf8_lossy(stderr);
        let seq = ctx.get("seq").and_then(|s| s.parse::<u64>().ok());
        let mut fx = match ctx.get("zeshij").map(String::as_str) {
            Some("config") => self.on_config_main(exit, &out, &err),
            Some("import") => {
                let i = ctx.get("i").and_then(|s| s.parse::<usize>().ok());
                self.on_import(i, exit, &out, &err)
            }
            Some("zoxide") => self.on_zoxide_list(exit, &out, &err),
            Some("probe") => self.on_probe(seq, exit, &out),
            Some("zquery") => self.on_zoxide_query(seq, exit, &out),
            Some("mkdir") => self.on_mkdir(seq, exit, &err),
            Some("preview") => self.on_preview(seq, exit, &out, &err),
            Some("pipe-preview") => self.on_pipe_preview(seq, exit, &out, &err),
            Some("zremove") => self.on_zoxide_removed(ctx.get("path").cloned(), exit, &err),
            Some("rename") => self.on_renamed(ctx.get("old").cloned().unwrap_or_default(), ctx.get("new").cloned().unwrap_or_default(), exit, &err),
            _ => Vec::new(),
        };
        fx.extend(self.sync_preview());
        fx
    }

    pub fn on_key(&mut self, key: &KeyWithModifier) -> Vec<Effect> {
        if self.closed {
            return Vec::new();
        }
        self.interacted = true;
        self.status = None;
        let ctrl = key.key_modifiers.contains(&KeyModifier::Ctrl);
        let alt = key.key_modifiers.contains(&KeyModifier::Alt);
        let mut fx = self.arm_refresh();
        if let Some(c) = self.confirm.take() {
            fx.extend(self.confirm_key(c, key, ctrl));
            return fx;
        }
        if let Some(r) = self.rename.take() {
            fx.extend(self.rename_key(r, key, ctrl, alt));
            return fx;
        }
        if let Some(n) = self.new_prompt.take() {
            fx.extend(self.new_prompt_key(n, key, ctrl, alt));
            return fx;
        }
        let half = (self.list_rows / 2).max(1) as isize;
        match key.bare_key {
            BareKey::Char('c') if ctrl => fx.extend(self.close()),
            BareKey::Esc if self.query.is_empty() => fx.extend(self.close()),
            BareKey::Esc => fx.extend(self.set_query(String::new(), false)),
            BareKey::Enter => fx.extend(self.connect_selected()),
            BareKey::Char('\n') if !ctrl && !alt => fx.extend(self.connect_selected()),
            BareKey::Up => self.move_cursor(-1),
            BareKey::Char('p' | 'k') if ctrl => self.move_cursor(-1),
            BareKey::Down => self.move_cursor(1),
            BareKey::Char('j') if ctrl => self.move_cursor(1),
            BareKey::Char('n') if ctrl && self.can_connect() => self.new_prompt = Some(NewPrompt::default()),
            BareKey::Char('u') if ctrl => self.move_cursor(-half),
            BareKey::Char('d') if ctrl => self.move_cursor(half),
            BareKey::Char('x') if ctrl => self.ask_remove(),
            BareKey::Char('r') if ctrl => self.ask_rename(),
            // Zellij's default preset takes Ctrl o (session mode) first: Tab always gets here.
            BareKey::Tab => self.toggle_preview(),
            BareKey::Char('o') if ctrl => self.toggle_preview(),
            BareKey::Char('w') if ctrl => {
                let kept = self.query.trim_end().trim_end_matches(|c: char| !c.is_whitespace()).len();
                let q = self.query[..kept].to_string();
                fx.extend(self.set_query(q, true));
            }
            BareKey::Backspace => {
                let mut q = self.query.clone();
                q.pop();
                fx.extend(self.set_query(q, true));
            }
            BareKey::Char(c) if !ctrl && !alt => {
                let index_mode = matcher::mode(&self.query, &self.filter_opts()).0 == Mode::Index;
                match c.to_digit(10).filter(|d| index_mode && (1..=9).contains(d)) {
                    // sesh `indexJump`: a digit past the end of the list is a no-op.
                    Some(d) => {
                        if self.can_connect()
                            && let Some(e) = self.hits.get(d as usize - 1).cloned().and_then(|h| self.hit_entry(&h))
                        {
                            fx.extend(self.connect_entry(e, Origin::Picker, None));
                        }
                    }
                    None => {
                        let q = format!("{}{c}", self.query);
                        fx.extend(self.set_query(q, true));
                    }
                }
            }
            _ => {}
        }
        fx.extend(self.sync_preview());
        fx
    }

    /// A bracketed paste reaches the plugin as one `PastedText` event, never as keys: the text
    /// joins the query at once, without control characters (the newline of a copied path).
    pub fn on_paste(&mut self, text: &str) -> Vec<Effect> {
        if self.closed || self.confirm.is_some() {
            return Vec::new();
        }
        self.interacted = true;
        self.status = None;
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        let mut fx = self.arm_refresh();
        if let Some(n) = &mut self.new_prompt {
            n.input().push_str(&text);
            n.cursor = 0;
            return fx;
        }
        if let Some(r) = &mut self.rename {
            r.input.push_str(&text);
            return fx;
        }
        let q = format!("{}{text}", self.query);
        fx.extend(self.set_query(q, true));
        fx.extend(self.sync_preview());
        fx
    }

    pub fn on_pipe(
        &mut self,
        origin: Origin,
        name: &str,
        payload: Option<&str>,
        args: &BTreeMap<String, String>,
    ) -> Vec<Effect> {
        if let Origin::Cli(id) = &origin {
            // Later messages of the same pipe are stdin lines sent after the unblock (D15).
            if !self.seen_pipes.insert(id.clone()) {
                return Vec::new();
            }
            self.launcher.get_or_insert_with(|| id.clone());
        }
        let (cmd, arg) = match (name, payload.map(str::trim)) {
            // `zellij pipe --name last` without a payload sends only this message.
            ("last", p) => ("last".to_string(), p.unwrap_or("").to_string()),
            ("connect", Some(p)) if !p.is_empty() => ("connect".to_string(), p.to_string()),
            (_, None | Some("")) => {
                // The EOF message `zellij pipe` sends after the unblock (`--name connect` too):
                // when it is what launched this instance, nobody needs it (D15).
                let idle = !self.interacted && self.queue.is_empty() && self.pending.is_none() && self.blocked.is_empty();
                return if idle && matches!(origin, Origin::Cli(_)) { self.close() } else { Vec::new() };
            }
            (_, Some(p)) => {
                let (c, a) = p.split_once(char::is_whitespace).unwrap_or((p, ""));
                (c.to_string(), a.trim().to_string())
            }
        };
        let mut fx = Vec::new();
        if let Origin::Cli(id) = &origin {
            self.blocked.push(id.clone());
            fx.push(Effect::CliBlock(id.clone()));
        }
        if self.perm == Perm::Denied || self.closed {
            fx.extend(self.fail(&origin, "permissions denied".into()));
            return fx;
        }
        let command = args.get("command").filter(|c| !c.trim().is_empty()).cloned();
        self.queue.push(Request { origin, cmd, arg, command });
        // Without clients Zellij drops the result sent during `load` (P24): ask again later.
        if self.perm == Perm::Unknown && !self.timers.iter().any(|(_, k)| *k == TimerKind::Permission) {
            fx.push(self.arm(PERM_RETRY_SECS, TimerKind::Permission));
        }
        fx.extend(self.drain());
        fx
    }

    pub fn on_timer(&mut self, elapsed: f64) -> Vec<Effect> {
        // `Timer` carries the measured time, not the requested one (D16): the timer it belongs
        // to is the longest one not longer than `elapsed`; the oldest wins a tie.
        let eligible = self
            .timers
            .iter()
            .enumerate()
            .filter(|(_, (d, _))| *d <= elapsed + 1e-3)
            .max_by(|a, b| a.1.0.total_cmp(&b.1.0).then(b.0.cmp(&a.0)))
            .map(|(i, _)| i);
        let shortest = || {
            self.timers
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
                .map(|(i, _)| i)
        };
        let Some(i) = eligible.or_else(shortest) else {
            return Vec::new();
        };
        let (_, kind) = self.timers.remove(i);
        let mut fx = match kind {
            TimerKind::Refresh => {
                self.refresh_armed = false;
                if !self.visible || self.closed || self.perm != Perm::Granted {
                    return Vec::new();
                }
                let mut fx = vec![Effect::RefreshSessions];
                fx.extend(self.arm_refresh());
                fx
            }
            TimerKind::Alias(seq) if seq == self.alias_seq && !self.closed => self.auto_connect(),
            TimerKind::Preview(seq) if seq == self.preview.seq && !self.closed => self.start_preview(),
            TimerKind::Permission if self.perm == Perm::Unknown => vec![Effect::RequestPermission],
            TimerKind::Listing if !self.listed && !self.closed => {
                self.listing_polls += 1;
                let mut fx = vec![Effect::RefreshSessions];
                fx.extend(self.drain());
                fx
            }
            _ => Vec::new(),
        };
        fx.extend(self.sync_preview());
        fx
    }

    pub fn on_visible(&mut self, visible: bool) -> Vec<Effect> {
        self.visible = visible;
        if visible && self.perm == Perm::Granted {
            let mut fx = vec![Effect::RefreshSessions];
            fx.extend(self.arm_refresh());
            fx
        } else {
            Vec::new()
        }
    }

    /// Result of [`Effect::Kill`] or [`Effect::DeleteDead`].
    pub fn on_removed(&mut self, name: &str, result: Result<(), String>) -> Vec<Effect> {
        match result {
            Ok(()) => {
                self.live.retain(|s| s.name != name);
                self.dead.retain(|d| d.name != name);
                self.rebuild();
                let mut fx = vec![Effect::RefreshSessions];
                fx.extend(self.sync_preview());
                fx
            }
            Err(e) => {
                self.status = Some(format!("Couldn't remove session: {e}"));
                Vec::new()
            }
        }
    }

    // ---- loading ---------------------------------------------------------------------------

    fn ready(&self) -> bool {
        self.perm == Perm::Granted
            && matches!(self.config_load, ConfigLoad::Ready)
            && self.zoxide_load == ZoxideLoad::Done
            && self.sessions_loaded
    }

    fn on_config_main(&mut self, exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        if !matches!(self.config_load, ConfigLoad::Main) {
            return Vec::new();
        }
        let (path, custom) = self.config_path.clone();
        let main = match exit {
            Some(0) => match config::parse(out) {
                Ok(c) => Some(c),
                Err(e) => {
                    eprintln!("zeshij: invalid config {path}: {e}");
                    self.messages.push(format!("invalid config {path}: {}", first_line(&e)));
                    None
                }
            },
            Some(config::MISSING_FILE_EXIT) => {
                if custom {
                    self.messages.push(format!("couldn't read config file {path}: not found"));
                }
                None
            }
            _ => {
                self.messages.push(format!("couldn't read config file {path}: {}", first_line(err)));
                None
            }
        };
        let Some(main) = main else {
            return self.config_ready(Config::fallback());
        };
        let imports = main.resolved_imports(&path, &self.home, &*self.env);
        if imports.is_empty() {
            let (cfg, errors) = config::assemble(main, Vec::new());
            self.messages.extend(errors);
            return self.config_ready(cfg);
        }
        let fx = imports
            .iter()
            .enumerate()
            .map(|(i, p)| cmd("import", config::read_file_argv(p), &[("i", i.to_string())]))
            .collect();
        self.config_load = ConfigLoad::Imports { main: Box::new(main), results: imports.into_iter().map(|p| (p, None)).collect() };
        fx
    }

    fn on_import(&mut self, i: Option<usize>, exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        let ConfigLoad::Imports { results, .. } = &mut self.config_load else {
            return Vec::new();
        };
        let Some(slot) = i.and_then(|i| results.get_mut(i)) else {
            return Vec::new();
        };
        slot.1 = Some(match exit {
            Some(0) => Ok(out.to_string()),
            Some(config::MISSING_FILE_EXIT) => Err("not found".into()),
            _ => Err(first_line(err).to_string()),
        });
        if results.iter().any(|(_, r)| r.is_none()) {
            return Vec::new();
        }
        let ConfigLoad::Imports { main, results } = std::mem::replace(&mut self.config_load, ConfigLoad::Main) else {
            return Vec::new();
        };
        let reads = results.into_iter().map(|(p, r)| (p, r.unwrap_or_else(|| Err("not read".into())))).collect();
        let (cfg, errors) = config::assemble(*main, reads);
        self.messages.extend(errors);
        self.config_ready(cfg)
    }

    fn config_ready(&mut self, cfg: Config) -> Vec<Effect> {
        self.blacklist = config::compile_blacklist(&cfg.blacklist);
        self.glyphs = cfg.glyphs().unwrap_or_default();
        self.preview_on = self.opts.preview.unwrap_or(cfg.tui.preview);
        // `finalize` has validated the sizes.
        let (width, height) = cfg.tui.pane_size().unwrap_or_default();
        self.config = cfg;
        self.config_load = ConfigLoad::Ready;
        let mut fx = Vec::new();
        if width.is_some() || height.is_some() {
            fx.push(Effect::ResizePane { width, height });
        }
        if self.opts.sources.zoxide {
            self.zoxide_load = ZoxideLoad::Running;
            let argv = self.frecency(|f| &f.list_command, "zoxide query --list --score", "");
            fx.push(cmd("zoxide", argv, &[]));
        } else {
            self.zoxide_load = ZoxideLoad::Done;
        }
        self.rebuild();
        fx.extend(self.drain());
        fx
    }

    fn on_zoxide_list(&mut self, exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        if self.zoxide_load != ZoxideLoad::Running {
            return Vec::new();
        }
        self.zoxide_load = ZoxideLoad::Done;
        if exit == Some(0) {
            self.zoxide = sources::parse_zoxide(out);
        } else {
            let why = first_line(err);
            self.status = Some(format!("zoxide: {}", if why.is_empty() { "not available" } else { why }));
        }
        self.rebuild();
        self.drain()
    }

    fn frecency(&self, pick: fn(&FrecencyConfig) -> &String, default: &str, value: &str) -> Vec<String> {
        frecency_argv(&self.config.frecency, pick, default, value, &self.home, &*self.env)
    }

    // ---- list ------------------------------------------------------------------------------

    fn filter_opts(&self) -> FilterOptions {
        FilterOptions {
            alias_prefix: self.config.tui.alias_prefix(),
            separator_aware: self.config.separator_aware,
            // ponytail: a separator of more characters is not read as `/`, the query must spell
            // it; normalize strings, not chars, if anyone configures one.
            separator: Some(self.opts.session_separator.as_str())
                .filter(|s| s.chars().count() == 1)
                .and_then(|s| s.chars().next()),
        }
    }

    fn list_input(&self, sources: Sources, hide_attached: bool, hide_duplicates: bool) -> ListInput<'_> {
        ListInput {
            config: &self.config,
            blacklist: &self.blacklist,
            home: &self.home,
            env: &*self.env,
            sources,
            live: &self.live,
            dead: &self.dead,
            zoxide: &self.zoxide,
            layouts: &self.layouts,
            history: &self.history,
            paths: &self.paths,
            hide_attached,
            hide_duplicates,
            blacklisted: false,
            separator: &self.opts.session_separator,
            name_budget: self.budget,
        }
    }

    fn rebuild(&mut self) {
        // Sources answer in any order: until the first key the cursor stays on the top row.
        let keep = if self.interacted { self.selected_key() } else { None };
        // The selected tab by name: the refresh can close or open the tabs before it.
        let tab = self.tab.and_then(|t| Some((t, self.selected_entry()?.tabs.get(t)?.clone())));
        let o = &self.opts;
        self.entries = sources::build_entries(&self.list_input(o.sources, o.hide_attached, o.hide_duplicates));
        self.refilter(keep);
        if let Some((t, name)) = tab.filter(|_| self.tab.is_some()) {
            let tabs = self.selected_entry().map(|e| e.tabs).unwrap_or_default();
            // The same index while it has the name (two tabs can share one), else the name.
            let at = if tabs.get(t) == Some(&name) { Some(t) } else { tabs.iter().position(|n| *n == name) };
            self.tab = at.filter(|&t| t < self.sub_tabs(self.cursor));
        }
    }

    fn refilter(&mut self, keep: Option<String>) {
        let hits = {
            let candidates: Vec<Candidate> = self
                .entries
                .iter()
                .map(|e| Candidate { name: &e.name, alias: e.alias.as_deref() })
                .collect();
            matcher::filter(&candidates, &alias_defs(&self.config), &self.query, &self.filter_opts())
        };
        self.hits = hits;
        let found = keep.and_then(|k| {
            (0..self.hits.len()).find(|&i| self.hit_entry(&self.hits[i]).map(|e| e.key()) == Some(k.clone()))
        });
        self.cursor = found.unwrap_or(self.cursor).min(self.hits.len().saturating_sub(1));
        // Another entry: not its tab. `rebuild` finds the tab of the same entry again.
        if found.is_none() {
            self.tab = None;
        }
    }

    fn set_query(&mut self, q: String, by_key: bool) -> Vec<Effect> {
        if q == self.query {
            return Vec::new();
        }
        self.query = q;
        self.cursor = 0;
        self.tab = None;
        self.offset = 0;
        self.refilter(None);
        if by_key { self.schedule_alias() } else { Vec::new() }
    }

    fn move_cursor(&mut self, delta: isize) {
        let rows = self.selectable();
        let at = rows.iter().position(|r| *r == (self.cursor, self.tab)).unwrap_or(0) as isize;
        if let Some(&(cursor, tab)) = rows.get((at + delta).clamp(0, rows.len().saturating_sub(1) as isize) as usize) {
            (self.cursor, self.tab) = (cursor, tab);
        }
    }

    /// The tabs a hit lists under its row (D40): a live session with 2 or more, without a query.
    fn sub_tabs(&self, i: usize) -> usize {
        let Some(Hit { row: Row::Item(k), .. }) = self.hits.get(i).filter(|_| self.query.is_empty()) else {
            return 0;
        };
        self.entries.get(*k).filter(|e| e.source == Source::Zellij && e.tabs.len() > 1).map_or(0, |e| e.tabs.len())
    }

    /// The rows the cursor stops on, in list order: each hit, then its tabs.
    fn selectable(&self) -> Vec<(usize, Option<usize>)> {
        (0..self.hits.len()).flat_map(|i| std::iter::once((i, None)).chain((0..self.sub_tabs(i)).map(move |t| (i, Some(t))))).collect()
    }

    fn hit_entry(&self, hit: &Hit) -> Option<Entry> {
        match hit.row {
            Row::Item(i) => self.entries.get(i).cloned(),
            Row::Alias(i) => {
                let target = alias_defs(&self.config).get(i)?.target.to_string();
                self.config_entry(&target)
            }
        }
    }

    fn selected_entry(&self) -> Option<Entry> {
        self.hits.get(self.cursor).and_then(|h| self.hit_entry(h))
    }

    fn selected_key(&self) -> Option<String> {
        self.selected_entry().map(|e| e.key())
    }

    /// The selected row: the entry's key and the tab of a sub-row.
    fn preview_key(&self) -> Option<(String, Option<usize>)> {
        self.selected_key().map(|k| (k, self.tab))
    }

    /// The row of a `[[session]]` that is not listed (sesh `configItem`).
    fn config_entry(&self, name: &str) -> Option<Entry> {
        let (idx, s) = self.config.find_session(name)?;
        Some(Entry {
            source: Source::Config,
            name: s.name.clone(),
            path: (!s.path.is_empty()).then(|| paths::expand_path(&s.path, &self.home, &*self.env)),
            score: 0.0,
            alias: (!s.alias.is_empty()).then(|| s.alias.clone()),
            alias_auto_connect: s.alias_auto_connect,
            icon: (!s.icon.is_empty()).then(|| s.icon.clone()),
            is_current: false,
            tabs: Vec::new(),
            config_index: Some(idx),
            dead_age_secs: None,
            group: 0,
        })
    }

    /// A live or EXITED session with this exact name, then (sesh `FindTmuxSessionByBase`) the
    /// first live one named `<name> — …`.
    fn find_session(&self, name: &str) -> Option<String> {
        let prefix = format!("{name} — ");
        self.live
            .iter()
            .map(|s| &s.name)
            .chain(self.dead.iter().map(|d| &d.name))
            .find(|n| *n == name)
            .or_else(|| self.live.iter().map(|s| &s.name).find(|n| n.starts_with(&prefix)))
            .cloned()
    }

    // ---- connect ---------------------------------------------------------------------------

    /// sesh: enter does nothing while the list is loading; zeshij also waits for a connect that is
    /// already on its way (a probe).
    fn can_connect(&self) -> bool {
        self.pending.is_none() && self.sessions_loaded && matches!(self.config_load, ConfigLoad::Ready)
    }

    fn connect_selected(&mut self) -> Vec<Effect> {
        if !self.can_connect() {
            return Vec::new();
        }
        match (self.selected_entry(), self.tab) {
            (Some(e), Some(tab)) => self.switch_to(e.name, e.path, Origin::Picker, true, Some(tab)),
            (Some(e), None) => self.connect_entry(e, Origin::Picker, None),
            (None, _) => Vec::new(),
        }
    }

    fn connect_entry(&mut self, e: Entry, origin: Origin, command: Option<String>) -> Vec<Effect> {
        match e.source {
            Source::Zellij | Source::Dead => self.switch_to(e.name, e.path, origin, true, None),
            Source::Config => {
                let Some(raw) = e.config_index.and_then(|i| self.config.sessions.get(i)).map(|s| s.name.clone()) else {
                    return self.fail(&origin, format!("no [[session]] named {}", e.name));
                };
                match naming::zellij_session_name(&raw, &self.opts.session_separator, self.budget) {
                    Err(m) => self.fail(&origin, m),
                    Ok(name) => match self.find_session(&name) {
                        Some(existing) => self.switch_to(existing, e.path, origin, true, None),
                        None => {
                            let path = e.path.unwrap_or_else(|| self.home.clone());
                            self.create(name, path, e.config_index, command, origin)
                        }
                    },
                }
            }
            Source::Zoxide => match e.path {
                Some(path) => self.start_probe(path, None, origin, command),
                None => self.fail(&origin, format!("{} has no path", e.name)),
            },
            Source::Layout => self.connect_layout(e.name, origin),
        }
    }

    /// sesh `connectToTmuxinator`: the session of that name, else a new one from the layout,
    /// without zoxide (`AddToZoxide: false`).
    fn connect_layout(&mut self, layout: String, origin: Origin) -> Vec<Effect> {
        match naming::zellij_session_name(&layout, &self.opts.session_separator, self.budget) {
            Err(m) => self.fail(&origin, m),
            Ok(name) => match self.find_session(&name) {
                Some(existing) => self.switch_to(existing, None, origin, false, None),
                None => {
                    let home = self.home.clone();
                    self.create_from_layout(name, home, &layout, None, origin)
                }
            },
        }
    }

    /// D21: `layout_name` is a name of `available_layouts` (a user file wins over a built-in) or
    /// a path; `record` = the `[[session]]` path, kept in `/cache/paths` and zoxide.
    fn create_from_layout(&mut self, name: String, cwd: String, layout_name: &str, record: Option<String>, origin: Origin) -> Vec<Effect> {
        // Zellij maps these to the plugin's folders (`translate_plugin_path`), and a layout file
        // cannot carry the cwd as the generated KDL does (V4).
        if layout::needs_kdl_cwd(&cwd) {
            let why = "Zellij maps /host, /data, /cache and /tmp to the plugin's folders";
            return self.fail(&origin, format!("can't create {name} from a layout in {cwd}: {why}"));
        }
        let expanded = paths::expand_path(layout_name, &self.home, &*self.env);
        let (layout, builtin) = if expanded.contains('/') {
            (expanded, false)
        } else {
            let stem = expanded.strip_suffix(".kdl").unwrap_or(&expanded).to_string();
            // The list is empty until Zellij writes the session's info (its first second).
            let listed = !self.layouts.is_empty();
            let user = self.layouts.iter().any(|l| !l.builtin && l.name == stem);
            let builtin = !user
                && if listed {
                    self.layouts.iter().any(|l| l.builtin && l.name == stem)
                } else {
                    ZELLIJ_BUILTIN_LAYOUTS.contains(&stem.as_str())
                };
            // Zellij gives no answer for a layout it cannot load: it uses its default one.
            if !user && !builtin && listed {
                return self.fail(&origin, format!("unknown layout '{stem}'"));
            }
            (stem, builtin)
        };
        let create = Effect::CreateFromLayout { name: name.clone(), cwd, layout, builtin };
        self.launch(name, record, create, None, origin)
    }

    /// sesh `connect` chain for a typed target (architettura.md §5).
    fn connect_target(&mut self, target: String, origin: Origin, command: Option<String>) -> Vec<Effect> {
        let target = self.remove_icon(&target);
        let lower = target.to_lowercase();
        let target = self
            .config
            .sessions
            .iter()
            .find(|s| !s.alias.is_empty() && s.alias.to_lowercase() == lower)
            .map(|s| s.name.clone())
            .unwrap_or(target);
        let exact = |n: &str| self.live.iter().any(|s| s.name == n) || self.dead.iter().any(|d| d.name == n);
        let as_zellij = naming::zellij_session_name(&target, &self.opts.session_separator, self.budget).ok();
        let existing = if exact(&target) { Some(target.clone()) } else { as_zellij.filter(|z| exact(z)) };
        if let Some(name) = existing {
            let path = self.paths.get(&name).cloned();
            return self.switch_to(name, path, origin, true, None);
        }
        if self.layouts.iter().any(|l| !l.builtin && l.name == target) {
            return self.connect_layout(target, origin);
        }
        if let Some(e) = self.config_entry(&target) {
            return self.connect_entry(e, origin, command);
        }
        let path = paths::expand_path(&target, &self.home, &*self.env);
        self.start_probe(path, Some(target), origin, command)
    }

    /// sesh `connect --root` (`seshcli/connect.go:38-43`): the `connect` chain on sesh `RootDir`
    /// of the target ([`naming::root_dir`]), or on the target when it has none. The icon goes
    /// first: sesh looks for the root of the name with its icon, and `-r` then does nothing.
    fn connect_root(&mut self, target: String, origin: Origin, command: Option<String>) -> Vec<Effect> {
        let target = self.remove_icon(&target);
        let path = paths::expand_path(&target, &self.home, &*self.env);
        if let Some(e) = self.foreign_cwd(&origin, &path) {
            return self.fail(&origin, e);
        }
        self.seq += 1;
        let seq = self.seq;
        let argv = naming::probe_argv(&path);
        self.pending = Some(Pending { seq, origin, command, step: Step::ConnectRoot { target } });
        vec![cmd("probe", argv, &[("seq", seq.to_string())])]
    }

    /// sesh `RemoveIcon`: a leading `<glyph> ` of any source.
    fn remove_icon(&self, name: &str) -> String {
        let g = &self.glyphs;
        [&g.zellij, &g.dead, &g.config, &g.zoxide, &g.layout]
            .iter()
            .find_map(|glyph| name.strip_prefix(&format!("{} ", glyph.icon)))
            .unwrap_or(name)
            .to_string()
    }

    fn last(&mut self, origin: Origin) -> Vec<Effect> {
        let current = self.current.clone().unwrap_or_default();
        let exists = |n: &str| self.live.iter().any(|s| s.name == n) || self.dead.iter().any(|d| d.name == n);
        match history::pick_last(&self.history, &current, exists, &self.blacklist, &self.opts.session_separator)
            .map(String::from)
        {
            Some(name) => self.switch_to(name, None, origin, false, None),
            None => self.fail(&origin, "no last session found".into()),
        }
    }

    fn start_probe(&mut self, path: String, then_query: Option<String>, origin: Origin, command: Option<String>) -> Vec<Effect> {
        self.seq += 1;
        let seq = self.seq;
        let argv = naming::probe_argv(&path);
        self.pending = Some(Pending { seq, origin, command, step: Step::Probe { path, then_query } });
        vec![cmd("probe", argv, &[("seq", seq.to_string())])]
    }

    fn start_zoxide_query(&mut self, target: String, origin: Origin, command: Option<String>) -> Vec<Effect> {
        self.seq += 1;
        let seq = self.seq;
        let argv = self.frecency(|f| &f.query_command, "zoxide query -- {}", &target);
        self.pending = Some(Pending { seq, origin, command, step: Step::ZoxideQuery { target } });
        vec![cmd("zquery", argv, &[("seq", seq.to_string())])]
    }

    fn take_pending(&mut self, seq: Option<u64>) -> Option<Pending> {
        match &self.pending {
            Some(p) if Some(p.seq) == seq => self.pending.take(),
            _ => None,
        }
    }

    fn on_probe(&mut self, seq: Option<u64>, exit: Option<i32>, out: &str) -> Vec<Effect> {
        let Some(p) = self.take_pending(seq) else {
            return Vec::new();
        };
        let probe = if exit == Some(0) { naming::parse_probe(out) } else { None };
        let (path, then_query) = match p.step {
            Step::Probe { path, then_query } => (path, then_query),
            Step::Root { path } => {
                let result = match probe {
                    Some(probe) => naming::root_name(&probe, &NamingOptions::new(&self.config, &self.home)),
                    None => Err(format!("directory not found: {path}")),
                };
                let mut fx = self.answer(&p.origin, result);
                fx.extend(self.drain());
                return fx;
            }
            Step::ConnectRoot { target } => {
                let root = probe.as_ref().and_then(naming::root_dir);
                let mut fx = self.connect_target(root.unwrap_or(target), p.origin, p.command);
                fx.extend(self.drain());
                return fx;
            }
            Step::PreviewDir { path } => {
                // An absolute path keeps its spelling in `{}`, as with sesh `filepath.Abs`; a
                // relative one becomes the probed directory, as with `connect .`.
                let mut fx = match probe {
                    Some(probe) => {
                        let path = if path.starts_with('/') { path } else { probe.resolved };
                        let argv = self.preview_argv(None, &path);
                        self.run_pipe_preview(PreviewJob::Run { argv, fallback: None, panes: Vec::new() }, p.origin)
                    }
                    None if exit == Some(naming::NOT_A_DIRECTORY_EXIT) => self.answer(&p.origin, Ok(String::new())),
                    None => self.fail(&p.origin, format!("preview: cannot check directory {path} (exit {exit:?})")),
                };
                fx.extend(self.drain());
                return fx;
            }
            Step::ZoxideQuery { .. } | Step::Mkdir { .. } | Step::Preview { .. } => return Vec::new(),
        };
        let mut fx = match (probe, then_query) {
            (None, Some(target)) => return self.start_zoxide_query(target, p.origin, p.command),
            (None, None) if exit == Some(naming::NOT_A_DIRECTORY_EXIT) => {
                self.fail(&p.origin, format!("directory not found: {path}"))
            }
            (None, None) => self.fail(&p.origin, format!("cannot check directory {path} (exit {exit:?})")),
            (Some(probe), _) => {
                // A relative target (`connect .`) was resolved by the probe's `cd`: the session
                // gets an absolute path, as with sesh `filepath.Abs`.
                let path = if path.starts_with('/') { path } else { probe.resolved.clone() };
                let named = naming::session_name(&probe, &NamingOptions::new(&self.config, &self.home))
                    .and_then(|n| naming::zellij_session_name(&n, &self.opts.session_separator, self.budget));
                match named {
                    Err(e) => self.fail(&p.origin, e),
                    Ok(name) => match self.find_session(&name) {
                        Some(existing) => self.switch_to(existing, Some(path), p.origin, true, None),
                        None => self.create(name, path, None, p.command, p.origin),
                    },
                }
            }
        };
        fx.extend(self.drain());
        fx
    }

    fn on_zoxide_query(&mut self, seq: Option<u64>, exit: Option<i32>, out: &str) -> Vec<Effect> {
        let Some(p) = self.take_pending(seq) else {
            return Vec::new();
        };
        let Step::ZoxideQuery { target } = p.step else {
            return Vec::new();
        };
        // `zoxide query` prints one path; a custom `query_command` may print more.
        let path = out.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
        if exit == Some(0) && !path.is_empty() {
            return self.start_probe(path.to_string(), None, p.origin, p.command);
        }
        let mut fx = self.fail(&p.origin, format!("no connection found for '{target}'"));
        fx.extend(self.drain());
        fx
    }

    /// sesh `mkdir` (`mkdirer/mkdirer.go:30-41`): the directory, then the `connect` chain on the
    /// expanded path. A relative path is created where the probe runs: the cwd `zellij pipe`
    /// gives the plugin, the caller's (D23.1).
    fn mkdir(&mut self, arg: String, origin: Origin, command: Option<String>) -> Vec<Effect> {
        let path = paths::expand_path(&arg, &self.home, &*self.env);
        if let Some(e) = self.foreign_cwd(&origin, &path) {
            return self.fail(&origin, e);
        }
        self.seq += 1;
        let seq = self.seq;
        let argv = ["mkdir", "-p", "--", &path].map(String::from).to_vec();
        self.pending = Some(Pending { seq, origin, command, step: Step::Mkdir { path } });
        vec![cmd("mkdir", argv, &[("seq", seq.to_string())])]
    }

    /// A relative path in a CLI pipe that did not launch this instance: Zellij serves pipes
    /// that arrive while it loads with the same instance, whose cwd is the first pipe's (P20).
    fn foreign_cwd(&self, origin: &Origin, path: &str) -> Option<String> {
        let foreign = matches!(origin, Origin::Cli(id) if self.launcher.as_ref() != Some(id));
        (foreign && !path.starts_with('/'))
            .then(|| format!("relative path '{path}' would resolve in another pipe's directory: use an absolute path"))
    }

    fn on_mkdir(&mut self, seq: Option<u64>, exit: Option<i32>, err: &str) -> Vec<Effect> {
        let Some(p) = self.take_pending(seq) else {
            return Vec::new();
        };
        let Step::Mkdir { path } = p.step else {
            return Vec::new();
        };
        let mut fx = if exit == Some(0) {
            self.connect_target(path, p.origin, p.command)
        } else {
            let why = first_line(err);
            let message = if why.is_empty() { format!("couldn't create directory {path} (exit {exit:?})") } else { why.to_string() };
            self.fail(&p.origin, message)
        };
        fx.extend(self.drain());
        fx
    }

    /// The session this client leaves, for `last`; a bridge of the binary is no session to go
    /// back to (P28).
    fn record_left(&self) -> Option<Effect> {
        self.current.clone().filter(|c| !is_bridge(c)).map(|left| Effect::RecordHistory { left })
    }

    /// Effects of moving this client to an existing session, in the order of D15; `tab` = the
    /// position of the tab to show (D40), else the one Zellij picks.
    fn switch_to(&mut self, name: String, path: Option<String>, origin: Origin, zoxide_add: bool, tab: Option<usize>) -> Vec<Effect> {
        if self.current.as_deref() == Some(name.as_str()) {
            let mut fx = self.reply(&origin, Ok(format!("already in session {name}")));
            if let Some(t) = tab {
                // D15: the blocked pipes are answered before the client moves.
                fx.extend(self.unblock_all());
                fx.push(Effect::GoToTab(t));
            }
            if origin == Origin::Picker || !self.interacted {
                fx.extend(self.close());
            }
            return fx;
        }
        let mut fx: Vec<Effect> = self.record_left().into_iter().collect();
        if let (true, Some(p)) = (zoxide_add, &path) {
            fx.push(cmd("zadd", self.frecency(|f| &f.add_command, "zoxide add -- {}", p), &[]));
        }
        // Not live: an EXITED session, which the switch resurrects with a new server (F22.2).
        let verb = if self.live.iter().any(|s| s.name == name) { "switching to" } else { "resurrecting" };
        fx.extend(self.reply(&origin, Ok(format!("{verb} session {name}"))));
        fx.extend(self.unblock_all());
        fx.push(Effect::Switch { name, tab });
        fx.extend(self.close());
        fx
    }

    /// Creates a session at `path`: from `[[session]] layout` when set (D21; the `command`
    /// argument replaces it, as it replaces the startup command), else from the plan of
    /// `layout::creation_plan`.
    fn create(&mut self, name: String, path: String, config_index: Option<usize>, command: Option<String>, origin: Origin) -> Vec<Effect> {
        let session_layout = config_index
            .and_then(|i| self.config.sessions.get(i))
            .map(|s| s.layout.clone())
            .filter(|l| !l.is_empty() && command.is_none());
        if let Some(layout) = session_layout {
            return self.create_from_layout(name, path.clone(), &layout, Some(path), origin);
        }
        let mut warning = None;
        let (startup, windows) = {
            let session = config_index.and_then(|i| self.config.sessions.get(i));
            let wildcard = sources::find_wildcard(&self.config, &path, &self.home, &*self.env);
            let resolved = layout::resolve(&self.config, session, wildcard, &path);
            match command {
                // sesh `--command`: priority 0, no windows.
                Some(c) => (Some(c), Vec::new()),
                None => match layout::window_specs(&self.config, &resolved.windows, &path, &self.home, &*self.env) {
                    (w, None) => (resolved.startup, w),
                    // sesh: an unknown window stops there, before the startup command.
                    (w, Some(e)) => {
                        eprintln!("zeshij: {e}");
                        warning = Some(e);
                        (None, w)
                    }
                },
            }
        };
        let session = NewSession { name: name.clone(), path: path.clone(), startup, windows };
        let kdl = layout::creation_plan(&session, &self.shell_path(), self.opts.template);
        let create = Effect::Create { name: name.clone(), cwd: path.clone(), kdl };
        self.launch(name, Some(path), create, warning, origin)
    }

    /// Effects around a `create` effect, in the order of D15; `path` is recorded in
    /// `/cache/paths` and added to zoxide.
    fn launch(&mut self, name: String, path: Option<String>, create: Effect, warning: Option<String>, origin: Origin) -> Vec<Effect> {
        let mut fx: Vec<Effect> = self.record_left().into_iter().collect();
        if let Some(path) = path {
            if !is_bridge(&name) {
                fx.push(Effect::RecordPath { name: name.clone(), path: path.clone() });
            }
            fx.push(cmd("zadd", self.frecency(|f| &f.add_command, "zoxide add -- {}", &path), &[]));
        }
        let text = match warning {
            Some(w) => format!("creating session {name} ({w})"),
            None => format!("creating session {name}"),
        };
        fx.extend(self.reply(&origin, Ok(text)));
        fx.extend(self.unblock_all());
        fx.push(create);
        fx.extend(self.close());
        fx
    }

    fn shell_path(&self) -> String {
        self.shell
            .clone()
            .or_else(|| (self.env)("SHELL"))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "sh".into())
    }

    // ---- pipe ------------------------------------------------------------------------------

    fn drain(&mut self) -> Vec<Effect> {
        let mut fx = Vec::new();
        while self.pending.is_none() && !self.closed && self.ready() && !self.queue.is_empty() {
            if self.waits_for_listing(&self.queue[0]) {
                if !self.timers.iter().any(|(_, k)| *k == TimerKind::Listing) {
                    fx.push(self.arm(LISTING_POLL_SECS, TimerKind::Listing));
                }
                break;
            }
            let r = self.queue.remove(0);
            let (root, arg) = match r.cmd.as_str() {
                "connect" => without_flags(&r.arg, "rs"),
                "mkdir" => without_flags(&r.arg, "s"),
                _ => (false, r.arg),
            };
            fx.extend(match r.cmd.as_str() {
                "connect" if !arg.is_empty() && root => self.connect_root(arg, r.origin, r.command),
                "connect" if !arg.is_empty() => self.connect_target(arg, r.origin, r.command),
                "connect" => self.fail(&r.origin, "connect needs a target".into()),
                "mkdir" if !arg.is_empty() => self.mkdir(arg, r.origin, r.command),
                "mkdir" => self.fail(&r.origin, "mkdir needs a path".into()),
                "last" => self.last(r.origin),
                "list" => self.list(&arg, r.origin),
                "root" => self.root(arg, r.origin),
                "preview" => self.preview_pipe(arg, r.origin),
                other => self.fail(
                    &r.origin,
                    format!(
                        "unknown command '{other}' (use: connect [-r] <target>, last, list [-ctTzHdbijn] [--icons-exclude <src,…>] [--format <fmt>], \
                         mkdir <path>, preview <name>, root [path])"
                    ),
                ),
            });
        }
        fx
    }

    /// Whether `r` must wait until `get_session_list` has the current session (P18): `connect`
    /// and `preview` may name a layout, `list` may show them. At most `LISTING_MAX_SECS`.
    fn waits_for_listing(&self, r: &Request) -> bool {
        if self.listed || f64::from(self.listing_polls) * LISTING_POLL_SECS >= LISTING_MAX_SECS - 1e-9 {
            return false;
        }
        match r.cmd.as_str() {
            "connect" | "preview" => true,
            "list" => self.list_shows_layouts(&r.arg),
            _ => false,
        }
    }

    /// The source flags of `list` (see [`App::list`]): `-T` (`--tmuxinator`, `--layout`), or no
    /// source flag and layouts among the plugin's `sources`.
    fn list_shows_layouts(&self, args: &str) -> bool {
        let mut picked = Sources::NONE;
        for word in split_format(args).0.split_whitespace() {
            let letters: Vec<char> = match word {
                "--config" => vec!['c'],
                "--tmux" | "--zellij" => vec!['t'],
                "--zoxide" => vec!['z'],
                "--tmuxinator" | "--layout" => vec!['T'],
                w if w.starts_with('-') && !w.starts_with("--") => w[1..].chars().collect(),
                _ => Vec::new(),
            };
            for c in letters {
                match c {
                    'c' => picked.config = true,
                    't' => picked.zellij = true,
                    'z' => picked.zoxide = true,
                    'T' => picked.layout = true,
                    _ => {}
                }
            }
        }
        if picked == Sources::NONE { self.opts.sources.layout } else { picked.layout }
    }

    /// sesh `list` (`seshcli/list.go:18-103`): one name per line, in list order. `-c` `-t` `-T`
    /// `-z` pick the sources (none = the plugin's `sources`; `-t` = Zellij sessions, live and
    /// exited; `-T` = layouts, sesh's tmuxinator), `-H` hides the current session, `-d` hides
    /// duplicates, `-b` keeps only the blacklisted entries, `-i` prefixes the colored source
    /// glyph (`icon.go:73-89`), which `connect` strips again. `-j` prints sesh's JSON and
    /// `--format` (the rest of the payload) sesh's row template (D23, `format.rs`). `-n` drops
    /// the ANSI colors of the glyph and of `--format` (sesh `AddIconNoColor`, `renderColors`).
    /// `--icons-exclude <src,…>` (repeatable) leaves those sources without glyph (D28).
    fn list(&mut self, args: &str, origin: Origin) -> Vec<Effect> {
        let none = Sources::NONE;
        let (mut wanted, mut hide_attached, mut hide_duplicates, mut icons) = (none, false, false, false);
        let (mut blacklisted, mut json, mut no_color) = (false, false, false);
        let mut icon_excludes = Vec::new();
        let (args, template) = split_format(args);
        let mut words = args.split_whitespace();
        while let Some(word) = words.next() {
            let flags: Vec<char> = match word {
                // cobra `StringSlice`: comma-separated values, the flag can be repeated.
                "--icons-exclude" => {
                    let Some(value) = words.next() else {
                        return self.fail(&origin, "list: flag needs an argument: --icons-exclude".into());
                    };
                    icon_excludes.extend(value.split(','));
                    continue;
                }
                w if w.starts_with("--icons-exclude=") => {
                    icon_excludes.extend(w["--icons-exclude=".len()..].split(','));
                    continue;
                }
                "--config" => vec!['c'],
                "--tmux" | "--zellij" => vec!['t'],
                "--zoxide" => vec!['z'],
                "--tmuxinator" | "--layout" => vec!['T'],
                "--hide-attached" => vec!['H'],
                "--hide-duplicates" => vec!['d'],
                "--blacklisted" => vec!['b'],
                "--icons" => vec!['i'],
                "--json" => vec!['j'],
                "--no-color" => vec!['n'],
                "--format" => return self.fail(&origin, "list: flag needs an argument: --format".into()),
                w if w.starts_with('-') && !w.starts_with("--") && w.len() > 1 => w[1..].chars().collect(),
                w => return self.fail(&origin, format!("list: unexpected argument '{w}'")),
            };
            for f in flags {
                match f {
                    'c' => wanted.config = true,
                    't' => wanted.zellij = true,
                    'z' => wanted.zoxide = true,
                    'T' => wanted.layout = true,
                    'H' => hide_attached = true,
                    'd' => hide_duplicates = true,
                    'b' => blacklisted = true,
                    'i' => icons = true,
                    'j' => json = true,
                    'n' => no_color = true,
                    other => return self.fail(&origin, format!("list: unknown flag -{other}")),
                }
            }
        }
        let template = match template {
            None => None,
            Some(_) if json => return self.fail(&origin, "list: --format cannot be used with --json".into()),
            Some(t) => match format::render_colors(t, no_color) {
                Ok(t) => Some(t),
                Err(e) => return self.fail(&origin, format!("list: {e}")),
            },
        };
        let o = &self.opts;
        let sources = if wanted == none { o.sources } else { wanted };
        let mut input = self.list_input(sources, hide_attached || o.hide_attached, hide_duplicates || o.hide_duplicates);
        input.blacklisted = blacklisted;
        let entries = sources::build_entries(&input);
        let text = if json {
            format::json(&entries, &input)
        } else {
            let lines: Vec<String> = entries
                .iter()
                .map(|e| {
                    let g = self.glyphs.get(e.source);
                    let name = match (icons && !icon_excluded(&icon_excludes, e.source), no_color) {
                        (false, _) => e.name.clone(),
                        (true, true) => format!("{} {}", g.icon, e.name),
                        (true, false) => format!("\x1b[{}m{}\x1b[39m {}", g.color, g.icon, e.name),
                    };
                    match &template {
                        Some(t) => format::format_row(t, e, &name, &input),
                        None => name,
                    }
                })
                .collect();
            lines.join("\n")
        };
        self.answer(&origin, Ok(text))
    }

    /// sesh `root` (`seshcli/root.go:14-30`): `RootName` of the current session's path, or of
    /// `path`. zeshij knows only the paths of the sessions it created (`/cache/paths`, D17), so
    /// scripts can pass `$(pwd)`.
    fn root(&mut self, arg: String, origin: Origin) -> Vec<Effect> {
        let current = self.current.clone().unwrap_or_default();
        let path = if arg.is_empty() { self.paths.get(&current).cloned() } else { Some(paths::expand_path(&arg, &self.home, &*self.env)) };
        let Some(path) = path else {
            return self.fail(&origin, format!("no known path for session {current} (use: root <path>)"));
        };
        if let Some(e) = self.foreign_cwd(&origin, &path) {
            return self.fail(&origin, e);
        }
        self.seq += 1;
        let seq = self.seq;
        let argv = naming::probe_argv(&path);
        self.pending = Some(Pending { seq, origin, command: None, step: Step::Root { path } });
        vec![cmd("probe", argv, &[("seq", seq.to_string())])]
    }

    /// The answer to whoever asked: CLI output and unblock, or the picker's status line.
    fn reply(&mut self, origin: &Origin, result: Result<String, String>) -> Vec<Effect> {
        match origin {
            Origin::Cli(id) => {
                self.blocked.retain(|b| b != id);
                let text = match result {
                    Ok(t) if t.is_empty() => t,
                    Ok(t) => format!("{t}\n"),
                    Err(e) => format!("zeshij: {e}\n"),
                };
                vec![Effect::CliOutput { pipe_id: id.clone(), text }, Effect::CliUnblock(id.clone())]
            }
            _ => {
                if let Err(e) = result {
                    self.status = Some(e);
                }
                Vec::new()
            }
        }
    }

    fn fail(&mut self, origin: &Origin, message: String) -> Vec<Effect> {
        self.answer(origin, Err(message))
    }

    /// A final answer that moves no client.
    fn answer(&mut self, origin: &Origin, result: Result<String, String>) -> Vec<Effect> {
        let mut fx = self.reply(origin, result);
        // An instance launched by the pipe has nothing left to show, once its queue is served.
        if matches!(origin, Origin::Cli(_)) && !self.interacted && self.queue.is_empty() {
            fx.extend(self.close());
        }
        fx
    }

    /// No CLI pipe may stay blocked once this instance switches or closes (D15).
    fn unblock_all(&mut self) -> Vec<Effect> {
        self.queue.clear();
        std::mem::take(&mut self.blocked)
            .into_iter()
            .flat_map(|id| [Effect::CliOutput { pipe_id: id.clone(), text: "zeshij: closed\n".into() }, Effect::CliUnblock(id)])
            .collect()
    }

    fn close(&mut self) -> Vec<Effect> {
        if self.closed {
            return Vec::new();
        }
        let mut fx = self.unblock_all();
        self.closed = true;
        // A probe or zoxide query still running must not move the client after a close.
        self.pending = None;
        fx.push(Effect::Close);
        fx
    }

    // ---- timers, alias, preview ------------------------------------------------------------

    fn arm(&mut self, secs: f64, kind: TimerKind) -> Effect {
        self.timers.push((secs, kind));
        Effect::SetTimeout(secs)
    }

    fn arm_refresh(&mut self) -> Vec<Effect> {
        if self.refresh_armed || self.closed || self.perm != Perm::Granted {
            return Vec::new();
        }
        self.refresh_armed = true;
        vec![self.arm(REFRESH_SECS, TimerKind::Refresh)]
    }

    /// sesh `scheduleAliasAutoConnect`: only for input typed with a key.
    fn schedule_alias(&mut self) -> Vec<Effect> {
        self.alias_seq += 1;
        let defs = alias_defs(&self.config);
        if matcher::exact_alias(&defs, &self.query, &self.filter_opts()).is_none() {
            return Vec::new();
        }
        let delay = self.config.tui.auto_connect_delay_secs();
        if delay <= 0.0 {
            return self.auto_connect();
        }
        let seq = self.alias_seq;
        vec![self.arm(delay, TimerKind::Alias(seq))]
    }

    fn auto_connect(&mut self) -> Vec<Effect> {
        let target = {
            let defs = alias_defs(&self.config);
            matcher::exact_alias(&defs, &self.query, &self.filter_opts()).map(|d| (d.alias.to_lowercase(), d.target.to_string()))
        };
        let Some((alias, target)) = target else {
            return Vec::new();
        };
        // sesh `aliasMatch`: the listed row with that alias, else the `[[session]]` itself.
        let entry = self
            .entries
            .iter()
            .find(|e| e.alias.as_ref().map(|a| a.to_lowercase()) == Some(alias.clone()))
            .cloned()
            .or_else(|| self.config_entry(&target));
        match entry {
            Some(e) if self.can_connect() => self.connect_entry(e, Origin::Picker, None),
            _ => Vec::new(),
        }
    }

    /// Zellij's floating panes are half the screen wide, often below sesh's 100-column
    /// minimum: say so instead of ignoring the key.
    fn toggle_preview(&mut self) {
        self.preview_on = !self.preview_on;
        self.preview.key = None;
        if self.preview_on && !self.preview_fits() {
            let min = self.config.tui.preview_min_cols();
            self.status = Some(format!("Preview needs a pane at least {min} columns wide ([tui] preview_min_width)"));
        }
    }

    fn preview_fits(&self) -> bool {
        self.preview_on
            && ui::preview_split(self.cols, self.config.tui.preview_width_pct(), self.config.tui.preview_min_cols()).is_some()
    }

    /// Schedules a preview when the selected row changed (sesh `schedulePreview`, 60 ms).
    fn sync_preview(&mut self) -> Vec<Effect> {
        if self.closed || !self.preview_fits() {
            return Vec::new();
        }
        let key = self.preview_key();
        if key == self.preview.key {
            return Vec::new();
        }
        self.preview.key = key;
        self.preview.seq += 1;
        self.preview.text = None;
        self.preview.fallback = None;
        self.preview.panes.clear();
        self.preview.tab = None;
        if self.preview.key.is_none() {
            return Vec::new();
        }
        let seq = self.preview.seq;
        vec![self.arm(PREVIEW_DEBOUNCE_SECS, TimerKind::Preview(seq))]
    }

    fn start_preview(&mut self) -> Vec<Effect> {
        let Some(e) = self.selected_entry() else {
            return Vec::new();
        };
        if self.preview_key() != self.preview.key {
            return Vec::new();
        }
        match self.preview_job(&e, self.tab) {
            PreviewJob::Text(text) => {
                let keys = if e.source == Source::Dead { "\n\nenter: resurrect\nctrl+x: delete" } else { "" };
                self.preview.text = Some(text + keys);
                Vec::new()
            }
            PreviewJob::Run { argv, fallback, panes } => {
                self.preview.fallback = fallback;
                self.preview.panes = panes;
                vec![cmd("preview", argv, &[("seq", self.preview.seq.to_string())])]
            }
        }
    }

    /// sesh `Previewer.Preview` for one entry (`previewer/previewer.go`); `tab` = a sub-row (D40).
    fn preview_job(&self, e: &Entry, tab: Option<usize>) -> PreviewJob {
        let path = e.path.clone();
        let shown_path = path.as_deref().map(|p| paths::shorten_home(p, &self.home));
        // sesh `Preview(name)` tries its tmux strategy first, for every row
        // (`previewer/previewer.go`): a row named like a live session shows that session's
        // screen, `tmux capture-pane -e -p` there. `dump-screen` works without clients too.
        let live_name = match e.source {
            Source::Zellij => Some(e.name.clone()),
            Source::Config | Source::Layout => {
                naming::zellij_session_name(&e.name, &self.opts.session_separator, self.budget).ok()
            }
            Source::Dead | Source::Zoxide => None,
        };
        // Every pane of the tab, as tmux `choose-tree` previews a window (D34): one command dumps
        // them in order, each screen followed by RS; the session name is an argument, not code.
        // The tab of the sub-row, else the active one; without clients there is none: the first
        // (D20, P16). ponytail: Zellij attaches to the last active tab, which `SessionInfo` does
        // not expose; right for one-tab sessions.
        let live = live_name.and_then(|n| self.live.iter().find(|s| s.name == n)).and_then(|s| {
            let panes = s.panes.get(tab.or(s.active_tab).unwrap_or(0)).filter(|p| !p.is_empty())?;
            Some((s, panes))
        });
        if let Some((s, panes)) = live {
            let dump = "s=$1; shift; for p; do zellij -s \"$s\" action dump-screen --pane-id \"terminal_$p\" --ansi || exit; printf '\\036'; done";
            let mut argv = ["sh", "-c", dump, "sh", &s.name].map(String::from).to_vec();
            argv.extend(panes.iter().map(|p| p.id.to_string()));
            let fallback = Some(tabs_card(&s.name, shown_path.as_deref(), &s.tabs));
            return PreviewJob::Run { argv, fallback, panes: panes.clone() };
        }
        match e.source {
            Source::Layout => {
                let tabs = self.layouts.iter().find(|l| !l.builtin && l.name == e.name).map(|l| l.tabs.clone()).unwrap_or_default();
                PreviewJob::Text(tabs_card(&e.name, Some("Zellij layout"), &tabs))
            }
            Source::Zellij => PreviewJob::Text(tabs_card(&e.name, shown_path.as_deref(), &e.tabs)),
            Source::Dead => {
                let ago = e.dead_age_secs.map(human_age).unwrap_or_default();
                PreviewJob::Text(format!("\x1b[1m{}\x1b[22m\n\x1b[2mexited {ago}\x1b[22m", e.name))
            }
            Source::Config | Source::Zoxide => match path {
                None => PreviewJob::Text(String::new()),
                Some(path) => PreviewJob::Run { argv: self.preview_argv(e.config_index, &path), fallback: None, panes: Vec::new() },
            },
        }
    }

    /// The preview command of a directory: `layout::resolve` (the `[[session]]`, then
    /// `[[wildcard]]`, then `[default_session]` preview command, else `ls {}`).
    fn preview_argv(&self, config_index: Option<usize>, path: &str) -> Vec<String> {
        let session = config_index.and_then(|i| self.config.sessions.get(i));
        let wildcard = sources::find_wildcard(&self.config, path, &self.home, &*self.env);
        let template = layout::resolve(&self.config, session, wildcard, path).preview;
        // sesh runs preview commands with `$SHELL -c` (`shell/shell.go:155-198`).
        let shell = (self.env)("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "sh".into());
        vec![shell, "-c".into(), paths::shell_substitute(&template, path)]
    }

    fn on_preview(&mut self, seq: Option<u64>, exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        if seq != Some(self.preview.seq) {
            return Vec::new();
        }
        self.preview.tab = screens(exit, out, std::mem::take(&mut self.preview.panes));
        if self.preview.tab.is_none() {
            let text = preview_text(exit, out, err, self.preview.fallback.take());
            self.preview.text = Some(text.unwrap_or_else(|why| format!("Preview unavailable: {why}")));
        }
        Vec::new()
    }

    /// sesh `preview` (`seshcli/preview.go`): the picker's preview of the entry called `arg` (a
    /// name `list` prints, with or without the glyph of `-i`), else of the directory `arg`, else
    /// nothing, as in sesh. `-w`/`--watch` and `--interval` give one frame: Zellij does not tell
    /// a plugin that `zellij pipe` exited, so a watch would never stop (D29, P22).
    fn preview_pipe(&mut self, arg: String, origin: Origin) -> Vec<Effect> {
        let name = match without_preview_flags(&arg) {
            Ok(name) => name,
            Err(e) => return self.fail(&origin, e),
        };
        if name.is_empty() {
            return self.fail(&origin, "preview needs a session name or a directory".into());
        }
        let name = self.remove_icon(&name);
        let Some(e) = self.preview_entry(&name) else {
            let path = paths::expand_path(&name, &self.home, &*self.env);
            if let Some(e) = self.foreign_cwd(&origin, &path) {
                return self.fail(&origin, e);
            }
            self.seq += 1;
            let seq = self.seq;
            let argv = naming::probe_argv(&path);
            self.pending = Some(Pending { seq, origin, command: None, step: Step::PreviewDir { path } });
            return vec![cmd("probe", argv, &[("seq", seq.to_string())])];
        };
        let job = self.preview_job(&e, None);
        self.run_pipe_preview(job, origin)
    }

    fn run_pipe_preview(&mut self, job: PreviewJob, origin: Origin) -> Vec<Effect> {
        match job {
            PreviewJob::Text(text) => self.answer(&origin, Ok(text)),
            PreviewJob::Run { argv, fallback, panes } => {
                self.seq += 1;
                let seq = self.seq;
                self.pending = Some(Pending { seq, origin, command: None, step: Step::Preview { fallback, panes } });
                vec![cmd("pipe-preview", argv, &[("seq", seq.to_string())])]
            }
        }
    }

    /// The first entry called `name`, the blacklisted ones last. Zoxide rows are left to the
    /// directory branch, as in sesh: a directory that is gone has no preview.
    fn preview_entry(&self, name: &str) -> Option<Entry> {
        let all = Sources { zellij: true, config: true, layout: true, zoxide: false };
        [false, true].into_iter().find_map(|blacklisted| {
            let mut input = self.list_input(all, false, false);
            input.blacklisted = blacklisted;
            sources::build_entries(&input).into_iter().find(|e| e.name == name)
        })
    }

    fn on_pipe_preview(&mut self, seq: Option<u64>, exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        let Some(p) = self.take_pending(seq) else {
            return Vec::new();
        };
        let Step::Preview { fallback, panes } = p.step else {
            return Vec::new();
        };
        // The pipe has no pane to fit: the tab at scale 1, without the padding of the boxes.
        let tab = screens(exit, out, panes).map(|tab| {
            let lines = ui::thumbnail(&tab, usize::MAX, usize::MAX);
            lines.iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n").trim_end().to_string()
        });
        let result = tab.map(Ok).unwrap_or_else(|| preview_text(exit, out, err, fallback)).map_err(|why| {
            let why = if why.is_empty() { format!("the preview command failed (exit {exit:?})") } else { why };
            format!("preview: {why}")
        });
        let mut fx = self.answer(&p.origin, result);
        fx.extend(self.drain());
        fx
    }

    // ---- removal ---------------------------------------------------------------------------

    fn ask_remove(&mut self) {
        let Some(e) = self.selected_entry() else {
            return;
        };
        let current = e.source == Source::Zellij && (e.is_current || self.current.as_deref() == Some(e.name.as_str()));
        match e.source {
            // Killing the current session makes every client of it leave Zellij (critica F2).
            _ if current => self.status = Some("Can't remove the current session".into()),
            Source::Zellij | Source::Dead | Source::Zoxide => self.confirm = Some(Confirm { entry: e, yes: true }),
            Source::Config | Source::Layout => self.status = Some("Only Zellij sessions and zoxide entries can be removed".into()),
        }
    }

    /// sesh `confirm.go:95-116`.
    fn confirm_key(&mut self, mut c: Confirm, key: &KeyWithModifier, ctrl: bool) -> Vec<Effect> {
        match key.bare_key {
            BareKey::Char('c') if ctrl => return self.close(),
            BareKey::Char('y' | 'Y') => return self.remove(c.entry),
            BareKey::Char('n' | 'N' | 'q') | BareKey::Esc => return Vec::new(),
            BareKey::Enter | BareKey::Char('\n') => return if c.yes { self.remove(c.entry) } else { Vec::new() },
            BareKey::Left | BareKey::Right | BareKey::Tab | BareKey::Char('h' | 'l') => c.yes = !c.yes,
            _ => {}
        }
        self.confirm = Some(c);
        Vec::new()
    }

    fn remove(&mut self, e: Entry) -> Vec<Effect> {
        match (e.source, e.path) {
            (Source::Zellij, _) => vec![Effect::Kill { name: e.name }],
            (Source::Dead, _) => vec![Effect::DeleteDead { name: e.name }],
            (Source::Zoxide, Some(p)) => {
                let argv = self.frecency(|f| &f.remove_command, "zoxide remove -- {}", &p);
                vec![cmd("zremove", argv, &[("path", p)])]
            }
            _ => Vec::new(),
        }
    }

    fn ask_rename(&mut self) {
        match self.selected_entry() {
            Some(e) if e.source == Source::Zellij => self.rename = Some(Rename { input: e.name.clone(), old: e.name }),
            Some(_) => self.status = Some("Only live Zellij sessions can be renamed".into()),
            None => {}
        }
    }

    fn rename_key(&mut self, mut r: Rename, key: &KeyWithModifier, ctrl: bool, alt: bool) -> Vec<Effect> {
        match key.bare_key {
            BareKey::Char('c') if ctrl => return self.close(),
            BareKey::Esc => return Vec::new(),
            BareKey::Enter | BareKey::Char('\n') => return self.rename_submit(r),
            BareKey::Backspace => _ = r.input.pop(),
            BareKey::Char('u') if ctrl => r.input.clear(),
            BareKey::Char(c) if !ctrl && !alt => r.input.push(c),
            _ => {}
        }
        self.rename = Some(r);
        Vec::new()
    }

    /// Zellij's own checks (`validate_session_name`, `rename-session`) plus the collision check
    /// it skips with cold caches (zellij-api.md section 5): a clash would orphan the other server.
    fn rename_submit(&mut self, r: Rename) -> Vec<Effect> {
        let new = r.input.trim().to_string();
        if new == r.old {
            return Vec::new();
        }
        let error = if new.is_empty() {
            Some("Session name cannot be empty".to_string())
        } else if new.contains('/') || new == "." || new == ".." {
            Some(format!("Invalid session name: {new}"))
        } else if new.len() > self.budget {
            Some(self.too_long())
        } else if self.live.iter().any(|s| s.name == new) || self.dead.iter().any(|s| s.name == new) {
            Some(format!("A session named {new} already exists"))
        } else {
            None
        };
        if let Some(e) = error {
            self.status = Some(e);
            self.rename = Some(r);
            return Vec::new();
        }
        let argv = ["zellij", "-s", &r.old, "action", "rename-session", &new].map(String::from).to_vec();
        vec![cmd("rename", argv, &[("old", r.old), ("new", new)])]
    }

    fn on_renamed(&mut self, old: String, new: String, exit: Option<i32>, err: &str) -> Vec<Effect> {
        if exit != Some(0) {
            self.status = Some(format!("Couldn't rename session: {}", first_line(err)));
            return Vec::new();
        }
        if self.current.as_deref() == Some(old.as_str()) {
            self.current = Some(new.clone());
        }
        let mut fx = vec![Effect::RefreshSessions];
        if let Some(path) = self.paths.remove(&old) {
            self.paths.insert(new.clone(), path.clone());
            fx.push(Effect::RecordPath { name: new, path });
        }
        fx
    }

    fn new_prompt_key(&mut self, mut n: NewPrompt, key: &KeyWithModifier, ctrl: bool, alt: bool) -> Vec<Effect> {
        let layouts = n.filter.is_some();
        match key.bare_key {
            BareKey::Char('c') if ctrl => return self.close(),
            BareKey::Esc if !layouts => return Vec::new(),
            BareKey::Esc => n.filter = None,
            BareKey::Enter | BareKey::Char('\n') if !layouts => return self.new_prompt_name(n),
            BareKey::Enter | BareKey::Char('\n') => return self.new_prompt_create(n),
            BareKey::Up if layouts => n.cursor = n.cursor.saturating_sub(1),
            BareKey::Char('p' | 'k') if ctrl && layouts => n.cursor = n.cursor.saturating_sub(1),
            BareKey::Down if layouts => n.cursor += 1,
            BareKey::Char('n' | 'j') if ctrl && layouts => n.cursor += 1,
            // The input changes: the filtered list starts again from its top.
            BareKey::Backspace => {
                n.input().pop();
                n.cursor = 0;
            }
            BareKey::Char('u') if ctrl => {
                n.input().clear();
                n.cursor = 0;
            }
            BareKey::Char(c) if !ctrl && !alt => {
                n.input().push(c);
                n.cursor = 0;
            }
            _ => {}
        }
        let last = self.layout_hits(n.filter.as_deref().unwrap_or_default()).len().max(1) - 1;
        n.cursor = n.cursor.min(last);
        self.new_prompt = Some(n);
        Vec::new()
    }

    /// Zellij's `validate_session_name` checks; a name in use connects to that session, as sesh
    /// `connect` (a live one switches, an EXITED one is resurrected).
    fn new_prompt_name(&mut self, mut n: NewPrompt) -> Vec<Effect> {
        let name = n.name.trim().to_string();
        if name.contains('/') || name == "." || name == ".." {
            self.status = Some(format!("Invalid session name: {name}"));
        } else if name.len() > self.budget {
            self.status = Some(self.too_long());
        } else if !name.is_empty() && (self.live.iter().any(|s| s.name == name) || self.dead.iter().any(|s| s.name == name)) {
            let path = self.paths.get(&name).cloned();
            return self.switch_to(name, path, Origin::Picker, true, None);
        } else {
            n.filter = Some(String::new());
            n.cursor = 0;
        }
        self.new_prompt = Some(n);
        Vec::new()
    }

    /// Zellij makes the client exit on a socket path past its limit (`naming::name_budget`).
    fn too_long(&self) -> String {
        format!("Session name too long (max {} bytes)", self.budget)
    }

    fn new_prompt_create(&mut self, mut n: NewPrompt) -> Vec<Effect> {
        let name = Some(n.name.trim().to_string()).filter(|s| !s.is_empty());
        let (layout, builtin) = if self.layouts.is_empty() {
            (None, false)
        } else {
            let hits = self.layout_hits(n.filter.as_deref().unwrap_or_default());
            // A refresh can shorten the list under the cursor.
            n.cursor = n.cursor.min(hits.len().saturating_sub(1));
            match hits.get(n.cursor).and_then(|h| match h.row {
                Row::Item(k) => self.layouts.get(k),
                Row::Alias(_) => None,
            }) {
                Some(l) => (Some(l.name.clone()), l.builtin),
                None => {
                    self.new_prompt = Some(n);
                    return Vec::new();
                }
            }
        };
        let shown = name.clone().unwrap_or_default();
        self.launch(shown, None, Effect::NewSession { name, layout, builtin }, None, Origin::Picker)
    }

    /// `available_layouts` in Zellij's order (its `default_layout` first, then by name), fuzzy
    /// filtered as in its session manager.
    fn layout_hits(&self, filter: &str) -> Vec<Hit> {
        let items: Vec<Candidate> = self.layouts.iter().map(|l| Candidate { name: &l.name, alias: None }).collect();
        matcher::filter(&items, &[], filter, &FilterOptions { alias_prefix: None, separator_aware: false, separator: None })
    }

    fn on_zoxide_removed(&mut self, path: Option<String>, exit: Option<i32>, err: &str) -> Vec<Effect> {
        if exit == Some(0) {
            self.zoxide.retain(|z| Some(&z.path) != path.as_ref());
            self.rebuild();
        } else {
            self.status = Some(format!("Couldn't remove entry: {}", first_line(err)));
        }
        Vec::new()
    }

    // ---- render ----------------------------------------------------------------------------

    /// The pane content: at most `rows` lines of at most `cols` columns (P8).
    pub fn render(&mut self, rows: usize, cols: usize) -> String {
        self.cols = cols;
        if rows == 0 || cols == 0 {
            return String::new();
        }
        let split = if self.preview_on {
            ui::preview_split(cols, self.config.tui.preview_width_pct(), self.config.tui.preview_min_cols())
        } else {
            None
        };
        let list_cols = split.map_or(cols, |(l, _)| l);
        let help = rows >= 8;
        let list_rows = rows.saturating_sub(HEADER_ROWS + help as usize);
        self.list_rows = list_rows.max(1);

        let mut lines = vec![self.prompt_line(list_cols), self.status_line()];
        lines.extend(self.list_lines(list_rows, list_cols));
        lines.truncate(rows - help as usize);
        lines.resize(rows - help as usize, String::new());
        if help {
            let keys = match self.new_prompt.as_ref().map(|n| n.filter.is_some()) {
                Some(false) => "enter choose a layout · esc cancel",
                Some(true) => "enter create · esc back",
                None => "enter connect · ctrl+n new · ctrl+x remove · ctrl+r rename · tab preview · esc close",
            };
            lines.push(format!("\x1b[2m  {keys}\x1b[22m"));
        }
        lines.truncate(rows);
        if let Some(c) = &self.confirm {
            let question = match c.entry.source {
                Source::Dead => "Delete exited session?",
                Source::Zoxide => "Remove from zoxide?",
                _ => "Kill session?",
            };
            let detail = match (c.entry.source, &c.entry.path) {
                (Source::Zoxide, Some(p)) if *p != c.entry.name => Some(p.as_str()),
                _ => None,
            };
            let detail = detail.map(ui::visible);
            let name = ui::visible(&c.entry.name);
            let boxed = ui::confirm_box(question, &name, detail.as_deref(), c.yes, list_cols);
            if boxed.len() > rows.saturating_sub(HEADER_ROWS) {
                // Too small for the dialog: one line in the status row, the keys stay the same.
                if let Some(slot) = lines.get_mut(1) {
                    *slot = format!("  \x1b[33m{question} {name} (y/n)\x1b[39m");
                }
            } else {
                let top = HEADER_ROWS + list_rows.saturating_sub(boxed.len()) / 2;
                for (k, l) in boxed.into_iter().enumerate() {
                    if let Some(slot) = lines.get_mut(top + k) {
                        let left = list_cols.saturating_sub(ui::display_width(&l)) / 2;
                        *slot = format!("{}{l}", " ".repeat(left));
                    }
                }
            }
        }
        if let Some((list_w, preview_w)) = split {
            let border = ui::border_char(self.config.tui.preview_border_kind());
            let text_w = preview_w.saturating_sub(border.is_some() as usize + 1);
            let content = match (&self.preview.tab, &self.preview.text) {
                (Some(tab), _) => ui::thumbnail(tab, list_rows, text_w),
                (None, Some(t)) if t.trim().is_empty() => vec!["\x1b[2mNo preview\x1b[22m".to_string()],
                (None, Some(t)) => ui::clip_lines(t, list_rows, text_w),
                (None, None) => vec!["\x1b[2mLoading preview...\x1b[22m".to_string()],
            };
            for (r, line) in lines.iter_mut().enumerate() {
                let left = ui::pad(&ui::truncate(line, list_w), list_w);
                let right = match (r.checked_sub(HEADER_ROWS), border) {
                    (Some(i), Some(b)) if i < list_rows => format!("\x1b[90m{b}\x1b[39m {}", content.get(i).map_or("", String::as_str)),
                    (Some(i), None) if i < list_rows => format!(" {}", content.get(i).map_or("", String::as_str)),
                    _ => String::new(),
                };
                *line = format!("{left}{right}");
            }
        }
        lines.iter().map(|l| ui::truncate(l, cols)).collect::<Vec<_>>().join("\n")
    }

    fn prompt_line(&self, width: usize) -> String {
        if let Some(r) = &self.rename {
            // ponytail: a name wider than the row is cut at the end, cursor included; fine for names.
            return format!("  \x1b[33mRename {}:\x1b[39m {}\x1b[7m \x1b[27m", ui::visible(&r.old), ui::visible(&r.input));
        }
        if let Some(n) = &self.new_prompt {
            return match &n.filter {
                None => format!("  \x1b[33mNew session:\x1b[39m {}\x1b[7m \x1b[27m", ui::visible(&n.name)),
                Some(f) => {
                    let name = n.name.trim();
                    let name = if name.is_empty() { "a random name".into() } else { ui::visible(name) };
                    format!("  \x1b[33mLayout for {name}:\x1b[39m {}\x1b[7m \x1b[27m", ui::visible(f))
                }
            };
        }
        let prompt = ui::visible(&self.config.tui.prompt);
        if self.query.is_empty() {
            return format!("  {prompt}\x1b[7m \x1b[27m\x1b[2m{}\x1b[22m", ui::visible(&self.config.tui.placeholder));
        }
        let query = ui::visible(&self.query);
        // As a text input, a query wider than the row shows its end and the cursor.
        let room = width.saturating_sub(2 + ui::display_width(&prompt) + 1);
        let shown = if ui::display_width(&query) <= room {
            query
        } else {
            let mut tail = Vec::new();
            let mut used = 1; // the leading `…`
            for c in query.chars().rev() {
                used += ui::display_width(c.encode_utf8(&mut [0; 4]));
                if used > room {
                    break;
                }
                tail.push(c);
            }
            format!("…{}", tail.into_iter().rev().collect::<String>())
        };
        format!("  {prompt}{shown}\x1b[7m \x1b[27m")
    }

    fn status_line(&self) -> String {
        let text = if let Some(s) = &self.status {
            s.clone()
        } else if !self.sessions_loaded || !matches!(self.config_load, ConfigLoad::Ready) {
            if self.perm == Perm::Denied { self.messages.last().cloned().unwrap_or_default() } else { "Loading sessions...".into() }
        } else if let Some(m) = self.messages.first() {
            let more = self.messages.len() - 1;
            if more > 0 { format!("{} (+{more})", first_line(m)) } else { first_line(m).to_string() }
        } else if matcher::mode(&self.query, &self.filter_opts()).0 == Mode::Alias && alias_defs(&self.config).is_empty() {
            "No aliases configured".into()
        } else {
            String::new()
        };
        if text.is_empty() { String::new() } else { format!("  \x1b[33m{}\x1b[39m", ui::visible(&text)) }
    }

    fn list_lines(&mut self, list_rows: usize, width: usize) -> Vec<String> {
        if list_rows == 0 {
            return Vec::new();
        }
        if let Some((filter, cursor)) = self.new_prompt.as_ref().and_then(|n| Some((n.filter.as_deref()?, n.cursor))) {
            return self.layout_lines(filter, cursor, list_rows, width);
        }
        if self.hits.is_empty() {
            let msg = if self.query.is_empty() { "" } else { "  \x1b[2mNo matches\x1b[22m" };
            return vec![msg.to_string()];
        }
        // Display rows: hit indices with a tab of a sub-row (D40), `None` for a group separator
        // (sesh `buildRows`).
        let separate = self.config.tui.group_separator && self.query.is_empty();
        let mut rows: Vec<Option<(usize, Option<usize>)>> = Vec::with_capacity(self.hits.len());
        let mut last_group = None;
        for (i, hit) in self.hits.iter().enumerate() {
            let group = match hit.row {
                Row::Item(k) => self.entries.get(k).map(|e| e.group),
                Row::Alias(_) => None,
            };
            if separate && i > 0 && group != last_group {
                rows.push(None);
            }
            last_group = group;
            rows.push(Some((i, None)));
            rows.extend((0..self.sub_tabs(i)).map(|t| Some((i, Some(t)))));
        }
        let cursor_row = rows.iter().position(|r| *r == Some((self.cursor, self.tab))).unwrap_or(0);
        if cursor_row < self.offset {
            self.offset = cursor_row;
        } else if cursor_row >= self.offset + list_rows {
            self.offset = cursor_row + 1 - list_rows;
        }
        let icons = self.opts.icons.unwrap_or(self.config.tui.show_icons);
        let icon_w = self.icon_column_width();
        let index_mode = matcher::mode(&self.query, &self.filter_opts()).0 == Mode::Index;
        rows.iter()
            .skip(self.offset)
            .take(list_rows)
            .map(|r| match *r {
                None => format!("  \x1b[90m{}\x1b[39m", "─".repeat(width.saturating_sub(2))),
                Some((i, None)) => self.row_line(i, width, icons, icon_w, index_mode),
                Some((i, Some(t))) => self.tab_line(i, t, width, icons, icon_w),
            })
            .collect()
    }

    /// A tab under its session's row (D40): the branch under the name, then the tab name.
    fn tab_line(&self, i: usize, t: usize, width: usize, icons: bool, icon_w: usize) -> String {
        let Some(e) = self.hits.get(i).and_then(|h| match h.row {
            Row::Item(k) => self.entries.get(k),
            Row::Alias(_) => None,
        }) else {
            return String::new();
        };
        let mark = if (i, Some(t)) == (self.cursor, self.tab) { "\x1b[1;32m> \x1b[22;39m" } else { "  " };
        let branch = if t + 1 == e.tabs.len() { '└' } else { '├' };
        let name = e.tabs.get(t).map(|n| ui::visible(n)).unwrap_or_default();
        let indent = " ".repeat(ui::display_width(&self.badges(e, 0, icons, icon_w)));
        ui::truncate(&format!("{mark}{indent}\x1b[90m{branch}\x1b[39m {name}"), width)
    }

    /// The `ctrl+n` layout step: the cursor row stays in view, without a scroll offset.
    fn layout_lines(&self, filter: &str, cursor: usize, list_rows: usize, width: usize) -> Vec<String> {
        const MARK: &str = "\x1b[1;32m> \x1b[22;39m";
        if self.layouts.is_empty() {
            return vec![ui::truncate(&format!("{MARK}default\x1b[2m (Zellij's default layout)\x1b[22m"), width)];
        }
        let hits = self.layout_hits(filter);
        if hits.is_empty() {
            return vec!["  \x1b[2mNo matches\x1b[22m".to_string()];
        }
        let first = cursor.saturating_sub(list_rows - 1);
        hits.iter()
            .enumerate()
            .skip(first)
            .take(list_rows)
            .filter_map(|(i, h)| {
                let Row::Item(k) = h.row else { return None };
                let l = self.layouts.get(k)?;
                let mark = if i == cursor { MARK } else { "  " };
                let name = ui::highlight(&ui::visible(&l.name), &h.positions, "\x1b[1;32m", "\x1b[22;39m");
                let tag = if l.builtin { "\x1b[2m (built-in)\x1b[22m" } else { "" };
                Some(ui::truncate(&format!("{mark}{name}{tag}"), width))
            })
            .collect()
    }

    /// sesh `icon.ColumnWidth`: one width for the whole list.
    fn icon_column_width(&self) -> usize {
        let c = &self.config;
        c.sessions
            .iter()
            .map(|s| &s.icon)
            .chain(c.wildcards.iter().map(|w| &w.icon))
            .chain(c.icons.values().map(|i| &i.icon))
            .map(|i| ui::icon_width(i))
            .fold(1, usize::max)
    }

    /// What a row shows before the name: the icon cell and the alias chip.
    fn badges(&self, e: &Entry, chip_len: usize, icons: bool, icon_w: usize) -> String {
        let mut s = String::new();
        if icons {
            let g = self.glyphs.get(e.source);
            s.push_str(&ui::icon_cell(e.icon.as_deref(), &g.icon, g.color, icon_w));
        }
        if let Some(a) = &e.alias {
            s.push_str(&ui::alias_chip(&ui::visible(a), chip_len, icons));
        }
        s
    }

    fn row_line(&self, i: usize, width: usize, icons: bool, icon_w: usize, index_mode: bool) -> String {
        let hit = &self.hits[i];
        let Some(e) = self.hit_entry(hit) else {
            return String::new();
        };
        let mut s = String::from(if i == self.cursor && self.tab.is_none() { "\x1b[1;32m> \x1b[22;39m" } else { "  " });
        if index_mode {
            s.push_str(&if i < 9 { format!("\x1b[34m{} \x1b[39m", i + 1) } else { "  ".into() });
        }
        s.push_str(&self.badges(&e, hit.chip_len, icons, icon_w));
        s.push_str(&ui::highlight(&ui::visible(&e.name), &hit.positions, "\x1b[1;32m", "\x1b[22;39m"));
        if e.source == Source::Dead && !icons {
            s.push_str("\x1b[2m (exited)\x1b[22m");
        }
        // D40: only the current tab, the sub-rows list them all; without clients a session with
        // more tabs has none (P16).
        let current = match &e.tabs[..] {
            [one] => Some(one),
            tabs => self.live.iter().find(|l| l.name == e.name).and_then(|l| tabs.get(l.active_tab?)),
        };
        if let Some(tab) = current.filter(|_| self.config.tui.show_windows) {
            // Whole or not at all, as sesh shows a window name.
            let w = format!(" {}", ui::visible(tab));
            if ui::display_width(&w) <= width.saturating_sub(ui::display_width(&s)) {
                s.push_str(&format!("\x1b[90m{w}\x1b[39m"));
            }
        }
        ui::truncate(&s, width)
    }
}

fn human_age(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s ago"),
        60..3600 => format!("{}m ago", secs / 60),
        3600..86400 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: char) -> KeyWithModifier {
        KeyWithModifier::new(BareKey::Char(c))
    }

    fn ctrl(c: char) -> KeyWithModifier {
        KeyWithModifier::new(BareKey::Char(c)).with_ctrl_modifier()
    }

    fn bare(k: BareKey) -> KeyWithModifier {
        KeyWithModifier::new(k)
    }

    fn new_app_with(options: &[(&str, &str)], history: &[&str]) -> App {
        let env: HashMap<String, String> = [("HOME", "/home/u"), ("SHELL", "/bin/zsh"), ("XDG_RUNTIME_DIR", "/run/user/1000"), ("ZESHIJ_LAYOUT", "dev")]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let opts = options.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        App::new(&opts, Box::new(move |k| env.get(k).cloned()), history.iter().map(|s| s.to_string()).collect(), HashMap::new())
    }

    fn new_app() -> App {
        new_app_with(&[], &[])
    }

    fn live(name: &str, current: bool) -> SessionData {
        SessionData { name: name.into(), is_current: current, tabs: vec!["Tab #1".into()], age_secs: 10, ..SessionData::default() }
    }

    /// Terminal `id`, 10x3, at column `x` of the tab.
    fn pane_at(id: u32, x: usize) -> ui::PaneBox {
        ui::PaneBox { id, x, y: 0, cols: 10, rows: 3 }
    }

    fn ctx(op: &str, extra: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut c = BTreeMap::from([("zeshij".to_string(), op.to_string())]);
        for (k, v) in extra {
            c.insert(k.to_string(), v.to_string());
        }
        c
    }

    fn run_of<'a>(fx: &'a [Effect], op: &str) -> Option<(&'a Vec<String>, &'a BTreeMap<String, String>)> {
        fx.iter().find_map(|e| match e {
            Effect::RunCommand { argv, ctx } if ctx.get("zeshij").map(String::as_str) == Some(op) => Some((argv, ctx)),
            _ => None,
        })
    }

    fn no_args() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// Permissions, sessions, the config read (`None` = no file) and the zoxide list.
    fn boot(app: &mut App, config: Option<&str>, zoxide: &str, sessions: Vec<SessionData>) -> Vec<Effect> {
        let mut fx = app.on_permissions(true);
        fx.extend(app.on_sessions(sessions, Vec::new(), Vec::new()));
        let (exit, out) = match config {
            Some(t) => (0, t),
            None => (config::MISSING_FILE_EXIT, ""),
        };
        fx.extend(app.on_command(Some(exit), out.as_bytes(), b"", &ctx("config", &[])));
        fx.extend(app.on_command(Some(0), zoxide.as_bytes(), b"", &ctx("zoxide", &[])));
        fx
    }

    /// D15: no Switch, Create or Close while a CLI pipe blocked earlier is still blocked.
    fn assert_effect_order(fx: &[Effect]) {
        let mut blocked = HashSet::new();
        for e in fx {
            match e {
                Effect::CliBlock(id) => {
                    blocked.insert(id.clone());
                }
                Effect::CliUnblock(id) => {
                    blocked.remove(id);
                }
                Effect::Switch { .. } | Effect::GoToTab(_) | Effect::Create { .. } | Effect::CreateFromLayout { .. } | Effect::NewSession { .. } | Effect::Close => {
                    assert!(blocked.is_empty(), "{e:?} with blocked pipes {blocked:?} in {fx:?}")
                }
                _ => {}
            }
        }
    }

    fn position(fx: &[Effect], pred: impl Fn(&Effect) -> bool) -> usize {
        fx.iter().position(pred).unwrap_or_else(|| panic!("missing effect in {fx:?}"))
    }

    #[test]
    fn permissions_start_loading() {
        let mut app = new_app();
        let fx = app.on_permissions(true);
        assert_eq!(&fx[..2], &[Effect::RenamePane, Effect::RefreshSessions]);
        assert_eq!(run_of(&fx, "config").unwrap().0[4], "/home/u/.config/zeshij/zeshij.toml");
        assert!(fx.contains(&Effect::SetTimeout(REFRESH_SECS)));
        assert!(app.on_permissions(true).is_empty(), "a repeated result is ignored");
    }

    #[test]
    fn the_config_sizes_the_picker_pane() {
        let resized = |config: Option<&str>| {
            let fx = boot(&mut new_app(), config, "", vec![live("main", true)]);
            fx.into_iter().filter(|e| matches!(e, Effect::ResizePane { .. })).collect::<Vec<_>>()
        };
        let resize = |w: Option<&str>, h: Option<&str>| Effect::ResizePane { width: w.map(String::from), height: h.map(String::from) };
        assert_eq!(resized(Some("[tui]\nwidth = 130\n")), [resize(Some("130"), None)]);
        assert_eq!(resized(Some("[tui]\nheight = \"60%\"\n")), [resize(None, Some("60%"))]);
        assert_eq!(resized(Some("[tui]\nprompt = \"$ \"\n")), [], "no size: Zellij's default");
        assert_eq!(resized(None), [], "no config file");
        assert_eq!(resized(Some("[tui]\nwidth = \"wide\"\n")), [], "an invalid config falls back");
    }

    #[test]
    fn pipe_before_permissions_waits_for_readiness() {
        let mut app = new_app();
        let first = app.on_pipe(Origin::Cli("p1".into()), "zeshij", Some("connect work"), &no_args());
        assert_eq!(first, vec![Effect::CliBlock("p1".into()), Effect::SetTimeout(PERM_RETRY_SECS)]);
        let fx = boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        assert_effect_order(&[first, fx.clone()].concat());
        let out = position(&fx, |e| matches!(e, Effect::CliOutput { .. }));
        let switch = position(&fx, |e| *e == Effect::Switch { name: "work".into(), tab: None });
        let history = position(&fx, |e| *e == Effect::RecordHistory { left: "main".into() });
        assert!(history < out && out < switch);
        assert_eq!(fx.last(), Some(&Effect::Close));
        assert!(app.on_timer(PERM_RETRY_SECS).is_empty(), "the result came: no new request");
    }

    /// P24: in a session without clients Zellij drops the result sent during `load`; the
    /// instance stays alive and gets the next pipes, which must not wait forever.
    #[test]
    fn a_lost_permission_result_is_asked_again() {
        let mut app = new_app();
        let first = app.on_pipe(Origin::Cli("p1".into()), "zeshij", Some("list"), &no_args());
        assert_eq!(first, vec![Effect::CliBlock("p1".into()), Effect::SetTimeout(PERM_RETRY_SECS)]);
        let second = app.on_pipe(Origin::Cli("p2".into()), "zeshij", Some("list"), &no_args());
        assert_eq!(second, vec![Effect::CliBlock("p2".into())], "one retry timer at a time");
        assert_eq!(app.on_timer(PERM_RETRY_SECS + 0.002), vec![Effect::RequestPermission]);
        let fx = boot(&mut app, None, "", vec![live("main", true)]);
        assert!(fx.contains(&Effect::CliUnblock("p1".into())) && fx.contains(&Effect::CliUnblock("p2".into())), "{fx:?}");
    }

    #[test]
    fn denied_permissions_answer_queued_pipes() {
        let mut app = new_app();
        let first = app.on_pipe(Origin::Cli("p".into()), "connect", Some("x"), &no_args());
        let fx = app.on_permissions(false);
        assert!(matches!(&fx[0], Effect::CliOutput { text, .. } if text.contains("permissions denied")));
        assert!(fx.contains(&Effect::CliUnblock("p".into())));
        assert_effect_order(&[first, fx].concat());
        assert!(app.on_timer(PERM_RETRY_SECS).is_empty(), "a denial is not asked again");
    }

    #[test]
    fn picker_switches_to_a_live_session() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        app.on_key(&bare(BareKey::Down));
        let fx = app.on_key(&bare(BareKey::Enter));
        assert!(fx.contains(&Effect::Switch { name: "work".into(), tab: None }));
        assert_eq!(fx.last(), Some(&Effect::Close));
        assert_effect_order(&fx);
    }

    #[test]
    fn the_current_session_only_closes_the_picker() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        let fx = app.on_key(&bare(BareKey::Enter));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Switch { .. })), "{fx:?}");
        assert_eq!(fx.last(), Some(&Effect::Close));
    }

    #[test]
    fn config_session_is_created_with_its_layout() {
        let mut app = new_app();
        let cfg = "[[session]]\nname = \"proj\"\npath = \"/srv/proj\"\nstartup_command = \"nvim\"\n";
        boot(&mut app, Some(cfg), "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Message, "connect", Some("proj"), &no_args());
        let (name, cwd, kdl) = fx
            .iter()
            .find_map(|e| match e {
                Effect::Create { name, cwd, kdl } => Some((name.clone(), cwd.clone(), kdl.clone())),
                _ => None,
            })
            .expect("create");
        assert_eq!((name.as_str(), cwd.as_str()), ("proj", "/srv/proj"));
        assert!(kdl.expect("startup needs a layout").contains("nvim"));
        assert!(fx.contains(&Effect::RecordPath { name: "proj".into(), path: "/srv/proj".into() }));
        assert_eq!(run_of(&fx, "zadd").unwrap().0, &vec!["zoxide".to_string(), "add".into(), "--".into(), "/srv/proj".into()]);
        assert_effect_order(&fx);
    }

    #[test]
    fn pipe_command_argument_has_priority() {
        let mut app = new_app();
        let cfg = "[[session]]\nname = \"proj\"\npath = \"/srv/proj\"\nstartup_command = \"nvim\"\n";
        boot(&mut app, Some(cfg), "", vec![live("main", true)]);
        let args = BTreeMap::from([("command".to_string(), "htop".to_string())]);
        let fx = app.on_pipe(Origin::Message, "connect", Some("proj"), &args);
        let kdl = fx.iter().find_map(|e| match e {
            Effect::Create { kdl, .. } => kdl.clone(),
            _ => None,
        });
        let kdl = kdl.expect("layout");
        assert!(kdl.contains("htop") && !kdl.contains("nvim"), "{kdl}");
    }

    /// Boots, then reports the layouts `dev` (user) and `compact` (built-in) with the sessions.
    fn boot_with_layouts(app: &mut App, config: Option<&str>, sessions: Vec<SessionData>) {
        boot(app, config, "", sessions.clone());
        let tabs = vec!["editor".to_string(), "logs".to_string()];
        // A user layout can share a built-in's name (`dev` here): the preview shows the user's.
        let layouts = vec![
            LayoutData { name: "dev".into(), tabs: Vec::new(), builtin: true },
            LayoutData { name: "dev".into(), tabs: tabs.clone(), builtin: false },
            LayoutData { name: "compact".into(), tabs, builtin: true },
        ];
        app.on_sessions(sessions, Vec::new(), layouts);
    }

    fn from_layout(name: &str, cwd: &str, layout: &str) -> Effect {
        Effect::CreateFromLayout { name: name.into(), cwd: cwd.into(), layout: layout.into(), builtin: false }
    }

    fn from_builtin(name: &str, cwd: &str, layout: &str) -> Effect {
        Effect::CreateFromLayout { name: name.into(), cwd: cwd.into(), layout: layout.into(), builtin: true }
    }

    #[test]
    fn a_layout_connects_like_a_tmuxinator_project() {
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        assert_eq!(app.entries.iter().map(Entry::key).collect::<Vec<_>>(), ["zellij:main", "layout:dev"]);
        for c in "dev".chars() {
            app.on_key(&key(c));
        }
        let fx = app.on_key(&bare(BareKey::Enter));
        assert_eq!(fx.first(), Some(&Effect::RecordHistory { left: "main".into() }));
        assert!(fx.contains(&from_layout("dev", "/home/u", "dev")), "{fx:?}");
        assert!(run_of(&fx, "zadd").is_none() && !fx.iter().any(|e| matches!(e, Effect::RecordPath { .. })), "{fx:?}");
        // From the pipe: after the sessions, before the [[session]] blocks (sesh's strategies).
        let mut app = new_app();
        boot_with_layouts(&mut app, Some("[[session]]\nname = \"dev\"\npath = \"/srv\"\n"), vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("connect dev"), &no_args());
        assert!(fx.contains(&from_layout("dev", "/home/u", "dev")), "{fx:?}");
        assert_eq!(cli_text(&fx), "creating session dev\n");
        assert_effect_order(&fx);
        // A session with that name wins, as `tmuxinator start` attaches to it.
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true), live("dev", false)]);
        let fx = app.on_pipe(Origin::Message, "connect", Some("dev"), &no_args());
        assert!(fx.contains(&Effect::Switch { name: "dev".into(), tab: None }), "{fx:?}");
        // `list -i` puts the glyph in front; `connect` takes it away again.
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        let icon = app.glyphs.layout.icon.clone();
        let fx = app.on_pipe(Origin::Message, "connect", Some(&format!("{icon} dev")), &no_args());
        assert!(fx.contains(&from_layout("dev", "/home/u", "dev")), "{fx:?}");
    }

    #[test]
    fn a_session_layout_key_creates_the_session_from_it() {
        let cfg = "[[session]]\nname = \"proj\"\npath = \"/srv/proj\"\nlayout = \"dev\"\nstartup_command = \"nvim\"\nwindows = [\"w\"]\n\
                   [[session]]\nname = \"bar\"\npath = \"/srv/bar\"\nlayout = \"compact\"\n\
                   [[session]]\nname = \"file\"\npath = \"/srv/file\"\nlayout = \"~/l/x.kdl\"\n\
                   [[session]]\nname = \"typo\"\npath = \"/srv/typo\"\nlayout = \"dve\"\n\
                   [[session]]\nname = \"ext\"\npath = \"/srv/ext\"\nlayout = \"dev.kdl\"\n\
                   [[session]]\nname = \"var\"\npath = \"/srv/var\"\nlayout = \"$ZESHIJ_LAYOUT\"\n";
        let connect = |target: &str, args: &BTreeMap<String, String>| {
            let mut app = new_app();
            boot_with_layouts(&mut app, Some(cfg), vec![live("main", true)]);
            app.on_pipe(Origin::Cli("p".into()), "connect", Some(target), args)
        };
        let fx = connect("proj", &no_args());
        assert!(fx.contains(&from_layout("proj", "/srv/proj", "dev")), "startup and windows ignored: {fx:?}");
        assert!(fx.contains(&Effect::RecordPath { name: "proj".into(), path: "/srv/proj".into() }));
        assert!(run_of(&fx, "zadd").is_some(), "a [[session]] path, as without a layout");
        assert_effect_order(&fx);
        // Zellij joins its layout dir to a `File` name: a built-in must go as `BuiltIn`.
        assert!(connect("bar", &no_args()).contains(&from_builtin("bar", "/srv/bar", "compact")), "built-in names are known");
        assert!(connect("ext", &no_args()).contains(&from_layout("ext", "/srv/ext", "dev")), "a .kdl suffix is the same name");
        assert!(connect("var", &no_args()).contains(&from_layout("var", "/srv/var", "dev")), "expanded before the check");
        assert!(connect("file", &no_args()).contains(&from_layout("file", "/srv/file", "/home/u/l/x.kdl")), "paths: expanded only");
        let fx = connect("typo", &no_args());
        assert_eq!(cli_text(&fx), "zeshij: unknown layout 'dve'\n");
        assert!(!fx.iter().any(|e| matches!(e, Effect::Create { .. } | Effect::CreateFromLayout { .. })), "{fx:?}");
        // The `command` argument replaces the layout, as it replaces the startup command.
        let args = BTreeMap::from([("command".to_string(), "htop".to_string())]);
        let fx = connect("proj", &args);
        assert!(fx.iter().any(|e| matches!(e, Effect::Create { kdl: Some(k), .. } if k.contains("htop"))), "{fx:?}");
    }

    #[test]
    fn an_empty_layout_list_refuses_no_name() {
        // The first second of a session: Zellij has not written its session info yet.
        let cfg = "[[session]]\nname = \"proj\"\npath = \"/srv/proj\"\nlayout = \"dev\"\n\
                   [[session]]\nname = \"bar\"\npath = \"/srv/bar\"\nlayout = \"compact\"\n";
        let connect = |target: &str| {
            let mut app = new_app();
            boot(&mut app, Some(cfg), "", vec![live("main", true)]);
            app.on_pipe(Origin::Message, "connect", Some(target), &no_args())
        };
        let fx = connect("proj");
        assert!(fx.contains(&from_layout("proj", "/srv/proj", "dev")), "{fx:?}");
        let fx = connect("bar");
        assert!(fx.contains(&from_builtin("bar", "/srv/bar", "compact")), "Zellij's own names are known: {fx:?}");
    }

    #[test]
    fn layouts_are_refused_where_zellij_would_move_the_cwd() {
        // `translate_plugin_path` maps /host, /data, /cache and /tmp to the plugin's folders.
        let cfg = "[[session]]\nname = \"scratch\"\npath = \"/tmp/scratch\"\nlayout = \"dev\"\n";
        let mut app = new_app();
        boot_with_layouts(&mut app, Some(cfg), vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("p".into()), "connect", Some("scratch"), &no_args());
        assert!(cli_text(&fx).starts_with("zeshij: can't create scratch from a layout in /tmp/scratch"), "{fx:?}");
        assert!(!fx.iter().any(|e| matches!(e, Effect::CreateFromLayout { .. })), "{fx:?}");
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        app.home = "/data/u".into();
        let fx = app.on_pipe(Origin::Cli("q".into()), "connect", Some("dev"), &no_args());
        assert!(cli_text(&fx).starts_with("zeshij: can't create dev from a layout in /data/u"), "{fx:?}");
    }

    #[test]
    fn rows_named_like_a_live_session_preview_its_screen() {
        // sesh `Preview(name)` tries the tmux strategy first, for every row (previewer.go).
        let mut app = new_app_with(&[("preview", "true")], &[]);
        let work = SessionData { panes: vec![vec![pane_at(3, 0)]], ..live("work", false) };
        boot(&mut app, Some("[[session]]\nname = \"work\"\npath = \"/srv/work\"\n"), "", vec![live("main", true), work]);
        app.render(40, 160);
        app.on_key(&bare(BareKey::Down));
        app.on_key(&bare(BareKey::Down));
        assert_eq!(app.selected_key().as_deref(), Some("config:work"));
        let mut fx = app.on_timer(PREVIEW_DEBOUNCE_SECS);
        fx.extend(app.on_timer(PREVIEW_DEBOUNCE_SECS));
        let (argv, _) = run_of(&fx, "preview").expect("capture");
        assert_eq!(argv[3..], ["sh", "work", "3"]);
    }

    #[test]
    fn layouts_show_their_tabs_and_cannot_be_removed() {
        let mut app = new_app_with(&[("preview", "true")], &[]);
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        app.render(40, 160);
        app.on_key(&bare(BareKey::Down));
        assert_eq!(app.selected_key().as_deref(), Some("layout:dev"));
        let fx = app.on_timer(PREVIEW_DEBOUNCE_SECS);
        assert!(run_of(&fx, "preview").is_none(), "{fx:?}");
        let t = app.preview.text.clone().unwrap_or_default();
        assert!(t.contains("dev") && t.contains("2 tabs") && t.contains("logs"), "{t:?}");
        app.on_key(&ctrl('x'));
        assert!(app.confirm.is_none(), "no confirmation for a layout");
        assert!(app.status.as_deref().unwrap_or_default().contains("can be removed"), "{:?}", app.status);
    }

    #[test]
    fn list_t_prints_the_layouts() {
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("a".into()), "zeshij", Some("list -T"), &no_args());
        assert_eq!(cli_text(&fx), "dev\n");
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("b".into()), "zeshij", Some("list --tmuxinator -i"), &no_args());
        let g = &app.glyphs.layout;
        assert_eq!(cli_text(&fx), format!("\x1b[{}m{}\x1b[39m dev\n", g.color, g.icon));
    }

    #[test]
    fn config_name_with_slash_reaches_the_converted_session() {
        let mut app = new_app();
        boot(&mut app, Some("[[session]]\nname = \"a/b\"\npath = \"/x\"\n"), "", vec![live("main", true), live("a\u{2215}b", false)]);
        let fx = app.on_pipe(Origin::Message, "connect", Some("a/b"), &no_args());
        assert!(fx.contains(&Effect::Switch { name: "a\u{2215}b".into(), tab: None }), "{fx:?}");
    }

    #[test]
    fn zoxide_entry_is_probed_then_created() {
        let mut app = new_app();
        boot(&mut app, None, "  12.0 /home/u/code/zeshij\n", vec![live("main", true)]);
        for c in "zeshij".chars() {
            app.on_key(&key(c));
        }
        let fx = app.on_key(&bare(BareKey::Enter));
        let (argv, c) = run_of(&fx, "probe").expect("probe");
        assert_eq!(argv[4], "/home/u/code/zeshij");
        let seq = c["seq"].clone();
        let probe = "/home/u/code/zeshij\n\u{1e}\u{1e}";
        let fx = app.on_command(Some(0), probe.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert!(fx.contains(&Effect::Create { name: "zeshij".into(), cwd: "/home/u/code/zeshij".into(), kdl: None }), "{fx:?}");
    }

    #[test]
    fn pipe_chain_ends_with_no_connection_found() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "connect", Some("nope"), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(naming::NOT_A_DIRECTORY_EXIT), b"", b"", &ctx("probe", &[("seq", &seq)]));
        let (argv, c) = run_of(&fx, "zquery").expect("zoxide query");
        assert_eq!(argv, &vec!["zoxide".to_string(), "query".into(), "--".into(), "nope".into()]);
        let seq = c["seq"].clone();
        let last = app.on_command(Some(1), b"", b"", &ctx("zquery", &[("seq", &seq)]));
        assert_eq!(last[0], Effect::CliOutput { pipe_id: "p".into(), text: "zeshij: no connection found for 'nope'\n".into() });
        assert!(last.contains(&Effect::CliUnblock("p".into())));
        assert_eq!(last.last(), Some(&Effect::Close), "launched by the pipe: nothing left to show");
        assert_effect_order(&[first, fx, last].concat());
    }

    fn cli_text(fx: &[Effect]) -> &str {
        fx.iter()
            .find_map(|e| match e {
                Effect::CliOutput { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .expect("CliOutput")
    }

    /// F22.2: the switch resurrects an EXITED session with a new server, whose socket the binary
    /// waits for, as for a session it creates.
    #[test]
    fn connect_to_an_exited_session_answers_resurrecting() {
        for (target, want) in [("work", "switching to session work\n"), ("old", "resurrecting session old\n")] {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
            app.on_sessions(vec![live("main", true), live("work", false)], vec![DeadSession { name: "old".into(), age_secs: 5 }], Vec::new());
            let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(&format!("connect {target}")), &no_args());
            assert!(fx.contains(&Effect::Switch { name: target.into(), tab: None }), "{fx:?}");
            assert_eq!(cli_text(&fx), want);
        }
    }

    const BRIDGE: &str = "zeshij-bridge-7-1";

    /// P28: the binary's bridges, live or exited, are neither in `list` nor in the picker.
    #[test]
    fn bridges_are_never_listed() {
        let boot_with_bridges = || {
            let mut app = new_app();
            boot(&mut app, None, "", Vec::new());
            let dead = |n: &str| DeadSession { name: n.into(), age_secs: 5 };
            app.on_sessions(
                vec![live("main", true), live(BRIDGE, false), live("work", false)],
                vec![dead("zeshij-bridge-8-2"), dead("old")],
                Vec::new(),
            );
            app
        };
        let app = boot_with_bridges();
        assert_eq!(app.entries.iter().map(Entry::key).collect::<Vec<_>>(), ["zellij:main", "zellij:work", "dead:old"], "picker");
        let mut app = boot_with_bridges();
        let text = cli_text(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("list -t"), &no_args())).to_string();
        assert_eq!(text, "main\nwork\nold\n", "list");
    }

    /// P28: a switch that starts in a bridge doesn't make it the last session.
    #[test]
    fn leaving_a_bridge_is_not_history() {
        let cfg = "[[session]]\nname = \"proj\"\npath = \"/srv/proj\"\n";
        for (target, created) in [("work", false), ("proj", true)] {
            let mut app = new_app();
            boot(&mut app, Some(cfg), "", vec![live(BRIDGE, true), live("work", false)]);
            let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(&format!("connect {target}")), &no_args());
            assert!(fx.iter().any(|e| matches!(e, Effect::Switch { .. } | Effect::Create { .. })), "{fx:?}");
            assert!(!fx.iter().any(|e| matches!(e, Effect::RecordHistory { .. })), "{fx:?}");
            assert_eq!(fx.contains(&Effect::RecordPath { name: "proj".into(), path: "/srv/proj".into() }), created, "{fx:?}");
        }
    }

    /// P28: `/cache/paths` never gets a session named like a bridge.
    #[test]
    fn a_session_named_like_a_bridge_has_no_path() {
        let mut app = new_app();
        let cfg = format!("[[session]]\nname = \"{BRIDGE}\"\npath = \"/srv/x\"\n");
        boot(&mut app, Some(&cfg), "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Message, "connect", Some(BRIDGE), &no_args());
        assert!(fx.iter().any(|e| matches!(e, Effect::Create { name, .. } if name == BRIDGE)), "{fx:?}");
        assert!(!fx.iter().any(|e| matches!(e, Effect::RecordPath { .. })), "{fx:?}");
        assert!(fx.contains(&Effect::RecordHistory { left: "main".into() }));
    }

    /// An instance in a session that `get_session_list` doesn't list yet (P18, the bridge).
    fn fresh_bridge_app() -> App {
        let mut app = new_app();
        app.on_mode(Some(BRIDGE.into()), None);
        boot(&mut app, None, "", vec![live("work", false)]);
        app
    }

    fn waits(fx: &[Effect]) -> bool {
        fx == [Effect::CliBlock("p".into()), Effect::SetTimeout(LISTING_POLL_SECS)]
    }

    /// P18: the layouts of a new session come with its info, about 1 s after it starts.
    #[test]
    fn a_new_session_waits_for_its_layouts() {
        let mut app = fresh_bridge_app();
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("list -T"), &no_args());
        assert!(waits(&first), "{first:?}");
        assert_eq!(app.on_timer(LISTING_POLL_SECS), [Effect::RefreshSessions, Effect::SetTimeout(LISTING_POLL_SECS)]);
        let layouts = vec![LayoutData { name: "dev".into(), ..LayoutData::default() }];
        let fx = app.on_sessions(vec![live(BRIDGE, true), live("work", false)], Vec::new(), layouts);
        assert_eq!(cli_text(&fx), "dev\n");
    }

    #[test]
    fn the_wait_for_the_layouts_is_limited() {
        let mut app = fresh_bridge_app();
        assert!(waits(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("list -T"), &no_args())));
        let polls = (LISTING_MAX_SECS / LISTING_POLL_SECS).round() as usize;
        for _ in 1..polls {
            let fx = app.on_timer(LISTING_POLL_SECS);
            assert!(!fx.iter().any(|e| matches!(e, Effect::CliOutput { .. })), "{fx:?}");
        }
        let last = app.on_timer(LISTING_POLL_SECS);
        assert_eq!(cli_text(&last), "", "after the limit: what there is, no layout");
    }

    #[test]
    fn only_requests_that_use_the_layouts_wait() {
        for payload in ["list", "list -T", "list --layout", "list -cT", "list -T --format {name}", "connect dev", "preview dev"] {
            let mut app = fresh_bridge_app();
            assert!(waits(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args())), "{payload}");
        }
        for payload in ["list -c", "list -t -z", "list --config --format -T", "last", "root /x", "mkdir /x"] {
            let mut app = fresh_bridge_app();
            let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args());
            assert!(fx.len() >= 2 && !fx.contains(&Effect::SetTimeout(LISTING_POLL_SECS)), "{payload}: {fx:?}");
        }
        let mut app = fresh_bridge_app();
        app.on_sessions(vec![live(BRIDGE, true)], Vec::new(), Vec::new());
        let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("list -T"), &no_args());
        assert!(!waits(&fx), "listed: no wait");
    }

    /// The payloads of the binary (`pipe_of` in `cli/src/main.rs`) through `on_pipe` and `drain`:
    /// the target reaches the probe or `mkdir` as typed.
    #[test]
    fn the_binary_payloads_reach_their_target() {
        let cases = [
            ("connect -- /srv/a  b", "probe", "/srv/a  b"),
            ("connect -s -r -- /srv/-r  x", "probe", "/srv/-r  x"),
            ("mkdir -s -- /srv/new  dir", "mkdir", "/srv/new  dir"),
            ("preview -w --interval 1s -- /srv/x  y", "probe", "/srv/x  y"),
        ];
        for (payload, op, path) in cases {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true)]);
            let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args());
            let argv = run_of(&fx, op).unwrap_or_else(|| panic!("{payload}: {fx:?}")).0;
            assert_eq!(argv.last().map(String::as_str), Some(path), "{payload}");
        }
    }

    /// The binary forwards `crate::commands::COMMANDS` (its own test checks its subcommands).
    #[test]
    fn every_shared_command_has_a_handler() {
        // A fresh instance each time: the one a pipe launched closes after answering. Without
        // arguments every command answers at once (an error or an empty list).
        let answer = |cmd: &str| {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true)]);
            cli_text(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(cmd), &no_args())).to_string()
        };
        for cmd in crate::commands::COMMANDS {
            let text = answer(cmd);
            assert!(!text.contains("unknown command") && !text.contains("permissions denied"), "{cmd}: {text}");
        }
        assert!(answer("picker").contains("unknown command"), "the picker is a binary command, not a pipe one");
    }

    #[test]
    fn list_prints_names_with_sesh_flags() {
        let mut app = new_app();
        let cfg = "[[session]]\nname = \"cfg\"\npath = \"/c\"\n";
        boot(&mut app, Some(cfg), "2 /home/u/z\n", vec![live("main", true), live("work", false)]);
        let all = app.on_pipe(Origin::Cli("a".into()), "zeshij", Some("list"), &no_args());
        assert_eq!(cli_text(&all), "main\nwork\ncfg\n~/z\n");
        assert_eq!(all.last(), Some(&Effect::Close), "launched by the pipe: nothing left to show");
        let mut app = new_app();
        boot(&mut app, Some(cfg), "2 /home/u/z\n", vec![live("main", true), live("work", false)]);
        let fx = app.on_pipe(Origin::Cli("b".into()), "zeshij", Some("list -tH --zoxide"), &no_args());
        assert_eq!(cli_text(&fx), "work\n~/z\n");
        let mut app = new_app();
        boot(&mut app, Some(cfg), "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("c".into()), "zeshij", Some("list -c -i"), &no_args());
        let g = &app.glyphs.config;
        assert_eq!(cli_text(&fx), format!("\x1b[{}m{}\x1b[39m cfg\n", g.color, g.icon));
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("d".into()), "zeshij", Some("list -x"), &no_args());
        assert_eq!(cli_text(&fx), "zeshij: list: unknown flag -x\n");
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("e".into()), "zeshij", Some("list -H"), &no_args());
        assert_eq!(cli_text(&fx), "", "empty list: no blank line");
        assert!(fx.contains(&Effect::CliUnblock("e".into())));
    }

    #[test]
    fn root_answers_with_the_root_name() {
        let git = "/r/nu/src\n\u{1e}/r/nu\n\u{1e}worktree /r/nu\nHEAD abc\nbranch refs/heads/main\n\n";
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("nu∕src", true)]);
        app.paths.insert("nu∕src".into(), "/r/nu/src".into());
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("root"), &no_args());
        let (argv, c) = run_of(&first, "probe").expect("probe");
        assert_eq!(argv.last().map(String::as_str), Some("/r/nu/src"));
        let seq = c["seq"].clone();
        let fx = app.on_command(Some(0), git.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert_eq!(cli_text(&fx), "nu\n");
        assert_eq!(fx.last(), Some(&Effect::Close));

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("q".into()), "zeshij", Some("root"), &no_args());
        assert_eq!(cli_text(&fx), "zeshij: no known path for session main (use: root <path>)\n");
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("r".into()), "zeshij", Some("root ~/code"), &no_args());
        let (argv, c) = run_of(&first, "probe").expect("probe");
        assert_eq!(argv.last().map(String::as_str), Some("/home/u/code"));
        let seq = c["seq"].clone();
        let fx = app.on_command(Some(naming::NOT_A_DIRECTORY_EXIT), b"", b"", &ctx("probe", &[("seq", &seq)]));
        assert_eq!(cli_text(&fx), "zeshij: directory not found: /home/u/code\n");
    }

    #[test]
    fn stray_eof_message_closes_only_a_fresh_instance() {
        let mut app = new_app();
        assert_eq!(app.on_pipe(Origin::Cli("p".into()), "file:/zeshij.wasm", None, &no_args()), vec![Effect::Close]);

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_key(&key('a'));
        assert!(app.on_pipe(Origin::Cli("q".into()), "file:/zeshij.wasm", None, &no_args()).is_empty());

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("w", false)]);
        app.on_key(&key('x'));
        let fx = app.on_pipe(Origin::Cli("r".into()), "z", Some("connect w"), &no_args());
        assert!(fx.contains(&Effect::Switch { name: "w".into(), tab: None }));
        assert!(app.on_pipe(Origin::Cli("r".into()), "z", None, &no_args()).is_empty(), "same pipe: stdin lines");
    }

    #[test]
    fn last_follows_the_history() {
        let mut app = new_app_with(&[], &["main", "gone", "work"]);
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        let fx = app.on_pipe(Origin::Message, "last", None, &no_args());
        assert!(fx.contains(&Effect::Switch { name: "work".into(), tab: None }), "{fx:?}");
        assert!(run_of(&fx, "zadd").is_none(), "sesh last does not touch zoxide");

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Message, "zeshij", Some("last"), &no_args());
        assert!(fx.is_empty());
        assert_eq!(app.status.as_deref(), Some("no last session found"));
    }

    #[test]
    fn ctrl_x_refuses_the_current_session_and_confirms_others() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        app.on_key(&ctrl('x'));
        assert!(app.confirm.is_none());
        assert!(app.status.as_deref().unwrap_or_default().contains("current session"));
        app.on_key(&bare(BareKey::Down));
        app.on_key(&ctrl('x'));
        app.on_key(&bare(BareKey::Tab));
        assert!(app.on_key(&bare(BareKey::Enter)).is_empty(), "No is focused");
        app.on_key(&ctrl('x'));
        assert_eq!(app.on_key(&key('y')), vec![Effect::Kill { name: "work".into() }]);
        assert!(app.on_removed("work", Ok(())).contains(&Effect::RefreshSessions));
        app.on_removed("x", Err("boom".into()));
        assert_eq!(app.status.as_deref(), Some("Couldn't remove session: boom"));
    }

    fn type_text(app: &mut App, text: &str) {
        text.chars().for_each(|c| _ = app.on_key(&key(c)));
    }

    #[test]
    fn a_separator_of_more_characters_is_not_read_as_a_slash() {
        let mut app = new_app_with(&[("session_separator", "::")], &[]);
        boot(&mut app, None, "", vec![live("main", true), live("repo::sub", false)]);
        for (query, found) in [("repo::sub", true), ("o::s", true), ("repo/sub", false)] {
            type_text(&mut app, query);
            let shown: Vec<String> = app.hits.iter().filter_map(|h| app.hit_entry(h)).map(|e| e.name).collect();
            assert_eq!(shown == ["repo::sub"], found, "{query}: {shown:?}");
            app.on_key(&bare(BareKey::Esc));
        }
    }

    #[test]
    fn a_slash_in_the_query_finds_a_session_named_with_the_separator() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("repo\u{2215}sub", false)]);
        for query in ["repo/sub", "o/s"] {
            type_text(&mut app, query);
            let shown: Vec<String> = app.hits.iter().filter_map(|h| app.hit_entry(h)).map(|e| e.name).collect();
            assert_eq!(shown, ["repo\u{2215}sub"], "{query}");
            app.on_key(&bare(BareKey::Esc));
        }
    }

    #[test]
    fn ctrl_r_renames_a_live_session_the_current_one_too() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        app.on_sessions(vec![live("main", true), live("work", false)], vec![DeadSession { name: "old".into(), age_secs: 5 }], Vec::new());
        app.paths.insert("main".into(), "/p".into());
        app.on_key(&ctrl('r'));
        assert!(app.render(20, 80).contains("Rename main:\x1b[39m main\x1b[7m"), "the input starts with the name");
        assert!(app.on_key(&bare(BareKey::Enter)).is_empty(), "same name: nothing to do");
        assert!(app.rename.is_none());
        app.on_key(&ctrl('r'));
        let long = "x".repeat(app.budget + 1);
        for (name, msg) in [("work", "already exists"), ("old", "already exists"), ("a/b", "Invalid session name"), (" ", "cannot be empty"), (long.as_str(), "too long")] {
            app.on_key(&ctrl('u'));
            type_text(&mut app, name);
            assert!(app.on_key(&bare(BareKey::Enter)).is_empty(), "{name}");
            assert!(app.status.as_deref().unwrap_or_default().contains(msg), "{name}: {:?}", app.status);
            assert!(app.rename.is_some(), "{name}: the prompt stays open");
        }
        app.on_key(&ctrl('u'));
        type_text(&mut app, "dev");
        let fx = app.on_key(&bare(BareKey::Enter));
        let (argv, c) = run_of(&fx, "rename").expect("rename command");
        assert_eq!(argv, &["zellij", "-s", "main", "action", "rename-session", "dev"]);
        let c = c.clone();
        assert!(app.rename.is_none());
        let fx = app.on_command(Some(0), b"", b"", &c);
        assert!(fx.contains(&Effect::RefreshSessions), "{fx:?}");
        assert!(fx.contains(&Effect::RecordPath { name: "dev".into(), path: "/p".into() }), "the path follows the name");
        assert_eq!(app.current.as_deref(), Some("dev"));
        app.on_command(Some(1), b"", b"boom\n", &c);
        assert_eq!(app.status.as_deref(), Some("Couldn't rename session: boom"));
    }

    #[test]
    fn ctrl_r_refuses_what_is_not_a_live_session_and_esc_cancels() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_sessions(vec![live("main", true)], vec![DeadSession { name: "old".into(), age_secs: 5 }], Vec::new());
        app.on_key(&bare(BareKey::Down));
        app.on_key(&ctrl('r'));
        assert!(app.rename.is_none());
        assert_eq!(app.status.as_deref(), Some("Only live Zellij sessions can be renamed"));
        app.on_key(&bare(BareKey::Up));
        app.on_key(&ctrl('r'));
        app.on_paste("x\n");
        assert!(app.render(20, 80).contains("Rename main:\x1b[39m mainx\x1b[7m"), "a paste goes to the prompt");
        assert!(app.query.is_empty());
        assert!(app.on_key(&bare(BareKey::Esc)).is_empty());
        assert!(app.rename.is_none() && app.query.is_empty(), "esc closes the prompt, the query stays empty");
        assert!(!app.closed);
    }

    fn new_session(name: Option<&str>, layout: Option<&str>, builtin: bool) -> Effect {
        Effect::NewSession { name: name.map(String::from), layout: layout.map(String::from), builtin }
    }

    #[test]
    fn ctrl_j_and_ctrl_k_move_the_cursor_ctrl_n_asks_a_new_session() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        app.on_key(&ctrl('j'));
        assert_eq!(app.cursor, 1);
        app.on_key(&ctrl('k'));
        assert_eq!(app.cursor, 0);
        app.on_key(&ctrl('n'));
        assert_eq!(app.cursor, 0, "ctrl+n no longer moves the cursor");
        assert!(app.render(20, 80).contains("New session:\x1b[39m \x1b[7m"), "the name starts empty");
    }

    #[test]
    fn ctrl_n_creates_a_session_from_the_chosen_layout() {
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        app.on_key(&ctrl('n'));
        type_text(&mut app, " dev2 ");
        assert!(app.on_key(&bare(BareKey::Enter)).is_empty(), "enter goes to the layout step");
        let screen = app.render(20, 80);
        assert!(screen.contains("Layout for dev2:"), "{screen}");
        // Zellij's own order (its `default_layout` first), as in its session manager.
        let rows: Vec<&str> = screen.lines().skip(2).take(3).collect();
        assert!(rows[0].contains("> ") && rows[0].contains("dev") && rows[0].contains("built-in"), "{rows:?}");
        assert!(rows[1].contains("dev") && !rows[1].contains("built-in") && rows[2].contains("compact"), "{rows:?}");
        type_text(&mut app, "cmp");
        let fx = app.on_key(&bare(BareKey::Enter));
        assert_eq!(fx.first(), Some(&Effect::RecordHistory { left: "main".into() }));
        assert!(fx.contains(&new_session(Some("dev2"), Some("compact"), true)), "{fx:?}");
        assert_eq!(fx.last(), Some(&Effect::Close));
        assert_effect_order(&fx);
    }

    #[test]
    fn ctrl_n_with_an_empty_name_lets_zellij_pick_one() {
        let mut app = new_app();
        boot_with_layouts(&mut app, None, vec![live("main", true)]);
        app.on_key(&ctrl('n'));
        type_text(&mut app, "  ");
        app.on_key(&bare(BareKey::Enter));
        assert!(app.render(20, 80).contains("Layout for a random name:"));
        app.on_key(&ctrl('j'));
        let fx = app.on_key(&bare(BareKey::Enter));
        assert!(fx.contains(&new_session(None, Some("dev"), false)), "{fx:?}");
        // Before Zellij lists the layouts: one row, its default layout.
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_key(&ctrl('n'));
        app.on_key(&bare(BareKey::Enter));
        assert!(app.render(20, 80).contains("default\x1b[2m (Zellij's default layout)"));
        let fx = app.on_key(&bare(BareKey::Enter));
        assert!(fx.contains(&new_session(None, None, false)), "{fx:?}");
    }

    #[test]
    fn ctrl_n_with_a_used_name_connects_to_that_session() {
        for (name, switch) in [("work", true), ("old", true), ("main", false)] {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
            app.on_sessions(vec![live("main", true), live("work", false)], vec![DeadSession { name: "old".into(), age_secs: 5 }], Vec::new());
            app.on_key(&ctrl('n'));
            type_text(&mut app, name);
            let fx = app.on_key(&bare(BareKey::Enter));
            assert_eq!(fx.contains(&Effect::Switch { name: name.into(), tab: None }), switch, "{name}: {fx:?}");
            assert!(!fx.iter().any(|e| matches!(e, Effect::NewSession { .. })), "{name}: no layout step");
            assert_eq!(fx.last(), Some(&Effect::Close), "{name}");
        }
    }

    #[test]
    fn ctrl_n_refuses_bad_names_esc_goes_back_and_paste_types() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_key(&ctrl('n'));
        let long = "x".repeat(app.budget + 1);
        for (name, msg) in [("a/b", "Invalid session name"), (".", "Invalid session name"), ("..", "Invalid session name"), (long.as_str(), "too long")] {
            app.on_key(&ctrl('u'));
            app.on_paste(name);
            assert!(app.on_key(&bare(BareKey::Enter)).is_empty(), "{name}");
            assert!(app.status.as_deref().unwrap_or_default().contains(msg), "{name}: {:?}", app.status);
            assert!(app.new_prompt.is_some(), "{name}: the prompt stays open");
        }
        app.on_key(&ctrl('u'));
        app.on_paste("x\n");
        assert!(app.query.is_empty(), "a paste goes to the prompt");
        app.on_key(&bare(BareKey::Enter));
        type_text(&mut app, "zz");
        assert!(app.render(20, 80).contains("Layout for x:\x1b[39m zz"));
        app.on_key(&bare(BareKey::Esc));
        assert!(app.render(20, 80).contains("New session:\x1b[39m x\x1b[7m"), "esc goes back to the name");
        assert!(app.on_key(&bare(BareKey::Esc)).is_empty());
        assert!(app.new_prompt.is_none() && app.query.is_empty() && !app.closed, "esc again cancels");
    }

    #[test]
    fn cursor_stays_on_top_while_sources_arrive() {
        let mut app = new_app();
        app.on_permissions(true);
        let cfg = "[[session]]\nname = \"cfg\"\npath = \"/c\"\n";
        app.on_command(Some(0), cfg.as_bytes(), b"", &ctx("config", &[]));
        app.on_command(Some(0), b"", b"", &ctx("zoxide", &[]));
        app.on_sessions(vec![live("main", true), live("work", false)], Vec::new(), Vec::new());
        assert_eq!(app.cursor, 0, "config arrived first, the sessions went above it");
        app.on_key(&bare(BareKey::Down));
        let picked = app.selected_key();
        app.on_sessions(vec![live("new", false), live("main", true), live("work", false)], Vec::new(), Vec::new());
        assert_eq!(app.selected_key(), picked, "after a key the cursor follows its entry");
    }

    #[test]
    fn tab_and_ctrl_o_toggle_the_preview() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        app.render(40, 160);
        let fx = app.on_key(&bare(BareKey::Tab));
        assert!(app.preview_on);
        assert!(fx.contains(&Effect::SetTimeout(PREVIEW_DEBOUNCE_SECS)), "{fx:?}");
        app.on_key(&ctrl('o'));
        assert!(!app.preview_on);
        app.render(40, 80);
        app.on_key(&bare(BareKey::Tab));
        assert!(app.status.as_deref().unwrap_or_default().contains("100 columns"), "{:?}", app.status);
    }

    #[test]
    fn zoxide_entries_are_removed_with_the_frecency_command() {
        let mut app = new_app();
        boot(&mut app, None, "1 /home/u/old\n", vec![live("main", true)]);
        app.on_key(&bare(BareKey::Down));
        app.on_key(&ctrl('x'));
        let fx = app.on_key(&key('y'));
        let (argv, c) = run_of(&fx, "zremove").expect("remove");
        assert_eq!(argv, &vec!["zoxide".to_string(), "remove".into(), "--".into(), "/home/u/old".into()]);
        let c = c.clone();
        app.on_command(Some(0), b"", b"", &c);
        assert!(app.entries.iter().all(|e| e.source != Source::Zoxide));
    }

    #[test]
    fn timers_are_attributed_by_duration() {
        let mut app = new_app();
        app.on_permissions(true);
        let seq = app.alias_seq;
        app.timers.push((0.15, TimerKind::Alias(seq)));
        assert!(app.on_timer(0.1512).is_empty());
        assert_eq!(app.timers, vec![(REFRESH_SECS, TimerKind::Refresh)]);
        let fx = app.on_timer(1.0031);
        assert_eq!(fx, vec![Effect::RefreshSessions, Effect::SetTimeout(REFRESH_SECS)]);
        app.on_visible(false);
        let fx = app.on_timer(1.002);
        assert!(fx.is_empty(), "no refresh while hidden");
        assert!(app.on_visible(true).contains(&Effect::RefreshSessions));
    }

    #[test]
    fn alias_auto_connects_after_the_delay() {
        let mut app = new_app();
        let cfg = "[[session]]\nname = \"wallpaper\"\npath = \"/w\"\nalias = \"wp\"\nalias_auto_connect = true\n";
        boot(&mut app, Some(cfg), "", vec![live("main", true)]);
        app.on_key(&key('w'));
        let fx = app.on_key(&key('p'));
        assert!(fx.contains(&Effect::SetTimeout(0.15)), "{fx:?}");
        let fx = app.on_timer(0.1504);
        assert!(fx.iter().any(|e| matches!(e, Effect::Create { name, .. } if name == "wallpaper")), "{fx:?}");
    }

    #[test]
    fn esc_clears_the_query_then_closes() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_key(&key('w'));
        assert!(!app.on_key(&bare(BareKey::Esc)).contains(&Effect::Close));
        assert_eq!(app.query, "");
        assert_eq!(app.on_key(&bare(BareKey::Esc)).last(), Some(&Effect::Close));
    }

    #[test]
    fn broken_config_keeps_the_list() {
        let mut app = new_app();
        boot(&mut app, Some("[[session"), "", vec![live("main", true)]);
        assert!(app.messages[0].starts_with("invalid config"), "{:?}", app.messages);
        assert!(app.entries.iter().any(|e| e.name == "main"));
        assert!(app.render(10, 60).contains("invalid config"));
    }

    #[test]
    fn imports_are_read_and_merged() {
        let mut app = new_app();
        app.on_permissions(true);
        app.on_sessions(vec![live("main", true)], Vec::new(), Vec::new());
        let fx = app.on_command(Some(0), b"import = [\"extra.toml\"]\n", b"", &ctx("config", &[]));
        let (argv, c) = run_of(&fx, "import").expect("import read");
        assert_eq!(argv[4], "/home/u/.config/zeshij/extra.toml");
        let c = c.clone();
        let fx = app.on_command(Some(0), b"[[session]]\nname = \"x\"\npath = \"/x\"\n", b"", &c);
        assert!(run_of(&fx, "zoxide").is_some());
        app.on_command(Some(0), b"", b"", &ctx("zoxide", &[]));
        assert!(app.entries.iter().any(|e| e.source == Source::Config && e.name == "x"));
    }

    // ---- F6 review findings ----

    fn first_line_of(out: &str) -> String {
        out.split('\n').next().unwrap_or_default().to_string()
    }

    #[test]
    fn probe_answer_after_close_does_nothing() {
        let mut app = new_app();
        boot(&mut app, None, "1 /home/u/code/zeshij\n", vec![live("main", true)]);
        for c in "zeshij".chars() {
            app.on_key(&key(c));
        }
        let fx = app.on_key(&bare(BareKey::Enter));
        let seq = run_of(&fx, "probe").expect("probe").1["seq"].clone();
        assert!(app.on_key(&ctrl('c')).contains(&Effect::Close));
        let late = app.on_command(Some(0), "/home/u/code/zeshij\n\u{1e}\u{1e}".as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert!(late.is_empty(), "the user closed the picker: {late:?}");
    }

    #[test]
    fn eof_message_named_connect_is_not_a_command() {
        let mut app = new_app();
        assert_eq!(app.on_pipe(Origin::Cli("p".into()), "connect", None, &no_args()), vec![Effect::Close]);
        // `zellij pipe --name last` (no payload) is the only message: still a command.
        let mut app = new_app_with(&[], &["work"]);
        app.on_pipe(Origin::Cli("q".into()), "last", None, &no_args());
        let fx = boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        assert!(fx.contains(&Effect::Switch { name: "work".into(), tab: None }), "{fx:?}");
    }

    #[test]
    fn a_failed_pipe_request_does_not_drop_the_queue() {
        let mut app = new_app();
        app.on_pipe(Origin::Cli("a".into()), "zeshij", Some("connect"), &no_args());
        app.on_pipe(Origin::Cli("b".into()), "zeshij", Some("list"), &no_args());
        let fx = boot(&mut app, None, "", vec![live("main", true)]);
        let a = Effect::CliOutput { pipe_id: "a".into(), text: "zeshij: connect needs a target\n".into() };
        let b = Effect::CliOutput { pipe_id: "b".into(), text: "main\n".into() };
        assert!(fx.contains(&a) && fx.contains(&b), "{fx:?}");
        assert_eq!(fx.last(), Some(&Effect::Close));
    }

    #[test]
    fn zoxide_query_ends_options_and_takes_one_line() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("connect --list"), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(naming::NOT_A_DIRECTORY_EXIT), b"", b"", &ctx("probe", &[("seq", &seq)]));
        let (argv, c) = run_of(&fx, "zquery").expect("zoxide query");
        assert_eq!(argv, &vec!["zoxide".to_string(), "query".into(), "--".into(), "--list".into()]);
        let seq = c["seq"].clone();
        let fx = app.on_command(Some(0), b"/srv/a\n/srv/b\n", b"", &ctx("zquery", &[("seq", &seq)]));
        let (argv, _) = run_of(&fx, "probe").expect("probe of the first line");
        assert_eq!(argv.last().map(String::as_str), Some("/srv/a"));
    }

    #[test]
    fn relative_targets_become_the_probed_directory() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("connect ."), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(0), "/home/u/proj\n\u{1e}\u{1e}".as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert!(fx.contains(&Effect::Create { name: "proj".into(), cwd: "/home/u/proj".into(), kdl: None }), "{fx:?}");
        assert!(fx.contains(&Effect::RecordPath { name: "proj".into(), path: "/home/u/proj".into() }));
    }

    #[test]
    fn mkdir_creates_the_directory_then_connects() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("mkdir ~/newproj"), &no_args());
        let (argv, c) = run_of(&first, "mkdir").expect("mkdir");
        assert_eq!(argv, &["mkdir", "-p", "--", "/home/u/newproj"].map(String::from).to_vec());
        let seq = c["seq"].clone();
        let fx = app.on_command(Some(0), b"", b"", &ctx("mkdir", &[("seq", &seq)]));
        let (argv, c) = run_of(&fx, "probe").expect("then the connect chain");
        assert_eq!(argv.last().map(String::as_str), Some("/home/u/newproj"));
        let seq = c["seq"].clone();
        let last = app.on_command(Some(0), "/home/u/newproj\n\u{1e}\u{1e}".as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert!(last.contains(&Effect::Create { name: "newproj".into(), cwd: "/home/u/newproj".into(), kdl: None }), "{last:?}");
        assert_eq!(cli_text(&last), "creating session newproj\n");
        assert_effect_order(&[first, fx, last].concat());
    }

    #[test]
    fn mkdir_reports_its_error_and_needs_a_path() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("mkdir /root/x"), &no_args());
        let seq = run_of(&first, "mkdir").expect("mkdir").1["seq"].clone();
        let err = b"mkdir: cannot create directory '/root/x': Permission denied\n";
        let fx = app.on_command(Some(1), b"", err, &ctx("mkdir", &[("seq", &seq)]));
        assert_eq!(cli_text(&fx), "zeshij: mkdir: cannot create directory '/root/x': Permission denied\n");
        assert!(run_of(&fx, "probe").is_none(), "no connect after a failed mkdir");
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("q".into()), "zeshij", Some("mkdir --switch"), &no_args());
        assert_eq!(cli_text(&fx), "zeshij: mkdir needs a path\n");
    }

    #[test]
    fn relative_paths_only_from_the_pipe_that_launched_the_instance() {
        // P20: a second pipe served by this instance would resolve them in the first one's cwd.
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("mkdir rel"), &no_args());
        assert_eq!(run_of(&fx, "mkdir").expect("the launching pipe").0.last().map(String::as_str), Some("rel"));
        // Pipes that arrive while the instance loads are served in order by the same instance.
        let mut app = new_app();
        let pipes = [("p", "list -c"), ("q", "mkdir other"), ("r", "root ."), ("t", "connect -r ."), ("u", "preview rel"), ("s", "mkdir /srv/abs")];
        for (id, payload) in pipes {
            app.on_pipe(Origin::Cli(id.into()), "zeshij", Some(payload), &no_args());
        }
        let fx = boot(&mut app, None, "", vec![live("main", true)]);
        let text_of = |id: &str| {
            fx.iter().find_map(|e| match e {
                Effect::CliOutput { pipe_id, text } if pipe_id == id => Some(text.as_str()),
                _ => None,
            })
        };
        let refused = |p: &str| format!("zeshij: relative path '{p}' would resolve in another pipe's directory: use an absolute path\n");
        assert_eq!(text_of("q"), Some(refused("other").as_str()));
        assert_eq!(text_of("r"), Some(refused(".").as_str()));
        assert_eq!(text_of("t"), Some(refused(".").as_str()));
        assert_eq!(text_of("u"), Some(refused("rel").as_str()));
        assert_eq!(run_of(&fx, "mkdir").expect("absolute paths are fine").0.last().map(String::as_str), Some("/srv/abs"));
    }

    #[test]
    fn the_switch_flag_changes_nothing() {
        for payload in ["connect -s work", "connect work --switch", "connect --switch work"] {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
            let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args());
            assert!(fx.contains(&Effect::Switch { name: "work".into(), tab: None }), "{payload}: {fx:?}");
        }
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("mkdir -s /srv/x"), &no_args());
        assert_eq!(run_of(&fx, "mkdir").expect("mkdir").0.last().map(String::as_str), Some("/srv/x"));
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("q".into()), "connect", Some("-s"), &no_args());
        assert_eq!(cli_text(&fx), "zeshij: connect needs a target\n");
    }

    #[test]
    fn connect_root_goes_to_the_root_of_the_target() {
        // sesh `connect --root` (D26): the chain runs on the git top level of the target.
        let porcelain = "worktree /home/u/code/nu\nHEAD abc\nbranch refs/heads/main\n\n";
        let sub = format!("/home/u/code/nu/src\n\u{1e}/home/u/code/nu\n\u{1e}{porcelain}");
        let top = format!("/home/u/code/nu\n\u{1e}/home/u/code/nu\n\u{1e}{porcelain}");
        let payloads = ["connect -r ~/code/nu/src", "connect ~/code/nu/src --root", "connect -rs ~/code/nu/src", "connect -sr ~/code/nu/src"];
        for payload in payloads {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true)]);
            let args = BTreeMap::from([("command".to_string(), "htop".to_string())]);
            let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &args);
            let (argv, c) = run_of(&first, "probe").expect("probe of the target");
            assert_eq!(argv.last().map(String::as_str), Some("/home/u/code/nu/src"), "{payload}");
            let seq = c["seq"].clone();
            let fx = app.on_command(Some(0), sub.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
            let (argv, c) = run_of(&fx, "probe").expect("then the connect chain on the root");
            assert_eq!(argv.last().map(String::as_str), Some("/home/u/code/nu"), "{payload}");
            let seq = c["seq"].clone();
            let last = app.on_command(Some(0), top.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
            let created = last.iter().find_map(|e| match e {
                Effect::Create { name, cwd, kdl } => Some((name.as_str(), cwd.as_str(), kdl.clone().unwrap_or_default())),
                _ => None,
            });
            let (name, cwd, kdl) = created.expect("a session for the root");
            assert_eq!((name, cwd), ("nu", "/home/u/code/nu"), "{payload}");
            assert!(kdl.contains("htop"), "the pipe's command survives the root step: {kdl}");
            assert_eq!(cli_text(&last), "creating session nu\n");
            assert_effect_order(&[first, fx, last].concat());
        }
        // The session of the root exists: switch to it.
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("nu", false)]);
        let first = app.on_pipe(Origin::Cli("q".into()), "zeshij", Some("connect -r /home/u/code/nu/src"), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(0), sub.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        let seq = run_of(&fx, "probe").expect("probe of the root").1["seq"].clone();
        let last = app.on_command(Some(0), top.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert!(last.contains(&Effect::Switch { name: "nu".into(), tab: None }), "{last:?}");
    }

    #[test]
    fn connect_root_without_a_root_connects_to_the_target() {
        // Not a directory: the chain on the name, as sesh when `RootDir` finds nothing.
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("connect -r work"), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(naming::NOT_A_DIRECTORY_EXIT), b"", b"", &ctx("probe", &[("seq", &seq)]));
        assert!(fx.contains(&Effect::Switch { name: "work".into(), tab: None }), "{fx:?}");
        // A directory outside git: the chain on the directory.
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("q".into()), "zeshij", Some("connect -r /srv/plain"), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(0), "/srv/plain\n\u{1e}\u{1e}".as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert_eq!(run_of(&fx, "probe").expect("the chain probes the target").0.last().map(String::as_str), Some("/srv/plain"));
        // The glyph of `list -i` goes before the root lookup (in sesh it makes `-r` do nothing).
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let icon = app.glyphs.zoxide.icon.clone();
        let first = app.on_pipe(Origin::Cli("r".into()), "zeshij", Some(&format!("connect -r {icon} /srv/plain")), &no_args());
        assert_eq!(run_of(&first, "probe").expect("probe").0.last().map(String::as_str), Some("/srv/plain"));
        // `--root` alone has no target.
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("t".into()), "zeshij", Some("connect --root"), &no_args());
        assert_eq!(cli_text(&fx), "zeshij: connect needs a target\n");
    }

    #[test]
    fn a_blacklist_with_a_slash_hides_the_live_session_too() {
        let cfg = "blacklist = [\"^a/b$\"]\n[[session]]\nname = \"a/b\"\npath = \"/c\"\n";
        let list = |payload: &str| {
            let mut app = new_app();
            boot(&mut app, Some(cfg), "", vec![live("main", true), live("a\u{2215}b", false)]);
            cli_text(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args())).to_string()
        };
        assert_eq!(list("list"), "main\n");
        assert_eq!(list("list -b"), "a\u{2215}b\na/b\n");
    }

    #[test]
    fn list_blacklisted_json_and_format() {
        let cfg = "blacklist = [\"^scratch$\"]\n[[session]]\nname = \"cfg\"\npath = \"/c\"\n";
        let list = |payload: &str| {
            let mut app = new_app();
            boot(&mut app, Some(cfg), "2 /home/u/z\n", vec![live("main", true), live("scratch", false)]);
            cli_text(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args())).to_string()
        };
        assert_eq!(list("list"), "main\ncfg\n~/z\n");
        assert_eq!(list("list -b"), "scratch\n");
        assert_eq!(list("list --blacklisted -c"), "", "-b composes with the source flags");
        assert!(list("list -j -c").starts_with(r#"[{"Src":"config","Name":"cfg","Path":"/c","#), "{}", list("list -j -c"));
        assert!(list("list -ib --json").starts_with(r#"[{"Src":"zellij","Name":"scratch","#), "--json ignores -i");
        assert_eq!(list("list -c --format {source}:{session}"), "config:cfg\n");
        assert_eq!(list(r#"list -c --format "{fg:red}{name}{/fg} {path}""#), "\x1b[31mcfg\x1b[39m /c\n");
        assert_eq!(list("list -c --format='{session}\t{path}'"), "cfg\t/c\n");
        let g = Glyphs::default().zellij;
        assert_eq!(list("list -t -i --format [{name}]"), format!("[\x1b[{}m{}\x1b[39m main]\n", g.color, g.icon));
        assert_eq!(list("list -j --format {name}"), "zeshij: list: --format cannot be used with --json\n");
        assert_eq!(list("list --format"), "zeshij: list: flag needs an argument: --format\n");
        // R7-1: cobra takes an empty value (`--format=`, `--format ''`): one empty row per entry.
        assert_eq!(list("list --format="), "\n\n\n");
        assert_eq!(list("list --format ''"), "\n\n\n");
        assert!(list("list --format {fg:orange}x").starts_with("zeshij: list: unsupported format color \"orange\""));
        assert_eq!(list("list --formats"), "zeshij: list: unexpected argument '--formats'\n");
    }

    #[test]
    fn list_no_color() {
        // sesh `-n`/`--no-color` (D27): the glyph and the `{fg:…}` colors without ANSI codes.
        let list = |payload: &str| {
            let mut app = new_app();
            boot(&mut app, None, "", vec![live("main", true)]);
            cli_text(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args())).to_string()
        };
        let g = Glyphs::default().zellij;
        assert_eq!(list("list -t -in"), format!("{} main\n", g.icon), "sesh AddIconNoColor");
        assert_eq!(list("list -t --icons --no-color"), format!("{} main\n", g.icon));
        assert_eq!(list("list -t -n"), "main\n", "without -i there is no glyph to change");
        assert_eq!(list("list -t -in --format {source}:{name}"), format!("zellij:{} main\n", g.icon), "sesh lister TestFormat");
        assert_eq!(list(r#"list -t -n --format "{fg:red}{session}{/fg}|{name}""#), "main|main\n", "sesh renderColors(…, true)");
        assert!(list("list -n --format {fg:orange}x").starts_with("zeshij: list: unsupported format color \"orange\""), "still checked");
        assert_eq!(list("list -jn"), list("list -j"), "--json ignores -n, as sesh skips the formatter");
    }

    #[test]
    fn list_icons_exclude() {
        // sesh `--icons-exclude` (D28): the rows of those sources lose the glyph of `-i`.
        let cfg = "[[session]]\nname = \"cfg\"\npath = \"/c\"\n";
        let list = |payload: &str| {
            let mut app = new_app();
            boot(&mut app, Some(cfg), "2 /home/u/z\n", vec![live("main", true)]);
            let layouts = vec![LayoutData { name: "dev".into(), tabs: Vec::new(), builtin: false }];
            app.on_sessions(vec![live("main", true)], vec![DeadSession { name: "old".into(), age_secs: 5 }], layouts);
            cli_text(&app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(payload), &no_args())).to_string()
        };
        // Sorted sources of the rows printed without a colored glyph.
        let glyphless = |flags: &str| {
            let out = list(&format!("list -i {flags} --format {{source}}|{{name}}"));
            let mut v: Vec<String> = out.lines().filter(|l| !l.contains('\x1b')).map(|l| l.split('|').next().unwrap_or("").to_string()).collect();
            v.sort();
            v
        };
        assert!(glyphless("").is_empty(), "every source has a glyph");
        assert_eq!(glyphless("--icons-exclude zoxide"), ["zoxide"]);
        assert_eq!(glyphless("--icons-exclude=config,zoxide"), ["config", "zoxide"]);
        assert_eq!(glyphless("--icons-exclude config --icons-exclude zoxide"), ["config", "zoxide"], "repeatable");
        assert_eq!(glyphless("--icons-exclude TMUX"), ["dead", "zellij"], "any case; tmux = zellij, exited ones too");
        assert_eq!(glyphless("--icons-exclude dead"), ["dead"]);
        assert_eq!(glyphless("--icons-exclude tmuxinator,foo"), ["layout"], "tmuxinator = layout; unknown names do nothing");
        assert!(glyphless("--icons-exclude=").is_empty());
        let g = Glyphs::default();
        assert_eq!(list("list -t -in --icons-exclude dead"), format!("{} main\nold\n", g.zellij.icon), "with -n");
        assert_eq!(list("list --icons-exclude zoxide"), list("list"), "without -i there is no glyph");
        assert_eq!(list("list -ij --icons-exclude zoxide"), list("list -j"), "--json ignores it");
        assert_eq!(list("list -i --icons-exclude"), "zeshij: list: flag needs an argument: --icons-exclude\n");
    }

    #[test]
    fn pasted_text_extends_the_query() {
        let mut app = new_app();
        boot(&mut app, None, "1 /home/u/code\n", vec![live("main", true)]);
        app.on_paste("co\tde\n");
        assert_eq!(app.query, "code");
    }

    #[test]
    fn index_jump_waits_like_enter() {
        let mut app = new_app();
        app.on_permissions(true);
        app.on_command(Some(config::MISSING_FILE_EXIT), b"", b"", &ctx("config", &[]));
        app.on_command(Some(0), b"1 /home/u/p\n", b"", &ctx("zoxide", &[]));
        app.on_key(&key('#'));
        let fx = app.on_key(&key('1'));
        assert!(run_of(&fx, "probe").is_none(), "sessions not loaded yet: {fx:?}");
    }

    #[test]
    fn long_queries_keep_their_tail_and_the_cursor() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        for c in "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJ".chars() {
            app.on_key(&key(c));
        }
        let line = first_line_of(&app.render(10, 40));
        assert!(line.contains("GHIJ") && line.contains("\x1b[7m \x1b[27m"), "{line:?}");
        assert!(ui::display_width(&line) <= 40);
    }

    #[test]
    fn control_characters_in_prompt_and_query_stay_on_one_line() {
        let mut app = new_app_with(&[("query", "a\nb")], &[]);
        boot(&mut app, Some("[tui]\nprompt = \"x\\ny\"\n"), "", vec![live("main", true)]);
        assert!(app.render(5, 40).split('\n').count() <= 5);
    }

    #[test]
    fn preview_text_is_bounded() {
        let mut app = new_app_with(&[("preview", "true")], &[]);
        boot(&mut app, None, "", vec![live("main", true)]);
        app.preview.seq = 7;
        let huge = format!("{}\n", "x".repeat(2_000_000)).repeat(3) + &"line\n".repeat(5000);
        app.on_preview(Some(7), Some(0), &huge, "");
        let t = app.preview.text.as_deref().unwrap();
        assert!(t.len() < 200_000 && t.lines().count() <= PREVIEW_MAX_LINES, "{} bytes", t.len());
    }

    /// Selects `work` (second row) with the preview open and fires the debounce timer.
    fn preview_of_work(panes: Vec<ui::PaneBox>) -> (App, Vec<Effect>) {
        let mut app = new_app_with(&[("preview", "true")], &[]);
        let work = SessionData { panes: vec![panes], tabs: vec!["editor".into(), "logs".into()], ..live("work", false) };
        boot(&mut app, None, "", vec![live("main", true), work]);
        app.render(40, 160);
        app.on_key(&bare(BareKey::Down));
        let fx = app.on_timer(PREVIEW_DEBOUNCE_SECS);
        (app, fx)
    }

    #[test]
    fn live_session_preview_draws_its_tab() {
        // D34: every pane of the tab, side by side as in Zellij.
        let (mut app, fx) = preview_of_work(vec![pane_at(7, 0), pane_at(8, 10)]);
        let (argv, c) = run_of(&fx, "preview").expect("capture");
        assert_eq!(argv[..2], ["sh", "-c"]);
        assert_eq!(argv[3..], ["sh", "work", "7", "8"], "the session name is an argument, not shell code");
        let c = c.clone();
        app.on_command(Some(0), b"\x1b[1m$ make\x1b[0m\nok\n\x1e$ top\n\x1e", b"", &c);
        assert_eq!(app.preview.tab.as_ref().map(Vec::len), Some(2));
        let screen = app.render(40, 160);
        let row = screen.lines().find(|l| l.contains("$ make")).unwrap_or_default();
        assert!(row.contains("\x1b[1m$ make\x1b[0m   \x1b[90m│\x1b[39m$ top"), "{row:?}");
    }

    #[test]
    fn a_failed_or_empty_capture_shows_the_tabs() {
        for (exit, out) in [(Some(1), ""), (None, ""), (Some(0), "  \n\n"), (Some(0), " \n\x1e\n\x1e")] {
            let (mut app, fx) = preview_of_work(vec![pane_at(7, 0)]);
            let c = run_of(&fx, "preview").expect("capture").1.clone();
            app.on_command(exit, out.as_bytes(), b"zellij: not found", &c);
            let t = app.preview.text.clone().unwrap_or_default();
            assert!(t.contains("2 tabs") && t.contains("logs"), "{exit:?} {out:?}: {t:?}");
        }
    }

    #[test]
    fn a_live_session_without_a_terminal_shows_its_tabs() {
        let (app, fx) = preview_of_work(Vec::new());
        assert!(run_of(&fx, "preview").is_none(), "{fx:?}");
        assert!(app.preview.text.as_deref().unwrap_or_default().contains("editor"));
    }

    #[test]
    fn a_new_selection_drops_the_old_fallback() {
        let (mut app, fx) = preview_of_work(vec![pane_at(7, 0)]);
        let stale = run_of(&fx, "preview").expect("capture").1.clone();
        app.on_key(&bare(BareKey::Up));
        app.on_command(Some(1), b"", b"gone", &stale);
        assert_eq!(app.preview.text, None, "a stale capture changes nothing");
        assert_eq!(app.preview.fallback, None);
    }

    #[test]
    fn the_picker_card_of_an_exited_session_lists_its_keys() {
        let mut app = new_app_with(&[("preview", "true")], &[]);
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_sessions(vec![live("main", true)], vec![DeadSession { name: "old".into(), age_secs: 5 }], Vec::new());
        app.render(40, 160);
        app.on_key(&bare(BareKey::Down));
        assert!(app.selected_key().unwrap_or_default().ends_with("old"), "{:?}", app.selected_key());
        app.on_timer(PREVIEW_DEBOUNCE_SECS);
        let t = app.preview.text.clone().unwrap_or_default();
        assert!(t.contains("exited 5s ago") && t.ends_with("enter: resurrect\nctrl+x: delete"), "{t:?}");
    }

    /// `zellij pipe -- "preview <payload>"`: `work` is live on panes 7 and 8, `secret`
    /// (blacklisted) on pane 9, `old` exited; `cfg` has a preview command, `dev` is a layout, `~/z` a zoxide row,
    /// `~/code/*` a wildcard with `eza {}`.
    fn pipe_preview(payload: &str) -> (App, Vec<Effect>) {
        let mut app = new_app();
        let cfg = "blacklist = [\"^secret$\"]\n[[session]]\nname = \"cfg\"\npath = \"/srv/cfg\"\npreview_command = \"bat {}\"\n\
                   [[wildcard]]\npattern = \"~/code/*\"\npreview_command = \"eza {}\"\n";
        let sessions = vec![
            live("main", true),
            SessionData { panes: vec![vec![pane_at(7, 0), pane_at(8, 10)]], tabs: vec!["editor".into(), "logs".into()], ..live("work", false) },
            SessionData { panes: vec![vec![pane_at(9, 0)]], ..live("secret", false) },
        ];
        boot(&mut app, Some(cfg), "1 /home/u/z\n", sessions.clone());
        let layouts = vec![LayoutData { name: "dev".into(), tabs: vec!["build".into()], builtin: false }];
        app.on_sessions(sessions, vec![DeadSession { name: "old".into(), age_secs: 5 }], layouts);
        let fx = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some(&format!("preview {payload}")), &no_args());
        (app, fx)
    }

    /// The effects of the result of the `pipe-preview` command in `fx`.
    fn answer_pipe_preview(app: &mut App, fx: &[Effect], exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        let c = run_of(fx, "pipe-preview").expect("pipe-preview").1.clone();
        app.on_command(exit, out.as_bytes(), err.as_bytes(), &c)
    }

    #[test]
    fn preview_pipe_shows_the_screen_of_a_live_session() {
        // sesh `preview` (D29): the picker's preview; `-w`/`--interval` give one frame.
        let iconed = format!("{} work", new_app().glyphs.zellij.icon);
        // The tab at scale 1, as the picker draws it (D34).
        let line = "\x1b[90m│\x1b[39m";
        let work = format!("$ make   {line}$ top\nok       {line}\n         {line}\n");
        let work_out = "$ make\nok\n\x1e$ top\n\x1e";
        let cases = [
            ("work", "work 7 8", work_out, work.as_str()),
            (iconed.as_str(), "work 7 8", work_out, &work),
            ("-w --interval 1s work", "work 7 8", work_out, &work),
            ("work --interval=2s --watch", "work 7 8", work_out, &work),
            ("--watch=false -w=true work", "work 7 8", work_out, &work),
            ("secret", "secret 9", "$ make\nok\n\x1e", "$ make\nok\n"),
        ];
        for (payload, args, out, want) in cases {
            let (mut app, fx) = pipe_preview(payload);
            let argv = run_of(&fx, "pipe-preview").unwrap_or_else(|| panic!("{payload}: {fx:?}")).0;
            assert_eq!(argv[4..].join(" "), args, "{payload}");
            let last = answer_pipe_preview(&mut app, &fx, Some(0), out, "");
            assert_eq!(cli_text(&last), want, "{payload}");
            assert_eq!(last.last(), Some(&Effect::Close), "launched by the pipe: nothing left to show");
        }
        let (mut app, fx) = pipe_preview("work");
        let card = cli_text(&answer_pipe_preview(&mut app, &fx, Some(1), "", "no such pane")).to_string();
        assert!(card.contains("2 tabs") && card.contains("logs"), "a failed capture shows the tabs: {card:?}");
    }

    #[test]
    fn preview_pipe_runs_the_preview_command_of_a_directory() {
        let (mut app, fx) = pipe_preview("cfg");
        assert_eq!(run_of(&fx, "pipe-preview").expect("command").0, &["/bin/zsh", "-c", "bat '/srv/cfg'"].map(String::from).to_vec());
        assert_eq!(cli_text(&answer_pipe_preview(&mut app, &fx, Some(0), "README.md\n", "")), "README.md\n");
        // sesh `DirectoryStrategy`, for zoxide rows too: the probe, then the command on a
        // directory. An absolute path keeps its spelling; a relative one becomes the probed one.
        let cases = [
            ("~/z", "/home/u/z", "/home/u/z", "ls '/home/u/z'"),
            ("/srv/link", "/srv/link", "/data/real", "ls '/srv/link'"),
            ("proj", "proj", "/home/u/code/proj", "eza '/home/u/code/proj'"),
        ];
        for (name, probed, resolved, command) in cases {
            let (mut app, fx) = pipe_preview(name);
            let (argv, c) = run_of(&fx, "probe").unwrap_or_else(|| panic!("{name}: {fx:?}"));
            assert_eq!(argv, &naming::probe_argv(probed), "{name}");
            let fx = app.on_command(Some(0), format!("{resolved}\n\u{1e}\u{1e}").as_bytes(), b"", &c.clone());
            assert_eq!(run_of(&fx, "pipe-preview").expect("command").0, &["/bin/zsh", "-c", command].map(String::from).to_vec(), "{name}");
        }
        for (exit, want) in [(Some(naming::NOT_A_DIRECTORY_EXIT), ""), (None, "zeshij: preview: cannot check directory /home/u/z (exit None)\n")] {
            let (mut app, fx) = pipe_preview("~/z");
            let c = run_of(&fx, "probe").expect("probe").1.clone();
            assert_eq!(cli_text(&app.on_command(exit, b"", b"", &c)), want, "{exit:?}");
        }
        // The command's own exit 3 is an error, not "no directory" (R9).
        let results = [
            (Some(0), "a\nb\n", "", "a\nb\n"),
            (Some(3), "", "ls: boom\nmore\n", "zeshij: preview: ls: boom\n"),
            (None, "", "", "zeshij: preview: the preview command failed (exit None)\n"),
        ];
        for (exit, out, err, want) in results {
            let (mut app, fx) = pipe_preview("~/z");
            let c = run_of(&fx, "probe").expect("probe").1.clone();
            let fx = app.on_command(Some(0), "/home/u/z\n\u{1e}\u{1e}".as_bytes(), b"", &c);
            assert_eq!(cli_text(&answer_pipe_preview(&mut app, &fx, exit, out, err)), want, "{exit:?}");
        }
    }

    #[test]
    fn a_cut_line_keeps_whole_escape_sequences() {
        // The `preview` pipe prints the text raw (R9): a cut CSI would eat the next line.
        let sgr = "\x1b[38;5;255m";
        for pad in 0..=sgr.len() {
            let x = "x".repeat(PREVIEW_MAX_LINE_BYTES - pad);
            let t = preview_text(Some(0), &format!("{x}{sgr}yyyy\nnext\n"), "", None).unwrap();
            let (first, second) = t.split_once('\n').unwrap();
            let want = match pad {
                0 => x,
                p if p == sgr.len() => format!("{x}{sgr}\x1b[0m"),
                _ => format!("{x}\x1b[0m"),
            };
            assert_eq!((first, second), (want.as_str(), "next"), "{pad}");
        }
    }

    #[test]
    fn preview_pipe_answers_cards_and_bad_payloads_at_once() {
        let cases = [
            ("dev", "build"),
            ("old", "exited 5s ago"),
            ("", "zeshij: preview needs a session name or a directory\n"),
            ("-w", "zeshij: preview needs a session name or a directory\n"),
            ("work --interval", "zeshij: preview: flag needs an argument: --interval\n"),
        ];
        for (payload, want) in cases {
            let (_, fx) = pipe_preview(payload);
            assert!(run_of(&fx, "pipe-preview").is_none(), "{payload}: {fx:?}");
            let text = cli_text(&fx);
            assert!(text.contains(want) && !text.contains("resurrect"), "{payload}: {text:?}");
        }
    }

    #[test]
    fn render_fits_any_pane() {
        let mut app = new_app_with(&[("preview", "true")], &[]);
        let cfg = "[tui]\nshow_icons = true\nshow_windows = true\ngroup_separator = true\n\
                   [[session]]\nname = \"a very long configured session name that will not fit\"\npath = \"/x\"\nalias = \"lg\"\n";
        let sessions = (0..30).map(|i| live(&format!("s{i}-全角の名前"), i == 0)).collect();
        boot(&mut app, Some(cfg), "3 /home/u/one\n2 /home/u/two\n", sessions);
        app.on_key(&ctrl('x'));
        app.on_key(&bare(BareKey::Down));
        app.on_key(&ctrl('x'));
        for (rows, cols) in [(0, 0), (1, 1), (2, 5), (6, 20), (10, 40), (30, 120), (40, 200)] {
            let out = app.render(rows, cols);
            let lines: Vec<&str> = if out.is_empty() { Vec::new() } else { out.split('\n').collect() };
            assert!(lines.len() <= rows, "{rows}x{cols}: {} lines", lines.len());
            for l in &lines {
                assert!(ui::display_width(l) <= cols, "{rows}x{cols}: {l:?}");
            }
            if rows >= 2 && cols >= 20 {
                assert!(out.contains("Kill session?"), "{rows}x{cols}: the question is always visible\n{out}");
            }
        }
    }

    // ---- tabs as sub-rows (D40) ------------------------------------------------------------

    fn plain(s: &str) -> String {
        Regex::new("\x1b\\[[0-9;]*m").unwrap().replace_all(s, "").into_owned()
    }

    fn down(app: &mut App, times: usize) {
        for _ in 0..times {
            app.on_key(&bare(BareKey::Down));
        }
    }

    fn at(app: &App) -> (Option<String>, Option<usize>) {
        (app.selected_key(), app.tab)
    }

    fn tabbed(name: &str, current: bool, tabs: &[&str], active: Option<usize>) -> SessionData {
        SessionData { tabs: tabs.iter().map(|t| t.to_string()).collect(), active_tab: active, ..live(name, current) }
    }

    /// `main` (current, tabs `a` `b`, on `b`), `work` (`editor` `git` `logs`, on `git`; panes 7, 8,
    /// 9, one per tab), `solo` (one tab, no client), `idle` (tabs `x` `y`, panes 10 and 11, no
    /// client: no active tab, P16).
    fn tabbed_sessions() -> Vec<SessionData> {
        let panes = vec![vec![pane_at(7, 0)], vec![pane_at(8, 0)], vec![pane_at(9, 0)]];
        let work = SessionData { panes, ..tabbed("work", false, &["editor", "git", "logs"], Some(1)) };
        let idle = SessionData { panes: vec![vec![pane_at(10, 0)], vec![pane_at(11, 0)]], ..tabbed("idle", false, &["x", "y"], None) };
        vec![tabbed("main", true, &["a", "b"], Some(1)), work, tabbed("solo", false, &["only"], None), idle]
    }

    /// [`tabbed_sessions`] in a picker with `show_windows` on.
    fn tabbed_app(options: &[(&str, &str)]) -> App {
        tabbed_app_with(options, "")
    }

    /// [`tabbed_app`] with more `zeshij.toml`.
    fn tabbed_app_with(options: &[(&str, &str)], config: &str) -> App {
        let mut app = new_app_with(options, &[]);
        boot(&mut app, Some(&format!("[tui]\nshow_windows = true\n{config}")), "", tabbed_sessions());
        app
    }

    #[test]
    fn sessions_with_more_tabs_list_them_under_their_row() {
        let mut app = tabbed_app(&[]);
        let screen = plain(&app.render(20, 60));
        let rows: Vec<&str> = screen.lines().skip(HEADER_ROWS).take(11).map(str::trim_end).collect();
        // Right of the name only the current tab: one tab is the current one; `idle` has none.
        let want = ["> main b", "  ├ a", "  └ b", "  work git", "  ├ editor", "  ├ git", "  └ logs", "  solo only", "  idle", "  ├ x", "  └ y"];
        assert_eq!(rows, want);
        down(&mut app, 5);
        let screen = plain(&app.render(20, 60));
        assert!(screen.lines().any(|l| l.trim_end() == "> ├ git"), "{screen}");
        for (rows, cols) in [(3, 5), (6, 9), (12, 14)] {
            assert!(app.render(rows, cols).lines().all(|l| ui::display_width(l) <= cols), "{rows}x{cols}");
        }
    }

    #[test]
    fn icons_and_alias_chips_keep_the_branch_under_the_name() {
        let alias = "[[session]]\nname = \"main\"\npath = \"/m\"\nalias = \"mm\"\n";
        for (icons, config) in [("true", ""), ("true", alias), ("false", alias)] {
            let mut app = tabbed_app_with(&[("icons", icons)], config);
            let screen = plain(&app.render(20, 60));
            let rows: Vec<&str> = screen.lines().skip(HEADER_ROWS).take(2).collect();
            let name = rows[0].find("main").unwrap();
            let branch = rows[1].find('├').map(|b| ui::display_width(&rows[1][..b]));
            assert_eq!(branch, Some(ui::display_width(&rows[0][..name])), "icons {icons}, {config:?}: {rows:?}");
        }
    }

    #[test]
    fn enter_on_a_tab_opens_the_session_on_that_tab() {
        let mut app = tabbed_app(&[]);
        down(&mut app, 3);
        assert_eq!(at(&app), (Some("zellij:work".into()), None));
        down(&mut app, 4);
        assert_eq!(at(&app), (Some("zellij:solo".into()), None), "one tab: no sub-row");
        down(&mut app, 10);
        assert_eq!(at(&app), (Some("zellij:idle".into()), Some(1)), "the end stops the cursor");
        for _ in 0..4 {
            app.on_key(&bare(BareKey::Up));
        }
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(2)));
        app.on_key(&ctrl('x'));
        assert_eq!(app.confirm.as_ref().map(|c| c.entry.name.as_str()), Some("work"), "ctrl+x asks about the session");
        app.on_key(&bare(BareKey::Esc));
        let fx = app.on_key(&bare(BareKey::Enter));
        assert!(fx.contains(&Effect::Switch { name: "work".into(), tab: Some(2) }), "{fx:?}");
        assert_eq!(fx.last(), Some(&Effect::Close));
        assert_effect_order(&fx);
    }

    #[test]
    fn a_tab_of_the_current_session_is_shown_in_place() {
        // zoxide is still loading: the CLI `list` waits, blocked, until the picker closes (D15).
        let mut app = new_app();
        app.on_permissions(true);
        app.on_sessions(tabbed_sessions(), Vec::new(), Vec::new());
        app.on_command(Some(config::MISSING_FILE_EXIT), b"", b"", &ctx("config", &[]));
        let first = app.on_pipe(Origin::Cli("p".into()), "zeshij", Some("list"), &no_args());
        assert!(first.contains(&Effect::CliBlock("p".into())), "{first:?}");
        down(&mut app, 2);
        let fx = app.on_key(&bare(BareKey::Enter));
        assert_effect_order(&[first, fx.clone()].concat());
        let moves: Vec<&Effect> = fx.iter().filter(|e| matches!(e, Effect::Switch { .. } | Effect::GoToTab(_) | Effect::Close)).collect();
        assert_eq!(moves, [&Effect::GoToTab(1), &Effect::Close]);
    }

    #[test]
    fn a_current_tab_that_does_not_fit_is_left_out() {
        let mut app = new_app();
        let main = tabbed("main", true, &["averyveryverylongtabname"], None);
        boot(&mut app, Some("[tui]\nshow_windows = true\n"), "", vec![main]);
        let screen = plain(&app.render(10, 24));
        assert_eq!(screen.lines().nth(HEADER_ROWS).map(str::trim_end), Some("> main"), "no +1: there is no other tab");
    }

    #[test]
    fn a_query_lists_the_sessions_without_their_tabs() {
        let mut app = tabbed_app(&[]);
        down(&mut app, 2);
        type_text(&mut app, "o");
        let screen = plain(&app.render(20, 60));
        assert!(!screen.contains('├') && !screen.contains('└'), "{screen}");
        assert_eq!(app.tab, None);
        down(&mut app, 1);
        assert_eq!(app.tab, None);
    }

    #[test]
    fn a_refresh_keeps_the_selected_tab() {
        let mut app = tabbed_app(&[]);
        down(&mut app, 5);
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(1)));
        let work_tabs = |tabs: &[&str]| {
            let s = tabbed_sessions().into_iter();
            s.map(|s| if s.name == "work" { SessionData { tabs: tabs.iter().map(|t| t.to_string()).collect(), ..s } } else { s }).collect()
        };
        app.on_sessions(tabbed_sessions(), Vec::new(), Vec::new());
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(1)));
        app.on_sessions(work_tabs(&["git", "logs"]), Vec::new(), Vec::new());
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(0)), "editor closed: still on git");
        app.on_sessions(work_tabs(&["new", "git", "git"]), Vec::new(), Vec::new());
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(1)), "a tab opened before it");
        down(&mut app, 1);
        app.on_sessions(work_tabs(&["new", "git", "git"]), Vec::new(), Vec::new());
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(2)), "two tabs with one name: the same index");
        app.on_sessions(work_tabs(&["editor"]), Vec::new(), Vec::new());
        assert_eq!(at(&app), (Some("zellij:work".into()), None), "the tab is gone: back to the session's row");
    }

    #[test]
    fn a_tab_row_previews_that_tab() {
        let mut app = tabbed_app(&[("preview", "true")]);
        app.render(40, 160);
        let capture = |app: &mut App, keys: usize| {
            down(app, keys);
            let fx: Vec<Effect> = (0..keys + 1).flat_map(|_| app.on_timer(PREVIEW_DEBOUNCE_SECS)).collect();
            run_of(&fx, "preview").map(|(argv, _)| argv[3..].to_vec())
        };
        assert_eq!(capture(&mut app, 3).unwrap(), ["sh", "work", "8"], "the session's row: its current tab");
        assert_eq!(capture(&mut app, 3).unwrap(), ["sh", "work", "9"], "a tab row: that tab");
        assert_eq!(capture(&mut app, 2).unwrap(), ["sh", "idle", "10"], "no client: the first tab");
    }

    #[test]
    fn the_preview_key_is_not_a_session_name() {
        // `work`'s tab 1 and a session called `work#1`: a jump between them captures again.
        let mut app = new_app_with(&[("preview", "true")], &[]);
        let panes = vec![vec![pane_at(7, 0)], vec![pane_at(8, 0)], vec![pane_at(9, 0)]];
        let work = SessionData { panes, ..tabbed("work", false, &["editor", "git", "logs"], Some(1)) };
        let other = SessionData { panes: vec![vec![pane_at(20, 0)]], ..live("work#1", false) };
        boot(&mut app, None, "", vec![live("main", true), work, other]);
        app.render(6, 160);
        down(&mut app, 3);
        (0..4).for_each(|_| drop(app.on_timer(PREVIEW_DEBOUNCE_SECS)));
        assert_eq!(at(&app), (Some("zellij:work".into()), Some(1)));
        app.on_key(&ctrl('d'));
        assert_eq!(at(&app), (Some("zellij:work#1".into()), None));
        let fx: Vec<Effect> = (0..2).flat_map(|_| app.on_timer(PREVIEW_DEBOUNCE_SECS)).collect();
        assert_eq!(run_of(&fx, "preview").map(|(argv, _)| argv[3..].to_vec()), Some(vec!["sh".into(), "work#1".into(), "20".into()]));
    }
}
