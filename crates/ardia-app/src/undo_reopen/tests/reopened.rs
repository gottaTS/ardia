use std::sync::Arc;

use super::*;
use ardia_engine::MockBrowserEngine;
use ardia_state::{EntryId, TabId};
use serde_json::json;

struct App(Arc<AppCoordinator>);

impl App {
    fn new() -> App {
        let store = Arc::new(crate::test_fixtures::fresh_store(IdGen::with_launch(
            "undo",
        )));
        let engine = Arc::new(MockBrowserEngine::started());
        let app = AppCoordinator::new(store, engine, crate::CoordinatorConfig::default());
        app.start();
        let app = App(app);
        app.act(Action::UpdateSettings {
            patch: SettingsPatch::new()
                .set("undoReopensClosedTab", true)
                .set("warnBeforeClosingTabGroup", false)
                .set("warnBeforeClosingWindow", false),
            from_sync: false,
        });
        app
    }

    fn pump(&self) {
        for _ in 0..12 {
            self.0.poll_parked();
            if self.0.pump().rounds == 0 && self.0.poll_parked() == 0 {
                break;
            }
        }
    }

    fn act(&self, action: Action) -> ardia_state::actions::Outcome {
        std::thread::sleep(ONE_GESTURE);
        let outcome = self.0.dispatch_action(action).expect("action");
        self.pump();
        outcome
    }

    fn window(&self, urls: &[&str]) -> (WindowId, Vec<TabId>) {
        let opened = self.act(Action::OpenWindow {
            kind: WindowKind::Main,
            profile: None,
            url: Some(urls[0].into()),
            frame: None,
        });
        let window = opened.window.expect("a window");
        let first = self.tab(urls[0]);
        let rest = urls[1..].iter().map(|url| {
            let tab = NewTab {
                url: Some((*url).into()),
                ..NewTab::default()
            };
            let window = window.clone();
            self.act(Action::NewTab { window, tab }).tab.expect("a tab")
        });
        let tabs = std::iter::once(first).chain(rest).collect();
        (window, tabs)
    }

    fn state(&self) -> Arc<BrowserState> {
        self.0.store().snapshot()
    }

    fn tab(&self, url: &str) -> TabId {
        let state = self.state();
        let tab = state.tabs.values().find(|tab| tab.url == url);
        tab.expect("an open tab").id.clone()
    }

    fn move_above(&self, tab: &TabId, above: &TabId) {
        self.act(Action::MoveTabs {
            tabs: vec![tab.clone()],
            window: self
                .state()
                .tab(tab.as_str())
                .expect("tab")
                .window_id
                .clone(),
            before: Some(above.clone()),
        });
    }

    fn front_urls(&self) -> Vec<String> {
        let state = self.state();
        let front = crate::menu_bridge::focused_window(&state).expect("a window");
        let tabs = &state.window(front.as_str()).expect("window").tab_ids;
        tabs.iter()
            .map(|id| state.tab(id.as_str()).expect("tab").url.clone())
            .collect()
    }

    fn undo(&self) {
        self.0.undo_or_reopen_closed_tab();
        self.pump();
    }

    fn redo(&self) {
        self.0.redo_or_close_reopened_tab();
        self.pump();
    }
}

type Reopen = fn(&App, &EntryId);

const A: &str = "https://a.example/";
const B: &str = "https://b.example/";
const C: &str = "https://c.example/";
const X: &str = "https://x.example/";
const Y: &str = "https://y.example/";
const PIN: &str = "https://pin.example/";

#[test]
fn issue_8627_undo_goes_on_through_a_windows_moves_after_it_brings_the_window_back() {
    let _scope = crate::control_scope::ControlScope::isolated();
    let app = App::new();
    let (first, older) = app.window(&[X, Y]);
    app.move_above(&older[1], &older[0]);
    let (second, tabs) = app.window(&[A, B, C, PIN]);
    app.act(Action::SetPin {
        tab: tabs[3].clone(),
        pin: Some(ardia_state::model::TabPin::Row),
    });
    let before = app.front_urls();
    app.move_above(&tabs[2], &tabs[0]);
    let moved = app.front_urls();
    assert_eq!(moved, [PIN, C, A, B]);

    app.act(Action::CloseWindow {
        window: second.clone(),
    });
    assert!(app.state().window(second.as_str()).is_none(), "it closed");
    app.undo();
    assert_eq!(app.front_urls(), moved, "the window is back");
    app.undo();
    assert_eq!(app.front_urls(), before, "its move is undone");
    app.redo();
    assert_eq!(app.front_urls(), moved, "its move is redone");
    app.undo();
    app.undo();
    app.act(Action::FocusWindow { window: first });
    let loose = |urls: Vec<String>| -> Vec<String> {
        urls.into_iter()
            .filter(|url| url == X || url == Y)
            .collect()
    };
    assert_eq!(loose(app.front_urls()), [Y, X]);
    app.undo();
    assert_eq!(loose(app.front_urls()), [X, Y], "the older move is undone");
}

#[test]
fn issue_8849_undo_goes_on_through_older_moves_after_any_other_way_of_reopening() {
    let _scope = crate::control_scope::ControlScope::isolated();
    let routes: [(&str, Reopen); 4] = [
        ("shortcut", |app, _| {
            app.0.run_command("reopenClosedTab", None).expect("reopen");
        }),
        ("history menu", |app, entry| {
            let id = Some(entry.as_str());
            app.0.run_command("restoreClosed", id).expect("restore");
        }),
        ("control socket", |app, entry| {
            let params = json!({ "id": entry.as_str() });
            app.0.control_closed_restore(&params).expect("restore");
        }),
        ("reopen closed window", |app, _| {
            app.0
                .run_command("reopenClosedWindow", None)
                .expect("reopen");
        }),
    ];
    for (route, reopen) in routes {
        for closes in ["tab", "folder", "window"] {
            if route == "reopen closed window" && closes != "window" {
                continue;
            }
            let app = App::new();
            app.window(&[X]);
            let (window, tabs) = app.window(&[A, B, C]);
            let folder = app.act(Action::GroupTabs {
                tabs: tabs[1..].to_vec(),
                name: "Folder".into(),
                pinned: false,
            });
            let before = app.front_urls();
            app.move_above(&tabs[2], &tabs[1]);
            let moved = app.front_urls();
            assert_eq!(moved, [A, C, B]);
            app.act(match closes {
                "tab" => close(&tabs[2]),
                "folder" => Action::CloseGroup {
                    group: folder.group.expect("a folder"),
                },
                _ => Action::CloseWindow { window },
            });
            let entry = app
                .state()
                .newest_closed(None)
                .unwrap_or_else(|| panic!("no {closes} closed before {route}"))
                .id()
                .clone();
            reopen(&app, &entry);
            app.pump();
            assert_eq!(app.front_urls(), moved, "{closes} back by {route}");
            app.undo();
            assert_eq!(app.front_urls(), before, "{closes} back by {route}, undone");
            app.redo();
            assert_eq!(app.front_urls(), moved, "{closes} back by {route}, redone");
        }
    }
}
