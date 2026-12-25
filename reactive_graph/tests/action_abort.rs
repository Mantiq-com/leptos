use any_spawner::Executor;
use reactive_graph::{actions::ArcAction, owner::Owner, traits::GetUntracked};
use tokio::sync::mpsc;

#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_abort_handle_does_not_abort_the_action() {
    // The handle has to be dropped at the very moment another thread first
    // polls the action, so a single dispatch would rarely catch a regression.
    const DISPATCHES: usize = 100_000;

    _ = Executor::init_tokio();
    let owner = Owner::new();
    owner.set();

    let (ran, mut runs) = mpsc::unbounded_channel();
    for _ in 0..DISPATCHES {
        let ran = ran.clone();
        let action = ArcAction::new(move |_: &()| {
            let ran = ran.clone();
            async move {
                _ = ran.send(());
            }
        });
        action.dispatch(());
    }

    // Every action owns a sender, so this ends once all of them are finished.
    drop(ran);
    let mut finished = 0;
    while runs.recv().await.is_some() {
        finished += 1;
    }
    assert_eq!(finished, DISPATCHES);
}

#[tokio::test]
async fn aborting_drops_the_future_without_setting_a_value() {
    _ = Executor::init_tokio();
    let owner = Owner::new();
    owner.set();

    let (alive, mut dropped) = mpsc::unbounded_channel::<()>();
    let action = ArcAction::new(move |_: &()| {
        let alive = alive.clone();
        async move {
            std::future::pending::<()>().await;
            drop(alive);
        }
    });
    let value = action.value();
    let pending = action.pending();

    let handle = action.dispatch(());
    Executor::tick().await;
    assert!(pending.get_untracked());

    handle.abort();
    drop(action);
    assert!(dropped.recv().await.is_none());
    assert!(!pending.get_untracked());
    assert_eq!(value.get_untracked(), None);
}
