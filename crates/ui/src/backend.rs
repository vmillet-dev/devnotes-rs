//! Where the interface hands its work to the core, and how the answer comes back.
//! The UI thread never does I/O, crypto or waiting: everything leaves through one of three
//! queues and returns as a [`Pending`], polled each frame, its worker waking the window.
//!
//! - `db`: anything that touches the database or the index, reads included — the core's one
//!   ordered queue (D11).
//! - `compute`: pure work, on rayon's pool.
//! - `spawn`: the network, on tokio.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use engine::Engine;
use engine::error::{AppError, StorageError};

use crate::inputs::Waker;

/// What a call's line says before it answers, read on the UI thread as it is queued.
struct Call {
    queue: &'static str,
    /// The api function that asked: `notes::get_note`.
    name: &'static str,
    /// The action being applied, or none.
    action: Option<u64>,
}

impl Call {
    /// Once, as it answers: its outcome is `ok` or the error's code, never its detail.
    fn answered<T>(&self, started: Instant, answer: &Result<T, AppError>) {
        let Self { queue, name, action } = self;
        let action = action.map_or_else(|| "-".to_owned(), |number| format!("#{number}"));
        let took = started.elapsed().as_millis();
        match answer {
            Ok(_) => log::debug!("{queue} {action} {name} {took} ms ok"),
            Err(error) => log::debug!("{queue} {action} {name} {took} ms {:?}", error.code),
        }
    }
}

/// `ui::api::notes::get_note::{{closure}}` is `notes::get_note`.
fn call_name<J>(job: &J) -> &'static str {
    let full = std::any::type_name_of_val(job);
    let name = full.strip_prefix("ui::api::").unwrap_or(full);
    name.split("::{{closure}}").next().unwrap_or(name)
}

thread_local! {
    /// The action whose call this worker is running, for the lines the core writes meanwhile.
    static ACTION: Cell<Option<u64>> = const { Cell::new(None) };
}

/// The action whose call the current thread is running: `None` outside a `db` or `compute` job,
/// and on tokio, where a task moves between threads at each wait.
pub fn current_action() -> Option<u64> {
    ACTION.get()
}

fn timed<T>(
    call: Call,
    job: impl FnOnce(&Engine) -> Result<T, AppError> + Send + 'static,
) -> impl FnOnce(&Engine) -> Result<T, AppError> + Send + 'static {
    move |engine| {
        let started = Instant::now();
        ACTION.set(call.action);
        let answer = job(engine);
        // Before the call's own line, which says its number already.
        ACTION.set(None);
        call.answered(started, &answer);
        answer
    }
}

pub struct Backend {
    engine: Arc<Engine>,
    /// ⚠️ Dropped after `engine`, whose tasks run on it: fields drop in order.
    runtime: tokio::runtime::Runtime,
    waker: Waker,
    in_flight: Arc<InFlight>,
    /// The person's actions applied in this session: the last one's number.
    actions: AtomicU64,
    /// The number of the one being applied; 0 between them.
    applying: AtomicU64,
}

impl Backend {
    /// The core, born with its runtime (D20): two workers for the network and the updater.
    pub fn start(
        paths: engine::Paths,
        events: Arc<dyn engine::EventSink>,
        waker: Waker,
    ) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("network")
            .enable_all()
            .build()?;
        let engine = Arc::new(Engine::new(paths, events, runtime.handle().clone()));
        let (actions, applying) = (AtomicU64::new(0), AtomicU64::new(0));
        Ok(Self { engine, runtime, waker, in_flight: Arc::default(), actions, applying })
    }

    /// `apply` under the next action's number, from 1: the calls it queues are said to be its
    /// doing.
    pub fn as_action(&self, apply: impl FnOnce(u64)) {
        let number = self.actions.fetch_add(1, Ordering::Relaxed) + 1;
        self.applying.store(number, Ordering::Relaxed);
        apply(number);
        self.applying.store(0, Ordering::Relaxed);
    }

    fn call<J>(&self, queue: &'static str, job: &J) -> Call {
        let action = Some(self.applying.load(Ordering::Relaxed)).filter(|number| *number != 0);
        Call { queue, name: call_name(job), action }
    }

    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// The core's db queue, in the order sent.
    pub fn db<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Engine) -> Result<T, AppError> + Send + 'static,
    ) -> Pending<T> {
        let (pending, answer) = self.pending();
        // Queued here, on the caller's thread: a task would reach the queue in its own time.
        let answered = engine::db::submit(&self.engine, timed(self.call("db", &job), job));
        self.runtime.spawn(async move { answer.send(answered.await) });
        pending
    }

    /// Pure work, on rayon's pool: neither the database nor the index.
    pub fn compute<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Engine) -> Result<T, AppError> + Send + 'static,
    ) -> Pending<T> {
        let (pending, answer) = self.pending();
        let engine = Arc::clone(&self.engine);
        let job = timed(self.call("compute", &job), job);
        rayon::spawn(move || answer.send(job(&engine)));
        pending
    }

    /// The network, on tokio.
    pub fn spawn<T, F>(&self, job: impl FnOnce(Arc<Engine>) -> F + Send + 'static) -> Pending<T>
    where
        F: Future<Output = Result<T, AppError>> + Send + 'static,
        T: Send + 'static,
    {
        let (pending, answer) = self.pending();
        let engine = Arc::clone(&self.engine);
        let handle = self.runtime.handle().clone();
        let call = self.call("spawn", &job);
        self.runtime.spawn(async move {
            let started = Instant::now();
            let result = handle.spawn(job(engine)).await.unwrap_or_else(|_| Err(unanswered()));
            call.answered(started, &result);
            answer.send(result);
        });
        pending
    }

    fn pending<T>(&self) -> (Pending<T>, Answer<T>) {
        let (sender, receiver) = mpsc::sync_channel(1);
        self.in_flight.add();
        let answer = Answer {
            sender: Some(sender),
            waker: self.waker.clone(),
            in_flight: Arc::clone(&self.in_flight),
        };
        (Pending { receiver, answered: false }, answer)
    }

    /// The one wait the UI thread is allowed (D19): at the exit, the window already gone, until
    /// every job queued before has run — drafts, an import, a restore — or `limit` has passed.
    /// `false` when it had not finished.
    pub fn drain(&self, limit: std::time::Duration) -> bool {
        let done = engine::db::submit(&self.engine, |_| Ok(()));
        self.runtime.block_on(async { tokio::time::timeout(limit, done).await }).is_ok()
    }

    /// Work the core goes on with after answering — the index filling behind an unlock —
    /// counted until it ends like an answer, so that waiting for the core waits for it too.
    pub fn background(&self) -> Background {
        self.in_flight.add();
        Background { waker: self.waker.clone(), in_flight: Arc::clone(&self.in_flight) }
    }

    /// Tests only: waits until everything launched has answered or ended. A condition, never a
    /// duration.
    #[cfg(test)]
    pub fn settle(&self) {
        self.in_flight.wait_for_none();
    }

    /// Tests only: how many jobs were ever launched, answered or not.
    #[cfg(test)]
    pub fn launched(&self) -> usize {
        self.in_flight.launched.load(Ordering::SeqCst)
    }
}

/// See [`Backend::background`]: counted from its creation, so that a job failing before it
/// starts the work still lets it go.
pub struct Background {
    waker: Waker,
    in_flight: Arc<InFlight>,
}

impl Background {
    pub fn run(self, work: impl Future<Output = ()> + Send + 'static) {
        tokio::spawn(async move {
            work.await;
            drop(self);
        });
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.waker.wake();
        self.in_flight.remove();
    }
}

/// What a worker gone without a word answers — a task dropped as the runtime stops.
fn unanswered() -> AppError {
    StorageError::Unavailable.into()
}

/// A result to come, read by [`Pending::poll`] each frame. Dropping it does not stop work
/// begun on the database; a send is cancelled explicitly.
#[must_use = "a Pending is the only way to its answer"]
pub struct Pending<T> {
    receiver: Receiver<Result<T, AppError>>,
    answered: bool,
}

impl<T> Pending<T> {
    /// The answer, the one frame it arrives; `None` before and after.
    pub fn poll(&mut self) -> Option<Result<T, AppError>> {
        if self.answered {
            return None;
        }
        let answer = match self.receiver.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            // The worker is gone without a word: still an answer, never a silence.
            Err(TryRecvError::Disconnected) => Err(unanswered()),
        };
        self.answered = true;
        Some(answer)
    }
}

/// The worker's end: sending wakes the window; dropping without sending still counts.
struct Answer<T> {
    sender: Option<SyncSender<Result<T, AppError>>>,
    waker: Waker,
    in_flight: Arc<InFlight>,
}

impl<T> Answer<T> {
    fn send(mut self, result: Result<T, AppError>) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(result);
        }
    }
}

impl<T> Drop for Answer<T> {
    fn drop(&mut self) {
        self.sender = None;
        self.waker.wake();
        self.in_flight.remove();
    }
}

/// How many answers, and how much work behind them, are still to come.
#[derive(Default)]
struct InFlight {
    count: Mutex<usize>,
    changed: Condvar,
    launched: std::sync::atomic::AtomicUsize,
}

impl InFlight {
    fn add(&self) {
        self.launched.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut count) = self.count.lock() {
            *count += 1;
        }
    }

    fn remove(&self) {
        if let Ok(mut count) = self.count.lock() {
            *count = count.saturating_sub(1);
            self.changed.notify_all();
        }
    }

    #[cfg(test)]
    fn wait_for_none(&self) {
        let mut count = self.count.lock().unwrap();
        while *count > 0 {
            count = self.changed.wait(count).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use engine::error::ErrorCode;

    use super::*;
    use crate::testing;

    #[test]
    fn each_queue_answers_and_wakes_the_window() {
        let (backend, _profile) = testing::backend();
        let ctx = egui::Context::default();
        backend.waker.fill(&ctx);

        let mut read = backend.db(|_| Ok(1));
        let mut computed = backend.compute(|_| Ok(2));
        let mut sent = backend.spawn(|_| async { Ok(3) });
        backend.settle();

        assert_eq!(read.poll().unwrap().unwrap(), 1);
        assert_eq!(computed.poll().unwrap().unwrap(), 2);
        assert_eq!(sent.poll().unwrap().unwrap(), 3);
        assert!(read.poll().is_none(), "an answer is read once");
        assert!(ctx.has_requested_repaint());
    }

    /// What `ui::backend` said, on any thread, of the calls named by `name`: a test's own path
    /// names its calls alone.
    fn calls_of(heard: &testing::Heard, name: &str) -> Vec<String> {
        let ours = heard.lines().into_iter().filter(|line| line.target == "ui::backend");
        ours.map(|line| line.text).filter(|text| text.contains(name)).collect()
    }

    /// `db #3 notes::get 2 ms ok` without its duration.
    fn timeless(line: &str) -> String {
        let words: Vec<&str> = line.split(' ').collect();
        [&words[..3], &words[5..]].concat().join(" ")
    }

    #[test]
    fn each_call_is_logged_as_it_answers_under_the_action_that_queued_it() {
        let heard = testing::listen();
        let (backend, _profile) = testing::backend();
        let mut number = 0;

        backend.as_action(|applied| {
            number = applied;
            drop(backend.db(|_| Ok(1)));
            drop(backend.compute(|_| Ok(2)));
            drop(backend.spawn(|_| async { Ok(3) }));
        });
        drop(backend.db(|_| Ok(4)));
        backend.settle();

        let test = "ui::backend::tests::each_call_is_logged_as_it_answers_under_the_action_that_queued_it";
        let mut said: Vec<String> = calls_of(heard, test).iter().map(|line| timeless(line)).collect();
        said.sort();
        let mut wanted = [
            format!("compute #{number} {test} ok"),
            format!("db #{number} {test} ok"),
            format!("db - {test} ok"),
            format!("spawn #{number} {test} ok"),
        ];
        wanted.sort();
        assert_eq!(said, wanted);
        assert!(calls_of(heard, test).iter().all(|line| line.split(' ').nth(4) == Some("ms")));
    }

    #[test]
    fn a_job_runs_under_the_number_of_the_action_that_queued_it() {
        let (backend, _profile) = testing::backend();
        let mut number = 0;
        let (mut on_db, mut on_compute) = (None, None);

        backend.as_action(|applied| {
            number = applied;
            on_db = Some(backend.db(|_| Ok(super::current_action())));
            on_compute = Some(backend.compute(|_| Ok(super::current_action())));
        });
        let mut outside = backend.db(|_| Ok(super::current_action()));
        backend.settle();

        assert_eq!(on_db.unwrap().poll().unwrap().unwrap(), Some(number));
        assert_eq!(on_compute.unwrap().poll().unwrap().unwrap(), Some(number));
        assert_eq!(outside.poll().unwrap().unwrap(), None);
    }

    #[test]
    fn a_call_is_named_by_its_api_function_and_a_failure_by_its_code_alone() {
        const TITLE: &str = "sentinel-title-91d2";
        let heard = testing::listen();
        let (backend, _profile) = testing::backend();

        drop(crate::api::notes::get(&backend, TITLE.to_owned()));
        drop(backend.db(|_| Err::<(), AppError>(StorageError::File(TITLE.to_owned()).into())));
        backend.settle();

        let test = "ui::backend::tests::a_call_is_named_by_its_api_function_and_a_failure_by_its_code_alone";
        let failed: Vec<String> = calls_of(heard, test).iter().map(|line| timeless(line)).collect();
        assert_eq!(failed, [format!("db - {test} FileAccess")]);
        let got: Vec<String> = calls_of(heard, " notes::get ").iter().map(|line| timeless(line)).collect();
        assert!(got.contains(&"db - notes::get Locked".to_owned()), "{got:?}");
        let lines = heard.lines();
        assert!(lines.iter().all(|line| !line.text.contains(TITLE)), "the detail stays out of the log");
    }

    #[test]
    fn an_answer_dropped_without_a_word_is_still_an_answer() {
        let (backend, _profile) = testing::backend();

        let (mut pending, answer) = backend.pending::<()>();
        drop(answer);

        let error = pending.poll().expect("answered").unwrap_err();
        assert_eq!(error.code, ErrorCode::StorageUnavailable);
        backend.settle();
    }

    #[test]
    fn the_exit_waits_for_what_was_queued_before_it() {
        let (backend, _profile) = testing::backend();
        let written = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&written);
        let _write = backend.db(move |_| {
            *flag.lock().unwrap() = true;
            Ok(())
        });

        assert!(backend.drain(std::time::Duration::from_secs(30)));
        assert!(*written.lock().unwrap());
    }

    #[test]
    fn two_writes_sent_in_a_row_land_in_that_order() {
        let (backend, _profile) = testing::backend();
        let order = Arc::new(Mutex::new(Vec::new()));

        let pendings: Vec<_> = (0..20)
            .map(|step| {
                let order = Arc::clone(&order);
                backend.db(move |_| {
                    order.lock().unwrap().push(step);
                    Ok(())
                })
            })
            .collect();
        backend.settle();

        drop(pendings);
        assert_eq!(*order.lock().unwrap(), (0..20).collect::<Vec<_>>());
    }

    #[test]
    fn a_job_that_fails_is_its_error_whatever_the_queue() {
        let (backend, _profile) = testing::backend();
        let failed = || AppError::from(StorageError::WrongPassphrase);

        let mut answers = [
            backend.db(move |_| Err::<(), _>(failed())),
            backend.compute(move |_| Err(failed())),
            backend.spawn(move |_| async move { Err(failed()) }),
        ];
        backend.settle();
        for answer in &mut answers {
            assert_eq!(answer.poll().unwrap().unwrap_err().code, ErrorCode::WrongPassphrase);
        }
    }

    #[test]
    fn work_begun_behind_an_answer_is_waited_for_until_it_ends() {
        let (backend, _profile) = testing::backend();
        let launched = backend.launched();
        let background = backend.background();
        assert_eq!(backend.launched(), launched + 1);
        let ended = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&ended);
        let _begun = backend.spawn(move |_| async move {
            background.run(async move {
                for _ in 0..1_000 {
                    tokio::task::yield_now().await;
                }
                *flag.lock().unwrap() = true;
            });
            Ok(())
        });

        backend.settle();
        assert!(*ended.lock().unwrap());
    }

    /// Never begun, it still lets go: nothing would be waited for for good.
    #[test]
    fn work_never_begun_lets_go_and_wakes_the_window() {
        let (backend, _profile) = testing::backend();
        let ctx = egui::Context::default();
        backend.waker.fill(&ctx);

        drop(backend.background());
        backend.settle();
        assert!(ctx.has_requested_repaint());
    }

    #[test]
    fn an_answer_not_there_yet_is_nothing() {
        let (backend, _profile) = testing::backend();

        let (mut pending, answer) = backend.pending::<u8>();
        assert!(pending.poll().is_none());
        answer.send(Ok(7));
        assert_eq!(pending.poll().unwrap().unwrap(), 7);
        assert!(pending.poll().is_none());
    }

    #[test]
    fn the_exit_does_not_wait_past_its_limit() {
        let (backend, _profile) = testing::backend();
        let (release, held) = std::sync::mpsc::channel::<()>();
        let _busy = backend.db(move |_| {
            let _ = held.recv();
            Ok(())
        });

        assert!(!backend.drain(std::time::Duration::ZERO));
        drop(release);
        backend.settle();
    }
}
