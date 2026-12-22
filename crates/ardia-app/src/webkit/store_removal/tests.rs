use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::task::{Context, Poll};

use super::*;

const POLLS: usize = 60;
const NOW: &str = "1.0 on 26.7";
const UPDATED: &str = "1.1 on 26.7";

type Names = BTreeSet<String>;

#[derive(Default)]
struct World {
    noted: RefCell<Stores>,
    disk: RefCell<Names>,
    live: RefCell<Names>,
    asked: RefCell<Vec<String>>,
    refusals: Cell<u32>,
    notes_fail: Cell<bool>,
}

fn names(names: &[&str]) -> Names {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn next_turn() -> impl Future<Output = ()> {
    let mut waited = false;
    std::future::poll_fn(move |_| {
        if std::mem::replace(&mut waited, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
}

fn change(world: Rc<World>, edit: Edit) -> Change {
    async move {
        next_turn().await;
        if world.notes_fail.get() {
            return Err(io::Error::other("disk full"));
        }
        edit(&mut world.noted.borrow_mut());
        let after = world.noted.borrow().clone();
        next_turn().await;
        Ok(after)
    }
    .boxed_local()
}

struct FakeStores(Rc<World>);

impl StoreRemover for FakeStores {
    fn remove(&self, store: &str) -> LocalBoxFuture<'static, bool> {
        let (world, store) = (self.0.clone(), store.to_owned());
        assert!(
            !world.live.borrow().contains(&store),
            "asked to remove {store}, which a profile uses"
        );
        assert!(
            matches!(world.noted.borrow().get(&store), Some(Some(_))),
            "asked to remove {store} before the attempt was noted"
        );
        world.asked.borrow_mut().push(store.clone());
        let refusals = world.refusals.get();
        world.refusals.set(refusals >> 1);
        async move {
            next_turn().await;
            if refusals & 1 == 0 {
                world.disk.borrow_mut().remove(&store);
            }
            next_turn().await;
            refusals & 1 == 0
        }
        .boxed_local()
    }
}

impl World {
    fn new(live: &[&str], deleted: &[&str]) -> Rc<Self> {
        let world = Self::default();
        *world.live.borrow_mut() = names(live);
        *world.disk.borrow_mut() = names(&[live, deleted].concat());
        Rc::new(world)
    }

    fn removal(self: &Rc<Self>, running: &str) -> Removal {
        let (world, notes) = (self.clone(), self.clone());
        Removal {
            running: running.to_owned(),
            notes: Box::new(move |edit| change(notes.clone(), edit)),
            remover: Box::new(FakeStores(self.clone())),
            in_use: Box::new(move |store| world.live.borrow().contains(store)),
            pause: Box::new(|_| next_turn().boxed_local()),
        }
    }

    fn delete(self: &Rc<Self>, store: &str) -> DataLeft {
        drive(self.removal(NOW).delete(store), POLLS, |_| {}).expect("an answer")
    }

    fn launch(self: &Rc<Self>, running: &str) {
        drive(self.removal(running).finish_noted(), POLLS * 2, |_| {}).expect("the launch settles");
    }

    fn died_removing(&self) -> Names {
        let noted = self.noted.borrow();
        let tried = noted.iter().filter(|(_, tried)| tried.is_some());
        tried.map(|(store, _)| store.clone()).collect()
    }
}

fn drive<T>(work: impl Future<Output = T>, polls: usize, mut turn: impl FnMut(usize)) -> Option<T> {
    let mut work = std::pin::pin!(work);
    let mut context = Context::from_waker(std::task::Waker::noop());
    for at in 0..polls {
        let answer = work.as_mut().poll(&mut context);
        turn(at);
        if let Poll::Ready(answer) = answer {
            return Some(answer);
        }
    }
    None
}

#[test]
fn a_free_store_goes_at_once_and_its_neighbour_stays() {
    let world = World::new(&["home"], &["work"]);
    assert_eq!(world.delete("work"), DataLeft::Nothing);
    assert_eq!(*world.disk.borrow(), names(&["home"]));
    assert_eq!(*world.asked.borrow(), ["work"]);
    assert!(world.noted.borrow().is_empty());
}

#[test]
fn a_store_webkit_holds_goes_at_a_later_launch() {
    let world = World::new(&["home"], &["work"]);
    world.refusals.set(u32::MAX);
    assert_eq!(world.delete("work"), DataLeft::UntilRestart);
    world.launch(NOW);
    assert_eq!(world.asked.borrow().len(), 2 * ROUNDS as usize);
    assert_eq!(*world.disk.borrow(), names(&["home", "work"]));
    world.refusals.set(0);
    world.launch(NOW);
    assert_eq!(*world.disk.borrow(), names(&["home"]));
    assert!(world.noted.borrow().is_empty());
}

#[test]
fn a_shared_a_default_and_a_private_store_are_never_asked_for() {
    let world = World::new(&["shared"], &[]);
    assert_eq!(world.delete("shared"), DataLeft::Refused);
    assert_eq!(world.delete(""), DataLeft::Refused);
    assert_eq!(world.delete("incognito:w-1@work"), DataLeft::Nothing);
    assert!(world.asked.borrow().is_empty());
    assert!(world.noted.borrow().is_empty());
}

#[test]
fn nothing_is_removed_when_the_attempt_cannot_be_noted() {
    let world = World::new(&[], &["work"]);
    world.notes_fail.set(true);
    assert_eq!(world.delete("work"), DataLeft::Refused);
    assert!(world.asked.borrow().is_empty());
}

#[test]
fn a_launch_that_died_removing_is_not_repeated_until_an_update() {
    let world = World::new(&[], &["work", "side"]);
    let noted = [("work", Some(NOW)), ("side", None)];
    *world.noted.borrow_mut() = noted
        .map(|(store, tried)| (store.to_owned(), tried.map(str::to_owned)))
        .into();
    for _ in 0..3 {
        world.launch(NOW);
    }
    assert_eq!(*world.asked.borrow(), ["side"]);
    assert_eq!(*world.disk.borrow(), names(&["work"]));
    world.launch(UPDATED);
    assert!(world.disk.borrow().is_empty());
    assert!(world.noted.borrow().is_empty());
}

#[test]
fn an_old_note_leaves_a_key_in_use_again_alone() {
    let world = World::new(&["work"], &[]);
    world.noted.borrow_mut().insert("work".to_owned(), None);
    world.launch(NOW);
    assert!(world.asked.borrow().is_empty());
    assert_eq!(*world.disk.borrow(), names(&["work"]));
    assert!(world.noted.borrow().is_empty());
}

#[test]
fn every_crash_keeps_live_stores_loses_no_note_and_never_dies_twice() {
    const DELETED: [&str; 2] = ["work", "side"];
    let (mut finished, mut died) = (0, 0);
    for deletes in 1..=DELETED.len() {
        for refusals in 0..1_u32 << 5 {
            for first_crash in 0..=POLLS {
                for second_crash in [0, 1, 2, 3, 4, 5, 6, 8, 12, 20, POLLS * 2] {
                    for revived in [false, true] {
                        let world = World::new(&["home", "shared"], &DELETED[..deletes]);
                        world.refusals.set(refusals);
                        let check = |_| {
                            let disk = world.disk.borrow();
                            assert!(world.live.borrow().is_subset(&disk));
                            for store in world.asked.borrow().iter() {
                                assert!(
                                    !disk.contains(store)
                                        || world.live.borrow().contains(store)
                                        || world.noted.borrow().contains_key(store),
                                    "{store} is on disk with no note"
                                );
                            }
                        };
                        let removal = world.removal(NOW);
                        for store in &DELETED[..deletes] {
                            match drive(removal.delete(store), first_crash, check) {
                                Some(DataLeft::Nothing) => {
                                    finished += 1;
                                    assert!(!world.disk.borrow().contains(*store));
                                }
                                Some(left) => {
                                    assert_eq!(left, DataLeft::UntilRestart);
                                    assert!(world.noted.borrow().contains_key(*store));
                                }
                                None => {}
                            }
                        }
                        if revived {
                            world.live.borrow_mut().insert("work".to_owned());
                            world.disk.borrow_mut().insert("work".to_owned());
                        }
                        for polls in [second_crash, POLLS * 2, POLLS * 2] {
                            let dead = world.died_removing();
                            let asked = world.asked.borrow().len();
                            let _ = drive(world.removal(NOW).finish_noted(), polls, check);
                            for store in &world.asked.borrow()[asked..] {
                                assert!(!dead.contains(store), "{store} killed two launches");
                            }
                            died += dead.len();
                        }
                        world.refusals.set(0);
                        let noted = world.noted.borrow().clone();
                        world.launch(UPDATED);
                        check(0);
                        assert!(world.noted.borrow().is_empty());
                        for store in noted.keys() {
                            assert_eq!(
                                world.disk.borrow().contains(store),
                                world.live.borrow().contains(store)
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(finished > 0 && died > 0);
}

#[test]
fn notes_survive_on_disk_and_a_broken_file_uses_the_last_good_copy() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join(NOTES_FILE);
    let look = || change_file(&path, Box::new(|_| {})).expect("notes");
    assert!(look().is_empty());
    assert!(!path.exists());
    let add = |store: &str, tried: Option<&str>| {
        let (store, tried) = (store.to_owned(), tried.map(str::to_owned));
        let added = change_file(&path, Box::new(|all| _ = all.insert(store, tried)));
        added.expect("a saved note")
    };
    add("work", None);
    add("side", Some(NOW));
    assert_eq!(look().get("side"), Some(&Some(NOW.to_owned())));
    std::fs::write(&path, b"{\"wo").expect("a torn write");
    assert_eq!(look().into_keys().collect::<Names>(), names(&["work"]));
    change_file(&path, Box::new(|all| _ = all.remove("work"))).expect("finished");
    assert!(look().is_empty());
}

#[test]
fn only_the_instance_whose_folder_names_the_stores_may_remove_them() {
    for (scratch, folder_from_env, env_names_folder, owns) in [
        (false, false, false, true),
        (true, true, true, true),
        (false, true, true, true),
        (true, false, false, false),
        (true, false, true, false),
        (false, false, true, false),
    ] {
        assert_eq!(
            owns_store_scope(scratch, folder_from_env, env_names_folder),
            owns
        );
    }
}
