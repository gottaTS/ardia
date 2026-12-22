use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Looked {
    pub tabs: u64,
    pub history: u64,
    pub bookmarks: u64,
}

thread_local! {
    static LOOKED: Cell<Looked> = const {
        Cell::new(Looked {
            tabs: 0,
            history: 0,
            bookmarks: 0,
        })
    };
}

fn note(add: impl FnOnce(&mut Looked)) {
    let _ = LOOKED.try_with(|looked| {
        let mut now = looked.get();
        add(&mut now);
        looked.set(now);
    });
}

pub(crate) fn tab() {
    note(|looked| looked.tabs += 1);
}

pub(crate) fn history_row() {
    note(|looked| looked.history += 1);
}

pub(crate) fn bookmark() {
    note(|looked| looked.bookmarks += 1);
}

pub fn counted<R>(run: impl FnOnce() -> R) -> (R, Looked) {
    let before = LOOKED.with(Cell::get);
    let out = run();
    let after = LOOKED.with(Cell::get);
    (
        out,
        Looked {
            tabs: after.tabs - before.tabs,
            history: after.history - before.history,
            bookmarks: after.bookmarks - before.bookmarks,
        },
    )
}
