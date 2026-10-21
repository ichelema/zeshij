//! The plugin's state machine (architettura.md §3–§5, decisioni.md D9, D15, D16). Every input is
//! a method that returns the [`Effect`]s for `main.rs` to run; nothing here calls the Zellij
//! host, so the whole flow is tested natively.

use crate::config::{self, Config, FrecencyConfig, Glyphs, PluginOptions, Sources};
use crate::history;
use crate::layout::{self, NewSession};
use crate::matcher::{self, AliasDef, Candidate, FilterOptions, Hit, Mode, Row};
use crate::naming::{self, NamingOptions};
use crate::paths;
use crate::sources::{self, DeadSession, Entry, ListInput, SessionData, Source, ZoxideItem};
use crate::ui;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use zellij_tile::prelude::{BareKey, KeyModifier, KeyWithModifier};

const REFRESH_SECS: f64 = 1.0;
const PREVIEW_DEBOUNCE_SECS: f64 = 0.06;
const HEADER_ROWS: usize = 2;

/// What `main.rs` must do, in order (architettura.md §4).
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    RunCommand { argv: Vec<String>, ctx: BTreeMap<String, String> },
    /// `get_session_list()`, then [`App::on_sessions`].
    RefreshSessions,
    Switch { name: String },
    /// `kdl: None` = `switch_session_with_cwd`, else `switch_session_with_layout`.
    Create { name: String, cwd: String, kdl: Option<String> },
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

#[derive(Default)]
struct Preview {
    key: Option<String>,
    seq: u64,
    text: Option<String>,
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
    sessions_loaded: bool,
    history: Vec<String>,
    paths: HashMap<String, String>,

    entries: Vec<Entry>,
    hits: Vec<Hit>,
    query: String,
    cursor: usize,
    offset: usize,
    status: Option<String>,
    confirm: Option<Confirm>,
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
    interacted: bool,
    closed: bool,
    cols: usize,
    list_rows: usize,
}

fn cmd(op: &str, argv: Vec<String>, extra: &[(&str, String)]) -> Effect {
    let mut ctx = BTreeMap::from([("zesh".to_string(), op.to_string())]);
    for (k, v) in extra {
        ctx.insert(k.to_string(), v.clone());
    }
    Effect::RunCommand { argv, ctx }
}

fn first_line(s: &str) -> &str {
    s.trim().lines().next().unwrap_or("")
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
            sessions_loaded: false,
            history,
            paths,
            entries: Vec::new(),
            hits: Vec::new(),
            query: opts.query.clone(),
            cursor: 0,
            offset: 0,
            status: None,
            confirm: None,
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
            self.messages.push("permissions denied: zesh cannot list or switch sessions".into());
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

    pub fn on_sessions(&mut self, live: Vec<SessionData>, dead: Vec<DeadSession>) -> Vec<Effect> {
        if let Some(cur) = live.iter().find(|s| s.is_current) {
            self.current = Some(cur.name.clone());
        }
        // Ages change every second: rebuild only when what the list shows changes.
        let shown = |l: &[SessionData], d: &[DeadSession]| -> Vec<(String, bool, Vec<String>)> {
            l.iter()
                .map(|s| (s.name.clone(), s.is_current, s.tabs.clone()))
                .chain(d.iter().map(|s| (s.name.clone(), false, Vec::new())))
                .collect()
        };
        let changed = !self.sessions_loaded || shown(&self.live, &self.dead) != shown(&live, &dead);
        self.live = live;
        self.dead = dead;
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
        let mut fx = match ctx.get("zesh").map(String::as_str) {
            Some("config") => self.on_config_main(exit, &out, &err),
            Some("import") => {
                let i = ctx.get("i").and_then(|s| s.parse::<usize>().ok());
                self.on_import(i, exit, &out, &err)
            }
            Some("zoxide") => self.on_zoxide_list(exit, &out, &err),
            Some("probe") => self.on_probe(seq, exit, &out),
            Some("zquery") => self.on_zoxide_query(seq, exit, &out),
            Some("preview") => self.on_preview(seq, exit, &out, &err),
            Some("zremove") => self.on_zoxide_removed(ctx.get("path").cloned(), exit, &err),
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
            BareKey::Char('n' | 'j') if ctrl => self.move_cursor(1),
            BareKey::Char('u') if ctrl => self.move_cursor(-half),
            BareKey::Char('d') if ctrl => self.move_cursor(half),
            BareKey::Char('x') if ctrl => self.ask_remove(),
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
                        if let Some(e) = self.hits.get(d as usize - 1).cloned().and_then(|h| self.hit_entry(&h)) {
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
        }
        let (cmd, arg) = if matches!(name, "connect" | "last") {
            (name.to_string(), payload.unwrap_or("").trim().to_string())
        } else {
            match payload.map(str::trim) {
                None | Some("") => {
                    // The EOF message `zellij pipe` sends after the unblock: when it is what
                    // launched this instance, nobody needs it (D15).
                    return if !self.interacted && matches!(origin, Origin::Cli(_)) {
                        self.close()
                    } else {
                        Vec::new()
                    };
                }
                Some(p) => {
                    let (c, a) = p.split_once(char::is_whitespace).unwrap_or((p, ""));
                    (c.to_string(), a.trim().to_string())
                }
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
                    eprintln!("zesh: invalid config {path}: {e}");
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
        self.config = cfg;
        self.config_load = ConfigLoad::Ready;
        let mut fx = Vec::new();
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
            history: &self.history,
            paths: &self.paths,
            hide_attached,
            hide_duplicates,
            separator: &self.opts.session_separator,
            name_budget: self.budget,
        }
    }

    fn rebuild(&mut self) {
        // Sources answer in any order: until the first key the cursor stays on the top row.
        let keep = if self.interacted { self.selected_key() } else { None };
        let o = &self.opts;
        self.entries = sources::build_entries(&self.list_input(o.sources, o.hide_attached, o.hide_duplicates));
        self.refilter(keep);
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
    }

    fn set_query(&mut self, q: String, by_key: bool) -> Vec<Effect> {
        if q == self.query {
            return Vec::new();
        }
        self.query = q;
        self.cursor = 0;
        self.offset = 0;
        self.refilter(None);
        if by_key { self.schedule_alias() } else { Vec::new() }
    }

    fn move_cursor(&mut self, delta: isize) {
        let last = self.hits.len().saturating_sub(1) as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, last) as usize;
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

    fn connect_selected(&mut self) -> Vec<Effect> {
        // sesh: enter does nothing while the list is loading.
        if self.pending.is_some() || !self.sessions_loaded || !matches!(self.config_load, ConfigLoad::Ready) {
            return Vec::new();
        }
        match self.selected_entry() {
            Some(e) => self.connect_entry(e, Origin::Picker, None),
            None => Vec::new(),
        }
    }

    fn connect_entry(&mut self, e: Entry, origin: Origin, command: Option<String>) -> Vec<Effect> {
        match e.source {
            Source::Zellij | Source::Dead => self.switch_to(e.name, e.path, origin, true),
            Source::Config => {
                let Some(raw) = e.config_index.and_then(|i| self.config.sessions.get(i)).map(|s| s.name.clone()) else {
                    return self.fail(&origin, format!("no [[session]] named {}", e.name));
                };
                match naming::zellij_session_name(&raw, &self.opts.session_separator, self.budget) {
                    Err(m) => self.fail(&origin, m),
                    Ok(name) => match self.find_session(&name) {
                        Some(existing) => self.switch_to(existing, e.path, origin, true),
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
        }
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
            return self.switch_to(name, path, origin, true);
        }
        if let Some(e) = self.config_entry(&target) {
            return self.connect_entry(e, origin, command);
        }
        let path = paths::expand_path(&target, &self.home, &*self.env);
        self.start_probe(path, Some(target), origin, command)
    }

    /// sesh `RemoveIcon`: a leading `<glyph> ` of any source.
    fn remove_icon(&self, name: &str) -> String {
        let g = &self.glyphs;
        [&g.zellij, &g.dead, &g.config, &g.zoxide]
            .iter()
            .find_map(|glyph| name.strip_prefix(&format!("{} ", glyph.icon)))
            .unwrap_or(name)
            .to_string()
    }

    fn last(&mut self, origin: Origin) -> Vec<Effect> {
        let current = self.current.clone().unwrap_or_default();
        let exists = |n: &str| self.live.iter().any(|s| s.name == n) || self.dead.iter().any(|d| d.name == n);
        match history::pick_last(&self.history, &current, exists, &self.blacklist).map(String::from) {
            Some(name) => self.switch_to(name, None, origin, false),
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
        let argv = self.frecency(|f| &f.query_command, "zoxide query {}", &target);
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
            Step::ZoxideQuery { .. } => return Vec::new(),
        };
        let mut fx = match (probe, then_query) {
            (None, Some(target)) => return self.start_zoxide_query(target, p.origin, p.command),
            (None, None) if exit == Some(naming::NOT_A_DIRECTORY_EXIT) => {
                self.fail(&p.origin, format!("directory not found: {path}"))
            }
            (None, None) => self.fail(&p.origin, format!("cannot check directory {path} (exit {exit:?})")),
            (Some(probe), _) => {
                let named = naming::session_name(&probe, &NamingOptions::new(&self.config, &self.home))
                    .and_then(|n| naming::zellij_session_name(&n, &self.opts.session_separator, self.budget));
                match named {
                    Err(e) => self.fail(&p.origin, e),
                    Ok(name) => match self.find_session(&name) {
                        Some(existing) => self.switch_to(existing, Some(path), p.origin, true),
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
        let path = out.trim();
        if exit == Some(0) && !path.is_empty() {
            return self.start_probe(path.to_string(), None, p.origin, p.command);
        }
        let mut fx = self.fail(&p.origin, format!("no connection found for '{target}'"));
        fx.extend(self.drain());
        fx
    }

    /// Effects of moving this client to an existing session, in the order of D15.
    fn switch_to(&mut self, name: String, path: Option<String>, origin: Origin, zoxide_add: bool) -> Vec<Effect> {
        if self.current.as_deref() == Some(name.as_str()) {
            let mut fx = self.reply(&origin, Ok(format!("already in session {name}")));
            if origin == Origin::Picker || !self.interacted {
                fx.extend(self.close());
            }
            return fx;
        }
        let mut fx = Vec::new();
        if let Some(cur) = self.current.clone() {
            fx.push(Effect::RecordHistory { left: cur });
        }
        if let (true, Some(p)) = (zoxide_add, &path) {
            fx.push(cmd("zadd", self.frecency(|f| &f.add_command, "zoxide add {}", p), &[]));
        }
        fx.extend(self.reply(&origin, Ok(format!("switching to session {name}"))));
        fx.extend(self.unblock_all());
        fx.push(Effect::Switch { name });
        fx.extend(self.close());
        fx
    }

    /// Effects of creating a session, in the order of D15.
    fn create(&mut self, name: String, path: String, config_index: Option<usize>, command: Option<String>, origin: Origin) -> Vec<Effect> {
        let mut warning = None;
        let (startup, windows) = {
            let session = config_index.and_then(|i| self.config.sessions.get(i));
            let wildcard = sources::find_wildcard(&self.config, &path, &self.home, &*self.env);
            let resolved = layout::resolve(&self.config, session, wildcard, &path);
            match command {
                // sesh `--command`: priority 0, no windows.
                Some(c) => (Some(c), Vec::new()),
                None => match layout::window_specs(&self.config, &resolved.windows, &path, &self.home, &*self.env) {
                    Ok(w) => (resolved.startup, w),
                    // sesh: an unknown window aborts windows and startup command alike.
                    Err(e) => {
                        eprintln!("zesh: {e}");
                        warning = Some(e);
                        (None, Vec::new())
                    }
                },
            }
        };
        let session = NewSession { name: name.clone(), path: path.clone(), startup, windows };
        let kdl = layout::creation_plan(&session, &self.shell_path(), self.opts.template);
        let mut fx = Vec::new();
        if let Some(cur) = self.current.clone() {
            fx.push(Effect::RecordHistory { left: cur });
        }
        fx.push(Effect::RecordPath { name: name.clone(), path: path.clone() });
        fx.push(cmd("zadd", self.frecency(|f| &f.add_command, "zoxide add {}", &path), &[]));
        let text = match warning {
            Some(w) => format!("creating session {name} ({w})"),
            None => format!("creating session {name}"),
        };
        fx.extend(self.reply(&origin, Ok(text)));
        fx.extend(self.unblock_all());
        fx.push(Effect::Create { name, cwd: path, kdl });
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
            let r = self.queue.remove(0);
            fx.extend(match r.cmd.as_str() {
                "connect" if !r.arg.is_empty() => self.connect_target(r.arg, r.origin, r.command),
                "connect" => self.fail(&r.origin, "connect needs a target".into()),
                "last" => self.last(r.origin),
                "list" => self.list(&r.arg, r.origin),
                "root" => self.root(r.arg, r.origin),
                other => self.fail(
                    &r.origin,
                    format!("unknown command '{other}' (use: connect <target>, last, list [-ctzHdi], root [path])"),
                ),
            });
        }
        fx
    }

    /// sesh `list` (`seshcli/list.go:82-103`): one name per line, in list order. `-c` `-t` `-z`
    /// pick the sources (none = the plugin's `sources`; `-t` = Zellij sessions, live and
    /// exited), `-H` hides the current session, `-d` hides duplicates, `-i` prefixes the colored
    /// source glyph (`icon.go:73-89`), which `connect` strips again.
    fn list(&mut self, args: &str, origin: Origin) -> Vec<Effect> {
        let none = Sources { zellij: false, config: false, zoxide: false };
        let (mut wanted, mut hide_attached, mut hide_duplicates, mut icons) = (none, false, false, false);
        for word in args.split_whitespace() {
            let flags: Vec<char> = match word {
                "--config" => vec!['c'],
                "--tmux" | "--zellij" => vec!['t'],
                "--zoxide" => vec!['z'],
                "--hide-attached" => vec!['H'],
                "--hide-duplicates" => vec!['d'],
                "--icons" => vec!['i'],
                w if w.starts_with('-') && !w.starts_with("--") && w.len() > 1 => w[1..].chars().collect(),
                w => return self.fail(&origin, format!("list: unexpected argument '{w}'")),
            };
            for f in flags {
                match f {
                    'c' => wanted.config = true,
                    't' => wanted.zellij = true,
                    'z' => wanted.zoxide = true,
                    'H' => hide_attached = true,
                    'd' => hide_duplicates = true,
                    'i' => icons = true,
                    other => return self.fail(&origin, format!("list: unknown flag -{other}")),
                }
            }
        }
        let o = &self.opts;
        let sources = if wanted == none { o.sources } else { wanted };
        let input = self.list_input(sources, hide_attached || o.hide_attached, hide_duplicates || o.hide_duplicates);
        let lines: Vec<String> = sources::build_entries(&input)
            .into_iter()
            .map(|e| {
                let g = self.glyphs.get(e.source);
                if icons { format!("\x1b[{}m{}\x1b[39m {}", g.color, g.icon, e.name) } else { e.name }
            })
            .collect();
        self.answer(&origin, Ok(lines.join("\n")))
    }

    /// sesh `root` (`seshcli/root.go:14-30`): `RootName` of the current session's path, or of
    /// `path`. zesh knows only the paths of the sessions it created (`/cache/paths`, D17), so
    /// scripts can pass `$(pwd)`.
    fn root(&mut self, arg: String, origin: Origin) -> Vec<Effect> {
        let current = self.current.clone().unwrap_or_default();
        let path = if arg.is_empty() { self.paths.get(&current).cloned() } else { Some(paths::expand_path(&arg, &self.home, &*self.env)) };
        let Some(path) = path else {
            return self.fail(&origin, format!("no known path for session {current} (use: root <path>)"));
        };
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
                    Err(e) => format!("zesh: {e}\n"),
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
        // An instance launched by the pipe has nothing left to show.
        if matches!(origin, Origin::Cli(_)) && !self.interacted {
            fx.extend(self.close());
        }
        fx
    }

    /// No CLI pipe may stay blocked once this instance switches or closes (D15).
    fn unblock_all(&mut self) -> Vec<Effect> {
        self.queue.clear();
        std::mem::take(&mut self.blocked)
            .into_iter()
            .flat_map(|id| [Effect::CliOutput { pipe_id: id.clone(), text: "zesh: closed\n".into() }, Effect::CliUnblock(id)])
            .collect()
    }

    fn close(&mut self) -> Vec<Effect> {
        if self.closed {
            return Vec::new();
        }
        let mut fx = self.unblock_all();
        self.closed = true;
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
            Some(e) if self.pending.is_none() => self.connect_entry(e, Origin::Picker, None),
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
        let key = self.selected_key();
        if key == self.preview.key {
            return Vec::new();
        }
        self.preview.key = key;
        self.preview.seq += 1;
        self.preview.text = None;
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
        if Some(e.key()) != self.preview.key {
            return Vec::new();
        }
        let path = e.path.clone();
        match e.source {
            Source::Zellij => {
                let mut t = format!("\x1b[1m{}\x1b[22m\n", e.name);
                if let Some(p) = &path {
                    t.push_str(&format!("\x1b[2m{}\x1b[22m\n", paths::shorten_home(p, &self.home)));
                }
                t.push_str(&format!("\n{} tab{}\n", e.tabs.len(), if e.tabs.len() == 1 { "" } else { "s" }));
                for tab in &e.tabs {
                    t.push_str(&format!("  • {tab}\n"));
                }
                self.preview.text = Some(t);
                Vec::new()
            }
            Source::Dead => {
                let ago = e.dead_age_secs.map(human_age).unwrap_or_default();
                self.preview.text = Some(format!(
                    "\x1b[1m{}\x1b[22m\n\x1b[2mexited {ago}\x1b[22m\n\nenter: resurrect\nctrl+x: delete",
                    e.name
                ));
                Vec::new()
            }
            Source::Config | Source::Zoxide => {
                let Some(path) = path else {
                    self.preview.text = Some(String::new());
                    return Vec::new();
                };
                let template = {
                    let session = e.config_index.and_then(|i| self.config.sessions.get(i));
                    let wildcard = sources::find_wildcard(&self.config, &path, &self.home, &*self.env);
                    layout::resolve(&self.config, session, wildcard, &path).preview
                };
                // sesh runs preview commands with `$SHELL -c` (`shell/shell.go:155-198`).
                let shell = (self.env)("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "sh".into());
                let argv = vec![shell, "-c".into(), paths::shell_substitute(&template, &path)];
                vec![cmd("preview", argv, &[("seq", self.preview.seq.to_string())])]
            }
        }
    }

    fn on_preview(&mut self, seq: Option<u64>, exit: Option<i32>, out: &str, err: &str) -> Vec<Effect> {
        if seq != Some(self.preview.seq) {
            return Vec::new();
        }
        self.preview.text = Some(if exit == Some(0) {
            out.to_string()
        } else {
            format!("Preview unavailable: {}", first_line(if err.trim().is_empty() { out } else { err }))
        });
        Vec::new()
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
            Source::Config => self.status = Some("Only Zellij sessions and zoxide entries can be removed".into()),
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
                let argv = self.frecency(|f| &f.remove_command, "zoxide remove {}", &p);
                vec![cmd("zremove", argv, &[("path", p)])]
            }
            _ => Vec::new(),
        }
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

        let mut lines = vec![self.prompt_line(), self.status_line()];
        lines.extend(self.list_lines(list_rows, list_cols));
        lines.truncate(rows - help as usize);
        lines.resize(rows - help as usize, String::new());
        if help {
            lines.push("\x1b[2m  enter connect · ctrl+x remove · tab preview · esc close\x1b[22m".into());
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
            let content = match &self.preview.text {
                Some(t) if t.trim().is_empty() => vec!["\x1b[2mNo preview\x1b[22m".to_string()],
                Some(t) => ui::clip_lines(t, list_rows, text_w),
                None => vec!["\x1b[2mLoading preview...\x1b[22m".to_string()],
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

    fn prompt_line(&self) -> String {
        let prompt = &self.config.tui.prompt;
        if self.query.is_empty() {
            format!("  {prompt}\x1b[7m \x1b[27m\x1b[2m{}\x1b[22m", self.config.tui.placeholder)
        } else {
            format!("  {prompt}{}\x1b[7m \x1b[27m", self.query)
        }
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
        if self.hits.is_empty() {
            let msg = if self.query.is_empty() { "" } else { "  \x1b[2mNo matches\x1b[22m" };
            return vec![msg.to_string()];
        }
        // Display rows: hit indices, with `None` for a group separator (sesh `buildRows`).
        let separate = self.config.tui.group_separator && self.query.is_empty();
        let mut rows: Vec<Option<usize>> = Vec::with_capacity(self.hits.len());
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
            rows.push(Some(i));
        }
        let cursor_row = rows.iter().position(|r| *r == Some(self.cursor)).unwrap_or(0);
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
            .map(|r| match r {
                None => format!("  \x1b[90m{}\x1b[39m", "─".repeat(width.saturating_sub(2))),
                Some(i) => self.row_line(*i, width, icons, icon_w, index_mode),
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

    fn row_line(&self, i: usize, width: usize, icons: bool, icon_w: usize, index_mode: bool) -> String {
        let hit = &self.hits[i];
        let Some(e) = self.hit_entry(hit) else {
            return String::new();
        };
        let mut s = String::from(if i == self.cursor { "\x1b[1;32m> \x1b[22;39m" } else { "  " });
        if index_mode {
            s.push_str(&if i < 9 { format!("\x1b[34m{} \x1b[39m", i + 1) } else { "  ".into() });
        }
        if icons {
            let g = self.glyphs.get(e.source);
            s.push_str(&ui::icon_cell(e.icon.as_deref(), &g.icon, g.color, icon_w));
        }
        if let Some(a) = &e.alias {
            s.push_str(&ui::alias_chip(&ui::visible(a), hit.chip_len, icons));
        }
        s.push_str(&ui::highlight(&ui::visible(&e.name), &hit.positions, "\x1b[1;32m", "\x1b[22;39m"));
        if e.source == Source::Dead && !icons {
            s.push_str("\x1b[2m (exited)\x1b[22m");
        }
        if self.config.tui.show_windows && !e.tabs.is_empty() {
            let tabs: Vec<String> = e.tabs.iter().map(|t| ui::visible(t)).collect();
            let w = ui::windows_text(&tabs, width.saturating_sub(ui::display_width(&s)));
            if !w.is_empty() {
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
        let env: HashMap<String, String> = [("HOME", "/home/u"), ("SHELL", "/bin/zsh"), ("XDG_RUNTIME_DIR", "/run/user/1000")]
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
        SessionData { name: name.into(), is_current: current, tabs: vec!["Tab #1".into()], age_secs: 10 }
    }

    fn ctx(op: &str, extra: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut c = BTreeMap::from([("zesh".to_string(), op.to_string())]);
        for (k, v) in extra {
            c.insert(k.to_string(), v.to_string());
        }
        c
    }

    fn run_of<'a>(fx: &'a [Effect], op: &str) -> Option<(&'a Vec<String>, &'a BTreeMap<String, String>)> {
        fx.iter().find_map(|e| match e {
            Effect::RunCommand { argv, ctx } if ctx.get("zesh").map(String::as_str) == Some(op) => Some((argv, ctx)),
            _ => None,
        })
    }

    fn no_args() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// Permissions, sessions, the config read (`None` = no file) and the zoxide list.
    fn boot(app: &mut App, config: Option<&str>, zoxide: &str, sessions: Vec<SessionData>) -> Vec<Effect> {
        let mut fx = app.on_permissions(true);
        fx.extend(app.on_sessions(sessions, Vec::new()));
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
                Effect::Switch { .. } | Effect::Create { .. } | Effect::Close => {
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
        assert_eq!(run_of(&fx, "config").unwrap().0[4], "/home/u/.config/sesh/sesh.toml");
        assert!(fx.contains(&Effect::SetTimeout(REFRESH_SECS)));
        assert!(app.on_permissions(true).is_empty(), "a repeated result is ignored");
    }

    #[test]
    fn pipe_before_permissions_waits_for_readiness() {
        let mut app = new_app();
        let first = app.on_pipe(Origin::Cli("p1".into()), "zesh", Some("connect work"), &no_args());
        assert_eq!(first, vec![Effect::CliBlock("p1".into())]);
        let fx = boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        assert_effect_order(&[first, fx.clone()].concat());
        let out = position(&fx, |e| matches!(e, Effect::CliOutput { .. }));
        let switch = position(&fx, |e| *e == Effect::Switch { name: "work".into() });
        let history = position(&fx, |e| *e == Effect::RecordHistory { left: "main".into() });
        assert!(history < out && out < switch);
        assert_eq!(fx.last(), Some(&Effect::Close));
    }

    #[test]
    fn denied_permissions_answer_queued_pipes() {
        let mut app = new_app();
        let first = app.on_pipe(Origin::Cli("p".into()), "connect", Some("x"), &no_args());
        let fx = app.on_permissions(false);
        assert!(matches!(&fx[0], Effect::CliOutput { text, .. } if text.contains("permissions denied")));
        assert!(fx.contains(&Effect::CliUnblock("p".into())));
        assert_effect_order(&[first, fx].concat());
    }

    #[test]
    fn picker_switches_to_a_live_session() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        app.on_key(&bare(BareKey::Down));
        let fx = app.on_key(&bare(BareKey::Enter));
        assert!(fx.contains(&Effect::Switch { name: "work".into() }));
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
        assert_eq!(run_of(&fx, "zadd").unwrap().0, &vec!["zoxide".to_string(), "add".into(), "/srv/proj".into()]);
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

    #[test]
    fn config_name_with_slash_reaches_the_converted_session() {
        let mut app = new_app();
        boot(&mut app, Some("[[session]]\nname = \"a/b\"\npath = \"/x\"\n"), "", vec![live("main", true), live("a\u{2215}b", false)]);
        let fx = app.on_pipe(Origin::Message, "connect", Some("a/b"), &no_args());
        assert!(fx.contains(&Effect::Switch { name: "a\u{2215}b".into() }), "{fx:?}");
    }

    #[test]
    fn zoxide_entry_is_probed_then_created() {
        let mut app = new_app();
        boot(&mut app, None, "  12.0 /home/u/code/zesh\n", vec![live("main", true)]);
        for c in "zesh".chars() {
            app.on_key(&key(c));
        }
        let fx = app.on_key(&bare(BareKey::Enter));
        let (argv, c) = run_of(&fx, "probe").expect("probe");
        assert_eq!(argv[4], "/home/u/code/zesh");
        let seq = c["seq"].clone();
        let probe = "/home/u/code/zesh\n\u{1e}\u{1e}";
        let fx = app.on_command(Some(0), probe.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert!(fx.contains(&Effect::Create { name: "zesh".into(), cwd: "/home/u/code/zesh".into(), kdl: None }), "{fx:?}");
    }

    #[test]
    fn pipe_chain_ends_with_no_connection_found() {
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("p".into()), "connect", Some("nope"), &no_args());
        let seq = run_of(&first, "probe").expect("probe").1["seq"].clone();
        let fx = app.on_command(Some(naming::NOT_A_DIRECTORY_EXIT), b"", b"", &ctx("probe", &[("seq", &seq)]));
        let (argv, c) = run_of(&fx, "zquery").expect("zoxide query");
        assert_eq!(argv, &vec!["zoxide".to_string(), "query".into(), "nope".into()]);
        let seq = c["seq"].clone();
        let last = app.on_command(Some(1), b"", b"", &ctx("zquery", &[("seq", &seq)]));
        assert_eq!(last[0], Effect::CliOutput { pipe_id: "p".into(), text: "zesh: no connection found for 'nope'\n".into() });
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

    #[test]
    fn list_prints_names_with_sesh_flags() {
        let mut app = new_app();
        let cfg = "[[session]]\nname = \"cfg\"\npath = \"/c\"\n";
        boot(&mut app, Some(cfg), "2 /home/u/z\n", vec![live("main", true), live("work", false)]);
        let all = app.on_pipe(Origin::Cli("a".into()), "zesh", Some("list"), &no_args());
        assert_eq!(cli_text(&all), "main\nwork\ncfg\n~/z\n");
        assert_eq!(all.last(), Some(&Effect::Close), "launched by the pipe: nothing left to show");
        let mut app = new_app();
        boot(&mut app, Some(cfg), "2 /home/u/z\n", vec![live("main", true), live("work", false)]);
        let fx = app.on_pipe(Origin::Cli("b".into()), "zesh", Some("list -tH --zoxide"), &no_args());
        assert_eq!(cli_text(&fx), "work\n~/z\n");
        let mut app = new_app();
        boot(&mut app, Some(cfg), "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("c".into()), "zesh", Some("list -c -i"), &no_args());
        let g = &app.glyphs.config;
        assert_eq!(cli_text(&fx), format!("\x1b[{}m{}\x1b[39m cfg\n", g.color, g.icon));
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("d".into()), "zesh", Some("list -x"), &no_args());
        assert_eq!(cli_text(&fx), "zesh: list: unknown flag -x\n");
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("e".into()), "zesh", Some("list -H"), &no_args());
        assert_eq!(cli_text(&fx), "", "empty list: no blank line");
        assert!(fx.contains(&Effect::CliUnblock("e".into())));
    }

    #[test]
    fn root_answers_with_the_root_name() {
        let git = "/r/nu/src\n\u{1e}/r/nu\n\u{1e}worktree /r/nu\nHEAD abc\nbranch refs/heads/main\n\n";
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("nu∕src", true)]);
        app.paths.insert("nu∕src".into(), "/r/nu/src".into());
        let first = app.on_pipe(Origin::Cli("p".into()), "zesh", Some("root"), &no_args());
        let (argv, c) = run_of(&first, "probe").expect("probe");
        assert_eq!(argv.last().map(String::as_str), Some("/r/nu/src"));
        let seq = c["seq"].clone();
        let fx = app.on_command(Some(0), git.as_bytes(), b"", &ctx("probe", &[("seq", &seq)]));
        assert_eq!(cli_text(&fx), "nu\n");
        assert_eq!(fx.last(), Some(&Effect::Close));

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Cli("q".into()), "zesh", Some("root"), &no_args());
        assert_eq!(cli_text(&fx), "zesh: no known path for session main (use: root <path>)\n");
        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let first = app.on_pipe(Origin::Cli("r".into()), "zesh", Some("root ~/code"), &no_args());
        let (argv, c) = run_of(&first, "probe").expect("probe");
        assert_eq!(argv.last().map(String::as_str), Some("/home/u/code"));
        let seq = c["seq"].clone();
        let fx = app.on_command(Some(naming::NOT_A_DIRECTORY_EXIT), b"", b"", &ctx("probe", &[("seq", &seq)]));
        assert_eq!(cli_text(&fx), "zesh: directory not found: /home/u/code\n");
    }

    #[test]
    fn stray_eof_message_closes_only_a_fresh_instance() {
        let mut app = new_app();
        assert_eq!(app.on_pipe(Origin::Cli("p".into()), "file:/zesh.wasm", None, &no_args()), vec![Effect::Close]);

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        app.on_key(&key('a'));
        assert!(app.on_pipe(Origin::Cli("q".into()), "file:/zesh.wasm", None, &no_args()).is_empty());

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true), live("w", false)]);
        app.on_key(&key('x'));
        let fx = app.on_pipe(Origin::Cli("r".into()), "z", Some("connect w"), &no_args());
        assert!(fx.contains(&Effect::Switch { name: "w".into() }));
        assert!(app.on_pipe(Origin::Cli("r".into()), "z", None, &no_args()).is_empty(), "same pipe: stdin lines");
    }

    #[test]
    fn last_follows_the_history() {
        let mut app = new_app_with(&[], &["main", "gone", "work"]);
        boot(&mut app, None, "", vec![live("main", true), live("work", false)]);
        let fx = app.on_pipe(Origin::Message, "last", None, &no_args());
        assert!(fx.contains(&Effect::Switch { name: "work".into() }), "{fx:?}");
        assert!(run_of(&fx, "zadd").is_none(), "sesh last does not touch zoxide");

        let mut app = new_app();
        boot(&mut app, None, "", vec![live("main", true)]);
        let fx = app.on_pipe(Origin::Message, "zesh", Some("last"), &no_args());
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

    #[test]
    fn cursor_stays_on_top_while_sources_arrive() {
        let mut app = new_app();
        app.on_permissions(true);
        let cfg = "[[session]]\nname = \"cfg\"\npath = \"/c\"\n";
        app.on_command(Some(0), cfg.as_bytes(), b"", &ctx("config", &[]));
        app.on_command(Some(0), b"", b"", &ctx("zoxide", &[]));
        app.on_sessions(vec![live("main", true), live("work", false)], Vec::new());
        assert_eq!(app.cursor, 0, "config arrived first, the sessions went above it");
        app.on_key(&bare(BareKey::Down));
        let picked = app.selected_key();
        app.on_sessions(vec![live("new", false), live("main", true), live("work", false)], Vec::new());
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
        assert_eq!(argv, &vec!["zoxide".to_string(), "remove".into(), "/home/u/old".into()]);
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
        app.on_sessions(vec![live("main", true)], Vec::new());
        let fx = app.on_command(Some(0), b"import = [\"extra.toml\"]\n", b"", &ctx("config", &[]));
        let (argv, c) = run_of(&fx, "import").expect("import read");
        assert_eq!(argv[4], "/home/u/.config/sesh/extra.toml");
        let c = c.clone();
        let fx = app.on_command(Some(0), b"[[session]]\nname = \"x\"\npath = \"/x\"\n", b"", &c);
        assert!(run_of(&fx, "zoxide").is_some());
        app.on_command(Some(0), b"", b"", &ctx("zoxide", &[]));
        assert!(app.entries.iter().any(|e| e.source == Source::Config && e.name == "x"));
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
}
