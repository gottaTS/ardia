use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::task::{Context, Poll};

use super::*;

const POLLS: usize = 40;

type Stores = BTreeSet<String>;

#[derive(Default)]
struct World {
    disk: RefCell<Stores>,
    live: RefCell<Stores>,
    asked: RefCell<Vec<String>>,
    refusals: Cell<u32>,
}

fn stores(names: &[&str]) -> Stores {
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

struct FakeStores(Rc<World>);

impl StoreRemover for FakeStores {
    fn remove(&self, store: &str) -> LocalBoxFuture<'static, bool> {
        let (world, store) = (self.0.clone(), store.to_owned());
        assert!(
            !world.live.borrow().contains(&store),
            "asked to remove {store}, which a profile uses"
        );
        world.asked.borrow_mut().push(store.clone());
        let refusals = world.refusals.get();
        world.refusals.set(refusals >> 1);
        async move {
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
        *world.live.borrow_mut() = stores(live);
        *world.disk.borrow_mut() = stores(&[live, deleted].concat());
        Rc::new(world)
    }

    fn delete(self: &Rc<Self>, store: &str, mut turn: impl FnMut(usize)) -> DataLeft {
        let world = self.clone();
        let removal = Removal {
            remover: Box::new(FakeStores(self.clone())),
            in_use: Box::new(move |store| world.live.borrow().contains(store)),
            pause: Box::new(|_| next_turn().boxed_local()),
        };
        let mut work = std::pin::pin!(removal.delete(store));
        let mut context = Context::from_waker(std::task::Waker::noop());
        for at in 0..POLLS {
            turn(at);
            if let Poll::Ready(left) = work.as_mut().poll(&mut context) {
                return left;
            }
        }
        panic!("the removal never answered");
    }
}

#[test]
fn a_free_store_goes_at_once_and_its_neighbour_stays() {
    let world = World::new(&["home"], &["work"]);
    assert_eq!(world.delete("work", |_| {}), DataLeft::Nothing);
    assert_eq!(*world.disk.borrow(), stores(&["home"]));
    assert_eq!(*world.asked.borrow(), ["work"]);
}

#[test]
fn a_store_webkit_never_lets_go_of_is_said_to_stay() {
    let world = World::new(&["home"], &["work"]);
    world.refusals.set(u32::MAX);
    assert_eq!(world.delete("work", |_| {}), DataLeft::Refused);
    assert_eq!(world.asked.borrow().len(), ROUNDS as usize);
    assert_eq!(*world.disk.borrow(), stores(&["home", "work"]));
}

#[test]
fn a_shared_a_default_and_a_private_store_are_never_asked_for() {
    let world = World::new(&["shared"], &[]);
    assert_eq!(world.delete("shared", |_| {}), DataLeft::Refused);
    assert_eq!(world.delete("", |_| {}), DataLeft::Refused);
    assert_eq!(
        world.delete("incognito:w-1@work", |_| {}),
        DataLeft::Nothing
    );
    assert!(world.asked.borrow().is_empty());
}

#[test]
fn every_refusal_and_reuse_leaves_live_stores_alone_and_tells_the_truth() {
    let mut answers = BTreeSet::new();
    for refusals in 0..1_u32 << ROUNDS {
        for taken_again in 0..=POLLS {
            let world = World::new(&["home"], &["work"]);
            world.refusals.set(refusals);
            let left = world.delete("work", |at| {
                if at == taken_again {
                    world.live.borrow_mut().insert("work".to_owned());
                }
                assert!(world.disk.borrow().contains("home"));
            });
            assert_eq!(
                left == DataLeft::Nothing,
                !world.disk.borrow().contains("work"),
                "refusals {refusals:b}, taken again at {taken_again}"
            );
            answers.insert(left);
        }
    }
    assert_eq!(answers.len(), 2);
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
