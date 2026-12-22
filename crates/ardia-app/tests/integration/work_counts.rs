use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use ardia_state::actions::{Action, NewTab, PageUpdate};
use ardia_state::work::{Looked, counted};
use ardia_state::{TabId, WindowId};

use crate::common::Harness;

thread_local! {
    static ALLOCATED: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}

struct CountingAllocator;

fn note(bytes: usize) {
    let _ = ALLOCATED.try_with(|total| {
        let (count, sum) = total.get();
        total.set((count + 1, sum + bytes as u64));
    });
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Debug)]
struct Work {
    looked: Looked,
    allocations: u64,
    bytes: u64,
    engine_calls: usize,
}

struct Desk {
    harness: Harness,
    window: WindowId,
    tabs: Vec<TabId>,
}

impl Desk {
    fn with(count: usize, loaded: bool) -> Self {
        let harness = Harness::new("work");
        let window = harness.window();
        let made = |index: usize| Action::NewTab {
            window: window.clone(),
            tab: NewTab {
                url: Some(format!("https://site{}.example/{index}", index % 60)),
                background: true,
                ..NewTab::default()
            },
        };
        harness
            .app
            .store()
            .dispatch_batch((0..count).map(made).collect())
            .expect("the tabs open");
        harness.pump();
        let state = harness.state();
        let tabs: Vec<TabId> = state
            .window(window.as_str())
            .expect("the window")
            .tab_ids
            .iter()
            .filter(|tab| !state.tabs[*tab].url.is_empty())
            .cloned()
            .collect();
        assert_eq!(tabs.len(), count);
        let desk = Desk {
            harness,
            window,
            tabs,
        };
        let shown = if loaded { count } else { 4 };
        for tab in &desk.tabs[..shown] {
            desk.act(Action::ActivateTab { tab: tab.clone() });
        }
        desk
    }

    fn act(&self, action: Action) {
        self.harness
            .app
            .dispatch_action(action)
            .expect("the action applies");
        self.harness.pump();
    }

    fn work(&self, action: Action) -> Work {
        self.harness.engine.take_calls();
        let before = ALLOCATED.with(Cell::get);
        let ((), looked) = counted(|| self.act(action));
        let after = ALLOCATED.with(Cell::get);
        Work {
            looked,
            allocations: after.0 - before.0,
            bytes: after.1 - before.1,
            engine_calls: self.harness.engine.take_calls().len(),
        }
    }
}

type Event = (&'static str, fn(&Desk) -> Action);

const EVENTS: [Event; 5] = [
    ("tab switch", |desk| Action::ActivateTab {
        tab: desk.tabs[1].clone(),
    }),
    ("title change", |desk| Action::UpdatePage {
        tab: desk.tabs[2].clone(),
        update: PageUpdate {
            title: Some("A new title".into()),
            ..PageUpdate::default()
        },
    }),
    ("address change", |desk| Action::UpdatePage {
        tab: desk.tabs[2].clone(),
        update: PageUpdate {
            url: Some("https://moved.example/".into()),
            ..PageUpdate::default()
        },
    }),
    ("new tab", |desk| Action::NewTab {
        window: desk.window.clone(),
        tab: NewTab {
            url: Some("https://new.example/".into()),
            ..NewTab::default()
        },
    }),
    ("closed tab", |desk| Action::CloseTabs {
        tabs: vec![desk.tabs[3].clone()],
        last_closes_window: false,
    }),
];

#[test]
fn work_per_event_at_10_200_and_2000_tabs() {
    for loaded in [false, true] {
        for count in [10, 200, 2_000] {
            let desk = Desk::with(count, loaded);
            for (name, action) in EVENTS {
                let work = desk.work(action(&desk));
                println!(
                    "WORK\t{name}\ttabs={count}\tloaded={loaded}\tlooked={}\tallocations={}\tbytes={}\tengine={}",
                    work.looked.tabs, work.allocations, work.bytes, work.engine_calls
                );
            }
        }
    }
}
