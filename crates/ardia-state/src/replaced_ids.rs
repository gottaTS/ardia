use std::collections::HashMap;

use crate::closed::{ClosedLists, ClosedWindow};
use crate::state::BrowserState;
use crate::windows::BrowserWindow;
use crate::{GroupId, ProfileId, TabId, WindowId};

#[derive(Clone, Debug, PartialEq)]
struct Pinned<Id> {
    id: Id,
    profile: ProfileId,
    key: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClosedWindowIds {
    window: WindowId,
    pins: Vec<Pinned<TabId>>,
    folders: Vec<Pinned<GroupId>>,
}

impl ClosedWindowIds {
    pub(crate) fn of(state: &BrowserState, window: &BrowserWindow) -> Self {
        ClosedWindowIds {
            window: window.id.clone(),
            pins: window
                .tab_ids
                .iter()
                .filter(|id| state.in_pinned_container(id.as_str()))
                .filter_map(|id| state.tabs.get(id))
                .map(|tab| Pinned {
                    id: tab.id.clone(),
                    profile: tab.profile_id.clone(),
                    key: tab.pin_key().to_owned(),
                })
                .collect(),
            folders: state
                .groups
                .values()
                .filter(|group| group.pinned && group.window_id == window.id)
                .map(|group| Pinned {
                    id: group.id.clone(),
                    profile: group.profile_id.clone(),
                    key: group.pin_key().to_owned(),
                })
                .collect(),
        }
    }
}

fn matched<Id: Clone>(old: &[Pinned<Id>], new: &[Pinned<Id>]) -> Vec<(Id, Id)> {
    let by_key: HashMap<_, _> = new.iter().map(|p| ((&p.profile, &p.key), &p.id)).collect();
    old.iter()
        .filter_map(|p| Some((p.id.clone(), (*by_key.get(&(&p.profile, &p.key))?).clone())))
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplacedIds {
    pub window: Option<(WindowId, WindowId)>,
    pub tabs: Vec<(TabId, TabId)>,
    pub folders: Vec<(GroupId, GroupId)>,
}

impl ReplacedIds {
    pub fn is_empty(&self) -> bool {
        self.window.is_none() && self.tabs.is_empty() && self.folders.is_empty()
    }

    pub(crate) fn of_window(
        entry: &ClosedWindow,
        tabs: &[TabId],
        window: &mut BrowserWindow,
        closed: &mut ClosedLists,
    ) -> Self {
        let old = &entry.ids.window;
        if old.as_str().is_empty() {
            return ReplacedIds::default();
        }
        let of_tabs = closed.tabs.iter_mut().chain(&mut closed.cleaned_tabs);
        let of_groups = closed.groups.iter_mut().chain(&mut closed.deleted_groups);
        of_tabs
            .map(|entry| &mut entry.window_id)
            .chain(of_groups.map(|entry| &mut entry.window_id))
            .chain(window.emptied_profiles.iter_mut().map(|e| &mut e.window_id))
            .filter(|id| *id == old)
            .for_each(|id| *id = window.id.clone());
        let old_tabs = entry.tabs.iter().map(|tab| tab.closed_tab_id.clone());
        ReplacedIds {
            window: Some((old.clone(), window.id.clone())),
            tabs: old_tabs
                .zip(tabs)
                .filter_map(|(old, new)| Some((old?, new.clone())))
                .collect(),
            folders: Vec::new(),
        }
    }

    pub(crate) fn settle(&mut self, before: &BrowserState, after: &BrowserState) {
        if let Some((old, new)) = &self.window
            && let Some(closed) = before.closed.windows.iter().find(|c| c.ids.window == *old)
            && let Some(window) = after.windows.get(new)
        {
            let now = ClosedWindowIds::of(after, window);
            self.tabs.extend(matched(&closed.ids.pins, &now.pins));
            self.folders = matched(&closed.ids.folders, &now.folders);
        }
        self.tabs.retain(|(old, _)| !after.tabs.contains_key(old));
    }
}
