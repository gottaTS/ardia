use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ardia_fs::durable::{self, Options};
use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::LocalBoxFuture;
use parking_lot::Mutex;

use super::{page, site_data};
use crate::coordinator::AppCoordinator;
use crate::state_files::{Restore, read_recovering};

const NOTES_FILE: &str = "webkit-stores-to-remove.json";
const MAX_NOTES_BYTES: u64 = 1 << 20;
const ROUNDS: u32 = 4;
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

static NOTES: Mutex<()> = Mutex::new(());

type Stores = BTreeMap<String, Option<String>>;
type Edit = Box<dyn FnOnce(&mut Stores) + Send>;
type Change = LocalBoxFuture<'static, io::Result<Stores>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DataLeft {
    Nothing,
    UntilRestart,
    Refused,
}

trait StoreRemover {
    fn remove(&self, store: &str) -> LocalBoxFuture<'static, bool>;
}

enum Step {
    Trying,
    Waiting,
    Over,
}

struct Removal {
    running: String,
    notes: Box<dyn Fn(Edit) -> Change>,
    remover: Box<dyn StoreRemover>,
    in_use: Box<dyn Fn(&str) -> bool>,
    pause: Box<dyn Fn(Duration) -> LocalBoxFuture<'static, ()>>,
}

impl Removal {
    async fn delete(&self, store: &str) -> DataLeft {
        if store.contains('@') {
            return DataLeft::Nothing;
        }
        if store.is_empty() || (self.in_use)(store) {
            return DataLeft::Refused;
        }
        self.finish(store).await
    }

    async fn finish(&self, store: &str) -> DataLeft {
        for round in 0..ROUNDS {
            if round > 0 {
                (self.pause)(Duration::from_secs(1 << (round - 1))).await;
            }
            if !self.note(store, Step::Trying).await {
                return if round == 0 {
                    DataLeft::Refused
                } else {
                    DataLeft::UntilRestart
                };
            }
            let left = if (self.in_use)(store) {
                DataLeft::Refused
            } else if self.remover.remove(store).await {
                DataLeft::Nothing
            } else {
                self.note(store, Step::Waiting).await;
                continue;
            };
            self.note(store, Step::Over).await;
            return left;
        }
        DataLeft::UntilRestart
    }

    async fn note(&self, store: &str, step: Step) -> bool {
        let (store, running) = (store.to_owned(), self.running.clone());
        let saved = (self.notes)(Box::new(move |stores| {
            _ = match step {
                Step::Trying => stores.insert(store, Some(running)),
                Step::Waiting => stores.insert(store, None),
                Step::Over => stores.remove(&store),
            }
        }));
        let saved = saved.await;
        if let Err(problem) = &saved {
            log::warn!("couldn't note how far removing WebKit data got: {problem}");
        }
        saved.is_ok()
    }

    async fn finish_noted(&self) {
        let Ok(noted) = (self.notes)(Box::new(|_| {})).await else {
            return log::warn!("couldn't read which WebKit data is left to remove");
        };
        for (store, tried) in noted {
            if tried.as_ref() == Some(&self.running) {
                log::warn!("removing WebKit data didn't end last time, so it waits for an update");
            } else {
                self.finish(&store).await;
            }
        }
    }
}

fn valid(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Stores>(bytes).is_ok()
}

fn change_file(path: &Path, edit: Edit) -> io::Result<Stores> {
    let _guard = NOTES.lock();
    let saved = read_recovering(path, MAX_NOTES_BYTES, valid, Restore::NowUnderCallersLock)?;
    let before: Stores = saved
        .bytes
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let mut stores = before.clone();
    edit(&mut stores);
    if stores != before {
        let options = Options::keeping_backup(valid).private();
        durable::replace_durably(path, &serde_json::to_vec(&stores)?, options)?;
    }
    Ok(stores)
}

struct WebKitStores {
    data_dir: PathBuf,
}

impl StoreRemover for WebKitStores {
    fn remove(&self, store: &str) -> LocalBoxFuture<'static, bool> {
        let (done, answer) = oneshot::channel();
        site_data::forget_profile(Some(&self.data_dir), store);
        page::remove_store(store, Box::new(|gone| _ = done.send(gone)));
        let gone = answer.map(|gone| gone == Ok(true));
        site_data::with_deadline(gone, ANSWER_WITHIN, false).boxed_local()
    }
}

fn owns_store_scope(scratch: bool, folder_from_env: bool, env_names_folder: bool) -> bool {
    folder_from_env || (!scratch && !env_names_folder)
}

impl AppCoordinator {
    fn webkit_store_removal(&self) -> Option<Removal> {
        let config = self.config();
        let named = std::env::var_os(crate::cli::DATA_DIR_ENV).is_some_and(|dir| !dir.is_empty());
        if !owns_store_scope(config.scratch, config.data_dir_from_env, named) {
            return None;
        }
        let data_dir = config.data_dir.clone()?;
        let (browser, clock) = (Arc::clone(self.store()), self.clock());
        let path = data_dir.join(NOTES_FILE);
        let executor = self.background_executor.get().cloned();
        let app = config.app_version.clone();
        let app = app.unwrap_or_else(crate::cli::current_app_version);
        let system = crate::telemetry::os_version().unwrap_or_default();
        Some(Removal {
            running: format!("{app} on {system}"),
            notes: Box::new(move |edit| {
                let path = path.clone();
                let work = move || change_file(&path, edit);
                crate::counted::prepare_in_background(executor.as_ref(), "ardia-store-notes", work)
                    .map(|saved| saved.unwrap_or_else(|gone| Err(io::Error::other(gone))))
                    .boxed_local()
            }),
            remover: Box::new(WebKitStores { data_dir }),
            in_use: Box::new(move |store| {
                browser.read(|state| state.profiles.values().any(|p| p.engine_profile() == store))
            }),
            pause: Box::new(move |delay| {
                let slept = clock.sleep("ardia-webkit-store-removal", delay);
                slept.map(|_| ()).boxed_local()
            }),
        })
    }

    pub(crate) fn remove_webkit_store(
        &self,
        store: String,
    ) -> impl Future<Output = DataLeft> + use<> {
        let (offered, removal) = (self.offers_webkit(), self.webkit_store_removal());
        async move {
            match removal {
                _ if !offered => DataLeft::Nothing,
                None => DataLeft::Refused,
                Some(removal) => removal.delete(&store).await,
            }
        }
    }

    pub(crate) fn finish_webkit_store_removals(&self) {
        if let Some(removal) = self.webkit_store_removal() {
            self.spawn(async move { removal.finish_noted().await });
        }
    }
}

#[cfg(test)]
mod tests;
