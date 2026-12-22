use ardia_engine::{EngineTabId, TabInfo};
use ardia_state::TabId;
use ardia_state::actions::{Action, PageUpdate};
use ardia_state::tabs::{Tab, is_blank_address};

use crate::coordinator::AppCoordinator;

fn shows_only_its_own_blank_page(info: &TabInfo) -> bool {
    is_blank_address(&info.committed_url)
        && !info.can_go_back
        && !info.can_go_forward
        && !info.initial_document_accessed
        && !info.discarded
        && !info.closed
}

fn asked_address(tab: &Tab) -> Option<&str> {
    [tab.live.navigation.as_deref(), Some(tab.url.as_str())]
        .into_iter()
        .flatten()
        .find(|url| !is_blank_address(url))
}

impl AppCoordinator {
    pub(crate) fn keeps_address(&self, page: EngineTabId, url: &str) -> bool {
        self.keeps_pin_address(page, url) || self.keeps_stopped_address(page, url)
    }

    pub(crate) fn note_stopped_load(&self, tab: &TabId) {
        let Some(info) = self.own_blank_page(tab) else {
            return;
        };
        let state = self.store().snapshot();
        let Some(listed) = state.tab(tab.as_str()) else {
            return;
        };
        let Some(asked) = asked_address(listed) else {
            return;
        };
        self.bridge.lock().runtime_mut(tab).stopped_load = Some(info.committed_document_count);
        if listed.url != asked {
            self.show_address(tab, asked.to_owned());
        }
    }

    pub(crate) fn forget_stopped_load(&self, tab: &TabId, page: EngineTabId) {
        let Some(documents) = self.bridge.lock().runtime(tab).stopped_load else {
            return;
        };
        let Some(info) = self.engine().and_then(|engine| engine.tab_info(page).ok()) else {
            return;
        };
        if info.committed_document_count == documents {
            return;
        }
        self.bridge.lock().runtime_mut(tab).stopped_load = None;
        if is_blank_address(&info.url) {
            self.show_address(tab, info.url);
        }
    }

    pub(crate) fn loads_asked_address_again(&self, tab: &TabId) -> bool {
        if self.own_blank_page(tab).is_none() {
            return false;
        }
        let state = self.store().snapshot();
        state
            .tab(tab.as_str())
            .and_then(|listed| asked_address(listed))
            .is_some_and(|asked| self.load_into_tab(tab, asked))
    }

    fn keeps_stopped_address(&self, page: EngineTabId, url: &str) -> bool {
        if !is_blank_address(url) {
            return false;
        }
        let Some(tab) = self.state_tab(page) else {
            return false;
        };
        let stopped = self.bridge.lock().runtime(&tab).stopped_load;
        stopped.is_some()
            && self
                .own_blank_page(&tab)
                .is_some_and(|info| stopped == Some(info.committed_document_count))
    }

    fn own_blank_page(&self, tab: &TabId) -> Option<TabInfo> {
        if self.opened_by_page(tab) {
            return None;
        }
        let page = self.engine_tab(tab)?;
        self.engine()?
            .tab_info(page)
            .ok()
            .filter(shows_only_its_own_blank_page)
    }

    fn show_address(&self, tab: &TabId, url: String) {
        self.dispatch_quietly(Action::UpdatePage {
            tab: tab.clone(),
            update: PageUpdate {
                url: Some(url),
                ..PageUpdate::default()
            },
        });
    }
}
