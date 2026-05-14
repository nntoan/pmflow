//! Bridge for executing async probe code from synchronous trait methods.
//!
//! The setup wizard and doctor expose **synchronous** probe traits so they can be
//! mocked trivially in tests. The real implementations need to perform async
//! HTTP requests though, and they may be invoked from inside an existing tokio
//! runtime (e.g. `pmflow setup` runs under `#[tokio::main]`).
//!
//! Building a fresh tokio runtime on the current thread and calling
//! `Runtime::block_on` from inside an outer runtime panics with
//! "Cannot start a runtime from within a runtime".
//!
//! `block_on_isolated` sidesteps this by running the future on a dedicated OS
//! thread that owns its own current-thread runtime. The calling thread parks
//! on `JoinHandle::join`, which is safe even when the caller is itself running
//! inside a tokio reactor.

use std::future::Future;
use std::thread;

/// Run `fut` to completion on a freshly-built single-threaded tokio runtime in
/// a dedicated OS thread, returning its output.
///
/// Safe to call from inside another tokio runtime (the future is driven on a
/// non-runtime thread, so no nested-runtime panic).
///
/// # Panics
/// - If the worker thread panics while polling `fut`, the panic is propagated
///   to the caller via `JoinHandle::join().unwrap()`.
/// - If the runtime fails to build, the closure that constructs it panics —
///   propagated identically.
pub fn block_on_isolated<F, T>(fut_factory: F) -> T
where
    F: FnOnce() -> Box<dyn Future<Output = T> + Send + Unpin> + Send + 'static,
    T: Send + 'static,
{
    thread::Builder::new()
        .name("pmflow-sync-probe".to_string())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("build current_thread runtime for sync probe");
            rt.block_on(fut_factory())
        })
        .expect("spawn pmflow-sync-probe thread")
        .join()
        .expect("pmflow-sync-probe thread panicked")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_value_when_called_without_outer_runtime() {
        let v = block_on_isolated(|| Box::new(Box::pin(async { 42u32 })));
        assert_eq!(v, 42);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn does_not_panic_when_called_from_inside_tokio_runtime() {
        // Regression: this is the exact pattern that crashed `pmflow setup`
        // with "Cannot start a runtime from within a runtime".
        let v = block_on_isolated(|| Box::new(Box::pin(async { "ok".to_string() })));
        assert_eq!(v, "ok");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn works_from_current_thread_tokio_runtime() {
        // `#[tokio::main]` defaults to the multi-threaded runtime, but verify
        // the current-thread flavour also works (covers `block_on` from a
        // single-threaded outer reactor).
        let v = block_on_isolated(|| Box::new(Box::pin(async { 7i64 })));
        assert_eq!(v, 7);
    }
}
