pub(crate) fn run() {
    std::process::exit(macos::run());
}

mod macos {
    use std::path::{Path, PathBuf};
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use ardia_app::webkit::{certs, page, site_data};
    use ardia_app::{AppCoordinator, CoordinatorConfig};
    use ardia_engine::{BrowserEngine, EngineBackend, MockBrowserEngine};
    use ardia_state::actions::{Action, NewTab};
    use ardia_state::model::PageEngine;
    use ardia_state::windows::WindowKind;
    use ardia_state::{ProfileId, TabId};
    use ardia_ui::UiHost;
    use ardia_ui::settings::delete_profile_question;
    use block2::RcBlock;
    use futures::FutureExt as _;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::AnyObject;
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSArray, NSDictionary, NSError, NSHTTPCookie, NSString, NSURL, NSUUID};
    use objc2_web_kit::WKWebsiteDataStore;

    use crate::common::fresh_store;
    use crate::common::native::{Run, pump, pump_until};

    const SITE: &str = "http://127.0.0.1:9/";
    const PART: &str = "ARDIA_TEST_STORE_REMOVAL_PART";
    const VERSION: &str = "ARDIA_TEST_STORE_REMOVAL_VERSION";
    const DIES: (&str, &str) = ("ARDIA_TEST_DIE_REMOVING", "1");
    const NOTES_FILE: &str = "webkit-stores-to-remove.json";

    fn answer<T: Send + 'static>(ask: impl FnOnce(Box<dyn Fn(T) + Send>)) -> Option<T> {
        let slot = Arc::new(Mutex::new(None));
        let filled = slot.clone();
        autoreleasepool(|_| {
            ask(Box::new(move |value| {
                filled.lock().expect("slot").replace(value);
            }));
        });
        pump_until(20, || {
            autoreleasepool(|_| slot.lock().expect("slot").is_some())
        });
        slot.lock().expect("slot").take()
    }

    fn open(key: &str) -> (Retained<WKWebsiteDataStore>, Retained<NSUUID>) {
        autoreleasepool(|_| {
            let store = page::store_for(key, false).expect("a store");
            let identifier = unsafe { store.identifier() }.expect("a persistent store");
            (store, identifier)
        })
    }

    fn put_cookie(store: &WKWebsiteDataStore) -> bool {
        autoreleasepool(|_| set_cookie(store))
    }

    fn set_cookie(store: &WKWebsiteDataStore) -> bool {
        let fields = NSDictionary::from_slices(
            &[&*NSString::from_str("Set-Cookie")],
            &[&*NSString::from_str("kept=1; Max-Age=3600; Path=/")],
        );
        let url = NSURL::URLWithString(&NSString::from_str("http://store.example/")).expect("url");
        let cookies = NSHTTPCookie::cookiesWithResponseHeaderFields_forURL(&fields, &url);
        let cookie = cookies.iter().next().expect("a cookie");
        answer(|done| unsafe {
            let block = RcBlock::new(move || done(()));
            store
                .httpCookieStore()
                .setCookie_completionHandler(&cookie, Some(&block));
        })
        .is_some()
    }

    fn cookies(store: &WKWebsiteDataStore) -> Option<usize> {
        answer(|done| unsafe {
            let block =
                RcBlock::new(move |all: NonNull<NSArray<NSHTTPCookie>>| done(all.as_ref().len()));
            store.httpCookieStore().getAllCookies(&block);
        })
    }

    fn listed(wanted: &Retained<NSUUID>) -> Option<bool> {
        let mtm = MainThreadMarker::new().expect("main thread");
        let wanted = wanted.clone();
        answer(|done| unsafe {
            let block = RcBlock::new(move |all: NonNull<NSArray<NSUUID>>| {
                done(all.as_ref().iter().any(|one| *one == *wanted));
            });
            WKWebsiteDataStore::fetchAllDataStoreIdentifiers(&block, mtm);
        })
    }

    fn remove(key: &str) -> Option<bool> {
        answer(|done| page::remove_store(key, Box::new(done)))
    }

    fn refusal(identifier: &NSUUID) -> Option<String> {
        let mtm = MainThreadMarker::new().expect("main thread");
        answer(|done| unsafe {
            let block = RcBlock::new(move |problem: *mut NSError| {
                let why = problem
                    .as_ref()
                    .map(|problem| problem.localizedDescription().to_string());
                done(why.unwrap_or_default());
            });
            WKWebsiteDataStore::removeDataStoreForIdentifier_completionHandler(
                identifier, &block, mtm,
            );
        })
    }

    fn removed_within(key: &str, tries: usize) -> Option<usize> {
        (1..=tries).find(|_| {
            let gone = remove(key) == Some(true);
            if !gone {
                pump(Duration::from_millis(500));
            }
            gone
        })
    }

    fn one_store_goes_and_its_neighbour_keeps_its_cookie(run: &mut Run) {
        let (kept, kept_id) = open("neighbour");
        let (removed, removed_id) = open("removed");
        run.check(
            "both stores take a cookie",
            put_cookie(&kept) && put_cookie(&removed),
        );
        run.check(
            "both stores are on disk",
            listed(&kept_id) == Some(true) && listed(&removed_id) == Some(true),
        );
        run.check(
            "WebKit refuses a store something still holds",
            remove("removed") == Some(false) && listed(&removed_id) == Some(true),
        );
        drop(removed);
        let tries = removed_within("removed", 10);
        eprintln!("the released store went on try {tries:?}");
        if tries.is_none() {
            eprintln!("WebKit says {:?}", refusal(&removed_id));
        }
        run.check(
            "the released store is gone from WebKit's list",
            tries.is_some() && listed(&removed_id) == Some(false),
        );
        let again = autoreleasepool(|_| page::store_for("removed", false)).expect("a store");
        run.check(
            "opening the removed store again makes nothing on disk",
            !unsafe { again.isPersistent() } && listed(&removed_id) == Some(false),
        );
        run.check(
            "its neighbour keeps its cookie",
            listed(&kept_id) == Some(true) && cookies(&kept) == Some(1),
        );
        run.check(
            "a default or private store is never removed",
            remove("") == Some(false) && remove("incognito:w@neighbour") == Some(false),
        );
        drop(kept);
        run.check("cleaned up", removed_within("neighbour", 10).is_some());
    }

    fn settle(app: &AppCoordinator) {
        autoreleasepool(|_| {
            for _ in 0..12 {
                app.poll_parked();
                if app.pump().rounds == 0 && app.poll_parked() == 0 {
                    break;
                }
            }
        });
        pump(Duration::from_millis(20));
    }

    fn start(folder: &Path) -> Arc<AppCoordinator> {
        let engine: Arc<dyn BrowserEngine> =
            Arc::new(MockBrowserEngine::started().reporting(EngineBackend::Mac));
        let app = AppCoordinator::new(
            Arc::new(fresh_store("store-removal")),
            engine,
            CoordinatorConfig {
                scratch: true,
                data_dir_from_env: true,
                data_dir: Some(folder.to_path_buf()),
                app_version: std::env::var(VERSION).ok(),
                ..CoordinatorConfig::default()
            },
        );
        app.set_waker(|| {});
        app.start();
        app.set_website_engine(SITE, Some(PageEngine::Webkit));
        settle(&app);
        app
    }

    fn act(app: &AppCoordinator, action: Action) -> ardia_state::Outcome {
        let outcome = autoreleasepool(|_| app.dispatch_action(action)).expect("action");
        settle(app);
        outcome
    }

    fn profile_with_a_page(app: &AppCoordinator, name: &str) -> (ProfileId, String, TabId) {
        let profile = act(
            app,
            Action::CreateProfile {
                name: name.into(),
                color: None,
                icon: None,
            },
        )
        .profile
        .expect("profile");
        let state = app.store().snapshot();
        let window = state
            .window_order
            .iter()
            .find(|id| {
                state
                    .window(id.as_str())
                    .is_some_and(|window| window.kind == WindowKind::Main)
            })
            .cloned()
            .expect("a main window");
        act(
            app,
            Action::SwitchProfile {
                window: window.clone(),
                profile: profile.clone(),
            },
        );
        let tab = act(
            app,
            Action::NewTab {
                window,
                tab: NewTab {
                    url: Some(SITE.into()),
                    profile: Some(profile.clone()),
                    ..NewTab::default()
                },
            },
        )
        .tab
        .expect("tab");
        let key = app.store().snapshot().engine_profile(&profile);
        (profile, key, tab)
    }

    fn names(folder: &Path, wanted: &str) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        entries
            .flatten()
            .flat_map(|entry| match entry.path() {
                path if path.is_dir() => names(&path, wanted),
                path if holds(&path, wanted) => vec![path],
                _ => Vec::new(),
            })
            .collect()
    }

    fn holds(path: &Path, wanted: &str) -> bool {
        std::fs::read(path).is_ok_and(|bytes| {
            bytes
                .windows(wanted.len())
                .any(|part| part == wanted.as_bytes())
        })
    }

    fn leave_records(folder: &Path, key: &str, host: &str) -> usize {
        let chromium = folder.join("Chromium");
        let transport = certs::transport_file(&chromium, key);
        let coded = transport.file_stem().expect("a coded key").to_owned();
        let history = chromium.join("WebKit Tab History").join(coded);
        std::fs::create_dir_all(transport.parent().expect("a folder")).expect("transport folder");
        std::fs::create_dir_all(&history).expect("history folder");
        std::fs::write(&transport, format!("{{\"{host}\":{{}}}}")).expect("transport file");
        std::fs::write(history.join("t-1.json"), host).expect("history file");
        site_data::with_ledger(Some(folder), |ledger| {
            let entry = ledger.entry(key.to_owned()).or_default();
            entry.sites.insert(host.to_owned(), Default::default());
        });
        site_data::save_now();
        pump_until(10, || holds(&folder.join(site_data::DOC), host));
        names(folder, host).len()
    }

    fn read_storage(key: &str) {
        let mut read = site_data::read_with_cookie_completion(
            key,
            &["127.0.0.1".to_owned()],
            &["http://127.0.0.1:9".to_owned()],
            || {},
            Rc::new(|| true),
            || true,
        );
        pump_until(10, || {
            autoreleasepool(|_| (&mut read).now_or_never().is_some())
        });
    }

    fn question(app: &AppCoordinator, profile: &ProfileId) -> String {
        let mut stays = UiHost::profile_data_stays(app, profile);
        let mut answer = None;
        pump_until(10, || {
            answer = stays.try_recv().ok().flatten();
            answer.is_some()
        });
        delete_profile_question("Work", answer.expect("whether its data stays")).message
    }

    fn the_confirmation_is_true_for_webkit_data(run: &mut Run, folder: &Path) {
        let app = start(folder);
        let (work, work_key, work_tab) = profile_with_a_page(&app, "Work");
        let (side, side_key, side_tab) = profile_with_a_page(&app, "Side");
        let (alias, _, alias_tab) = profile_with_a_page(&app, "Alias");
        act(
            &app,
            Action::ShareProfileData {
                profile: alias.clone(),
                with: side.clone(),
            },
        );
        run.check(
            "the profiles have WebKit pages",
            page::has(&work_tab) && page::has(&side_tab),
        );
        let ids = [&work_key, &side_key].map(|key| {
            let (store, identifier) = open(key);
            run.check("the profile's store takes a cookie", put_cookie(&store));
            read_storage(key);
            identifier
        });
        run.check(
            "both profiles leave three records of the sites they opened",
            leave_records(folder, &work_key, "work.example") == 3
                && leave_records(folder, &side_key, "side.example") == 3,
        );

        run.check(
            "deleting a profile with its own data promises that all of it is removed",
            question(&app, &work).starts_with("All data associated with this Profile"),
        );
        act(&app, Action::DeleteProfile { profile: work });
        let gone = pump_until(40, || {
            settle(&app);
            listed(&ids[0]) == Some(false) && names(folder, "work.example").is_empty()
        });
        if !gone {
            let left = names(folder, "work.example");
            eprintln!("left {left:?}, WebKit says {:?}", refusal(&ids[0]));
        }
        run.check("nothing of the deleted profile is left on disk", gone);

        run.check(
            "deleting a profile that shares its data says the data stays",
            question(&app, &alias).contains("its browsing data stays on this computer"),
        );
        act(&app, Action::DeleteProfile { profile: alias });
        pump(Duration::from_secs(1));
        settle(&app);
        let (store, _) = open(&side_key);
        run.check(
            "the data that was said to stay is all there",
            listed(&ids[1]) == Some(true)
                && cookies(&store) == Some(1)
                && names(folder, "side.example").len() == 3,
        );
        autoreleasepool(|_| {
            page::close(&side_tab);
            page::close(&alias_tab);
        });
        drop(store);
        drop(app);
        run.check(
            "cleaned up the app's store",
            removed_within(&side_key, 20).is_some(),
        );
    }

    fn in_its_own_process(part: &str) -> Option<String> {
        in_a_process_with(part, &[])
    }

    fn in_a_process_with(part: &str, set: &[(&str, &str)]) -> Option<String> {
        let made = std::process::Command::new(std::env::current_exe().ok()?)
            .arg("webkit_store_removal")
            .env(PART, part)
            .envs(set.iter().copied())
            .stderr(std::process::Stdio::piped())
            .output()
            .ok()?;
        let said = String::from_utf8_lossy(&made.stderr).into_owned();
        eprintln!("{part} ended with {}: {}", made.status, said.trim());
        made.status.success().then_some(said)
    }

    fn left_store() -> Retained<NSUUID> {
        in_its_own_process("leave a store")
            .and_then(|said| {
                let id = said.lines().find_map(|line| line.strip_prefix("made "))?;
                NSUUID::initWithUUIDString(NSUUID::alloc(), &NSString::from_str(id))
            })
            .expect("an earlier launch leaves a store")
    }

    fn a_launch_finishes_a_removal_and_never_dies_of_it_twice(run: &mut Run, folder: &Path) {
        let noted = |text: &str| std::fs::write(folder.join(NOTES_FILE), text).expect("a note");
        let identifier = left_store();
        noted(r#"{"earlier":null,"never opened":null}"#);
        run.check(
            "a launch that hasn't used WebKit yet finishes the noted removals",
            in_its_own_process("launch").is_some()
                && !holds(&folder.join(NOTES_FILE), "earlier")
                && listed(&identifier) == Some(false),
        );
        let identifier = left_store();
        noted(r#"{"earlier":null}"#);
        run.check(
            "a launch dies while it removes a store",
            in_a_process_with("launch", &[(VERSION, "1.0"), DIES]).is_none()
                && holds(&folder.join(NOTES_FILE), "1.0"),
        );
        run.check(
            "the next launch leaves that store alone and starts",
            in_a_process_with("launch", &[(VERSION, "1.0"), DIES]).is_some()
                && listed(&identifier) == Some(true),
        );
        run.check(
            "a launch after an update removes it",
            in_a_process_with("launch", &[(VERSION, "1.1")]).is_some()
                && !holds(&folder.join(NOTES_FILE), "earlier")
                && listed(&identifier) == Some(false),
        );
    }

    fn launch() -> bool {
        let folder = PathBuf::from(std::env::var_os("ARDIA_DATA_DIR").expect("a made-up folder"));
        let app = start(&folder);
        pump_until(3, || {
            settle(&app);
            !holds(&folder.join(NOTES_FILE), "earlier")
        });
        true
    }

    fn leave_a_store() -> bool {
        let (store, identifier) = open("earlier");
        eprintln!("made {}", identifier.UUIDString());
        put_cookie(&store) && listed(&identifier) == Some(true)
    }

    fn remove_before_any_page(key: &str) -> bool {
        let began = Instant::now();
        let mut held = Duration::ZERO;
        let gone = answer(|done| {
            page::remove_store(key, Box::new(done));
            held = began.elapsed();
        });
        eprintln!(
            "held the main thread {held:?}, answered after {:?}",
            began.elapsed()
        );
        gone == Some(true)
    }

    fn a_process_that_never_used_webkit_removes_a_store(run: &mut Run) {
        let identifier = left_store();
        run.check(
            "an earlier launch left a store",
            listed(&identifier) == Some(true),
        );
        run.check(
            "a launch that hasn't used WebKit yet removes it",
            in_its_own_process("earlier").is_some() && listed(&identifier) == Some(false),
        );
        run.check(
            "and says a store that never existed is gone",
            in_its_own_process("never opened").is_some(),
        );
    }

    pub fn run() -> i32 {
        if let Ok(part) = std::env::var(PART) {
            return i32::from(!match part.as_str() {
                "leave a store" => leave_a_store(),
                "launch" => launch(),
                key => remove_before_any_page(key),
            });
        }
        let folder = tempfile::tempdir().expect("a made-up data folder");
        unsafe {
            std::env::set_var("ARDIA_DATA_DIR", folder.path());
            std::env::set_var("ARDIA_BACKGROUND", "1");
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: bool = msg_send![app, setActivationPolicy: 2isize];
        }
        let mut run = Run {
            failures: Vec::new(),
            passed: 0,
        };
        one_store_goes_and_its_neighbour_keeps_its_cookie(&mut run);
        a_process_that_never_used_webkit_removes_a_store(&mut run);
        the_confirmation_is_true_for_webkit_data(&mut run, folder.path());
        a_launch_finishes_a_removal_and_never_dies_of_it_twice(&mut run, folder.path());
        eprintln!("{} passed, {} failed", run.passed, run.failures.len());
        i32::from(!run.failures.is_empty())
    }
}
