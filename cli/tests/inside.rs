//! The route inside Zellij (`$ZELLIJ` set) and the local commands, with a fake `zellij` first in
//! `PATH`: it records its argv and answers from `FAKE_*` variables.

use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;

const FAKE: &str = r#"#!/bin/sh
printf '%s\n' "$@" >> "$FAKE_DIR/argv"; echo '--end--' >> "$FAKE_DIR/argv"
[ -n "$FAKE_HANG" ] && [ "$1 $2" = "$FAKE_HANG" ] && exec sleep 30
n=$(cat "$FAKE_DIR/count" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "$FAKE_DIR/count"
if [ "$n" -le "${FAKE_NO_SESSION:-0}" ]; then echo 'There is no active session!' >&2; exit 1; fi
printf '%s' "$FAKE_STDOUT"; printf '%s' "$FAKE_STDERR" >&2; exit "${FAKE_RC:-0}"
"#;

struct Fake {
    dir: PathBuf,
}

impl Fake {
    fn new(test: &str) -> Fake {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fake-zellij-{test}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("zellij");
        fs::write(&bin, FAKE).unwrap();
        Command::new("chmod").arg("+x").arg(&bin).status().unwrap();
        Fake { dir }
    }

    /// `zeshij <args>` with `ZELLIJ` set when `inside`; `env` sets `FAKE_*`.
    fn command(&self, inside: bool, args: &[&str], env: &[(&str, &str)]) -> Command {
        let path = format!("{}:{}", self.dir.display(), std::env::var("PATH").unwrap());
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_zeshij"));
        // The socket dir too: the binary lists it before every zellij call (P32).
        cmd.args(args).env("PATH", path).env("FAKE_DIR", &self.dir).env("ZELLIJ_SOCKET_DIR", &self.dir);
        cmd.env_remove("ZELLIJ").env_remove("ZELLIJ_SESSION_NAME");
        if inside {
            cmd.env("ZELLIJ", "0").env("ZELLIJ_SESSION_NAME", "main");
        }
        cmd.envs(env.iter().copied());
        cmd
    }

    fn run(&self, inside: bool, args: &[&str], env: &[(&str, &str)]) -> Output {
        self.command(inside, args, env).output().unwrap()
    }

    /// The argv of every zellij call, in order.
    fn calls(&self) -> Vec<Vec<String>> {
        let text = fs::read_to_string(self.dir.join("argv")).unwrap_or_default();
        let mut calls = vec![Vec::new()];
        for line in text.lines() {
            match line {
                "--end--" => calls.push(Vec::new()),
                l => calls.last_mut().unwrap().push(l.to_string()),
            }
        }
        calls.pop();
        calls
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn a_command_is_one_pipe_and_its_answer_goes_to_stdout() {
    let fake = Fake::new("answer");
    let out = fake.run(true, &["connect", "~/code/space dir"], &[("FAKE_STDOUT", "creating session space_dir\n")]);
    assert_eq!(fake.calls(), [["pipe", "--plugin", "zeshij", "--", "connect ~/code/space dir"]]);
    assert_eq!((out.status.code(), text(&out.stdout), text(&out.stderr)), (Some(0), "creating session space_dir\n", ""));
}

#[test]
fn the_command_flag_is_a_pipe_argument() {
    let fake = Fake::new("command");
    let out = fake.run(true, &["cn", "-c", "nvim .", "proj"], &[]);
    assert_eq!(fake.calls(), [["pipe", "--plugin", "zeshij", "--args", "command=nvim .", "--", "connect proj"]]);
    assert_eq!(out.status.code(), Some(0));
    let out = fake.run(true, &["connect", "-c", "a,b", "proj"], &[]);
    assert_eq!(out.status.code(), Some(2), "clap's usage error");
    assert!(text(&out.stderr).contains("can't contain ','"), "{}", text(&out.stderr));
    assert_eq!(fake.calls().len(), 1, "no call for the rejected command");
}

#[test]
fn a_plugin_error_goes_to_stderr_with_exit_1() {
    let fake = Fake::new("error");
    let out = fake.run(true, &["connect", "nope"], &[("FAKE_STDOUT", "zeshij: no connection found for 'nope'\n")]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!((text(&out.stdout), text(&out.stderr)), ("", "zeshij: no connection found for 'nope'\n"));
}

#[test]
fn a_longer_answer_that_starts_like_an_error_is_output() {
    let fake = Fake::new("not-an-error");
    let answer = "zeshij: one\nzeshij: two\n";
    let out = fake.run(true, &["list", "--format", "zeshij: {name}"], &[("FAKE_STDOUT", answer)]);
    assert_eq!((out.status.code(), text(&out.stdout), text(&out.stderr)), (Some(0), answer, ""));
}

#[test]
fn a_zellij_error_keeps_its_exit_code_and_message() {
    let fake = Fake::new("zellij-error");
    let out = fake.run(true, &["list"], &[("FAKE_STDERR", "boom\n"), ("FAKE_RC", "3")]);
    assert_eq!((out.status.code(), text(&out.stdout), text(&out.stderr)), (Some(3), "", "boom\n"));
}

#[test]
fn a_session_that_is_not_live_is_an_error() {
    let fake = Fake::new("not-found");
    let env = [
        ("FAKE_STDERR", "Session 'zeshij-bridge-1-2' not found. The following sessions are active:\n"),
        ("FAKE_STDOUT", "beta [Created 0s ago]\nalpha [Created 1s ago]\n"),
    ];
    let out = fake.run(true, &["list"], &env);
    assert_eq!(out.status.code(), Some(1), "Zellij exits 0 here");
    assert_eq!(text(&out.stdout), "", "the list of live sessions is no answer");
    assert!(text(&out.stderr).contains("not found"), "{}", text(&out.stderr));
}

#[test]
fn no_active_session_is_tried_twice_more() {
    let fake = Fake::new("p23-ok");
    let out = fake.run(true, &["list", "-c"], &[("FAKE_NO_SESSION", "2"), ("FAKE_STDOUT", "cfg\n")]);
    assert_eq!(fake.calls().len(), 3);
    assert!(fake.calls().iter().all(|c| c == &["pipe", "--plugin", "zeshij", "--", "list -c"]));
    assert_eq!((out.status.code(), text(&out.stdout), text(&out.stderr)), (Some(0), "cfg\n", ""));

    let fake = Fake::new("p23-fail");
    let out = fake.run(true, &["list", "-c"], &[("FAKE_NO_SESSION", "9")]);
    assert_eq!(fake.calls().len(), 3, "at most 2 retries");
    assert_eq!((out.status.code(), text(&out.stderr)), (Some(1), "There is no active session!\n"));
}

#[test]
fn the_picker_opens_the_floating_plugin() {
    for args in [&[][..], &["picker"], &["pk"], &["pick"]] {
        let fake = Fake::new("picker");
        let out = fake.run(true, args, &[("FAKE_STDOUT", "plugin_7\n")]);
        assert_eq!(fake.calls(), [["action", "launch-or-focus-plugin", "zeshij", "--floating", "--move-to-focused-tab"]], "{args:?}");
        assert_eq!((out.status.code(), text(&out.stdout)), (Some(0), ""), "the pane id is not printed");
    }
}

#[test]
fn local_commands_never_call_zellij() {
    for inside in [true, false] {
        let fake = Fake::new("local");
        for args in [&["--help"][..], &["connect", "--help"], &["help", "list"], &["--version"], &["man"], &["completion", "zsh"]] {
            let out = fake.run(inside, args, &[]);
            assert_eq!(out.status.code(), Some(0), "{args:?}");
            assert!(!out.stdout.is_empty(), "{args:?}");
        }
        assert!(fake.calls().is_empty(), "{:?}", fake.calls());
    }
}

#[test]
fn without_zellij_in_path_the_error_says_so() {
    for (inside, args) in [(true, &["list"][..]), (false, &["list", "-c"]), (true, &[][..]), (false, &["connect", "x"])] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_zeshij"));
        let sockets = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-sockets");
        cmd.args(args).env("PATH", "/var/empty").env("ZELLIJ_SOCKET_DIR", sockets).env_remove("ZELLIJ");
        if inside {
            cmd.env("ZELLIJ", "0");
        }
        let out = cmd.output().unwrap();
        assert_eq!((out.status.code(), text(&out.stderr)), (Some(1), "zeshij: zellij not found in PATH\n"), "{inside} {args:?}");
    }
}

/// A shell stops its loop only when the command dies by the signal: an exit 130 lets it go on.
/// Ctrl-C reaches the whole process group, so the zellij call the main thread waits on fails
/// too: the main thread must not exit 1 before the signal does, nor print that call's error.
/// That race is lost about once in 10 runs (review R20), hence 30.
#[test]
fn ctrl_c_outside_zellij_removes_the_bridge_and_dies_by_the_signal() {
    for run in 0..30 {
        let fake = Fake::new("sigint");
        let mut cmd = fake.command(false, &["connect", "x"], &[("FAKE_HANG", "attach --create-background")]);
        let child = cmd.process_group(0).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let start = Instant::now();
        while !fake.calls().iter().any(|c| c.iter().any(|a| a == "--create-background")) {
            assert!(start.elapsed() < Duration::from_secs(10), "no bridge: {:?}", fake.calls());
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(Duration::from_millis(50)); // the fake is in its sleep
        kill(Pid::from_raw(-(child.id() as i32)), Signal::SIGINT).unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!((out.status.signal(), out.status.code(), text(&out.stderr)), (Some(2), None, ""), "run {run}: {out:?}");
        let first = |c: &Vec<String>| c.first().cloned().unwrap_or_default();
        assert!(fake.calls().iter().any(|c| first(c) == "delete-session"), "{:?}", fake.calls());
    }
}

#[test]
fn root_without_a_path_needs_zellij() {
    let fake = Fake::new("root");
    let out = fake.run(false, &["root"], &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).starts_with("zeshij: root without a path"), "{}", text(&out.stderr));
    assert!(fake.calls().is_empty());
    fake.run(true, &["root"], &[]);
    assert_eq!(fake.calls(), [["pipe", "--plugin", "zeshij", "--", "root"]], "inside it is the current session's root");
}
