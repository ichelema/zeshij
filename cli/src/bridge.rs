//! Outside Zellij (D35.3–D35.5). `zellij pipe` reaches a plugin only in a session with a client
//! (P12), so each run creates a bridge session `zeshij-bridge-<pid>-<nonce>` with the default
//! layout (a layout of its own would pass to the sessions it creates, P27) and removes it at the
//! end, also on SIGINT, SIGTERM and SIGHUP. A later run removes the bridges of runs that died
//! (`kill -9`).
//!
//! - Commands: a ghost client, `zellij attach` in a PTY of this process whose output nobody
//!   reads, so the terminal never shows Zellij (D35.4). For `connect`, `last` and `mkdir` the
//!   ghost switches, so the new session gets every rule of the plugin; then the real terminal
//!   attaches to it.
//! - Picker: a visible client in the bridge, and a thread that opens the picker in it and removes
//!   the bridge after the switch or the cancel (D35.5).

use crate::commands::BRIDGE_PREFIX;
use crate::{
    PERMISSION_HINT, Pipe, READY_SOCKET, deliver, fail, fail_zellij, probe, session_sockets, sockets,
    wait_for_quiet_servers, zellij, zellij_shielded,
};
use nix::errno::Errno;
use nix::fcntl::{FcntlArg, FdFlag, OFlag, fcntl};
use nix::libc;
use nix::pty::{OpenptyResult, Winsize, openpty};
use nix::sys::signal::{SaFlags, SigAction, SigHandler, SigSet, Signal, kill, raise, sigaction, signal};
use nix::unistd::{Pid, setsid};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, IntoRawFd};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// The ghost shows up in the bridge within this. Usually 0.1 s, but every zellij call waits while
/// a server shuts down (P32), the one that `zellij attach --create` makes too.
const CLIENT_WAIT: Duration = Duration::from_secs(15);
/// After the answer, the ghost reaches the session it switched to within this.
const SWITCH_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(50);

/// The bridge to remove: what a signal handler thread needs, while the main thread owns the rest.
struct Bridge {
    name: String,
    ghost: Option<Pid>,
}

static ACTIVE: Mutex<Option<Bridge>> = Mutex::new(None);
static SIGNAL_PIPE: AtomicI32 = AtomicI32::new(-1);
/// The signal that came, 0 if none: every thread that removes the bridge then dies by it.
static SIGNALED: AtomicI32 = AtomicI32::new(0);
/// The signals that remove the bridge before the run ends.
const GUARDED: [Signal; 3] = [Signal::SIGINT, Signal::SIGTERM, Signal::SIGHUP];
/// The picker's visible client ended: its helper thread has nothing left to wait for.
static VISIBLE_DONE: AtomicBool = AtomicBool::new(false);
/// The picker thread got no `plugin_N` from `launch-or-focus-plugin`.
static PICKER_FAILED: AtomicBool = AtomicBool::new(false);

fn set_active(bridge: Option<Bridge>) {
    *ACTIVE.lock().unwrap_or_else(|e| e.into_inner()) = bridge;
}

/// Removes the bridge once, whoever comes first: the main thread, the picker thread or a signal.
/// The lock stays taken until the bridge is gone, so a second caller waits for the removal
/// instead of ending the process halfway (review R13.1). After a signal the caller dies by it:
/// a shell stops its loop on a death by signal, not on an exit code (F22.3). Ctrl-C also kills
/// the zellij call the main thread waits on, so the main thread can get here first.
fn cleanup() {
    let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = active.take() {
        if let Some(ghost) = b.ghost {
            // setsid made the ghost a process group leader.
            let _ = kill(Pid::from_raw(-ghost.as_raw()), Signal::SIGKILL);
        }
        remove(&b.name);
    }
    // Nothing left to remove: a later signal ends the run by itself, so an exec or an exit of
    // the main thread can't swallow it before the signal thread raises it (review R20).
    for sig in GUARDED {
        // SAFETY: the default action installs no handler.
        let _ = unsafe { signal(sig, SigHandler::SigDfl) };
    }
    if let Ok(sig) = Signal::try_from(SIGNALED.load(Ordering::Relaxed)) {
        let _ = raise(sig);
    }
}

/// `delete-session` probes the session first, so it returns once the killed server is gone;
/// `--force` kills it again if the probe got there before the kill (`assert_dead_session`).
fn remove(name: &str) {
    let _ = zellij_shielded(&args(&["kill-session", name]));
    let _ = zellij_shielded(&args(&["delete-session", "--force", name]));
    // The server is gone: its zj-radar can't write the file again.
    forget_radar(name);
}

/// Zellij's cache dir (`zellij-utils` `ZELLIJ_CACHE_DIR`, from `ProjectDirs::cache_dir`).
fn cache_dir(env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let abs = |k: &str| env(k).filter(|v| v.starts_with('/')).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return abs("HOME").map(|h| h.join("Library/Caches/org.Zellij-Contributors.Zellij"));
    }
    abs("XDG_CACHE_HOME").or_else(|| abs("HOME").map(|h| h.join(".cache"))).map(|d| d.join("zellij"))
}

/// zj-radar, a sidebar plugin of the user's layout, runs in the bridge too: its presence file
/// would list the bridge in the sidebar of every other session for 5 minutes (P33).
fn forget_radar(name: &str) {
    if let Some(dir) = cache_dir(|k| std::env::var(k).ok()) {
        remove_presence(&dir, name);
    }
}

/// The `zj-radar.presence.<pid>.json` files of `session` under `dir` (the plugin caches).
fn remove_presence(dir: &Path, session: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let file = entry.file_name();
        let file = file.to_string_lossy();
        // file_type doesn't follow symlinks: no loops.
        match entry.file_type() {
            Ok(t) if t.is_dir() => remove_presence(&path, session),
            Ok(t) if t.is_file() && file.starts_with("zj-radar.presence.") && file.ends_with(".json") => {
                let of_session = std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .is_some_and(|v| v["session_name"] == session);
                if of_session {
                    let _ = std::fs::remove_file(&path);
                }
            }
            _ => {}
        }
    }
}

/// The ghost is about to be reaped: its pid may belong to another process afterwards.
fn forget_ghost() {
    if let Some(b) = ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        b.ghost = None;
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

extern "C" fn on_signal(sig: libc::c_int) {
    SIGNALED.store(sig, Ordering::Relaxed);
    let byte = sig as u8;
    // SAFETY: write(2) is async-signal-safe; the fd stays open for the whole run.
    unsafe { libc::write(SIGNAL_PIPE.load(Ordering::Relaxed), (&byte as *const u8).cast(), 1) };
}

/// SIGINT, SIGTERM and SIGHUP remove the bridge, then end the run as the signal would. A
/// handler and not a blocked mask: std keeps the mask in children and across `exec`, which
/// would deafen the zellij clients; handlers go back to the default with `exec`.
fn guard_signals() {
    let Ok((read, write)) = nix::unistd::pipe2(OFlag::O_CLOEXEC) else {
        return;
    };
    SIGNAL_PIPE.store(write.into_raw_fd(), Ordering::Relaxed);
    let action = SigAction::new(SigHandler::Handler(on_signal), SaFlags::SA_RESTART, SigSet::empty());
    for sig in GUARDED {
        // SAFETY: the handler only calls write(2).
        let _ = unsafe { sigaction(sig, &action) };
    }
    thread::spawn(move || {
        let mut byte = [0u8];
        if File::from(read).read_exact(&mut byte).is_ok() {
            cleanup();
            std::process::exit(128 + i32::from(byte[0]));
        }
    });
}

/// `zeshij-bridge-<pid>-<nonce>`: the pid tells a later run whether the bridge is orphaned.
fn bridge_name(pid: u32, nonce: u32) -> String {
    format!("{BRIDGE_PREFIX}{pid}-{nonce}")
}

fn new_bridge_name() -> String {
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    bridge_name(std::process::id(), nanos % 100_000)
}

/// The pid in a bridge name; `None` for any other session.
fn bridge_pid(name: &str) -> Option<i32> {
    let (pid, nonce) = name.strip_prefix(BRIDGE_PREFIX)?.split_once('-')?;
    nonce.parse::<u32>().ok()?;
    pid.parse::<i32>().ok().filter(|p| *p > 0)
}

/// Bridges in `list-sessions --short` (live and exited) whose run is gone.
fn orphans(sessions: &str, alive: impl Fn(i32) -> bool) -> Vec<&str> {
    sessions.lines().map(str::trim).filter(|n| bridge_pid(n).is_some_and(|p| !alive(p))).collect()
}

fn sweep() {
    let Some(out) = probe(&args(&["list-sessions", "--short", "--no-formatting"])) else {
        return;
    };
    let alive = |pid: i32| kill(Pid::from_raw(pid), None) != Err(Errno::ESRCH);
    for name in orphans(&String::from_utf8_lossy(&out.stdout), alive) {
        remove(name);
    }
}

/// Rows of `list-clients` (a header, then one row per client).
fn count_clients(list_clients: &str) -> usize {
    list_clients.lines().skip(1).filter(|l| !l.trim().is_empty()).count()
}

/// Clients of `session`; `None` when it is not a live session, or when the probe failed.
fn clients(session: &str) -> Option<usize> {
    let out = probe(&args(&["--session", session, "action", "list-clients"]))?;
    out.status.success().then(|| count_clients(&String::from_utf8_lossy(&out.stdout)))
}

/// Where the ghost goes, from the plugin's answer (`app.rs`, `launch` and `switch_to`):
/// `creating session X`, `creating session X (window W is not defined in config)`,
/// `switching to session X` or `resurrecting session X`. Names may contain spaces.
fn destination(answer: &str) -> Option<&str> {
    let line = answer.lines().next()?;
    let name = ["creating session ", "switching to session ", "resurrecting session "].iter().find_map(|p| line.strip_prefix(p))?;
    let name = name
        .strip_suffix(" is not defined in config)")
        .and_then(|n| n.rsplit_once(" (window "))
        .map_or(name, |(n, _)| n);
    (!name.is_empty()).then_some(name)
}

/// Whether the ghost's move starts a server: a new session, or an EXITED one it resurrects.
fn starts_server(answer: &str) -> bool {
    answer.starts_with("creating session ") || answer.starts_with("resurrecting session ")
}

/// The ghost is in the target: it left the bridge and the target is live with a client. A new
/// session is live only once the ghost created it; an existing one may have another client
/// already, and then the ghost may still be on its way, which is harmless: the real terminal
/// attaches anyway.
fn arrived(bridge_clients: Option<usize>, target_clients: Option<usize>) -> bool {
    bridge_clients.unwrap_or(0) == 0 && target_clients.unwrap_or(0) > 0
}

fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if done() {
            return true;
        }
        thread::sleep(POLL);
    }
    done()
}

nix::ioctl_read_bad!(tiocgwinsz, libc::TIOCGWINSZ, Winsize);

/// The caller's terminal size: a session created by the ghost gets it (C15).
fn caller_size() -> Winsize {
    let tty = File::open("/dev/tty").ok();
    let fds = [0, 1, 2].into_iter().chain(tty.as_ref().map(|t| t.as_raw_fd()));
    for fd in fds {
        let mut ws = Winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: TIOCGWINSZ writes one Winsize.
        if unsafe { tiocgwinsz(fd, &mut ws) }.is_ok() && ws.ws_col > 0 && ws.ws_row > 0 {
            return ws;
        }
    }
    Winsize { ws_row: 24, ws_col: 80, ws_xpixel: 0, ws_ypixel: 0 }
}

/// openpty(3) leaves both ends inheritable: the ghost would keep its own master open, and would
/// get no SIGHUP when this process dies (C10).
fn open_pty(size: &Winsize) -> io::Result<OpenptyResult> {
    let pty = openpty(Some(size), None)?;
    for fd in [&pty.master, &pty.slave] {
        fcntl(fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC))?;
    }
    Ok(pty)
}

/// The names of the session sockets.
fn socket_names() -> Vec<String> {
    session_sockets(&sockets()).filter_map(|e| e.file_name().into_string().ok()).collect()
}

/// The sockets in `now` that were not in `before`: sessions started in between. Zellij 0.45 names
/// a socket after its session, 0.46 after an id (`sessions::register_session`).
fn new_sockets(before: &[String], now: Vec<String>) -> Vec<String> {
    now.into_iter().filter(|s| !before.contains(s)).collect()
}

/// The bridge, with the default layout (P27). `--create-background` sends the first client
/// message in the same connection: the new server can't get a probe before it (P32).
fn create_bridge(name: &str) -> Result<(), ExitCode> {
    let before = socket_names();
    match zellij(&args(&["attach", "--create-background", name])) {
        Ok(Some(out)) if out.status.success() => {
            // A single new socket is the bridge's; else, as in 0.45, the socket has its name.
            let socket = match new_sockets(&before, socket_names()).as_slice() {
                [one] => one.clone(),
                _ => name.to_string(),
            };
            let _ = READY_SOCKET.set(socket);
            Ok(())
        }
        // cleanup() first: after a Ctrl-C, which killed this call too, it ends the run silently.
        Ok(Some(out)) => {
            cleanup();
            let _ = io::stderr().write_all(&out.stderr);
            Err(fail(&format!("zellij couldn't create the bridge session {name}")))
        }
        Ok(None) => {
            cleanup();
            Err(fail(&format!("zellij didn't create the bridge session {name}")))
        }
        Err(e) => Err(fail_zellij(&e)),
    }
}

/// `zellij attach <name>` on the slave of a new PTY, in its own session with that PTY as
/// controlling terminal; a thread reads the master so the client never blocks on output.
fn spawn_ghost(name: &str) -> io::Result<Child> {
    let pty = open_pty(&caller_size())?;
    wait_for_quiet_servers();
    let mut cmd = Command::new("zellij");
    cmd.args(["attach", name])
        .stdin(pty.slave.try_clone()?)
        .stdout(pty.slave.try_clone()?)
        .stderr(pty.slave);
    // SAFETY: setsid(2) and ioctl(2) are async-signal-safe; stdin is already the slave here.
    unsafe {
        cmd.pre_exec(|| {
            setsid()?;
            if libc::ioctl(0, libc::TIOCSCTTY, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    drop(cmd); // our copies of the slave: the master reads EIO once the ghost is gone
    let mut master = File::from(pty.master);
    thread::spawn(move || io::copy(&mut master, &mut io::sink()));
    Ok(child)
}

/// SIGKILL, never SIGTERM: on SIGTERM a zellij client sends its server the user's
/// `on_force_close`, and `"quit"` would end the session the ghost just created
/// (`zellij-client/src/lib.rs:1311`). A closed socket is a plain detach (`route.rs:2941`).
fn stop_ghost(ghost: &mut Child) {
    forget_ghost();
    let _ = kill(Pid::from_raw(-(ghost.id() as i32)), Signal::SIGKILL);
    let _ = ghost.wait();
}

/// A command through the bridge and the ghost.
pub fn run(pipe: &Pipe) -> ExitCode {
    guard_signals();
    sweep();
    let name = new_bridge_name();
    set_active(Some(Bridge { name: name.clone(), ghost: None }));
    if let Err(code) = create_bridge(&name) {
        cleanup();
        return code;
    }
    let mut ghost = match spawn_ghost(&name) {
        Ok(g) => g,
        Err(e) => {
            cleanup();
            return fail_zellij(&e);
        }
    };
    set_active(Some(Bridge { name: name.clone(), ghost: Some(Pid::from_raw(ghost.id() as i32)) }));
    let started = wait_until(CLIENT_WAIT, || clients(&name).unwrap_or(0) > 0 || matches!(ghost.try_wait(), Ok(Some(_))));
    if let Ok(Some(status)) = ghost.try_wait() {
        forget_ghost();
        cleanup();
        return fail(&format!("zellij attach {name} ended ({status}): check the Zellij config with `zellij setup --check`"));
    }
    if !started {
        cleanup();
        return fail(&format!("the bridge session {name} has no client after {} s", CLIENT_WAIT.as_secs()));
    }
    let before = socket_names();
    let mut argv = args(&["--session", &name]);
    argv.extend(pipe.argv());
    let out = match zellij(&argv) {
        Ok(Some(out)) => out,
        Ok(None) => {
            cleanup();
            return fail(PERMISSION_HINT);
        }
        Err(e) => {
            cleanup();
            return fail_zellij(&e);
        }
    };
    let answer = String::from_utf8_lossy(&out.stdout).into_owned();
    let target = destination(&answer).filter(|_| pipe.moves_client() && out.status.success());
    let Some(target) = target else {
        cleanup(); // before the output: a closed stdout must not leave the bridge behind
        return deliver(&out);
    };
    let deadline = Instant::now() + SWITCH_WAIT;
    if starts_server(&answer) {
        // The ghost is starting that server now: a probe between our socket check and the
        // probe's own connections could still hit it (P32), so first its socket, then the quiet.
        // Zellij 0.46 names that socket by an id: any socket that wasn't there before the pipe.
        // ponytail: a session another process starts meanwhile counts too; to tell them apart,
        // read the name → id map in Zellij's session_index.sqlite.
        wait_until(SWITCH_WAIT, || !new_sockets(&before, socket_names()).is_empty());
    }
    if !wait_until(deadline.saturating_duration_since(Instant::now()), || arrived(clients(&name), clients(target))) {
        cleanup();
        return fail(&format!("no client reached the session {target} within {} s (try: zellij attach {target})", SWITCH_WAIT.as_secs()));
    }
    stop_ghost(&mut ghost);
    cleanup();
    let _ = io::stdout().write_all(answer.as_bytes());
    wait_for_quiet_servers();
    let e = Command::new("zellij").args(["attach", target]).exec();
    fail(&format!("zellij attach {target}: {e}"))
}

/// The picker id in `launch-or-focus-plugin`'s answer (`plugin_3`).
fn plugin_id(answer: &str) -> Option<u64> {
    answer.trim().strip_prefix("plugin_")?.parse().ok()
}

/// Whether `list-panes -j` has the plugin pane `id`.
fn has_plugin_pane(list_panes_json: &str, id: u64) -> bool {
    let Ok(serde_json::Value::Array(panes)) = serde_json::from_str(list_panes_json) else {
        return false;
    };
    panes.iter().any(|p| p["is_plugin"] == true && p["id"] == id)
}

/// Whether the picker pane is still there; `None` when the probe failed.
fn picker_open(bridge: &str, id: u64) -> Option<bool> {
    let out = probe(&args(&["--session", bridge, "action", "list-panes", "-j"])).filter(|o| o.status.success())?;
    Some(has_plugin_pane(&String::from_utf8_lossy(&out.stdout), id))
}

/// The picker in the bridge; the bridge goes once the client switched (no client left) or the
/// picker closed without a switch (then the visible client exits with the bridge). A failed
/// probe proves nothing: only answers count, so a slow Zellij doesn't end the picker.
fn open_picker(bridge: &str) {
    let ended = || VISIBLE_DONE.load(Ordering::Relaxed);
    let left = || clients(bridge) == Some(0);
    // As long as the visible client runs, it may still be on its way (P32).
    while clients(bridge).unwrap_or(0) == 0 {
        if ended() {
            return;
        }
        thread::sleep(POLL);
    }
    let launch = ["--session", bridge, "action", "launch-or-focus-plugin", "zeshij", "--floating", "--move-to-focused-tab"];
    let id = zellij(&args(&launch)).ok().flatten().and_then(|o| plugin_id(&String::from_utf8_lossy(&o.stdout)));
    PICKER_FAILED.store(id.is_none(), Ordering::Relaxed);
    if let Some(id) = id {
        while !ended() && !left() {
            if picker_open(bridge, id) == Some(false) {
                // The plugin closes itself right after the switch: give the client a moment to leave.
                wait_until(Duration::from_millis(500), left);
                break;
            }
            thread::sleep(POLL * 4);
        }
    }
    cleanup();
}

/// The picker through a visible client in the bridge.
pub fn picker() -> ExitCode {
    guard_signals();
    sweep();
    let name = new_bridge_name();
    set_active(Some(Bridge { name: name.clone(), ghost: None }));
    if let Err(code) = create_bridge(&name) {
        cleanup();
        return code;
    }
    let helper_name = name.clone();
    thread::spawn(move || open_picker(&helper_name));
    // Ends when the user leaves the session the client is in: the bridge or, after a switch,
    // the chosen one.
    wait_for_quiet_servers();
    let status = Command::new("zellij").args(["attach", &name]).status();
    VISIBLE_DONE.store(true, Ordering::Relaxed);
    cleanup();
    match status {
        Err(e) => fail_zellij(&e),
        // Zellij logs a missing plugin and answers nothing (review R13.2).
        Ok(_) if PICKER_FAILED.load(Ordering::Relaxed) => {
            fail("the zeshij plugin didn't open in the bridge session: is the `zeshij` alias in the Zellij config?")
        }
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_cache_dir_is_zellijs() {
        let env = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        assert_eq!(cache_dir(env(&[("XDG_CACHE_HOME", "/c"), ("HOME", "/h")])), Some(PathBuf::from("/c/zellij")));
        assert_eq!(cache_dir(env(&[("XDG_CACHE_HOME", "rel"), ("HOME", "/h")])), Some(PathBuf::from("/h/.cache/zellij")));
        assert_eq!(cache_dir(env(&[])), None);
    }

    #[test]
    fn only_the_bridges_radar_presence_goes() {
        let root = std::env::temp_dir().join(format!("zeshij-radar-test-{}", std::process::id()));
        let cache = root.join("file:/x/zj_radar.wasm/plugin_cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        let write = |file: &str, body: String| std::fs::write(cache.join(file), body).unwrap();
        let presence = |session: &str| format!(r#"{{"v":1,"session_name":"{session}","running":0,"tabs":[]}}"#);
        write("zj-radar.presence.1.json", presence("zeshij-bridge-7-1"));
        write("zj-radar.presence.2.json", presence("main"));
        write("zj-radar.presence.3.json", presence("zeshij-bridge-7-10"));
        write("zj-radar.1.presence-writer", presence("zeshij-bridge-7-1"));
        write("zj-radar.presence.4.json", "not json".into());
        remove_presence(&root, "zeshij-bridge-7-1");
        let mut left: Vec<_> = std::fs::read_dir(&cache).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(left, ["zj-radar.1.presence-writer", "zj-radar.presence.2.json", "zj-radar.presence.3.json", "zj-radar.presence.4.json"]);
    }

    #[test]
    fn bridge_names_carry_the_pid() {
        let name = bridge_name(4242, 17);
        assert_eq!(name, "zeshij-bridge-4242-17");
        assert_eq!(bridge_pid(&name), Some(4242));
        assert!(new_bridge_name().starts_with(&format!("zeshij-bridge-{}-", std::process::id())));
        for other in ["zeshij-bridge-", "zeshij-bridge-12", "zeshij-bridge-x-1", "zeshij-bridge-12-x", "zeshij-bridge-0-1", "zeshij-bridge--5-1", "work", "my-zeshij-bridge-1-2"] {
            assert_eq!(bridge_pid(other), None, "{other}");
        }
    }

    #[test]
    fn only_bridges_of_dead_runs_are_swept() {
        let sessions = "work\nzeshij-bridge-10-1\nzeshij-bridge-20-2\nzeshij-bridge-x-3\nzeshij-bridge-30-4\n";
        let alive = |pid: i32| pid == 20;
        assert_eq!(orphans(sessions, alive), ["zeshij-bridge-10-1", "zeshij-bridge-30-4"]);
        assert!(orphans("", alive).is_empty());
    }

    #[test]
    fn clients_are_the_rows_after_the_header() {
        assert_eq!(count_clients("CLIENT_ID ZELLIJ_PANE_ID RUNNING_COMMAND\n"), 0);
        assert_eq!(count_clients("CLIENT_ID ZELLIJ_PANE_ID RUNNING_COMMAND\n1         terminal_0     N/A            \n"), 1);
        assert_eq!(count_clients("CLIENT_ID ZELLIJ_PANE_ID RUNNING_COMMAND\n1 terminal_0 N/A\n2 plugin_3 N/A\n\n"), 2);
        assert_eq!(count_clients(""), 0);
    }

    #[test]
    fn the_destination_is_read_from_the_answer() {
        assert_eq!(destination("creating session proj\n"), Some("proj"));
        assert_eq!(destination("switching to session alpha∕src\n"), Some("alpha∕src"));
        assert_eq!(destination("resurrecting session old\n"), Some("old"));
        assert_eq!(destination("creating session my proj\n"), Some("my proj"), "config names may have spaces");
        assert_eq!(destination("creating session web (window git is not defined in config)\n"), Some("web"));
        assert_eq!(destination("creating session a (b) (window x (y) is not defined in config)\n"), Some("a (b)"));
        assert_eq!(destination("creating session a (b)\n"), Some("a (b)"));
        for none in ["zeshij: no connection found for 'nope'\n", "already in session x\n", "creating session \n", ""] {
            assert_eq!(destination(none), None, "{none}");
        }
    }

    #[test]
    fn a_created_or_resurrected_session_starts_a_server() {
        assert!(starts_server("creating session proj\n"));
        assert!(starts_server("resurrecting session old\n"), "F22.2: an EXITED session gets a new server");
        assert!(!starts_server("switching to session work\n"));
    }

    #[test]
    fn a_new_session_is_a_socket_that_was_not_there() {
        let names = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let before = names(&["9e6589ead3e0", "zeshij-bridge-7-1"]);
        assert_eq!(new_sockets(&before, names(&["9e6589ead3e0", "zeshij-bridge-7-1", "dd72920f1d6a"])), ["dd72920f1d6a"], "0.46: an id");
        assert_eq!(new_sockets(&before, names(&["proj", "9e6589ead3e0", "zeshij-bridge-7-1"])), ["proj"], "0.45: the name");
        assert!(new_sockets(&before, before.clone()).is_empty(), "not started yet");
        assert!(new_sockets(&before, names(&["9e6589ead3e0"])).is_empty(), "a session that ended is no new one");
        assert_eq!(new_sockets(&[], names(&["a", "b"])), ["a", "b"]);
    }

    #[test]
    fn the_ghost_arrives_when_it_left_the_bridge_for_a_live_target() {
        assert!(arrived(Some(0), Some(1)));
        assert!(arrived(None, Some(2)), "bridge already gone, target with another client too (C14)");
        assert!(!arrived(Some(1), Some(1)), "still in the bridge");
        assert!(!arrived(Some(0), None), "the new session doesn't exist yet");
        assert!(!arrived(Some(0), Some(0)), "exited or without clients");
    }

    #[test]
    fn the_pty_ends_are_not_inherited() {
        let pty = open_pty(&Winsize { ws_row: 40, ws_col: 120, ws_xpixel: 0, ws_ypixel: 0 }).unwrap();
        for fd in [&pty.master, &pty.slave] {
            let flags = FdFlag::from_bits_truncate(fcntl(fd, FcntlArg::F_GETFD).unwrap());
            assert!(flags.contains(FdFlag::FD_CLOEXEC));
        }
        let mut ws = Winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: TIOCGWINSZ writes one Winsize.
        unsafe { tiocgwinsz(pty.slave.as_raw_fd(), &mut ws) }.unwrap();
        assert_eq!((ws.ws_row, ws.ws_col), (40, 120), "the caller's size");
    }

    #[test]
    fn the_picker_pane_is_found_in_real_list_panes_output() {
        let open = include_str!("../tests/fixtures/list-panes-picker.json");
        let closed = include_str!("../tests/fixtures/list-panes-closed.json");
        assert_eq!(plugin_id("plugin_3\n"), Some(3));
        assert_eq!(plugin_id("terminal_3\n"), None);
        assert!(has_plugin_pane(open, 3));
        assert!(!has_plugin_pane(open, 7));
        assert!(!has_plugin_pane(closed, 3), "closed with Esc");
        // Terminal 0 and plugin 0 (zellij:link) share the id: only plugins count.
        assert!(has_plugin_pane(closed, 0));
        let terminal_only = r#"[{"id": 5, "is_plugin": false}]"#;
        assert!(!has_plugin_pane(terminal_only, 5));
        assert!(!has_plugin_pane("not json", 3));
    }
}
