mod app;
mod commands;
mod config;
mod format;
mod history;
mod layout;
mod matcher;
mod naming;
mod paths;
mod sources;
mod ui;

use app::{App, Effect, Origin};
use sources::{DeadSession, LayoutData, SessionData};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use zellij_tile::prelude::*;

/// The shell around [`App`] (decisioni.md D9): Zellij events in, host calls out.
#[derive(Default)]
struct State {
    app: Option<App>,
}

register_plugin!(State);

const PERMISSIONS: &[PermissionType] = &[
    PermissionType::ReadApplicationState,
    PermissionType::ChangeApplicationState,
    PermissionType::RunCommands,
    PermissionType::ReadCliPipes,
];

fn session_data(info: SessionInfo) -> SessionData {
    let mut tabs = info.tabs;
    tabs.sort_by_key(|t| t.position);
    SessionData {
        name: info.name,
        is_current: info.is_current_session,
        // ponytail: `active` = a tab some client looks at; with clients on different tabs the
        // first wins, not this client's. Use `other_focused_clients` if users share sessions.
        active_tab: tabs.iter().position(|t| t.active),
        panes: tabs.iter().map(|t| capture_panes(t, &info.panes)).collect(),
        tabs: tabs.into_iter().map(|t| t.name).collect(),
        age_secs: info.creation_time.as_secs(),
        clients: info.connected_clients,
    }
}

/// User layouts (`File`) and built-ins; URL and string layouts are not offered by Zellij here.
fn layout_data(info: &LayoutInfo) -> Option<LayoutData> {
    match info {
        LayoutInfo::File(name, meta) => Some(LayoutData {
            name: name.clone(),
            tabs: meta
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| t.name.clone().unwrap_or_else(|| format!("Tab #{}", i + 1)))
                .collect(),
            builtin: false,
        }),
        LayoutInfo::BuiltIn(name) => Some(LayoutData { name: name.clone(), tabs: Vec::new(), builtin: true }),
        _ => None,
    }
}

/// sesh previews a session with `tmux capture-pane -t <session>`, the active pane of the active
/// window. Here a whole tab, as tmux `choose-tree` draws a window (D34): its tiled terminals,
/// only the fullscreen one when a pane is fullscreen. Plugins are skipped: their screens are
/// empty (P3). ponytail: floating panes are left out; overlay them if users miss them.
fn capture_panes(tab: &TabInfo, manifest: &PaneManifest) -> Vec<ui::PaneBox> {
    let tiled: Vec<&PaneInfo> =
        manifest.panes.get(&tab.position).into_iter().flatten().filter(|p| !p.is_plugin && !p.is_suppressed && !p.is_floating).collect();
    let shown = match tiled.iter().find(|p| p.is_fullscreen) {
        Some(p) => vec![*p],
        None => tiled,
    };
    shown.into_iter().map(|p| ui::PaneBox { id: p.id, x: p.pane_x, y: p.pane_y, cols: p.pane_columns, rows: p.pane_rows }).collect()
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
                    Ok(list) => {
                        // Only the current session's info carries the layouts (with their tabs).
                        let layouts = list
                            .live_sessions
                            .iter()
                            .find(|s| s.is_current_session)
                            .map(|s| s.available_layouts.iter().filter_map(layout_data).collect())
                            .unwrap_or_default();
                        queue.extend(app.on_sessions(
                            list.live_sessions.into_iter().map(session_data).collect(),
                            list.resurrectable_sessions
                                .into_iter()
                                .map(|(name, age)| DeadSession { name, age_secs: age.as_secs() })
                                .collect(),
                            layouts,
                        ))
                    }
                    Err(e) => eprintln!("zeshij: get_session_list: {e}"),
                },
                // As Zellij's session manager: the tab position, or `None` for the tab Zellij picks.
                Effect::Switch { name, tab } => switch_session_with_focus(&name, tab, None),
                Effect::GoToTab(position) => go_to_tab(position as u32),
                Effect::Create { name, cwd, kdl: None } => {
                    switch_session_with_cwd(Some(&name), Some(PathBuf::from(cwd)))
                }
                Effect::Create { name, cwd, kdl: Some(kdl) } => switch_session_with_layout(
                    Some(&name),
                    LayoutInfo::Stringified(kdl),
                    Some(PathBuf::from(cwd)),
                ),
                // Zellij joins its layout dir to a `File` name (`apply_layout_dir`), so a built-in
                // only loads as `BuiltIn`, as in Zellij's session manager.
                Effect::CreateFromLayout { name, cwd, layout, builtin } => switch_session_with_layout(
                    Some(&name),
                    if builtin { LayoutInfo::BuiltIn(layout) } else { LayoutInfo::File(layout, LayoutMetadata::default()) },
                    Some(PathBuf::from(cwd)),
                ),
                Effect::NewSession { name, layout: None, .. } => switch_session_with_cwd(name.as_deref(), None),
                Effect::NewSession { name, layout: Some(layout), builtin } => switch_session_with_layout(
                    name.as_deref(),
                    if builtin { LayoutInfo::BuiltIn(layout) } else { LayoutInfo::File(layout, LayoutMetadata::default()) },
                    None,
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
                        eprintln!("zeshij: {}: {e}", history::FILE);
                    }
                }
                Effect::RecordPath { name, path } => {
                    if let Err(e) = history::record_path(&name, &path) {
                        eprintln!("zeshij: {}: {e}", history::PATHS_FILE);
                    }
                }
                Effect::SetTimeout(secs) => set_timeout(secs),
                Effect::CliBlock(id) => block_cli_pipe_input(&id),
                Effect::CliOutput { pipe_id, text } => cli_pipe_output(&pipe_id, &text),
                Effect::CliUnblock(id) => unblock_cli_pipe_input(&id),
                Effect::RenamePane => rename_plugin_pane(get_plugin_ids().plugin_id, "zeshij"),
                // Floating only: Zellij 0.45.1 pulls the last tiled pane of a tab out of the tiling
                // to float it, which closes the tab, and the session with it (D32). Without x and y
                // Zellij centers the pane (`PaneGeom::apply_floating_pane_position`).
                Effect::ResizePane { width, height } => {
                    let id = PaneId::Plugin(get_plugin_ids().plugin_id);
                    if let Some(coords) = get_pane_info(id)
                        .filter(|p| p.is_floating)
                        .and_then(|_| FloatingPaneCoordinates::new(None, None, width, height, None, None))
                    {
                        change_floating_panes_coordinates(vec![(id, coords)]);
                    }
                }
                Effect::RequestPermission => request_permission(PERMISSIONS),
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
        request_permission(PERMISSIONS);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn pane(id: u32, focused: bool, floating: bool, plugin: bool) -> PaneInfo {
        PaneInfo { id, is_focused: focused, is_floating: floating, is_plugin: plugin, is_selectable: true, ..Default::default() }
    }

    fn ids(panes: &[ui::PaneBox]) -> Vec<u32> {
        panes.iter().map(|p| p.id).collect()
    }

    /// Tab 0 has a focused terminal 50 that must never be captured with tab 1.
    fn pick(panes: Vec<PaneInfo>) -> Vec<ui::PaneBox> {
        let tab = TabInfo { position: 1, active: true, are_floating_panes_visible: true, ..Default::default() };
        let manifest = PaneManifest { panes: HashMap::from([(0, vec![pane(50, true, false, false)]), (1, panes)]) };
        capture_panes(&tab, &manifest)
    }

    #[test]
    fn the_preview_captures_the_tiled_terminals_of_a_tab() {
        let zeshij = pane(9, true, true, true);
        let right = PaneInfo { pane_x: 123, pane_y: 1, pane_columns: 122, pane_rows: 26, ..pane(2, true, false, false) };
        let got = pick(vec![pane(1, false, false, false), right, zeshij.clone(), pane(3, true, true, false)]);
        assert_eq!(ids(&got), [1, 2], "plugins and floating panes left out");
        assert_eq!(got[1], ui::PaneBox { id: 2, x: 123, y: 1, cols: 122, rows: 26 });
        let hidden = PaneInfo { is_suppressed: true, ..pane(5, true, false, false) };
        assert_eq!(ids(&pick(vec![hidden, pane(4, false, false, false)])), [4]);
        let full = PaneInfo { is_fullscreen: true, ..pane(7, true, false, false) };
        assert_eq!(ids(&pick(vec![pane(6, false, false, false), full])), [7], "a fullscreen pane hides the others");
        assert!(pick(vec![zeshij, pane(6, false, true, false)]).is_empty(), "no tiled terminal");
        assert!(pick(Vec::new()).is_empty());
    }

    #[test]
    fn layouts_keep_their_tab_names() {
        let tab = |name: Option<&str>| TabMetadata { panes: Vec::new(), name: name.map(String::from) };
        let meta = LayoutMetadata { tabs: vec![tab(Some("editor")), tab(None)], ..Default::default() };
        let user = layout_data(&LayoutInfo::File("dev".into(), meta)).unwrap();
        assert_eq!((user.name.as_str(), user.builtin), ("dev", false));
        assert_eq!(user.tabs, ["editor", "Tab #2"]);
        assert!(layout_data(&LayoutInfo::BuiltIn("compact".into())).unwrap().builtin);
        assert_eq!(layout_data(&LayoutInfo::Url("https://x/l.kdl".into())), None);
    }

    #[test]
    fn each_tab_has_its_panes_in_tab_order() {
        // D40: a sub-row previews its tab; the index in `tabs` is the tab position.
        let tabs = vec![TabInfo { position: 1, ..Default::default() }, TabInfo { position: 0, ..Default::default() }];
        let panes = PaneManifest {
            panes: HashMap::from([(0, vec![pane(3, false, false, false), pane(4, true, false, false)]), (1, vec![pane(8, true, false, false)])]),
        };
        let s = session_data(SessionInfo { tabs, panes, ..Default::default() });
        assert_eq!(s.panes.iter().map(|p| ids(p)).collect::<Vec<_>>(), [vec![3, 4], vec![8]]);
    }

    #[test]
    fn session_data_keeps_the_active_tab_and_the_clients() {
        let tab = |name: &str, position, active| TabInfo { name: name.into(), position, active, ..Default::default() };
        let info = SessionInfo { tabs: vec![tab("b", 1, true), tab("a", 0, false)], connected_clients: 2, ..Default::default() };
        let s = session_data(info);
        assert_eq!((s.tabs, s.active_tab, s.clients), (vec!["a".to_string(), "b".into()], Some(1), 2));
    }
}
