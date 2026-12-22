use super::*;
use ardia_state::closed::ClosedEntry;
use ardia_state::model::TabPin;
use ardia_state::{EntryId, TabId};

const STEPS_IN_A_ROW: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    MoveTab,
    LeaveFolder,
    MovePin,
    CloseTab,
    CloseFolder,
    CloseWindow,
    OtherWindow,
    Undo,
    Redo,
    ReopenLast,
    ReopenOldest,
    ReopenWindow,
}

const STEPS: [Step; 12] = [
    Step::MoveTab,
    Step::LeaveFolder,
    Step::MovePin,
    Step::CloseTab,
    Step::CloseFolder,
    Step::CloseWindow,
    Step::OtherWindow,
    Step::Undo,
    Step::Redo,
    Step::ReopenLast,
    Step::ReopenOldest,
    Step::ReopenWindow,
];

#[derive(Clone, Debug, PartialEq)]
enum Did {
    Move(usize),
    Close,
}

#[derive(Clone)]
struct Session {
    state: BrowserState,
    history: KeyHistory,
    started: Instant,
    now: Millis,
    windows: [WindowId; 2],
    done: Vec<(Did, Option<Vec<String>>)>,
    in_order: bool,
}

impl Session {
    fn new(ids: &IdGen) -> Session {
        let mut state = BrowserState::from_session(SessionData::fresh(LoadOptions::default()), 1);
        let settings = Action::UpdateSettings {
            patch: SettingsPatch::new().set("undoReopensClosedTab", true),
            from_sync: false,
        };
        act(&mut state, ids, settings);
        let window = |state: &mut BrowserState, urls: &[&str]| {
            let open = Action::OpenWindow {
                kind: WindowKind::Main,
                profile: None,
                url: Some(urls[0].into()),
                frame: None,
            };
            let opened = state.apply(open, 2, ids).expect("window");
            let window = opened.window.expect("a window");
            let mut tabs = state
                .window(window.as_str())
                .expect("window")
                .tab_ids
                .clone();
            tabs.retain(|id| state.tab(id.as_str()).is_some_and(|t| t.url == urls[0]));
            for url in &urls[1..] {
                let tab = NewTab {
                    url: Some((*url).into()),
                    ..NewTab::default()
                };
                let window = window.clone();
                let made = state.apply(Action::NewTab { window, tab }, 2, ids);
                tabs.push(made.expect("tab").tab.expect("a tab"));
            }
            (window, tabs)
        };
        let (first, tabs) = window(
            &mut state,
            &[
                "a://1", "a://2", "a://3", "f://1", "f://2", "f://3", "p://1", "p://2", "p://3",
            ],
        );
        let folder = |state: &mut BrowserState, tabs: &[TabId], name: &str, pinned| {
            let action = Action::GroupTabs {
                tabs: tabs.to_vec(),
                name: name.into(),
                pinned,
            };
            let made = state.apply(action, 2, ids).expect("folder");
            made.group.expect("a folder")
        };
        folder(&mut state, &tabs[3..4], "Outer", false);
        let inner = folder(&mut state, &tabs[4..6], "Inner", false);
        let outer = state.group_of(tabs[3].as_str()).expect("outer").id.clone();
        act(
            &mut state,
            ids,
            Action::MoveGroup {
                group: inner,
                before: None,
                pinned: false,
                parent: Some(outer),
            },
        );
        folder(&mut state, &tabs[6..8], "Pinned", true);
        act(
            &mut state,
            ids,
            Action::SetPin {
                tab: tabs[8].clone(),
                pin: Some(TabPin::Row),
            },
        );
        let (second, _) = window(&mut state, &["b://1", "b://2", "b://3"]);
        Session {
            state,
            history: KeyHistory::default(),
            started: Instant::now(),
            now: 10_000,
            windows: [first, second],
            done: Vec::new(),
            in_order: true,
        }
    }

    fn front(&self) -> Option<usize> {
        let front = crate::menu_bridge::focused_window(&self.state)?;
        self.windows.iter().position(|w| *w == front)
    }

    fn sidebars(&self) -> Vec<String> {
        self.windows
            .iter()
            .map(|window| {
                let Some(window) = self.state.window(window.as_str()) else {
                    return "closed".into();
                };
                let rows = window.tab_ids.iter().map(|id| {
                    let tab = self.state.tab(id.as_str()).expect("listed");
                    let mut folders: Vec<_> = self
                        .state
                        .groups
                        .values()
                        .filter(|g| g.window_id == window.id && g.tab_ids.contains(id))
                        .map(|g| (g.tab_ids.len(), &g.name, g.pinned, g.parent_id.is_some()))
                        .collect();
                    folders.sort();
                    format!("{} {:?} {folders:?}", tab.url, tab.pin)
                });
                rows.collect::<Vec<_>>().join("\n")
            })
            .collect()
    }

    fn dispatch(&mut self, ids: &IdGen, action: Action) -> Option<ardia_state::actions::Outcome> {
        self.now += 1_000;
        self.history.forget_redo_after(&self.state, &action);
        let before = Arrangement::touched_by(&self.state, &action);
        let outcome = self.state.apply(action, self.now, ids).ok()?;
        if let Some(before) = before {
            let at = self.started + Duration::from_millis(self.now as u64);
            self.history.record(before, &self.state, at);
        }
        self.history.follow(&outcome.replaced);
        if let Some((old, new)) = &outcome.replaced.window {
            for window in self.windows.iter_mut().filter(|w| *w == old) {
                *window = new.clone();
            }
        }
        Some(outcome)
    }

    fn does(&mut self, ids: &IdGen, did: Did, action: Action) -> bool {
        let before = self.sidebars();
        if self.dispatch(ids, action).is_none() || self.sidebars() == before {
            return false;
        }
        self.done.push((did, Some(before)));
        true
    }

    fn undone(&mut self, did: impl Fn(&Did) -> bool) {
        let Some(at) = self.done.iter().rposition(|(done, _)| did(done)) else {
            self.in_order = false;
            return;
        };
        let (did, _) = self.done.remove(at);
        if at < self.done.len() {
            self.in_order &= did != Did::Close;
            self.done[at..]
                .iter_mut()
                .for_each(|(_, before)| *before = None);
        }
    }

    fn undo(&mut self, ids: &IdGen) -> bool {
        let Some(front) = self.front() else {
            return false;
        };
        if let Some(step) = self.history.next_move_back(&self.state) {
            let Action::Rearrange { to, .. } = &step else {
                panic!("{step:?} is no sidebar move");
            };
            self.dispatch(ids, step.clone())
                .expect("the move goes back");
            assert_eq!(to.current(&self.state).as_ref(), Some(&**to));
            self.history.moved_back(&step);
            self.undone(|did| *did == Did::Move(front));
            return true;
        }
        let window = Some(self.windows[front].clone());
        self.reopen(ids, Action::ReopenClosed { window })
            .is_some_and(|reopened| {
                let reopened = reopened.expect("what came back");
                self.history.redo.push(Redoable::Close(reopened));
                true
            })
    }

    fn redo(&mut self, ids: &IdGen) -> bool {
        let Some(step) = self.history.next_redo(&self.state) else {
            return false;
        };
        let before = Some(self.sidebars());
        self.dispatch(ids, step.clone()).expect("redo");
        let front = self.front();
        self.done.push(if matches!(step, Action::Rearrange { .. }) {
            self.history.moved_again(&self.state, &step);
            (Did::Move(front.expect("a window")), before)
        } else {
            (Did::Close, before)
        });
        true
    }

    fn reopen(&mut self, ids: &IdGen, action: Action) -> Option<Option<Reopened>> {
        let outcome = self.dispatch(ids, action)?;
        self.undone(|did| *did == Did::Close);
        Some(outcome.reopened)
    }

    fn restore(&mut self, ids: &IdGen, entry: Option<(EntryId, bool)>) -> bool {
        let window = self.front().map(|front| self.windows[front].clone());
        let Some((id, newest)) = entry else {
            return false;
        };
        self.in_order &= newest;
        self.reopen(ids, Action::RestoreClosed { id, window })
            .is_some()
    }

    fn take(&mut self, ids: &IdGen, step: Step) -> bool {
        let Some(front) = self.front() else {
            return false;
        };
        let state = self.state.clone();
        let window = self.windows[front].clone();
        let tabs = &state.window(window.as_str()).expect("front").tab_ids;
        let pinned = |id: &&TabId| state.in_pinned_container(id.as_str());
        let loose: Vec<&TabId> = tabs
            .iter()
            .filter(|id| !pinned(id) && state.group_of(id.as_str()).is_none())
            .collect();
        let to_front = |tabs: Vec<&TabId>| Action::MoveTabs {
            tabs: tabs.last().map(|id| (*id).clone()).into_iter().collect(),
            window: window.clone(),
            before: tabs.first().map(|id| (*id).clone()),
        };
        let inner = state
            .groups
            .values()
            .find(|g| g.window_id == window && g.parent_id.is_some());
        let newest = state.newest_closed(None).map(|e| e.id().clone());
        let closed = |id: &EntryId| (id.clone(), newest.as_ref() == Some(id));
        match step {
            Step::MoveTab => self.does(ids, Did::Move(front), to_front(loose)),
            Step::MovePin => {
                let in_folder = tabs
                    .iter()
                    .filter(pinned)
                    .filter(|id| state.group_of(id.as_str()).is_some());
                self.does(ids, Did::Move(front), to_front(in_folder.collect()))
            }
            Step::LeaveFolder => inner.is_some_and(|inner| {
                let tabs = vec![inner.tab_ids[0].clone()];
                self.does(ids, Did::Move(front), Action::RemoveFromGroups { tabs })
            }),
            Step::CloseTab => loose.len() > 1 && self.does(ids, Did::Close, close(loose[0])),
            Step::CloseFolder => inner.is_some_and(|inner| {
                let group = inner.id.clone();
                self.does(ids, Did::Close, Action::CloseGroup { group })
            }),
            Step::CloseWindow => self.does(ids, Did::Close, Action::CloseWindow { window }),
            Step::OtherWindow => self.focus(ids, 1 - front),
            Step::Undo => self.undo(ids),
            Step::Redo => self.redo(ids),
            Step::ReopenLast => self
                .reopen(
                    ids,
                    Action::ReopenClosed {
                        window: Some(window),
                    },
                )
                .is_some(),
            Step::ReopenOldest => {
                let oldest = [
                    state.closed.tabs.first().map(ClosedEntry::Tab),
                    state.closed.groups.first().map(ClosedEntry::Group),
                    state.closed.windows.first().map(ClosedEntry::Window),
                ];
                let oldest = oldest.into_iter().flatten().min_by_key(|e| e.closed_at());
                self.restore(ids, oldest.map(|e| closed(e.id())))
            }
            Step::ReopenWindow => {
                self.restore(ids, state.closed.windows.last().map(|w| closed(&w.id)))
            }
        }
    }

    fn focus(&mut self, ids: &IdGen, window: usize) -> bool {
        let window = self.windows[window].clone();
        self.state.window(window.as_str()).is_some()
            && self.dispatch(ids, Action::FocusWindow { window }).is_some()
    }

    fn undo_everything(mut self, ids: &IdGen, start: &[String], taken: &[Step]) {
        let mut undone = Vec::new();
        while let Some((did, before)) = self.done.last().cloned() {
            if let Did::Move(window) = did {
                assert!(self.focus(ids, window), "{taken:?} lost a window");
            }
            let after = self.sidebars();
            if self.front().is_none() {
                undone.clear();
                let from_menu = Action::ReopenClosed { window: None };
                assert!(self.reopen(ids, from_menu).is_some(), "{taken:?}");
                continue;
            }
            assert!(self.undo(ids), "{taken:?} left {did:?} stuck");
            if let Some(before) = before {
                assert_eq!(self.sidebars(), before, "{taken:?} undid {did:?}");
            }
            undone.push((did, after));
        }
        assert_eq!(self.sidebars(), start, "{taken:?} undone");
        for (did, after) in undone.into_iter().rev() {
            if let Did::Move(window) = did {
                assert!(self.focus(ids, window), "{taken:?} lost a window");
            }
            assert!(self.redo(ids), "{taken:?} can't redo {did:?}");
            assert_eq!(self.sidebars(), after, "{taken:?} redid {did:?}");
        }
    }
}

fn explore(
    session: &Session,
    ids: &IdGen,
    start: &[String],
    taken: &mut Vec<Step>,
    checked: &mut usize,
) {
    if session.in_order {
        session.clone().undo_everything(ids, start, taken);
        *checked += 1;
    }
    if taken.len() == STEPS_IN_A_ROW {
        return;
    }
    for step in STEPS {
        let mut next = session.clone();
        taken.push(step);
        if next.take(ids, step) {
            explore(&next, ids, start, taken, checked);
        }
        taken.pop();
    }
}

#[test]
fn every_short_sequence_of_moves_closes_and_reopens_can_be_undone() {
    let ids = IdGen::with_launch("sequences");
    let session = Session::new(&ids);
    let start = session.sidebars();
    let checked: usize = std::thread::scope(|scope| {
        let runs = STEPS.map(|step| {
            let (mut next, start) = (session.clone(), &start);
            scope.spawn(move || {
                let ids = IdGen::with_launch(format!("{step:?}"));
                let mut checked = 0;
                if next.take(&ids, step) {
                    explore(&next, &ids, start, &mut vec![step], &mut checked);
                }
                checked
            })
        });
        runs.map(|run| run.join().expect("a sequence failed"))
            .iter()
            .sum()
    });
    println!("{checked} sequences undone and redone");
    assert!(checked > 1_000, "only {checked} sequences ran");
}

#[test]
fn a_move_that_no_longer_fits_lets_older_ones_be_undone() {
    let ids = IdGen::with_launch("sequences");
    let mut session = Session::new(&ids);
    let start = session.sidebars();
    for step in [Step::MoveTab, Step::OtherWindow, Step::MoveTab] {
        assert!(session.take(&ids, step));
    }
    let moved = session.sidebars();
    let window = session.windows[0].clone();
    let blocked = session
        .state
        .apply(
            Action::NewTab {
                window,
                tab: NewTab {
                    url: Some("n://1".into()),
                    ..NewTab::default()
                },
            },
            session.now,
            &ids,
        )
        .expect("a new tab")
        .tab
        .expect("a tab");
    assert!(session.focus(&ids, 0));
    let with_new_tab = session.sidebars();
    assert!(!session.undo(&ids), "the sidebar has a tab the move didn't");
    assert_eq!(session.sidebars(), with_new_tab);
    assert!(session.focus(&ids, 1));
    assert!(session.undo(&ids), "the other window's move isn't stuck");
    assert_eq!(session.sidebars()[1], start[1]);
    act(
        &mut session.state,
        &ids,
        Action::ForgetTabs {
            tabs: vec![blocked],
        },
    );
    assert!(session.focus(&ids, 0));
    assert_eq!(session.sidebars()[0], moved[0]);
    assert!(session.undo(&ids), "the skipped move fits again");
    assert_eq!(session.sidebars(), start);
}

#[test]
fn a_move_put_back_another_way_is_skipped_for_the_one_before_it() {
    let ids = IdGen::with_launch("sequences");
    let mut session = Session::new(&ids);
    let start = session.sidebars();
    assert!(session.take(&ids, Step::MoveTab));
    let first = session.sidebars();
    let order = session.state.windows[&session.windows[1]].tab_ids.clone();
    assert!(session.take(&ids, Step::MoveTab));
    let moved = session.state.windows[&session.windows[1]].tab_ids.clone();
    let at = order.iter().zip(&moved).position(|(was, is)| was != is);
    let put_back = Action::MoveTabs {
        tabs: vec![moved[at.expect("a moved tab")].clone()],
        window: session.windows[1].clone(),
        before: None,
    };
    act(&mut session.state, &ids, put_back);
    assert_eq!(session.sidebars(), first);
    assert!(session.undo(&ids), "the first move still fits");
    assert_eq!(session.sidebars(), start);
}

#[test]
fn a_pin_waits_for_a_newer_move_in_another_window_that_shows_it_too() {
    let ids = IdGen::with_launch("sequences");
    let mut session = Session::new(&ids);
    let start = session.sidebars();
    for step in [
        Step::MovePin,
        Step::OtherWindow,
        Step::MoveTab,
        Step::OtherWindow,
    ] {
        assert!(session.take(&ids, step));
    }
    let moved = session.sidebars();
    assert!(!session.undo(&ids), "the other window's move comes first");
    assert_eq!(session.sidebars(), moved);
    for window in [0, 1] {
        assert!(session.focus(&ids, window));
        assert!(session.undo(&ids), "window {window} isn't stuck");
    }
    assert_eq!(session.sidebars(), start);
}
