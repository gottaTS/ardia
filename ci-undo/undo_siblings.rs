#[path = "common/mod.rs"]
mod common;

use ardia_state::actions::{Action, NewTab};
use ardia_state::ids::{TabId, WindowId};
use ardia_state::model::{PageKind, TabPin};
use ardia_state::settings::AfterClosingTab;
use ardia_state::splits::SplitSide;
use common::World;
use std::sync::Arc;

fn tab(w: &mut World, window: &WindowId, name: &str) -> TabId {
    w.act(Action::NewTab {
        window: window.clone(),
        tab: NewTab {
            url: Some(format!("https://{name}.test/")),
            background: true,
            ..NewTab::default()
        },
    })
    .tab
    .expect("a tab")
}

fn named(w: &World, name: &str) -> TabId {
    let url = format!("https://{name}.test/");
    let mut found = w.state.tabs.values().filter(|t| t.url == url);
    let tab = found
        .next()
        .unwrap_or_else(|| panic!("no {name}"))
        .id
        .clone();
    assert!(found.next().is_none(), "{name} twice");
    tab
}

fn names(w: &World, window: &WindowId) -> Vec<String> {
    let tabs = w.state.windows[window].tab_ids.iter();
    tabs.map(|id| {
        w.state.tabs[id]
            .url
            .trim_start_matches("https://")
            .trim_end_matches(".test/")
            .to_owned()
    })
    .collect()
}

fn reopen(w: &mut World) {
    w.act(Action::ReopenClosed { window: None });
}

fn reopen_window(w: &mut World, window: &WindowId) -> WindowId {
    w.act(Action::CloseWindow {
        window: window.clone(),
    });
    let back = w.act(Action::ReopenClosed { window: None });
    back.replaced.window.expect("the window came back").1
}

fn split_c_beside_last(w: &mut World, window: &WindowId) {
    for name in ["a", "b", "c", "d", "last"] {
        tab(w, window, name);
    }
    let (c, last) = (named(w, "c"), named(w, "last"));
    w.act(Action::DropIntoSplit {
        tab: c,
        anchor: last,
        side: SplitSide::Right,
    });
}

fn unsplit_after(reopened_neighbours: bool) -> Vec<String> {
    let mut w = World::new();
    let window = w.open();
    split_c_beside_last(&mut w, &window);
    if reopened_neighbours {
        for name in ["b", "d"] {
            let closing = named(&w, name);
            w.close(&[&closing]);
            reopen(&mut w);
        }
    }
    let a = named(&w, "a");
    w.close(&[&a]);
    let last = named(&w, "last");
    w.close(&[&last]);
    names(&w, &window)
}

#[test]
fn split_origins_after_the_neighbours_were_reopened() {
    assert_eq!(unsplit_after(true), unsplit_after(false));
}

#[test]
fn split_origins_after_the_window_was_reopened() {
    let run = |reopened: bool| {
        let mut w = World::new();
        let mut window = w.open();
        split_c_beside_last(&mut w, &window);
        if reopened {
            window = reopen_window(&mut w, &window);
        }
        let last = named(&w, "last");
        w.close(&[&last]);
        names(&w, &window)
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn opener_id_after_the_opener_was_reopened() {
    let run = |reopened: bool| {
        let mut w = World::new();
        let window = w.open();
        let opener = tab(&mut w, &window, "opener");
        tab(&mut w, &window, "other");
        w.open_child(&window, &opener, "https://first.test/", true);
        if reopened {
            w.close(&[&opener]);
            reopen(&mut w);
        }
        let opener = named(&w, "opener");
        w.open_child(&window, &opener, "https://second.test/", true);
        names(&w, &window)
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn opener_id_after_the_window_was_reopened() {
    let run = |reopened: bool| {
        let mut w = World::new();
        let mut window = w.open();
        let opener = tab(&mut w, &window, "opener");
        tab(&mut w, &window, "other");
        w.open_child(&window, &opener, "https://first.test/", true);
        if reopened {
            window = reopen_window(&mut w, &window);
        }
        let opener = named(&w, "opener");
        w.open_child(&window, &opener, "https://second.test/", true);
        names(&w, &window)
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn pinned_opener_id_after_the_window_was_reopened() {
    let run = |reopened: bool| {
        let mut w = World::new();
        let mut window = w.open();
        w.set_setting("cmdClickCreatesTabGroup", true);
        tab(&mut w, &window, "other");
        let pin = tab(&mut w, &window, "pin");
        w.set_pin(&pin, Some(TabPin::Row));
        w.open_child(&window, &pin, "https://first.test/", true);
        if reopened {
            window = reopen_window(&mut w, &window);
        }
        let pin = named(&w, "pin");
        w.open_child(&window, &pin, "https://second.test/", true);
        let mut groups: Vec<usize> = w.state.groups.values().map(|g| g.tab_ids.len()).collect();
        groups.sort();
        groups
    };
    assert_eq!(run(true), run(false), "tabs in each group");
}

fn close_over_top_app(reopened: bool, awake: bool) -> String {
    let mut w = World::new();
    let mut window = w.open();
    w.set_setting("afterClosingTab", AfterClosingTab::PreviouslyActive);
    let top_app = w.open_tab(&window, "https://app.test/");
    w.set_pin(&top_app, Some(TabPin::TILE));
    w.open_tab(&window, "https://other.test/");
    w.act(Action::ActivateTab { tab: top_app });
    w.open_tab(&window, "https://over.test/");
    if reopened {
        window = reopen_window(&mut w, &window);
    }
    if awake {
        let ids: Vec<TabId> = w.state.tabs.keys().cloned().collect();
        for id in ids {
            let tabs = Arc::make_mut(&mut w.state.tabs);
            Arc::make_mut(tabs.get_mut(&id).expect("tab")).page.kind = PageKind::Loaded;
        }
    }
    let over = named(&w, "over");
    w.close(&[&over]);
    w.active_url(&window)
}

#[test]
fn close_return_to_after_the_window_was_reopened() {
    assert_eq!(
        close_over_top_app(true, false),
        close_over_top_app(false, false)
    );
}

#[test]
fn close_return_to_after_the_window_was_reopened_with_every_page_loaded() {
    assert_eq!(
        close_over_top_app(true, true),
        close_over_top_app(false, true)
    );
}
