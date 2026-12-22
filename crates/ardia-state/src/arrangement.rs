use std::collections::HashMap;

use crate::actions::Action;
use crate::groups::TabGroup;
use crate::model::TabPin;
use crate::replaced_ids::ReplacedIds;
use crate::state::BrowserState;
use crate::{ProfileId, TabId, WindowId};

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedTab {
    pub id: TabId,
    pub pin: Option<TabPin>,
    pub pinned_url: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Arrangement {
    pub window: WindowId,
    pub profile: ProfileId,
    pub tabs: Vec<PlacedTab>,
    pub groups: Vec<TabGroup>,
}

impl PartialEq for Arrangement {
    fn eq(&self, other: &Self) -> bool {
        let shape = |g: &TabGroup| {
            (
                g.id.clone(),
                g.parent_id.clone(),
                g.name.clone(),
                g.icon.clone(),
                g.color,
                g.pinned,
                g.tab_ids.clone(),
            )
        };
        self.window == other.window
            && self.profile == other.profile
            && self.tabs == other.tabs
            && self.groups.len() == other.groups.len()
            && self
                .groups
                .iter()
                .zip(&other.groups)
                .all(|(a, b)| shape(a) == shape(b))
    }
}

impl Arrangement {
    pub fn of(state: &BrowserState, window: &WindowId, profile: &ProfileId) -> Option<Arrangement> {
        let tabs = state
            .window(window.as_str())?
            .tab_ids
            .iter()
            .filter_map(|id| state.tab(id.as_str()))
            .filter(|tab| tab.profile_id == *profile)
            .map(|tab| PlacedTab {
                id: tab.id.clone(),
                pin: tab.pin.clone(),
                pinned_url: tab.pinned_url.clone(),
            })
            .collect();
        let groups: Vec<TabGroup> = state
            .groups
            .values()
            .filter(|g| g.window_id == *window && g.profile_id == *profile)
            .map(|g| (**g).clone())
            .collect();
        let mut arrangement = Arrangement {
            window: window.clone(),
            profile: profile.clone(),
            tabs,
            groups,
        };
        arrangement.sort_groups();
        Some(arrangement)
    }

    pub fn current(&self, state: &BrowserState) -> Option<Arrangement> {
        Arrangement::of(state, &self.window, &self.profile)
    }

    pub fn touched_by(state: &BrowserState, action: &Action) -> Option<Arrangement> {
        let tab = |id: &TabId| {
            state
                .tab(id.as_str())
                .map(|t| (t.window_id.clone(), t.profile_id.clone()))
        };
        let group = |id: &crate::GroupId| {
            state
                .groups
                .get(id)
                .map(|g| (g.window_id.clone(), g.profile_id.clone()))
        };
        let (window, profile) = match action {
            Action::MoveTab { tab: id, .. } | Action::SetPin { tab: id, .. } => tab(id),
            Action::MoveTabs { tabs, .. }
            | Action::PinTabs { tabs, .. }
            | Action::DropPinnedRows { tabs, .. }
            | Action::CreateGroup { tabs, .. }
            | Action::GroupTabs { tabs, .. }
            | Action::RemoveFromGroups { tabs }
            | Action::AddToTileFolder { tabs, .. } => tabs.first().and_then(tab),
            Action::LeaveTileFolder { tabs } => tabs.first().and_then(tab),
            Action::DropTabsInProfile {
                tabs,
                profile: target,
                ..
            } => tabs
                .first()
                .and_then(tab)
                .filter(|(_, profile)| profile == target),
            Action::AddToGroup { group: id, .. }
            | Action::DropIntoGroup { group: id, .. }
            | Action::Ungroup { group: id }
            | Action::MoveGroup { group: id, .. } => group(id),
            _ => None,
        }?;
        Arrangement::of(state, &window, &profile)
    }

    pub fn same_tabs(&self, other: &Arrangement) -> bool {
        self.tabs.len() == other.tabs.len()
            && self
                .tabs
                .iter()
                .all(|tab| other.tabs.iter().any(|t| t.id == tab.id))
    }

    pub fn is_current(&self, state: &BrowserState) -> bool {
        self.current(state).as_ref() == Some(self)
    }

    pub fn pinned(&self) -> Arrangement {
        let mut pinned = self.clone();
        pinned.groups.retain(|g| g.pinned);
        let folders = &pinned.groups;
        pinned
            .tabs
            .retain(|t| t.pin.is_some() || folders.iter().any(|g| g.tab_ids.contains(&t.id)));
        pinned
    }

    pub fn follow(&mut self, replaced: &ReplacedIds) {
        if let Some((_, new)) = replaced.window.as_ref().filter(|w| w.0 == self.window) {
            self.window = new.clone();
            self.groups
                .iter_mut()
                .for_each(|g| g.window_id = new.clone());
        }
        let tabs: HashMap<_, _> = replaced.tabs.iter().map(|(old, new)| (old, new)).collect();
        let follow_tab = |id: &mut TabId| {
            if let Some(new) = tabs.get(id) {
                *id = (*new).clone();
            }
        };
        self.tabs.iter_mut().for_each(|tab| follow_tab(&mut tab.id));
        for group in &mut self.groups {
            group
                .tab_ids
                .iter_mut()
                .chain(group.shown_tab_ids.iter_mut().flatten())
                .chain(&mut group.pinned_opener_id)
                .for_each(follow_tab);
            for (old, new) in &replaced.folders {
                if group.id == *old {
                    group.id = new.clone();
                    group.pin_key.get_or_insert_with(|| old.to_string());
                }
                if group.parent_id.as_ref() == Some(old) {
                    group.parent_id = Some(new.clone());
                }
            }
        }
        self.sort_groups();
    }

    fn sort_groups(&mut self) {
        self.groups.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
    }
}
