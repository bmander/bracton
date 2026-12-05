//! Threads with room for the interpreter, which recurses as deep as the rules do.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

/// The stack of each thread the interpreter runs on.
pub const STACK: usize = 256 << 20;

/// What `f` comes to, worked out on a thread of its own with room for the interpreter. Where it
/// panics, the caller panics as it did.
pub fn deep<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, f).expect("a thread");
        worker.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
    })
}

/// Each item worked on by one of `jobs` threads with room for the interpreter, and what it comes
/// to handed to `each`, with its index, in the order of the items: as soon as it and every one
/// before it are done. Where `each` says false, no item not yet begun is begun. Where a worker
/// panics, the caller panics as it did, once the others are done.
pub fn in_order<T: Sync, R: Send>(items: &[T], jobs: usize, work: impl Fn(&T) -> R + Sync,
                                  mut each: impl FnMut(usize, R) -> bool) {
    let next = AtomicUsize::new(0);
    let (send, done) = mpsc::channel::<(usize, R)>();
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs.clamp(1, items.len().max(1))).map(|_| {
            let (send, next, work) = (send.clone(), &next, &work);
            std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, move || loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= items.len() || send.send((i, work(&items[i]))).is_err() {
                    break;
                }
            }).expect("a thread")
        }).collect();
        drop(send);
        let mut waiting = BTreeMap::new();
        'items: for i in 0..items.len() {
            while !waiting.contains_key(&i) {
                match done.recv() {
                    Ok((j, r)) => {
                        waiting.insert(j, r);
                    }
                    Err(_) => break 'items, // a worker panicked, and the rest are done
                }
            }
            if !each(i, waiting.remove(&i).unwrap()) {
                next.store(items.len(), Ordering::SeqCst);
                break;
            }
        }
        let mut panicked = None;
        for w in workers {
            if let Err(p) = w.join() {
                panicked.get_or_insert(p);
            }
        }
        if let Some(p) = panicked {
            std::panic::resume_unwind(p);
        }
    })
}

/// Each item worked on by one of a few threads with room for the interpreter: what each comes
/// to, in the order of the items.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let jobs = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let mut out = Vec::with_capacity(items.len());
    in_order(items, jobs, f, |_, r| {
        out.push(r);
        true
    });
    out
}
