use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::LocalBoxFuture;

use super::{page, site_data};
use crate::coordinator::AppCoordinator;

const ROUNDS: u32 = 4;
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DataLeft {
    Nothing,
    UntilRestart,
    Refused,
}

trait StoreRemover {
    fn remove(&self, store: &str) -> LocalBoxFuture<'static, bool>;
}

struct Removal {
    remover: Box<dyn StoreRemover>,
    in_use: Box<dyn Fn(&str) -> bool>,
    pause: Box<dyn Fn(Duration) -> LocalBoxFuture<'static, ()>>,
}

impl Removal {
    async fn delete(&self, store: &str) -> DataLeft {
        if store.contains('@') {
            return DataLeft::Nothing;
        }
        for round in 0..ROUNDS {
            if round > 0 {
                (self.pause)(Duration::from_secs(1 << (round - 1))).await;
            }
            if store.is_empty() || (self.in_use)(store) {
                return DataLeft::Refused;
            }
            if self.remover.remove(store).await {
                return DataLeft::Nothing;
            }
        }
        DataLeft::Refused
    }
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
        Some(Removal {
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
}

#[cfg(test)]
mod tests;
