//! Minimal helper for spreading work over the available CPU cores.

use std::num::NonZero;
use std::panic;
use std::sync::Mutex;
use std::thread;

/// Apply `f` to every item and return the results in the order of the
/// items.
///
/// The items are handed out one by one, since the time needed for a
/// chapter varies a lot with the amount of code in it.
pub(crate) fn map<T, R, F>(items: Vec<T>, f: F) -> Vec<R>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    let threads = thread::available_parallelism()
        .map_or(1, NonZero::get)
        .min(items.len());
    map_with_threads(items, f, threads)
}

fn map_with_threads<T, R, F>(items: Vec<T>, f: F, threads: usize) -> Vec<R>
where
    T: Send,
    R: Send,
    F: Fn(T) -> R + Sync,
{
    if threads <= 1 {
        return items.into_iter().map(f).collect();
    }

    let queue = Mutex::new(items.into_iter().enumerate());
    let worker = || {
        let mut results = Vec::new();
        loop {
            // Release the lock before calling `f`.
            let next = queue.lock().unwrap().next();
            let Some((idx, item)) = next else {
                return results;
            };
            results.push((idx, f(item)));
        }
    };

    let mut results = thread::scope(|scope| {
        let handles = (0..threads)
            .map(|_| scope.spawn(worker))
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|payload| panic::resume_unwind(payload))
            })
            .collect::<Vec<_>>()
    });
    results.sort_unstable_by_key(|(idx, _)| *idx);
    results.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_keeps_the_order_of_the_items() {
        for threads in [0, 1, 2, 8] {
            for len in [0, 1, 3, 100] {
                assert_eq!(
                    map_with_threads((0..len).collect(), |n| n * 2, threads),
                    (0..len).map(|n| n * 2).collect::<Vec<_>>(),
                    "{len} items on {threads} threads"
                );
            }
        }
    }

    #[test]
    #[should_panic(expected = "bad item")]
    fn map_propagates_panics() {
        map_with_threads(vec![1, 2, 3], |n| assert!(n != 2, "bad item"), 2);
    }
}
