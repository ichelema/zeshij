mod app;
mod config;
mod history;
mod layout;
mod matcher;
mod naming;
mod paths;
mod sources;
mod ui;

use app::{App, Effect, Origin};
use sources::{DeadSession, SessionData};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use zellij_tile::prelude::*;

/// The shell around [`App`] (decisioni.md D9): Zellij events in, host calls out.
#[derive(Default)]
struct State {
    app: Option<App>,
}

register_plugin!(State);

fn session_data(info: SessionInfo) -> SessionData {
    let mut tabs = info.tabs;
    tabs.sort_by_key(|t| t.position);
    SessionData {
        name: info.name,
        is_current: info.is_current_session,
        tabs: tabs.into_iter().map(|t| t.name).collect(),
        age_secs: info.creation_time.as_secs(),
    }
}

impl State {
    /// Runs the effects in order; synchronous host answers feed more effects into the queue.
    fn run(&mut self, effects: Vec<Effect>) {
        let Some(app) = self.app.as_mut() else {
            return;
        };
        let mut queue: VecDeque<Effect> = effects.into();
        while let Some(effect) = queue.pop_front() {
            match effect {
                Effect::RunCommand { argv, ctx } => {
                    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                    run_command(&argv, ctx);
                }
                Effect::RefreshSessions => match get_session_list() {
                    Ok(list) => queue.extend(app.on_sessions(
                        list.live_sessions.into_iter().map(session_data).collect(),
                        list.resurrectable_sessions
                            .into_iter()
                            .map(|(name, age)| DeadSession { name, age_secs: age.as_secs() })
                            .collect(),
                    )),
                    Err(e) => eprintln!("zesh: get_session_list: {e}"),
                },
                Effect::Switch { name } => switch_session(Some(&name)),
                Effect::Create { name, cwd, kdl: None } => {
                    switch_session_with_cwd(Some(&name), Some(PathBuf::from(cwd)))
                }
                Effect::Create { name, cwd, kdl: Some(kdl) } => switch_session_with_layout(
                    Some(&name),
                    LayoutInfo::Stringified(kdl),
                    Some(PathBuf::from(cwd)),
                ),
                Effect::Kill { name } => {
                    let result = kill_sessions(&[name.as_str()]);
                    queue.extend(app.on_removed(&name, result));
                }
                Effect::DeleteDead { name } => {
                    let result = delete_dead_session(&name);
                    queue.extend(app.on_removed(&name, result));
                }
                Effect::RecordHistory { left } => {
                    if let Err(e) = history::record(&left) {
                        eprintln!("zesh: {}: {e}", history::FILE);
                    }
                }
                Effect::RecordPath { name, path } => {
                    if let Err(e) = history::record_path(&name, &path) {
                        eprintln!("zesh: {}: {e}", history::PATHS_FILE);
                    }
                }
                Effect::SetTimeout(secs) => set_timeout(secs),
                Effect::CliBlock(id) => block_cli_pipe_input(&id),
                Effect::CliOutput { pipe_id, text } => cli_pipe_output(&pipe_id, &text),
                Effect::CliUnblock(id) => unblock_cli_pipe_input(&id),
                Effect::RenamePane => rename_plugin_pane(get_plugin_ids().plugin_id, "zesh"),
                Effect::Close => close_self(),
            }
        }
    }
}

impl ZellijPlugin for State {
    fn load(&mut self, configuration: BTreeMap<String, String>) {
        // Subscribe first: with cached permissions the result is sent at once (critica F1).
        subscribe(&[
            EventType::PermissionRequestResult,
            EventType::ModeUpdate,
            EventType::Key,
            EventType::RunCommandResult,
            EventType::Timer,
            EventType::Visible,
            EventType::PastedText,
        ]);
        request_permission(&[
            PermissionType::ReadApplicationState,
            PermissionType::ChangeApplicationState,
            PermissionType::RunCommands,
            PermissionType::ReadCliPipes,
        ]);
        // Variables are read one by one: the environment holds the server's secrets (P7).
        let env = Box::new(|k: &str| std::env::var(k).ok());
        self.app = Some(App::new(&configuration, env, history::load(), history::load_paths()));
    }

    fn update(&mut self, event: Event) -> bool {
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        let effects = match event {
            Event::PermissionRequestResult(status) => {
                app.on_permissions(matches!(status, PermissionStatus::Granted))
            }
            Event::ModeUpdate(mode) => app.on_mode(
                mode.session_name,
                mode.shell.map(|p| p.to_string_lossy().into_owned()),
            ),
            Event::Key(key) => app.on_key(&key),
            Event::RunCommandResult(exit, stdout, stderr, ctx) => {
                app.on_command(exit, &stdout, &stderr, &ctx)
            }
            Event::Timer(elapsed) => app.on_timer(elapsed),
            Event::Visible(visible) => app.on_visible(visible),
            Event::PastedText(text) => app.on_paste(&text),
            _ => return false,
        };
        self.run(effects);
        true
    }

    fn pipe(&mut self, message: PipeMessage) -> bool {
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        let origin = match message.source {
            PipeSource::Cli(id) => Origin::Cli(id),
            _ => Origin::Message,
        };
        let effects = app.on_pipe(origin, &message.name, message.payload.as_deref(), &message.args);
        self.run(effects);
        true
    }

    fn render(&mut self, rows: usize, cols: usize) {
        if let Some(app) = self.app.as_mut() {
            print!("{}", app.render(rows, cols));
        }
    }
}
