//! `zeshij`: sesh's command line for the zeshij plugin (decisioni.md D35). A thin client: config,
//! sources, names, layouts and history stay in the plugin; the binary picks a route and forwards.

mod bridge;
// The payload parsers in it belong to the plugin: the binary runs them only in its round-trip test.
#[allow(dead_code)]
#[path = "../../src/commands.rs"]
mod commands;

use clap::{Args, CommandFactory, Parser, Subcommand};
use nix::sys::signal::{SigHandler, Signal, kill, signal};
use nix::unistd::Pid;
use std::io::{self, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, ExitCode, ExitStatus, Output, Stdio};
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// P23: Zellij's CLI sometimes doesn't find a live session; the pipe never left, so trying again
/// is safe.
const NO_SESSION: &str = "There is no active session!";
const NO_SESSION_RETRIES: usize = 2;
/// Zellij answers a request for a session that isn't live with this, the list of the live ones
/// on stdout, and exit code 0 (`list_sessions` exits 0).
const NOT_FOUND: &str = "not found. The following sessions are active:";
/// Any zellij call; a plugin without permissions never answers (the prompt shows only in the picker).
const TIMEOUT: Duration = Duration::from_secs(10);
/// A new Zellij server must not get a probe before its first client (P32): sockets younger than
/// this get none, for at most `QUIET_MAX`.
const QUIET: Duration = Duration::from_millis(300);
const QUIET_MAX: Duration = Duration::from_secs(3);
/// The socket name of this run's bridge, made with `attach --create-background`, which sends the
/// first client message itself: initialized when the command returns, so no need to wait for it.
pub static READY_SOCKET: OnceLock<String> = OnceLock::new();
/// A probe answers in milliseconds; one stuck on a server that is shutting down (P32) must not
/// hold the polling loops for long.
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const PERMISSION_HINT: &str =
    "no answer from the zeshij plugin within 10 s: on first use, run `zeshij` (the picker) to grant its permissions";

#[derive(Parser, Debug)]
#[command(
    name = "zeshij",
    version,
    about = "Smart session manager for Zellij",
    long_about = "Smart session manager for Zellij, a port of sesh. Every command goes to the zeshij \
plugin: inside Zellij through `zellij pipe`, outside through a short-lived bridge session; there \
the terminal shows Zellij only for the picker and for the session it connects to. Without a \
command, zeshij opens the picker."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Connect to the given session
    #[command(visible_alias = "cn")]
    Connect {
        /// Switch the session (rather than attach); zeshij always moves the client, as sesh does
        /// from inside tmux
        #[arg(short, long)]
        switch: bool,
        /// Execute a command when connecting to a new session. Will be ignored if the session
        /// exists
        #[arg(short, long, value_name = "CMD", value_parser = no_comma)]
        command: Option<String>,
        /// Connect to the git root of the target
        #[arg(short, long)]
        root: bool,
        /// Alias, session name, layout, config entry, path or zoxide query
        #[arg(required = true)]
        target: Vec<String>,
    },
    /// Connect to the last session
    #[command(visible_alias = "L")]
    Last,
    /// List sessions
    #[command(visible_alias = "l")]
    List(ListArgs),
    /// Create a directory and connect to it as a session
    #[command(visible_alias = "md")]
    Mkdir {
        /// Switch the session (rather than attach); zeshij always moves the client
        #[arg(short, long)]
        switch: bool,
        /// Execute a command when connecting to the new session
        #[arg(short, long, value_name = "CMD", value_parser = no_comma)]
        command: Option<String>,
        /// The directory to create (`mkdir -p`); a relative path starts from the current directory
        path: String,
    },
    /// Preview a session or directory
    #[command(visible_alias = "p")]
    Preview {
        /// Continuously refresh the preview; zeshij prints one frame (use `watch -c`)
        #[arg(short, long)]
        watch: bool,
        /// Refresh interval when watching
        #[arg(long, value_name = "DURATION", default_value = "500ms", value_parser = go_duration)]
        interval: String,
        /// A name printed by `zeshij list` (also with the glyph of `-i`) or a directory
        name: String,
    },
    /// Show the root name of the current session, or of PATH
    #[command(visible_alias = "r")]
    Root {
        /// A directory; required outside Zellij
        path: Option<String>,
    },
    /// Interactive session picker (the default command)
    #[command(visible_aliases = ["pick", "pk"])]
    Picker,
    /// Generate the autocompletion script for the specified shell
    Completion {
        /// The shell to complete
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
    /// Print the man page
    #[command(hide = true)]
    Man,
}

#[derive(Args, Debug)]
struct ListArgs {
    /// Show configured sessions
    #[arg(short = 'c', long)]
    config: bool,
    /// Show Zellij sessions, live and exited
    #[arg(short = 't', long, visible_alias = "zellij")]
    tmux: bool,
    /// Show zoxide results
    #[arg(short = 'z', long)]
    zoxide: bool,
    /// Show Zellij layouts
    #[arg(short = 'T', long, visible_alias = "layout")]
    tmuxinator: bool,
    /// Don't show the current session
    #[arg(short = 'H', long)]
    hide_attached: bool,
    /// Hide duplicate entries
    #[arg(short = 'd', long)]
    hide_duplicates: bool,
    /// Show blacklisted sessions
    #[arg(short = 'b', long)]
    blacklisted: bool,
    /// Show icons
    #[arg(short = 'i', long)]
    icons: bool,
    /// Output as json
    #[arg(short = 'j', long)]
    json: bool,
    /// Show icons without color (requires --icons); also drops the colors of --format
    #[arg(short = 'n', long)]
    no_color: bool,
    /// Don't show source icons for these session sources (for example: zellij,zoxide)
    #[arg(long, value_name = "SOURCES")]
    icons_exclude: Vec<String>,
    /// Format each session row ({name}, {session}, {source}, {path}, {active_window_name},
    /// {active_window_name_prefix}; colors: {fg:yellow}...{/fg})
    #[arg(long, value_name = "FORMAT")]
    format: Option<String>,
}

/// sesh's `--interval` is a cobra `Duration`, Go's `time.ParseDuration`: `500ms`, `1.5s`, `1h2m`.
/// The plugin ignores the value, but a space or an empty value would eat the name (one payload).
fn go_duration(s: &str) -> Result<String, String> {
    let bad = || Err(format!("time: invalid duration {s:?}"));
    let mut rest = s.strip_prefix(['-', '+']).unwrap_or(s);
    if rest == "0" {
        return Ok(s.to_string());
    }
    if rest.is_empty() {
        return bad();
    }
    while !rest.is_empty() {
        let (number, after) = rest.split_at(rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len()));
        let (unit, next) = after.split_at(after.find(|c: char| c.is_ascii_digit() || c == '.').unwrap_or(after.len()));
        let digits = number.chars().any(|c| c.is_ascii_digit()) && number.matches('.').count() <= 1;
        if !digits || !["ns", "us", "µs", "μs", "ms", "s", "m", "h"].contains(&unit) {
            return bad();
        }
        rest = next;
    }
    Ok(s.to_string())
}

/// Zellij splits `--args` on commas (`PluginUserConfiguration::from_str`); `=` is kept.
fn no_comma(cmd: &str) -> Result<String, String> {
    if cmd.contains(',') {
        return Err("the command can't contain ',': zellij pipe splits --args on commas".into());
    }
    Ok(cmd.to_string())
}

/// What a command asks of the plugin: `zellij pipe --plugin zeshij [--args command=<c>] -- <payload>`.
#[derive(Debug, PartialEq)]
pub struct Pipe {
    pub payload: String,
    pub command: Option<String>,
}

impl Pipe {
    pub fn argv(&self) -> Vec<String> {
        let mut argv = ["pipe", "--plugin", "zeshij"].map(String::from).to_vec();
        if let Some(c) = &self.command {
            argv.extend(["--args".into(), format!("command={c}")]);
        }
        argv.extend(["--".into(), self.payload.clone()]);
        argv
    }

    /// `connect`, `last` and `mkdir` move the client to another session.
    pub fn moves_client(&self) -> bool {
        matches!(self.payload.split(' ').next(), Some("connect" | "last" | "mkdir"))
    }
}

/// The payload as the plugin parses it (`src/commands.rs`): `<command> <args>` in one string
/// (P19), the flags first, then the target (after `--` when it has a word like a flag), or
/// `--format` last, since it takes the rest of the payload in quotes.
fn pipe_of(cmd: Cmd) -> Pipe {
    let flag = |on: bool, f: &str| on.then(|| f.to_string());
    // The plugin reads flags from the payload too: `--` keeps a target like `-x` or `a -r b`.
    // Only then: the other payloads stay as a `.wasm` older than `--` reads them, in a session
    // that still runs it.
    let end = |target: &str| target.split_whitespace().any(|w| w.starts_with('-')).then(|| "--".to_string());
    let (words, command): (Vec<Option<String>>, _) = match cmd {
        Cmd::Connect { switch, command, root, target } => {
            let target = target.join(" ");
            (vec![Some("connect".into()), flag(switch, "-s"), flag(root, "-r"), end(&target), Some(target)], command)
        }
        Cmd::Mkdir { switch, command, path } => (vec![Some("mkdir".into()), flag(switch, "-s"), end(&path), Some(path)], command),
        Cmd::Last => (vec![Some("last".into())], None),
        Cmd::Preview { watch, interval, name } => {
            let interval = watch.then(|| format!("--interval {interval}"));
            (vec![Some("preview".into()), flag(watch, "-w"), interval, end(&name), Some(name)], None)
        }
        Cmd::Root { path } => (vec![Some("root".into()), path], None),
        Cmd::List(a) => {
            let shorts = [
                (a.config, "-c"),
                (a.tmux, "-t"),
                (a.zoxide, "-z"),
                (a.tmuxinator, "-T"),
                (a.hide_attached, "-H"),
                (a.hide_duplicates, "-d"),
                (a.blacklisted, "-b"),
                (a.icons, "-i"),
                (a.json, "-j"),
                (a.no_color, "-n"),
            ];
            let mut words = vec![Some("list".into())];
            words.extend(shorts.into_iter().map(|(on, f)| flag(on, f)));
            // The plugin splits the payload on whitespace; source names have none ("spazi non contano").
            words.extend(a.icons_exclude.iter().map(|x| Some(format!("--icons-exclude={}", x.split_whitespace().collect::<String>()))));
            // The plugin strips exactly one pair of quotes around the value.
            words.push(a.format.map(|f| format!("--format '{f}'")));
            (words, None)
        }
        Cmd::Picker | Cmd::Completion { .. } | Cmd::Man => unreachable!("local commands"),
    };
    Pipe { payload: words.into_iter().flatten().collect::<Vec<_>>().join(" "), command }
}

fn main() -> ExitCode {
    // Like Go's sesh: `zeshij completion zsh | head` ends quietly instead of failing on EPIPE.
    // SAFETY: before any thread; children get the default anyway (std resets it).
    unsafe {
        let _ = signal(Signal::SIGPIPE, SigHandler::SigDfl);
    }
    let cli = Cli::parse();
    let inside = std::env::var_os("ZELLIJ").is_some();
    match cli.command.unwrap_or(Cmd::Picker) {
        Cmd::Completion { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "zeshij", &mut io::stdout());
            ExitCode::SUCCESS
        }
        Cmd::Man => match man_page(&mut io::stdout()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => fail(&format!("man: {e}")),
        },
        // Inside Zellij (D35.2): the client of this pane is the one that moves.
        Cmd::Picker if inside => {
            let argv = ["action", "launch-or-focus-plugin", "zeshij", "--floating", "--move-to-focused-tab"];
            match zellij(&argv.map(String::from)) {
                Ok(Some(out)) => {
                    let _ = io::stderr().write_all(&out.stderr);
                    exit_code(&out)
                }
                Ok(None) => fail("zellij didn't answer"),
                Err(e) => fail_zellij(&e),
            }
        }
        Cmd::Root { path: None } if !inside => {
            fail("root without a path needs a Zellij session: run it inside Zellij or pass a path")
        }
        Cmd::Picker => bridge::picker(),
        cmd if inside => match zellij(&pipe_of(cmd).argv()) {
            Ok(Some(out)) => deliver(&out),
            Ok(None) => fail(PERMISSION_HINT),
            Err(e) => fail_zellij(&e),
        },
        cmd => bridge::run(&pipe_of(cmd)),
    }
}

/// One page like `sesh man`: clap_mangen's sections for `zeshij`, then every command with its
/// usage and options, instead of links to `zeshij-<command>(1)` pages that nobody installs.
fn man_page(w: &mut dyn Write) -> io::Result<()> {
    use clap_mangen::roff::{Roff, bold, roman};
    let mut cmd = Cli::command();
    cmd.build();
    let man = clap_mangen::Man::new(cmd.clone());
    man.render_title(w)?;
    man.render_name_section(w)?;
    man.render_synopsis_section(w)?;
    man.render_description_section(w)?;
    man.render_options_section(w)?;
    let mut roff = Roff::default();
    roff.control("SH", ["COMMANDS"]);
    for sub in cmd.get_subcommands_mut().filter(|s| !s.is_hide_set() && s.get_name() != "help") {
        let usage = sub.render_usage().to_string();
        roff.control("TP", []);
        roff.text([bold(usage.trim_start_matches("Usage: "))]);
        let aliases: Vec<&str> = sub.get_visible_aliases().collect();
        let about = sub.get_about().map(|a| a.to_string()).unwrap_or_default();
        let about = if aliases.is_empty() { about } else { format!("{about} (aliases: {})", aliases.join(", ")) };
        roff.control("RS", ["4"]).text([roman(about)]);
        for arg in sub.get_arguments().filter(|a| !a.is_hide_set() && a.get_id() != "help") {
            let mut names: Vec<String> = arg.get_short().map(|c| format!("-{c}")).into_iter().collect();
            names.extend(arg.get_long().map(|l| format!("--{l}")));
            names.extend(arg.get_visible_aliases().into_iter().flatten().map(|l| format!("--{l}")));
            let mut label = names.join(", ");
            if arg.get_action().takes_values() {
                let value = arg.get_value_names().map(|v| v.join(" ")).unwrap_or_else(|| arg.get_id().to_string());
                label = format!("{label} <{value}>").trim_start().to_string();
            }
            roff.control("TP", []).text([bold(label)]);
            let mut help = arg.get_help().map(|h| h.to_string()).unwrap_or_default();
            if arg.get_action().takes_values() {
                // What `--help` shows after the text, as clap writes it.
                let values: Vec<String> = arg.get_possible_values().iter().filter(|v| !v.is_hide_set()).map(|v| v.get_name().to_string()).collect();
                if !values.is_empty() {
                    help = format!("{help} [possible values: {}]", values.join(", "));
                }
                let defaults: Vec<String> = arg.get_default_values().iter().map(|v| v.to_string_lossy().into_owned()).collect();
                if !defaults.is_empty() {
                    help = format!("{help} [default: {}]", defaults.join(", "));
                }
            }
            roff.text([roman(help)]);
        }
        roff.control("RE", []);
    }
    roff.to_writer(w)?;
    man.render_version_section(w)
}

pub fn fail(message: &str) -> ExitCode {
    eprintln!("zeshij: {message}");
    ExitCode::FAILURE
}

/// A zellij process that didn't start: most often no `zellij` in `PATH`.
pub fn fail_zellij(e: &io::Error) -> ExitCode {
    match e.kind() {
        io::ErrorKind::NotFound => fail("zellij not found in PATH"),
        _ => fail(&format!("zellij: {e}")),
    }
}

/// `zellij <argv>` with stdin from /dev/null (P6: otherwise the CLI keeps reading it after the
/// answer), tried again on P23. `None`: no answer within [`TIMEOUT`], the process is killed.
pub fn zellij(argv: &[String]) -> io::Result<Option<Output>> {
    for _ in 0..NO_SESSION_RETRIES {
        match zellij_once(argv, TIMEOUT, false)? {
            Some(out) if !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(NO_SESSION) => continue,
            other => return Ok(other),
        }
    }
    zellij_once(argv, TIMEOUT, false)
}

/// One try in a process group of its own: Ctrl-C at the terminal doesn't stop it halfway. Only
/// for the bridge removal, which the signal thread itself runs before exiting (review R13.1).
pub fn zellij_shielded(argv: &[String]) -> Option<Output> {
    zellij_once(argv, TIMEOUT, true).ok().flatten()
}

/// One try within [`PROBE_TIMEOUT`], for the state checks that a loop repeats anyway.
pub fn probe(argv: &[String]) -> Option<Output> {
    zellij_once(argv, PROBE_TIMEOUT, false).ok().flatten()
}

/// Zellij's socket dir (`zellij-utils` `ZELLIJ_SOCK_DIR`; the plugin's `naming::name_budget`
/// computes it the same way).
fn socket_dir(env: impl Fn(&str) -> Option<String>, uid: u32) -> PathBuf {
    let set = |k: &str| env(k).filter(|v| !v.is_empty());
    set("ZELLIJ_SOCKET_DIR")
        .map(PathBuf::from)
        .or_else(|| set("XDG_RUNTIME_DIR").filter(|d| d.starts_with('/')).map(|d| PathBuf::from(d).join("zellij")))
        .unwrap_or_else(|| std::env::temp_dir().join(format!("zellij-{uid}")))
        .join("contract_version_1")
}

/// How long to wait before the youngest socket is `QUIET` old; `None`: go.
fn quiet_wait(ages: impl Iterator<Item = Duration>) -> Option<Duration> {
    ages.min().filter(|age| *age < QUIET).map(|age| QUIET - age)
}

/// Zellij's socket dir for this process.
pub fn sockets() -> PathBuf {
    socket_dir(|k| std::env::var(k).ok(), nix::unistd::getuid().as_raw())
}

/// The session sockets in `dir`, as Zellij's `get_sessions` (`is_ipc_socket`): 0.46 puts a
/// `.<id>.lock` file next to each.
pub fn session_sockets(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_socket()))
}

/// Every zellij command connects to every server (`get_sessions` → `assert_socket`), and a
/// connection that ends before a new server's first client makes it panic (`RemoveClient` with no
/// session, `zellij-server/src/lib.rs:1462`): that session never starts and its client waits
/// forever (P32). The servers this binary makes start this way all the time.
pub fn wait_for_quiet_servers() {
    let dir = sockets();
    let ready = READY_SOCKET.get();
    let end = Instant::now() + QUIET_MAX;
    while Instant::now() < end {
        let ages = session_sockets(&dir)
            .filter(|e| ready.is_none_or(|r| e.file_name().to_str() != Some(r.as_str())))
            .filter_map(|e| e.metadata().ok()?.modified().ok()?.elapsed().ok());
        match quiet_wait(ages) {
            Some(wait) => thread::sleep(wait.min(end.saturating_duration_since(Instant::now()))),
            None => return,
        }
    }
}

fn zellij_once(argv: &[String], timeout: Duration, own_group: bool) -> io::Result<Option<Output>> {
    wait_for_quiet_servers();
    let mut command = Command::new("zellij");
    command.args(argv).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if own_group {
        command.process_group(0);
    }
    let child = command.spawn()?;
    let pid = Pid::from_raw(child.id() as i32);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(child.wait_with_output()));
    match rx.recv_timeout(timeout) {
        Ok(Ok(mut out)) => {
            if out.status.success() && String::from_utf8_lossy(&out.stderr).contains(NOT_FOUND) {
                out.status = ExitStatus::from_raw(1 << 8);
                out.stdout.clear();
            }
            Ok(Some(out))
        }
        Ok(Err(e)) => Err(e),
        Err(_) => {
            let _ = kill(pid, Signal::SIGKILL);
            let _ = rx.recv(); // the reaping thread ends too
            Ok(None)
        }
    }
}

fn exit_code(out: &Output) -> ExitCode {
    match out.status.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(c) => ExitCode::from(c.clamp(1, 255) as u8),
        None => ExitCode::FAILURE,
    }
}

/// The plugin's answer. Its exit code is always 0 (a plugin can't set it): an error is one line
/// `zeshij: …` (`App::reply`), printed on stderr with exit 1; a longer answer that starts the same
/// way is output (a preview, a `--format`). Zellij's own errors pass as they are.
pub fn deliver(out: &Output) -> ExitCode {
    let _ = io::stderr().write_all(&out.stderr);
    if !out.status.success() {
        return exit_code(out);
    }
    let one_line = out.stdout.iter().position(|b| *b == b'\n').is_none_or(|i| i + 1 == out.stdout.len());
    if out.stdout.starts_with(b"zeshij: ") && one_line {
        let _ = io::stderr().write_all(&out.stdout);
        return ExitCode::FAILURE;
    }
    let _ = io::stdout().write_all(&out.stdout);
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pipe(args: &[&str]) -> Pipe {
        let cli = Cli::try_parse_from(std::iter::once("zeshij").chain(args.iter().copied())).expect("parse");
        pipe_of(cli.command.expect("a command"))
    }

    fn payload(args: &[&str]) -> String {
        pipe(args).payload
    }

    #[test]
    fn the_command_tree_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn the_subcommands_are_the_plugin_commands() {
        let local = ["picker", "completion", "man", "help"];
        let mut forwarded: Vec<String> = Cli::command()
            .get_subcommands()
            .map(|c| c.get_name().to_string())
            .filter(|n| !local.contains(&n.as_str()))
            .collect();
        forwarded.sort();
        assert_eq!(forwarded, commands::COMMANDS);
    }

    #[test]
    fn payloads_are_what_the_plugin_parses() {
        let cases: &[(&[&str], &str)] = &[
            (&["connect", "proj"], "connect proj"),
            (&["cn", "proj"], "connect proj"),
            (&["connect", "~/code/space dir"], "connect ~/code/space dir"),
            (&["connect", "two", "words"], "connect two words"),
            (&["connect", "-r", "."], "connect -r ."),
            (&["connect", "--root", "-s", "x"], "connect -s -r x"),
            (&["connect", "-rs", "x"], "connect -s -r x"),
            (&["connect", "--switch", "x"], "connect -s x"),
            (&["last"], "last"),
            (&["L"], "last"),
            (&["list"], "list"),
            (&["l", "-c"], "list -c"),
            (&["list", "-ctzTHdbijn"], "list -c -t -z -T -H -d -b -i -j -n"),
            (&["list", "--zellij", "--layout"], "list -t -T"),
            (&["list", "--config", "--hide-attached", "--hide-duplicates", "--blacklisted"], "list -c -H -d -b"),
            (&["list", "--icons", "--no-color", "--json", "--zoxide", "--tmux", "--tmuxinator"], "list -t -z -T -i -j -n"),
            (&["list", "-i", "--icons-exclude", "zellij", "--icons-exclude=config,zoxide"], "list -i --icons-exclude=zellij --icons-exclude=config,zoxide"),
            (&["list", "--icons-exclude", "zellij, config"], "list --icons-exclude=zellij,config"),
            (&["list", "-t", "--format", "{name} | {path}"], "list -t --format '{name} | {path}'"),
            (&["list", "--format={session}\t{path}"], "list --format '{session}\t{path}'"),
            (&["list", "--format", ""], "list --format ''"),
            (&["list", "--format", "'q'"], "list --format ''q''"),
            (&["list", "--format", "{name}", "-c"], "list -c --format '{name}'"),
            (&["mkdir", "new"], "mkdir new"),
            (&["md", "-s", "a b"], "mkdir -s a b"),
            (&["preview", "proj"], "preview proj"),
            (&["p", "space dir"], "preview space dir"),
            (&["preview", "-w", "proj"], "preview -w --interval 500ms proj"),
            (&["preview", "--watch", "--interval", "1s", "proj"], "preview -w --interval 1s proj"),
            (&["preview", "--interval", "1s", "proj"], "preview proj"),
            (&["connect", "--", "-x"], "connect -- -x"),
            (&["connect", "-r", "notes -r old"], "connect -r -- notes -r old"),
            (&["mkdir", "--", "-new"], "mkdir -- -new"),
            (&["preview", "-w", "--", "-w x"], "preview -w --interval 500ms -- -w x"),
            (&["root"], "root"),
            (&["r", "/srv/x y"], "root /srv/x y"),
        ];
        for (args, want) in cases {
            assert_eq!(payload(args), *want, "{args:?}");
        }
    }

    /// The plugin's own parsers (`src/commands.rs`) read back what the user typed.
    #[test]
    fn the_plugin_reads_back_what_was_typed() {
        // `on_pipe`: the payload trimmed, then `<command> <arg>`.
        let arg = |args: &[&str], cmd: &str| {
            let p = payload(args);
            let (c, a) = p.trim().split_once(char::is_whitespace).unwrap_or((p.trim(), ""));
            assert_eq!(c, cmd, "{args:?}");
            a.trim().to_string()
        };
        let connect: &[(&[&str], bool, &str)] = &[
            (&["connect", "-r", "/srv/a  b"], true, "/srv/a  b"),
            (&["connect", "-s", "x"], false, "x"),
            (&["cn", "-rs", "two", "words"], true, "two words"),
            (&["connect", "-sr", "a  b"], true, "a  b"),
            (&["connect", "~/code/space dir"], false, "~/code/space dir"),
            (&["connect", "notes -r  old"], false, "notes -r  old"),
            (&["connect", "-r", "--", "-weird"], true, "-weird"),
        ];
        for (args, root, target) in connect {
            assert_eq!(commands::without_flags(&arg(args, "connect"), "rs"), (*root, target.to_string()), "{args:?}");
        }
        assert_eq!(commands::without_flags(&arg(&["md", "-s", "new  dir"], "mkdir"), "s"), (false, "new  dir".into()));
        for args in [&["preview", "-w", "--interval", "1h2.5s", "x  y"][..], &["p", "x  y"], &["preview", "--interval", "1s", "x  y"]] {
            assert_eq!(commands::without_preview_flags(&arg(args, "preview")), Ok("x  y".to_string()), "{args:?}");
        }
        assert_eq!(commands::without_preview_flags(&arg(&["p", "-w", "--", "-w x"], "preview")), Ok("-w x".to_string()));
        for format in ["{name} | {path}", "", "'q'", "\"q\"", "it's", "  lead", "{session}\t{path} "] {
            let a = arg(&["list", "-c", "--format", format], "list");
            assert_eq!(commands::split_format(&a), ("-c ", Some(format)), "{format:?}");
        }
    }

    #[test]
    fn intervals_are_go_durations() {
        for ok in ["500ms", "1s", "1.5s", "1h2m3s", "0", "-1s", ".5s", "1.s", "2µs", "3us"] {
            assert_eq!(go_duration(ok), Ok(ok.to_string()), "{ok}");
        }
        for bad in ["", "1", "1 s", "s", "abc", "1x", "1..2s", " 1s", "1s ", "."] {
            assert!(go_duration(bad).is_err(), "{bad:?}");
        }
        let err = Cli::try_parse_from(["zeshij", "preview", "-w", "--interval", "1 s", "proj"]).unwrap_err().to_string();
        assert!(err.contains("invalid duration"), "{err}");
    }

    #[test]
    fn the_command_flag_becomes_a_pipe_argument() {
        let argv = |args: &[&str]| pipe(args).argv();
        assert_eq!(argv(&["connect", "proj"]), ["pipe", "--plugin", "zeshij", "--", "connect proj"]);
        let with = ["pipe", "--plugin", "zeshij", "--args", "command=nvim .", "--", "connect proj"];
        assert_eq!(argv(&["connect", "-c", "nvim .", "proj"]), with);
        assert_eq!(argv(&["connect", "--command=nvim .", "proj"]), with);
        assert_eq!(argv(&["connect", "--command", "a=b", "proj"])[4], "command=a=b", "Zellij keeps '=' in values");
        assert_eq!(argv(&["mkdir", "-c", "echo Y", "/t/n"])[3..], ["--args", "command=echo Y", "--", "mkdir /t/n"]);
        let err = Cli::try_parse_from(["zeshij", "connect", "-c", "a,b", "x"]).unwrap_err().to_string();
        assert!(err.contains("can't contain ','"), "{err}");
    }

    #[test]
    fn the_socket_dir_is_zellijs() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        let dir = |pairs| socket_dir(env(pairs), 1001);
        assert_eq!(dir(&[("ZELLIJ_SOCKET_DIR", "/s"), ("XDG_RUNTIME_DIR", "/run/user/1001")]), PathBuf::from("/s/contract_version_1"));
        assert_eq!(dir(&[("XDG_RUNTIME_DIR", "/run/user/1001")]), PathBuf::from("/run/user/1001/zellij/contract_version_1"));
        assert_eq!(dir(&[("ZELLIJ_SOCKET_DIR", ""), ("XDG_RUNTIME_DIR", "relative")]), std::env::temp_dir().join("zellij-1001/contract_version_1"));
    }

    #[test]
    fn only_sockets_are_sessions() {
        let dir = std::env::temp_dir().join(format!("zeshij-sock-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        let _listener = std::os::unix::net::UnixListener::bind(dir.join("cb3d1347ff18")).unwrap();
        std::fs::write(dir.join(".cb3d1347ff18.lock"), "").unwrap();
        let names: Vec<_> = session_sockets(&dir).map(|e| e.file_name()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["cb3d1347ff18"], "0.46 puts a lock file next to each socket");
        assert_eq!(session_sockets(&dir).count(), 0, "no dir");
    }

    #[test]
    fn calls_wait_until_every_socket_is_quiet() {
        let ms = Duration::from_millis;
        assert_eq!(quiet_wait([ms(5000), ms(100)].into_iter()), Some(ms(200)), "the youngest counts");
        assert_eq!(quiet_wait([ms(5000), ms(300)].into_iter()), None);
        assert_eq!(quiet_wait(std::iter::empty()), None, "no server");
    }

    #[test]
    fn the_man_page_has_every_command_and_no_missing_pages() {
        let mut page = Vec::new();
        man_page(&mut page).unwrap();
        let page = String::from_utf8(page).unwrap();
        for usage in [r"zeshij connect [OPTIONS] <TARGET>...", "zeshij list [OPTIONS]", "zeshij picker", "zeshij completion <SHELL>"] {
            assert!(page.contains(usage), "{usage}");
        }
        assert!(page.contains(r"\-t, \-\-tmux, \-\-zellij"), "aliases of the options");
        assert!(page.contains("[default: 500ms]") && page.contains("[possible values: bash, elvish, fish, powershell, zsh]"), "as --help");
        assert!(!page.contains("zeshij\\-connect(1)") && !page.contains("zeshij man"), "no sub pages, man is hidden");
    }

    #[test]
    fn only_connect_last_and_mkdir_move_the_client() {
        let moves = |args: &[&str]| pipe(args).moves_client();
        assert!(moves(&["connect", "x"]) && moves(&["last"]) && moves(&["mkdir", "x"]));
        assert!(!moves(&["list"]) && !moves(&["preview", "x"]) && !moves(&["root", "x"]));
    }

    #[test]
    fn targets_are_required_where_sesh_requires_them() {
        for args in [&["connect"][..], &["mkdir"], &["preview"], &["connect", "-r"]] {
            assert!(Cli::try_parse_from(std::iter::once("zeshij").chain(args.iter().copied())).is_err(), "{args:?}");
        }
    }
}
