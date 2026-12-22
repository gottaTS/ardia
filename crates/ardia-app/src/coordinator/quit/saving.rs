use std::time::Duration;

use ardia_state::BrowserStore;

use super::AppCoordinator;
use crate::system_quit::EngineAttempt;

#[cfg(test)]
mod tests;

pub(crate) const SAVE_LIMIT: Duration = Duration::from_secs(2);

pub(super) fn finish(store: &BrowserStore) -> bool {
    let session = store.flush_before_quit(SAVE_LIMIT);
    let state_files = ardia_fs::durable::flush(SAVE_LIMIT);
    session && state_files
}

fn start(store: &BrowserStore) -> bool {
    let session = store.flush_before_quit(Duration::ZERO);
    let state_files = ardia_fs::durable::flush(Duration::ZERO);
    session && state_files
}

fn finish_or_warn(store: &BrowserStore) {
    if !finish(store) {
        log::warn!("the session didn't finish saving before quitting");
    }
}

pub(super) fn then_answer(app: &AppCoordinator, id: u64, engine_attempt: EngineAttempt) {
    if start(&app.store) {
        return app.answer_saved_quit(id, &engine_attempt);
    }
    let store = app.store.clone();
    let me = app.weak();
    let answer = engine_attempt.clone();
    let waiting =
        crate::counted::thread_under("ardia-quit-save", crate::counted::token(), move || {
            finish_or_warn(&store);
            if let Some(app) = me.upgrade() {
                app.post(move |app| app.answer_saved_quit(id, &answer));
            }
        });
    if let Err(problem) = waiting {
        log::warn!("the quit waits for the session on the main thread: {problem}");
        finish_or_warn(&app.store);
        app.answer_saved_quit(id, &engine_attempt);
    }
}

pub(crate) fn state_files_by(deadline: std::time::Instant) -> bool {
    let left = deadline.saturating_duration_since(std::time::Instant::now());
    ardia_fs::durable::flush(left.min(SAVE_LIMIT))
}
