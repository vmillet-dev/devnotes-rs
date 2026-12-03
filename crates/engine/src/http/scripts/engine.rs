//! `QuickJS` running one phase's scripts, with the prelude's API. It holds no network, file or
//! clock of its own: what a script asks beyond the language goes to a `Host`. In the
//! application the host is the script process's link to its parent; in the tests, a fake.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use rquickjs::context::EvalOptions;
use rquickjs::promise::PromiseState;
use rquickjs::{Array, Context, Ctx, Function, Object, Promise, Runtime, Value};

use super::libraries;
use super::model::{FailureKind, Job, LogEntry, Outcome, ScriptFailure};

const PRELUDE: &str = include_str!("prelude.js");
/// What a phase may hold: a response of a megabyte parsed several times fits, a runaway does not.
const MEMORY: usize = 128 * 1024 * 1024;
/// `QuickJS`'s own count, which Ajv's compiler needs past a megabyte; the thread running it is
/// given twice this (`child::STACK`).
pub(crate) const STACK: usize = 8 * 1024 * 1024;
/// The quota of one `crypto.getRandomValues`, as browsers set it.
const RANDOM_AT_MOST: u32 = 65_536;

/// What the scripts reach beyond the language.
pub trait Host {
    /// A call the prelude waits for — a send, the jar —, answered `{ "ok": … }` or
    /// `{ "error": … }` as JSON.
    fn call(&mut self, kind: &str, payload: &str) -> String;
    fn log(&mut self, entry: LogEntry);
}

#[derive(Debug, thiserror::Error)]
#[error("The script engine cannot start: {0}")]
pub struct StartError(String);

pub struct Engine {
    context: Context,
    deadline: Rc<Cell<Instant>>,
}

/// A deadline nobody reaches: while the prelude loads, and between two phases.
fn unbounded() -> Instant {
    Instant::now() + Duration::from_hours(24)
}

fn options(filename: &str) -> EvalOptions {
    let mut options = EvalOptions::default();
    options.strict = false;
    options.filename = Some(filename.to_string());
    options
}

fn install<'js>(ctx: &Ctx<'js>, host: &Rc<RefCell<Box<dyn Host>>>) -> rquickjs::Result<()> {
    let native = Object::new(ctx.clone())?;
    let calls = Rc::clone(host);
    native.set(
        "call",
        Function::new(ctx.clone(), move |kind: String, payload: String| {
            calls.borrow_mut().call(&kind, &payload)
        })?,
    )?;
    let logs = Rc::clone(host);
    native.set(
        "log",
        Function::new(ctx.clone(), move |entry: String| {
            if let Ok(entry) = serde_json::from_str::<LogEntry>(&entry) {
                logs.borrow_mut().log(entry);
            }
        })?,
    )?;
    native.set(
        "random",
        Function::new(ctx.clone(), |count: u32| {
            let mut bytes = vec![0_u8; count.min(RANDOM_AT_MOST) as usize];
            // Without randomness the bytes stay zero, and a uuid says so plainly.
            let _ = getrandom::fill(&mut bytes);
            base64::engine::general_purpose::STANDARD.encode(bytes)
        })?,
    )?;
    native.set(
        "module",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, name: String| -> rquickjs::Result<Option<Function<'js>>> {
                let Some(source) = libraries::source(&name) else {
                    return Ok(None);
                };
                let wrapped = format!("(function (module, exports, require) {{{source}\n}})");
                ctx.eval_with_options(wrapped, options(&format!("library:{name}")))
                    .map(Some)
            },
        )?,
    )?;
    ctx.globals().set("__native", native)?;
    ctx.eval_with_options::<(), _>(PRELUDE, options("prelude"))
}

/// `script-3:12:5` in a stack: the fourth script of the job, line 12.
fn place_in(stack: &str) -> Option<(usize, u32)> {
    let mut rest = stack;
    while let Some(at) = rest.find("script-") {
        rest = &rest[at + "script-".len()..];
        let index: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let after = &rest[index.len()..];
        if let Some(line) = after.strip_prefix(':') {
            let line: String = line.chars().take_while(char::is_ascii_digit).collect();
            if let (Ok(index), Ok(line)) = (index.parse(), line.parse()) {
                return Some((index, line));
            }
        }
    }
    None
}

/// What the engine threw, as a failure: the message, and the script and line it came from.
fn caught(ctx: &Ctx<'_>, error: &rquickjs::Error, job: &Job, kind: FailureKind) -> ScriptFailure {
    let mut failure = ScriptFailure {
        kind,
        message: error.to_string(),
        ..ScriptFailure::default()
    };
    if !matches!(error, rquickjs::Error::Exception) {
        return failure;
    }
    let value: Value<'_> = ctx.catch();
    if let Some(object) = value.as_object() {
        let read = |key: &str| object.get::<_, Option<String>>(key).ok().flatten();
        let message = read("message").unwrap_or_default();
        failure.message = match read("name") {
            Some(name) if !name.is_empty() => format!("{name}: {message}"),
            _ => message,
        };
        if let Some((index, line)) = read("stack").as_deref().and_then(place_in) {
            failure.script = job.scripts.get(index).map(|script| script.id.clone());
            failure.line = Some(line);
        }
    } else if let Some(text) = value.as_string().and_then(|text| text.to_string().ok()) {
        failure.message = text;
    }
    classify(&mut failure);
    failure
}

/// `QuickJS`'s own two: the interrupt at the deadline, and the heap's end. Thrown inside a script,
/// the prelude reports them as any error.
fn classify(failure: &mut ScriptFailure) {
    if failure.message.contains("InternalError: interrupted") {
        failure.kind = FailureKind::Timeout;
    } else if failure.message.contains("out of memory") {
        failure.kind = FailureKind::Memory;
    }
}

/// Each script as the body of an async function, compiled under a name of its own: its lines
/// stay the user's, and an `await` at its top level reads.
fn compile<'js>(ctx: &Ctx<'js>, job: &Job) -> Result<Array<'js>, ScriptFailure> {
    let failed = |error: &rquickjs::Error, kind| caught(ctx, error, job, kind);
    let functions = Array::new(ctx.clone()).map_err(|error| failed(&error, FailureKind::Error))?;
    for (index, script) in job.scripts.iter().enumerate() {
        let wrapped = format!("(async function () {{{}\n}})", script.source);
        let function: Function<'js> = ctx
            .eval_with_options(wrapped, options(&format!("script-{index}")))
            .map_err(|error| {
                let mut failure = failed(&error, FailureKind::Syntax);
                failure.script.get_or_insert_with(|| script.id.clone());
                // The kind says it is a syntax error: the engine's words alone follow the front's.
                if let Some(words) = failure.message.strip_prefix("SyntaxError: ") {
                    failure.message = words.to_owned();
                }
                failure
            })?;
        functions
            .set(index, function)
            .map_err(|error| failed(&error, FailureKind::Error))?;
    }
    Ok(functions)
}

fn timeout(time: Duration) -> ScriptFailure {
    ScriptFailure {
        kind: FailureKind::Timeout,
        message: format!("The scripts ran past {} ms", time.as_millis()),
        ..ScriptFailure::default()
    }
}

struct Loop<'js> {
    next_timer: Function<'js>,
    fire_timers: Function<'js>,
    wake_idle: Function<'js>,
}

fn drive(ctx: &Ctx<'_>, job: &Job, deadline: Instant, time: Duration) -> Outcome {
    let failed =
        |error: &rquickjs::Error| Outcome::failed(caught(ctx, error, job, FailureKind::Error));
    let functions = match compile(ctx, job) {
        Ok(functions) => functions,
        Err(failure) => return Outcome::failed(failure),
    };
    let started = (|| -> rquickjs::Result<(Promise<'_>, Loop<'_>)> {
        let devnotes: Object<'_> = ctx.globals().get("__devnotes")?;
        let phase: Function<'_> = devnotes.get("phase")?;
        let given = ctx.json_parse(serde_json::to_string(job).unwrap_or_default())?;
        let promise: Promise<'_> = phase.call((given, functions))?;
        let driven = Loop {
            next_timer: devnotes.get("nextTimer")?,
            fire_timers: devnotes.get("fireTimers")?,
            wake_idle: devnotes.get("wakeIdle")?,
        };
        Ok((promise, driven))
    })();
    let (promise, driven) = match started {
        Ok(started) => started,
        Err(error) => return failed(&error),
    };
    loop {
        while Instant::now() < deadline && ctx.execute_pending_job() {}
        match promise.state() {
            PromiseState::Resolved => {
                return match promise.result::<String>() {
                    Some(Ok(answer)) => {
                        let mut outcome: Outcome =
                            serde_json::from_str(&answer).unwrap_or_else(|error| {
                                Outcome::failed(ScriptFailure {
                                    message: error.to_string(),
                                    ..ScriptFailure::default()
                                })
                            });
                        if let Some(failure) = outcome.failure.as_mut() {
                            classify(failure);
                        }
                        outcome
                    }
                    Some(Err(error)) => failed(&error),
                    None => Outcome::failed(timeout(time)),
                };
            }
            PromiseState::Rejected => {
                return match promise.result::<Value<'_>>() {
                    Some(Err(error)) => failed(&error),
                    _ => Outcome::failed(timeout(time)),
                };
            }
            PromiseState::Pending => {}
        }
        let now = Instant::now();
        if now >= deadline {
            return Outcome::failed(timeout(time));
        }
        let next: f64 = match driven.next_timer.call(()) {
            Ok(next) => next,
            Err(error) => return failed(&error),
        };
        if next >= 0.0 {
            // A whole number of milliseconds, under a day: the cast loses nothing.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let wait = Duration::from_millis(next.ceil() as u64);
            std::thread::sleep(wait.min(deadline - now));
            if let Err(error) = driven.fire_timers.call::<_, ()>(()) {
                return failed(&error);
            }
            continue;
        }
        match driven.wake_idle.call::<_, bool>(()) {
            Ok(true) => {}
            Ok(false) => {
                return Outcome::failed(ScriptFailure {
                    kind: FailureKind::Timeout,
                    message: "The scripts wait on a promise that nothing settles".to_string(),
                    ..ScriptFailure::default()
                });
            }
            Err(error) => return failed(&error),
        }
    }
}

impl Engine {
    pub fn new(host: Box<dyn Host>) -> Result<Self, StartError> {
        let fault = |error: rquickjs::Error| StartError(error.to_string());
        let runtime = Runtime::new().map_err(fault)?;
        runtime.set_memory_limit(MEMORY);
        runtime.set_max_stack_size(STACK);
        let deadline = Rc::new(Cell::new(unbounded()));
        let watched = Rc::clone(&deadline);
        runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= watched.get())));
        let context = Context::full(&runtime).map_err(fault)?;
        let host = Rc::new(RefCell::new(host));
        context.with(|ctx| install(&ctx, &host)).map_err(fault)?;
        Ok(Self { context, deadline })
    }

    /// One phase, within `time`: what a later phase reads of this one (`pm.variables`) stays in
    /// the engine.
    pub fn run(&self, job: &Job, time: Duration) -> Outcome {
        let deadline = Instant::now() + time;
        self.deadline.set(deadline);
        let outcome = self.context.with(|ctx| drive(&ctx, job, deadline, time));
        self.deadline.set(unbounded());
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::scripts::model::{
        LayerScope, Phase, Script, ScriptBody, ScriptCookie, ScriptInfo, ScriptKind, ScriptLayer,
        ScriptLevel, ScriptRequest, ScriptResponse, ScriptRow, TestResult, WriteScope,
    };
    use serde_json::json;

    #[derive(Default)]
    struct Seen {
        calls: Vec<(String, serde_json::Value)>,
        logs: Vec<LogEntry>,
    }

    /// Answers every send with a 200 carrying the request's URL, and keeps what it was asked.
    struct Fake(Rc<RefCell<Seen>>);

    impl Host for Fake {
        fn call(&mut self, kind: &str, payload: &str) -> String {
            let payload: serde_json::Value = serde_json::from_str(payload).unwrap();
            let answer = match kind {
                "send" if payload["method"] == "DELETE" => {
                    json!({ "error": "refused", "code": "httpScriptProtected" })
                }
                "send" => json!({ "ok": {
                    "code": 200, "reason": "OK", "millis": 12, "size": 40,
                    "headers": [{ "key": "Content-Type", "value": "application/json" }],
                    "body": json!({ "url": payload["url"] }).to_string(),
                }}),
                _ => json!({ "ok": [] }),
            };
            self.0.borrow_mut().calls.push((kind.to_string(), payload));
            answer.to_string()
        }

        fn log(&mut self, entry: LogEntry) {
            self.0.borrow_mut().logs.push(entry);
        }
    }

    fn engine() -> (Engine, Rc<RefCell<Seen>>) {
        let seen = Rc::new(RefCell::new(Seen::default()));
        (Engine::new(Box::new(Fake(Rc::clone(&seen)))).unwrap(), seen)
    }

    /// `QuickJS` is given more stack than a test thread has: each test runs on a thread like the
    /// host's.
    fn hosted<T: Send + 'static>(test: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(2 * STACK)
            .spawn(test)
            .unwrap()
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    const SECONDS: Duration = Duration::from_secs(5);

    fn script(id: &str, source: &str) -> Script {
        Script {
            id: id.to_string(),
            level: ScriptLevel::Request,
            kind: ScriptKind::Before,
            name: "Pay".to_string(),
            owner: None,
            source: source.to_string(),
        }
    }

    fn layer(scope: LayerScope, values: &[(&str, &str)]) -> ScriptLayer {
        let values = values
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        ScriptLayer {
            scope,
            from: String::new(),
            values,
        }
    }

    fn row(key: &str, value: &str) -> ScriptRow {
        ScriptRow {
            key: key.to_string(),
            value: value.to_string(),
            ..ScriptRow::default()
        }
    }

    /// A phase before the send: a `POST` of `{{baseUrl}}/pay?page=1`, on Staging.
    fn before(source: &str) -> Job {
        Job {
            phase: Phase::Before,
            scripts: vec![script("request:before", source)],
            request: ScriptRequest {
                method: "POST".to_string(),
                url: "{{baseUrl}}/pay?page=1".to_string(),
                headers: vec![row("Accept", "application/json")],
                ..ScriptRequest::default()
            },
            layers: vec![
                layer(LayerScope::Data, &[("customer", "cus_1")]),
                layer(LayerScope::Collection, &[("tenant", "near"), ("page", "2")]),
                layer(LayerScope::Environment, &[("baseUrl", "https://api.test")]),
                layer(LayerScope::Globals, &[("tenant", "far")]),
            ],
            environment: Some("Staging".to_string()),
            info: ScriptInfo {
                iteration: 2,
                iteration_count: 5,
                request_name: "Pay".to_string(),
                request_id: Some("r1".to_string()),
            },
            ..Job::default()
        }
    }

    fn cookie(name: &str, value: &str) -> ScriptCookie {
        ScriptCookie {
            name: name.to_string(),
            value: value.to_string(),
            ..ScriptCookie::default()
        }
    }

    /// A phase after the answer: a `402` whose body is `{"currency":"usd","items":[{"id":7}]}`.
    fn after(source: &str) -> Job {
        Job {
            phase: Phase::After,
            scripts: vec![script("request:tests", source)],
            response: Some(ScriptResponse {
                code: 402,
                reason: "Payment Required".to_string(),
                headers: vec![
                    row("Content-Type", "application/json"),
                    row("Vary", "a"),
                    row("vary", "b"),
                ],
                body: r#"{"currency":"usd","items":[{"id":7}]}"#.to_string(),
                millis: 203,
                size: 37,
                cookies: vec![cookie("sid", "42")],
            }),
            cookies: vec![cookie("jar", "1")],
            ..before("")
        }
    }

    fn run(job: &Job) -> Outcome {
        engine().0.run(job, SECONDS)
    }

    fn failure(source: &str) -> ScriptFailure {
        run(&before(source)).failure.unwrap()
    }

    /// Each expression, and its value as JSON, said in the console. They run in order, in one
    /// script.
    fn hold(make: fn(&str) -> Job, cases: &'static [(&'static str, &'static str)]) {
        hosted(move || {
            let lines: Vec<String> = cases
                .iter()
                .map(|(expression, _)| {
                    format!("console.log(String(JSON.stringify({expression})));")
                })
                .collect();
            let (engine, seen) = engine();
            let outcome = engine.run(
                &make(&lines.join(
                    "
",
                )),
                SECONDS,
            );
            assert_eq!(outcome.failure, None);
            let seen = seen.borrow();
            for (log, (expression, expected)) in seen.logs.iter().zip(cases) {
                assert_eq!(log.text, *expected, "{expression}");
            }
            assert_eq!(seen.logs.len(), cases.len());
        });
    }

    fn tested(source: &'static str) -> Vec<TestResult> {
        hosted(move || {
            let outcome = run(&after(source));
            assert_eq!(outcome.failure, None);
            outcome.tests
        })
    }

    /// Each assertion stands alone as a test: whether it holds.
    fn judge(cases: &'static [(&'static str, bool)]) {
        hosted(move || {
            let tests: Vec<String> = cases
                .iter()
                .map(|(assertion, _)| format!("test('t', () => {{ {assertion}; }});"))
                .collect();
            let outcome = run(&after(&tests.join("\n")));
            assert_eq!((outcome.failure, outcome.tests.len()), (None, cases.len()));
            for (test, (assertion, passed)) in outcome.tests.iter().zip(cases) {
                assert_eq!(test.passed, *passed, "{assertion}: {:?}", test.message);
            }
        });
    }

    // ── The request ──

    #[test]
    fn a_script_changes_the_request_through_req_and_pm_request() {
        hosted(|| {
            let outcome = run(&before(
                "req.method = 'put';
                 req.url = req.url + '&retry=1';
                 req.headers.set('X-Signature', 'abc');
                 pm.request.headers.add({ key: 'X-Trace', value: 1 });
                 pm.request.body.update(JSON.stringify({ amount: 2 }));",
            ));
            assert_eq!(outcome.failure, None);
            let request = outcome.request.unwrap();
            assert_eq!(
                (request.method.as_str(), request.url.as_str()),
                ("PUT", "{{baseUrl}}/pay?page=1&retry=1")
            );
            let headers = [
                row("Accept", "application/json"),
                row("X-Signature", "abc"),
                row("X-Trace", "1"),
            ];
            assert_eq!(request.headers, headers);
            assert_eq!(
                (request.body.mode.as_str(), request.body.raw.as_str()),
                ("raw", "{\"amount\":2}")
            );
        });
    }

    /// Any script rewrote it: `?flag` left as `?flag=` (#1766).
    #[test]
    fn a_url_no_script_changes_comes_back_as_typed() {
        hosted(|| {
            let (engine, _) = engine();
            for url in [
                "{{baseUrl}}/pay",
                "https://user:pw@shop.test:8443/a/b/?x=1&y=#top",
                "https://shop.test/a?flag",
                "https://shop.test/a?flag&x=1",
                "https://shop.test/a?x=1&",
                "https://shop.test//a//b",
                "shop.test/",
                "http://[::1]:8080/a",
            ] {
                let mut job = before("");
                job.request.url = url.to_string();
                assert_eq!(engine.run(&job, SECONDS).request.unwrap().url, url);
            }
        });
    }

    /// Read as a text, its path left in place of the file (#1765).
    #[test]
    fn a_form_s_file_part_stays_a_file_through_a_script() {
        hosted(|| {
            let mut job = before("pm.request.body.formdata.add({ key: 'note', value: 'x' });");
            let scan = ScriptRow {
                part: Some("file".to_string()),
                ..row("scan", "/tmp/scan.png")
            };
            job.request.body = ScriptBody {
                mode: "formdata".to_string(),
                formdata: vec![scan],
                ..ScriptBody::default()
            };
            let parts = run(&job).request.unwrap().body.formdata;
            let parts: Vec<_> = parts
                .iter()
                .map(|part| (part.key.as_str(), part.part.as_deref()))
                .collect();
            assert_eq!(parts, [("scan", Some("file")), ("note", Some("text"))]);
        });
    }

    #[test]
    fn a_phase_after_the_answer_leaves_the_request_alone() {
        hosted(|| assert_eq!(run(&after("req.method = 'PUT';")).request, None));
    }

    #[test]
    fn the_request_reads_as_the_user_wrote_it() {
        hold(
            before,
            &[
                (
                    "[req.method, req.url, req.body]",
                    r#"["POST","{{baseUrl}}/pay?page=1",""]"#,
                ),
                ("req.headers.get('accept')", r#""application/json""#),
                ("request.headers", r#"{"Accept":"application/json"}"#),
                (
                    "[request.method, request.url]",
                    r#"["POST","{{baseUrl}}/pay?page=1"]"#,
                ),
                (
                    "pm.request.getHeaders({ ignoreCase: true })",
                    r#"{"accept":"application/json"}"#,
                ),
                (
                    "(pm.request.addHeader({ key: 'A', value: 'b', disabled: true }), pm.request.getHeaders({ enabled: true }))",
                    r#"{"Accept":"application/json"}"#,
                ),
                (
                    "(pm.request.upsertHeader('A: c'), pm.request.removeHeader('accept'), pm.request.getHeaders())",
                    r#"{"A":"c"}"#,
                ),
            ],
        );
    }

    /// `req.body` is the body a script reads as JSON, and sets as a text.
    #[test]
    fn a_body_is_read_and_set_in_four_words() {
        hold(
            before,
            &[
                ("(req.body = { a: 1 }, req.body)", r#""{\"a\":1}""#),
                ("req.json()", r#"{"a":1}"#),
                ("(req.body = 'plain', pm.request.body.mode)", r#""raw""#),
                ("pm.request.body.isEmpty()", "false"),
                (
                    "(pm.request.body.update({ mode: 'urlencoded', urlencoded: [{ key: 'a b', value: '&' }, { key: 'x', value: '1', disabled: true }] }), req.body)",
                    r#""a%20b=%26""#,
                ),
                ("pm.request.body.isEmpty()", "false"),
                (
                    "(pm.request.body.update({ mode: 'formdata' }), [pm.request.body.isEmpty(), req.body])",
                    r#"[true,""]"#,
                ),
                (
                    "(pm.request.body.update({ mode: 'file', file: { src: '' } }), pm.request.body.isEmpty())",
                    "true",
                ),
                (
                    "(pm.request.body.update(null), [pm.request.body.mode, pm.request.body.isEmpty()])",
                    r#"["none",true]"#,
                ),
            ],
        );
    }

    /// As typed: `{{baseUrl}}/pay` is not a URL a parser accepts.
    #[test]
    fn a_url_is_read_in_its_parts() {
        hold(
            before,
            &[
                (
                    "[pm.request.url.getHost(), pm.request.url.getPath(), pm.request.url.getQueryString()]",
                    r#"["{{baseUrl}}","/pay","page=1"]"#,
                ),
                (
                    "(req.url = 'https://u:p@a.test:80/b/c?d=1&e#f', [pm.request.url.protocol, pm.request.url.auth, pm.request.url.getRemote(), pm.request.url.hash])",
                    r#"["https","u:p","a.test:80","f"]"#,
                ),
                ("pm.request.url.getPathWithQuery()", r#""/b/c?d=1&e""#),
                (
                    "(pm.request.url.addQueryParams('g=2&h'), pm.request.url.removeQueryParams(['d', { key: 'h' }]), req.url)",
                    r#""https://u:p@a.test:80/b/c?e&g=2#f""#,
                ),
                (
                    "(pm.request.url.addQueryParams([{ key: 'i', value: 3 }]), pm.request.url.getQueryString())",
                    r#""e&g=2&i=3""#,
                ),
                (
                    "(req.url = 'a.test', [pm.request.url.getRemote(), pm.request.url.getPath(), pm.request.url.getPathWithQuery(), pm.request.url])",
                    r#"["a.test","/","/","a.test"]"#,
                ),
            ],
        );
    }

    /// Headers whatever their case, as Postman's lists.
    #[test]
    fn a_list_of_rows_answers_as_postman_s_does() {
        hold(
            before,
            &[
                (
                    "(pm.request.headers.clear(), pm.request.headers.populate([{ key: 'A', value: '1' }, { name: 'B', value: null, disabled: true }, 'C: 3']), pm.request.headers.count())",
                    "3",
                ),
                (
                    "pm.request.headers.all()",
                    r#"[{"key":"A","value":"1","disabled":false},{"key":"B","value":"","disabled":true},{"key":"C","value":"3","disabled":false}]"#,
                ),
                (
                    "[pm.request.headers.get('a'), pm.request.headers.get('b'), pm.request.headers.one('b').key]",
                    r#"["1",null,"B"]"#,
                ),
                (
                    "[pm.request.headers.has('a'), pm.request.headers.has('a', 1), pm.request.headers.has('a', 2), pm.request.headers.has('b')]",
                    "[true,true,false,false]",
                ),
                ("pm.request.headers.toString()", r#""A: 1\nC: 3""#),
                (
                    "[pm.request.headers.toObject(), pm.request.headers.toObject(true)]",
                    r#"[{"A":"1","B":"","C":"3"},{"A":"1","C":"3"}]"#,
                ),
                (
                    "[pm.request.headers.idx(0).key, pm.request.headers.map((row) => row.key), pm.request.headers.filter((row) => row.disabled).length, pm.request.headers.find((row) => row.value === '3').key, pm.request.headers.reduce((sum, row) => sum + row.key, '')]",
                    r#"["A",["A","B","C"],1,"C","ABC"]"#,
                ),
                ("[...pm.request.headers].length", "3"),
                (
                    "(() => { const keys = []; pm.request.headers.each((row) => keys.push(row.key)); return keys; })()",
                    r#"["A","B","C"]"#,
                ),
                (
                    "(pm.request.headers.prepend('Z', 0), pm.request.headers.append('Y'), pm.request.headers.upsert({ key: 'a', value: 9 }), pm.request.headers.map((row) => row.key + row.value))",
                    r#"["Z0","a9","B","C3","Y"]"#,
                ),
                (
                    "(pm.request.headers.remove('z'), pm.request.headers.remove({ key: 'y' }), pm.request.headers.remove((row) => row.value === '3'), pm.request.headers.delete('A'), pm.request.headers.repopulate([{ key: 'last' }]), pm.request.headers)",
                    r#"[{"key":"last","value":"","disabled":false}]"#,
                ),
                (
                    "(pm.request.headers.set('last'), pm.request.headers.get('last'))",
                    r#""""#,
                ),
            ],
        );
    }

    #[test]
    fn headers_are_given_as_a_list_an_object_or_lines() {
        hosted(|| {
            let (engine, seen) = engine();
            let asking = |header: &str| {
                format!("await pm.sendRequest({{ url: 'https://a.test', header: {header} }});")
            };
            let source = [
                "[{ key: 'A', value: '1' }]",
                "{ A: 1 }",
                "'A: 1\\r\\nnot a header'",
                "null",
            ]
            .map(asking)
            .join("\n");
            assert_eq!(engine.run(&before(&source), SECONDS).failure, None);
            let sent: Vec<_> = seen
                .borrow()
                .calls
                .iter()
                .map(|(_, payload)| payload["headers"].clone())
                .collect();
            let one = json!([{ "key": "A", "value": "1", "disabled": false }]);
            assert_eq!(sent, [one.clone(), one.clone(), one, json!([])]);
        });
    }

    // ── The answer ──

    #[test]
    fn the_answer_reads_in_plain_values_through_res() {
        hold(
            after,
            &[
                (
                    "[res.status, res.statusText, res.time, res.size]",
                    r#"[402,"Payment Required",203,37]"#,
                ),
                // Two headers of one name are one, as a browser joins them.
                (
                    "res.headers",
                    r#"{"content-type":"application/json","vary":"a, b"}"#,
                ),
                (
                    "[res.body === res.text(), res.json().currency, res.cookies]",
                    r#"[true,"usd",{"sid":"42"}]"#,
                ),
            ],
        );
    }

    #[test]
    fn the_answer_reads_as_postman_s_through_pm_response() {
        hold(
            after,
            &[
                (
                    "[pm.response.code, pm.response.status, pm.response.reason(), pm.response.responseTime, pm.response.responseSize]",
                    r#"[402,"Payment Required","Payment Required",203,37]"#,
                ),
                ("pm.response.size()", r#"{"body":37,"header":0,"total":37}"#),
                (
                    "[pm.response.json().items[0].id, pm.response.stream.length, pm.response.headers.get('VARY')]",
                    r#"[7,37,"a"]"#,
                ),
                (
                    "Object.keys(pm.response.toJSON())",
                    r#"["code","status","headers","body"]"#,
                ),
            ],
        );
    }

    #[test]
    fn the_answer_reads_under_postman_s_older_names() {
        hold(
            after,
            &[
                (
                    "[responseBody === res.body, responseCode, responseTime]",
                    r#"[true,{"code":402,"name":"Payment Required","detail":"Payment Required"},203]"#,
                ),
                (
                    "[responseHeaders['Content-Type'], responseCookies[0].name]",
                    r#"["application/json","sid"]"#,
                ),
                (
                    "[postman.getResponseHeader('content-type'), postman.getResponseCookie('sid').value]",
                    r#"["application/json","42"]"#,
                ),
                ("xml2Json('<a><b>1</b></a>')", r#"{"a":{"b":"1"}}"#),
            ],
        );
    }

    #[test]
    fn before_the_send_there_is_no_answer() {
        hold(
            before,
            &[
                (
                    "[typeof res, pm.response, typeof responseBody]",
                    r#"["undefined",null,"undefined"]"#,
                ),
                (
                    "[postman.getResponseHeader('a') === undefined, postman.getResponseCookie('a') === undefined]",
                    "[true,true]",
                ),
            ],
        );
    }

    #[test]
    fn an_answer_that_is_not_json_says_so_when_read_as_json() {
        hosted(|| {
            let mut job = after("res.json();");
            job.response.as_mut().unwrap().body = "<html>".to_string();
            let failure = run(&job).failure.unwrap();
            assert!(
                failure
                    .message
                    .starts_with("SyntaxError: The response is not JSON: "),
                "{}",
                failure.message
            );
        });
    }

    #[test]
    fn the_cookies_of_the_url_and_of_the_answer_are_lists() {
        hold(
            after,
            &[
                (
                    "[pm.cookies.get('jar'), pm.cookies.has('jar'), pm.cookies.has('gone'), pm.cookies.get('gone') === undefined]",
                    r#"["1",true,false,true]"#,
                ),
                (
                    "[pm.cookies.count(), pm.cookies.one('jar').value, pm.cookies.all()[0].name, pm.cookies.toObject()]",
                    r#"[1,"1","jar",{"jar":"1"}]"#,
                ),
                (
                    "(() => { const names = []; pm.response.cookies.each((cookie) => names.push(cookie.name)); return names; })()",
                    r#"["sid"]"#,
                ),
            ],
        );
    }

    // ── Variables ──

    #[test]
    fn a_variable_reads_from_the_nearest_level_that_holds_it() {
        hold(
            before,
            &[
                (
                    "[env.get('tenant'), pm.variables.get('tenant'), pm.globals.get('tenant'), pm.collectionVariables.get('tenant')]",
                    r#"["near","near","far","near"]"#,
                ),
                (
                    "[env.has('customer'), env.has('gone'), pm.variables.has('gone'), pm.environment.has('tenant')]",
                    "[true,false,false,false]",
                ),
                (
                    "[pm.iterationData.get('customer'), data.customer, environment.baseUrl, globals.tenant]",
                    r#"["cus_1","cus_1","https://api.test","far"]"#,
                ),
                (
                    "[pm.environment.name, pm.environment.toObject(), pm.environment.values.get('baseUrl')]",
                    r#"["Staging",{"baseUrl":"https://api.test"},"https://api.test"]"#,
                ),
                (
                    "pm.variables.toObject()",
                    r#"{"tenant":"near","baseUrl":"https://api.test","page":"2","customer":"cus_1"}"#,
                ),
            ],
        );
    }

    #[test]
    fn a_text_is_filled_with_what_its_names_resolve_to() {
        hold(
            before,
            &[
                (
                    "pm.variables.replaceIn('{{baseUrl}}/{{tenant}}/{{missing}}/{{ not }}')",
                    r#""https://api.test/near/{{missing}}/{{ not }}""#,
                ),
                (
                    "[env.replaceIn('{{page}}'), pm.environment.replaceIn('{{page}}'), env.replaceIn(3)]",
                    r#"["2","2",3]"#,
                ),
            ],
        );
    }

    #[test]
    fn what_a_script_sets_is_read_back_at_once() {
        hold(
            before,
            &[
                (
                    "(pm.variables.set('tenant', 'local'), [env.get('tenant'), pm.variables.toObject().tenant, env.replaceIn('{{tenant}}')])",
                    r#"["local","local","local"]"#,
                ),
                (
                    "(pm.variables.unset('tenant'), env.get('tenant'))",
                    r#""near""#,
                ),
                (
                    "(pm.variables.set('a', 1), pm.variables.clear(), env.has('a'))",
                    "false",
                ),
            ],
        );
    }

    /// What a variable holds is a text, as an environment stores it.
    #[test]
    fn a_value_is_stored_as_a_text() {
        hosted(|| {
            let outcome = run(&before(
                "for (const value of ['a', 42, true, null, undefined, { a: 1 }, [1, 2]]) pm.globals.set('v', value);
                 const loop = {}; loop.self = loop; pm.globals.set('v', loop);",
            ));
            let values: Vec<_> = outcome
                .writes
                .iter()
                .map(|write| write.value.as_deref().unwrap())
                .collect();
            assert_eq!(
                values,
                [
                    "a",
                    "42",
                    "true",
                    "",
                    "",
                    "{\"a\":1}",
                    "[1,2]",
                    "[object Object]"
                ]
            );
        });
    }

    fn writes(outcome: &Outcome) -> Vec<(WriteScope, &str, Option<&str>, bool)> {
        let writes = outcome.writes.iter();
        writes
            .map(|write| {
                (
                    write.scope,
                    write.name.as_str(),
                    write.value.as_deref(),
                    write.secret,
                )
            })
            .collect()
    }

    #[test]
    fn a_write_goes_to_the_level_it_names() {
        hosted(|| {
            let outcome = run(&before(
                "env.set('token', 'abc'); env.secret('key', 42); env.unset('old');
                 pm.environment.set('e', 1); pm.environment.unset('e');
                 pm.globals.set('g', 1); pm.collectionVariables.set('c', 2); pm.iterationData.unset('customer');",
            ));
            assert_eq!(
                writes(&outcome),
                [
                    (WriteScope::Environment, "token", Some("abc"), false),
                    (WriteScope::Environment, "key", Some("42"), true),
                    (WriteScope::Environment, "old", None, false),
                    (WriteScope::Environment, "e", Some("1"), false),
                    (WriteScope::Environment, "e", None, false),
                    (WriteScope::Globals, "g", Some("1"), false),
                    (WriteScope::Collection, "c", Some("2"), false),
                    (WriteScope::Data, "customer", None, false),
                ]
            );
        });
    }

    #[test]
    fn with_no_environment_chosen_env_writes_the_globals() {
        hosted(|| {
            let mut job = before("env.set('a', 1); pm.environment.set('b', 2);");
            job.environment = None;
            let outcome = run(&job);
            assert!(
                outcome
                    .writes
                    .iter()
                    .all(|write| write.scope == WriteScope::Globals)
            );
            assert_eq!(outcome.writes.len(), 2);
        });
    }

    #[test]
    fn clearing_a_level_unsets_each_of_its_variables() {
        hosted(|| {
            let outcome = run(&before("pm.collectionVariables.clear();"));
            let cleared = writes(&outcome);
            assert_eq!(
                cleared,
                [
                    (WriteScope::Collection, "page", None, false),
                    (WriteScope::Collection, "tenant", None, false)
                ]
            );
        });
    }

    #[test]
    fn postman_s_older_names_write_the_same_levels() {
        hosted(|| {
            let outcome = run(&before(
                "postman.setEnvironmentVariable('a', postman.getEnvironmentVariable('baseUrl'));
                 postman.clearEnvironmentVariable('a'); postman.clearEnvironmentVariables();
                 postman.setGlobalVariable('b', postman.getGlobalVariable('tenant'));
                 postman.clearGlobalVariable('b'); postman.clearGlobalVariables();
                 postman.setNextRequest('Next');",
            ));
            let written: Vec<_> = writes(&outcome)
                .into_iter()
                .map(|(scope, name, value, _)| (scope, name, value))
                .collect();
            assert_eq!(
                written,
                [
                    (WriteScope::Environment, "a", Some("https://api.test")),
                    (WriteScope::Environment, "a", None),
                    (WriteScope::Environment, "baseUrl", None),
                    (WriteScope::Globals, "b", Some("far")),
                    (WriteScope::Globals, "b", None),
                    (WriteScope::Globals, "tenant", None),
                ]
            );
            assert_eq!(outcome.next.name.as_deref(), Some("Next"));
        });
    }

    #[test]
    fn a_local_variable_lasts_from_the_script_before_to_the_tests_after() {
        hosted(|| {
            let (engine, _) = engine();
            let outcome = engine.run(&before("pm.variables.set('started', 'yes');"), SECONDS);
            assert_eq!(
                outcome.locals,
                [("started".to_string(), "yes".to_string())].into()
            );
            assert!(outcome.writes.is_empty());

            let outcome = engine.run(
                &after("env.set('kept', pm.variables.get('started'));"),
                SECONDS,
            );
            assert_eq!(outcome.writes[0].value.as_deref(), Some("yes"));
        });
    }

    #[test]
    fn the_dynamic_variables_fill_a_text_each_time_anew() {
        hosted(|| {
            let outcome = run(&before(
                "const fill = (name) => pm.variables.replaceIn('{{$' + name + '}}');
                 const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
                 if (!uuid.test(fill('guid')) || !uuid.test(fill('randomUUID')) || !uuid.test(crypto.randomUUID())) throw new Error('uuid');
                 if (fill('guid') === fill('guid')) throw new Error('same');
                 if (!/^\\d{10}$/.test(fill('timestamp'))) throw new Error('timestamp');
                 if (Number.isNaN(Date.parse(fill('isoTimestamp')))) throw new Error('iso');
                 const n = Number(fill('randomInt'));
                 if (!(n >= 0 && n <= 1000)) throw new Error('int');
                 if (fill('unknown') !== '{{$unknown}}') throw new Error('unknown');",
            ));
            assert_eq!(outcome.failure, None);
        });
    }

    // ── Tests ──

    #[test]
    fn a_test_that_fails_says_what_was_expected_what_came_and_the_line() {
        let tests = tested(
            "test('passes', () => expect(1).toBe(1));
             pm.test('fails', () => {
               pm.expect(res.json().currency).to.equal('eur');
             });",
        );
        assert!(tests[0].passed && tests[0].line.is_none() && tests[0].message.is_none());
        let failed = &tests[1];
        assert!(!failed.passed && !failed.skipped);
        assert_eq!(
            (failed.expected.as_deref(), failed.actual.as_deref()),
            (Some("\"eur\""), Some("\"usd\""))
        );
        assert_eq!(
            (failed.script.as_deref(), failed.line),
            (Some("request:tests"), Some(3))
        );
        assert!(failed.message.as_deref().unwrap().contains("eur"));
    }

    #[test]
    fn a_test_skipped_neither_passes_nor_fails() {
        let tests =
            tested("test.skip('later'); pm.test.skip('never', () => { throw new Error('ran'); });");
        assert_eq!(tests.len(), 2);
        assert!(
            tests
                .iter()
                .all(|test| test.skipped && !test.passed && test.message.is_none())
        );
    }

    #[test]
    fn a_test_fails_by_whatever_it_throws() {
        let tests = tested(
            "test('error', () => { throw new TypeError('no'); });
             test('text', () => { throw 'plain'; });
             test('nothing', () => { throw undefined; });
             test('no body');",
        );
        let messages: Vec<_> = tests.iter().map(|test| test.message.as_deref()).collect();
        assert_eq!(
            messages,
            [Some("no"), Some("plain"), Some("undefined"), None]
        );
        assert!(tests[0].expected.is_none() && tests[0].actual.is_none());
        assert!(tests[3].passed);
    }

    /// One that answers later is waited for, by its promise or the callback it takes.
    #[test]
    fn a_test_that_answers_later_is_waited_for() {
        let tests = tested(
            "test('promise', async () => { await new Promise((r) => setTimeout(r, 5)); expect(1).toBe(2); });
             test('callback', (done) => setTimeout(done, 5));
             test('passes', async () => {});",
        );
        let passed: Vec<bool> = tests.iter().map(|test| test.passed).collect();
        assert_eq!(passed, [false, true, true]);
        assert_eq!(tests[0].actual.as_deref(), Some("1"));
    }

    #[test]
    fn the_older_tests_object_is_one_test_an_entry() {
        let tests = tested("tests['holds'] = responseCode.code === 402; tests['fails'] = 0;");
        let read: Vec<_> = tests
            .iter()
            .map(|test| (test.name.as_str(), test.passed, test.message.as_deref()))
            .collect();
        assert_eq!(
            read,
            [("holds", true, None), ("fails", false, Some("false"))]
        );
    }

    /// As the prelude writes a value: a text quoted, the rest as JSON, a long one cut.
    #[test]
    fn a_value_compared_is_shown_as_it_reads() {
        let tests = tested(
            "for (const value of ['a', undefined, null, NaN, 12n, Symbol('s'), () => 1, function named() {}, new RangeError('r'), { a: [1] }, 'x'.repeat(10)])
               test('t', () => expect(value).toBe('never'));
             const loop = {}; loop.self = loop;
             test('loop', () => { const e = new Error('m'); e.actual = loop; throw e; });
             test('long', () => { const e = new Error('m'); e.actual = [...'x'.repeat(3000)]; throw e; });",
        );
        let shown: Vec<_> = tests
            .iter()
            .take(12)
            .map(|test| test.actual.as_deref().unwrap())
            .collect();
        assert_eq!(
            shown,
            [
                "\"a\"",
                "undefined",
                "null",
                "NaN",
                "12n",
                "Symbol(s)",
                "[Function value]",
                "[Function named]",
                "RangeError: r",
                "{\"a\":[1]}",
                "\"xxxxxxxxxx\"",
                "[object Object]"
            ]
            .map(|shown| if shown == "[Function value]" {
                "[Function]"
            } else {
                shown
            })
        );
        let long = tests[12].actual.as_deref().unwrap();
        assert!(
            long.ends_with('…') && long.chars().count() == 2001,
            "{}",
            long.len()
        );
    }

    #[test]
    fn the_jest_words_hold_and_fail_as_jest_s_do() {
        judge(&[
            ("expect(1).toBe(1)", true),
            ("expect(NaN).toBe(NaN)", true),
            ("expect({}).toBe({})", false),
            (
                "expect({ a: { b: [1, 2] } }).toEqual({ a: { b: [1, 2] } })",
                true,
            ),
            ("expect({ a: 1 }).toEqual({ a: 2 })", false),
            ("expect([1]).toStrictEqual([1])", true),
            ("expect([1]).toStrictEqual([2])", false),
            ("expect('DevNotes').toContain('Notes')", true),
            ("expect([1, 2]).toContain(2)", true),
            ("expect([{ a: 1 }]).toContain({ a: 1 })", false),
            ("expect(null).toContain(1)", false),
            ("expect([{ a: 1 }]).toContainEqual({ a: 1 })", true),
            ("expect([{ a: 1 }]).toContainEqual({ a: 2 })", false),
            ("expect('DevNotes').toMatch(/notes/i)", true),
            ("expect('DevNotes').toMatch('notes')", false),
            (
                "expect({ a: 1, b: { c: 2, d: 3 } }).toMatchObject({ b: { c: 2 } })",
                true,
            ),
            ("expect({ a: [1, 2] }).toMatchObject({ a: [1] })", false),
            ("expect({ a: 1 }).toMatchObject({ b: undefined })", false),
            ("expect('a').toMatchObject({ a: 1 })", false),
            ("expect(1).toMatchObject(1)", true),
            ("expect(1).toBeLessThan(2)", true),
            ("expect(2).toBeLessThan(2)", false),
            ("expect(2).toBeLessThanOrEqual(2)", true),
            ("expect(2).toBeGreaterThan(2)", false),
            ("expect(2).toBeGreaterThanOrEqual(2)", true),
            ("expect(0.1 + 0.2).toBeCloseTo(0.3)", true),
            ("expect(0.31).toBeCloseTo(0.3)", false),
            ("expect(0.31).toBeCloseTo(0.3, 1)", true),
            (
                "expect(res.headers).toHaveProperty('content-type', 'application/json')",
                true,
            ),
            ("expect(res.json()).toHaveProperty('items[0].id', 7)", true),
            (
                "expect(res.json()).toHaveProperty(['items', 0, 'id'])",
                true,
            ),
            ("expect(res.json()).toHaveProperty('items[1].id')", false),
            (
                "expect(res.json()).toHaveProperty('currency', 'eur')",
                false,
            ),
            ("expect(null).toHaveProperty('a')", false),
            ("expect([1, 2, 3]).toHaveLength(3)", true),
            ("expect('abc').toHaveLength(2)", false),
            ("expect(null).toHaveLength(0)", false),
            ("expect('a').toBeTruthy()", true),
            ("expect(0).toBeTruthy()", false),
            ("expect(0).toBeFalsy()", true),
            ("expect(null).toBeNull()", true),
            ("expect(undefined).toBeNull()", false),
            ("expect(undefined).toBeUndefined()", true),
            ("expect(null).toBeDefined()", true),
            ("expect(null).not.toBeDefined()", false),
            ("expect(NaN).toBeNaN()", true),
            ("expect('NaN').toBeNaN()", false),
            ("expect(new TypeError('x')).toBeInstanceOf(Error)", true),
            ("expect({}).toBeInstanceOf(Error)", false),
            (
                "expect(() => { throw new TypeError('no'); }).toThrow()",
                true,
            ),
            (
                "expect(() => { throw new TypeError('no'); }).toThrow(TypeError)",
                true,
            ),
            (
                "expect(() => { throw new TypeError('no'); }).toThrow(RangeError)",
                false,
            ),
            (
                "expect(() => { throw new TypeError('no way'); }).toThrow('way')",
                true,
            ),
            (
                "expect(() => { throw new TypeError('no way'); }).toThrow(/^way/)",
                false,
            ),
            ("expect(() => { throw 'plain'; }).toThrow('plain')", true),
            ("expect(() => {}).toThrow()", false),
            ("expect(() => {}).not.toThrow()", true),
            ("expect(1).not.toBe(1)", false),
            ("expect(1, 'said').to.equal(1)", true),
        ]);
    }

    #[test]
    fn postman_s_response_assertions_hold_and_fail_as_postman_s_do() {
        judge(&[
            ("pm.response.to.have.status(402)", true),
            ("pm.response.to.have.status(200)", false),
            ("pm.response.to.have.status('Payment Required')", true),
            ("pm.response.to.not.have.status(200)", true),
            ("pm.response.not.to.have.status(402)", false),
            ("pm.response.to.be.clientError", true),
            ("pm.response.to.be.error", true),
            ("pm.response.to.be.success", false),
            ("pm.response.to.be.info", false),
            ("pm.response.to.be.redirection", false),
            ("pm.response.to.be.serverError", false),
            ("pm.response.to.be.ok", false),
            ("pm.response.to.be.accepted", false),
            ("pm.response.to.be.badRequest", false),
            ("pm.response.to.be.unauthorized", false),
            ("pm.response.to.be.forbidden", false),
            ("pm.response.to.be.notFound", false),
            ("pm.response.to.not.be.rateLimited", true),
            ("pm.response.to.have.header('content-type')", true),
            (
                "pm.response.to.have.header('Content-Type', 'application/json')",
                true,
            ),
            (
                "pm.response.to.have.header('Content-Type', 'text/html')",
                false,
            ),
            ("pm.response.to.have.header('X-Gone')", false),
            ("pm.response.to.have.body()", true),
            ("pm.response.to.have.body(responseBody)", true),
            ("pm.response.to.have.body('other')", false),
            ("pm.response.to.have.body(/usd/)", true),
            (
                "pm.response.to.have.body({ currency: 'usd', items: [{ id: 7 }] })",
                true,
            ),
            ("pm.response.to.have.body({ currency: 'eur' })", false),
            ("pm.response.to.have.jsonBody()", true),
            ("pm.response.to.have.jsonBody('items[0].id')", true),
            ("pm.response.to.have.jsonBody('items[0].id', 7)", true),
            ("pm.response.to.have.jsonBody('items[0].id', 8)", false),
            ("pm.response.to.have.jsonBody('gone')", false),
            (
                "pm.response.to.have.jsonBody({ currency: 'usd', items: [{ id: 7 }] })",
                true,
            ),
            ("pm.response.to.be.json", true),
            ("pm.response.to.be.withBody", true),
            ("pm.expect(pm.response).to.have.responseTime(203)", true),
            ("pm.expect(pm.response).to.have.responseTime(202)", false),
            // Chai's own words stay chai's for anything but a response.
            ("pm.expect(1).to.be.ok", true),
            ("pm.expect(0).to.be.ok", false),
        ]);
    }

    #[test]
    fn an_answer_of_200_is_ok_and_one_that_is_empty_has_no_body() {
        hosted(|| {
            let mut job = after(
                "test('ok', () => pm.response.to.be.ok);
                 test('success', () => pm.response.to.be.success);
                 test('body', () => pm.response.to.have.body());
                 test('withBody', () => pm.response.to.be.withBody);
                 test('json', () => pm.response.to.be.json);
                 test('jsonBody', () => pm.response.to.have.jsonBody());",
            );
            let response = job.response.as_mut().unwrap();
            (response.code, response.body) = (200, String::new());
            let passed: Vec<bool> = run(&job).tests.iter().map(|test| test.passed).collect();
            assert_eq!(passed, [true, true, false, false, false, false]);
        });
    }

    // ── How a script stops ──

    #[test]
    fn an_error_names_its_script_and_line_and_stops_the_phase() {
        hosted(|| {
            let mut job =
                before("env.set('first', 1);\nconst b = 2;\ntokn.read();\nenv.set('never', 1);");
            job.scripts
                .push(script("collection:before", "env.set('later', 1);"));
            let outcome = run(&job);
            let failure = outcome.failure.clone().unwrap();
            assert_eq!(
                (failure.kind, failure.script.as_deref(), failure.line),
                (FailureKind::Error, Some("request:before"), Some(3))
            );
            assert!(
                failure.message.starts_with("ReferenceError: "),
                "{}",
                failure.message
            );
            // What it did before it stopped is kept.
            assert_eq!(
                writes(&outcome),
                [(WriteScope::Environment, "first", Some("1"), false)]
            );
        });
    }

    #[test]
    fn an_error_of_a_later_script_names_that_one() {
        hosted(|| {
            let mut job = before("const a = 1;");
            job.scripts
                .push(script("collection:before", "\nthrow new Error('x');"));
            let failure = run(&job).failure.unwrap();
            assert_eq!(
                (failure.script.as_deref(), failure.line),
                (Some("collection:before"), Some(2))
            );
        });
    }

    #[test]
    fn a_script_stops_by_whatever_it_throws() {
        hosted(|| {
            for (source, message) in [
                ("throw 'plain';", "plain"),
                ("throw null;", "null"),
                ("throw { message: 'object' };", "Error: object"),
                (
                    "await Promise.reject(new TypeError('late'));",
                    "TypeError: late",
                ),
                (
                    "test('t', () => {}); throw new RangeError('after');",
                    "RangeError: after",
                ),
            ] {
                let failure = failure(source);
                assert_eq!(
                    (failure.kind, failure.message.as_str()),
                    (FailureKind::Error, message),
                    "{source}"
                );
                assert_eq!(failure.script.as_deref(), Some("request:before"));
            }
        });
    }

    #[test]
    fn a_script_that_does_not_read_is_a_syntax_failure_on_its_line_and_nothing_runs() {
        hosted(|| {
            let mut job = before("env.set('ran', 1);");
            job.scripts
                .push(script("folder:before", "const ok = 1;\nif (ok {\n}"));
            let outcome = run(&job);
            let failure = outcome.failure.unwrap();
            assert_eq!(
                (failure.kind, failure.script.as_deref(), failure.line),
                (FailureKind::Syntax, Some("folder:before"), Some(2))
            );
            assert!(
                !failure.message.is_empty() && !failure.message.starts_with("SyntaxError"),
                "{}",
                failure.message
            );
            assert!(outcome.writes.is_empty());
        });
    }

    #[test]
    fn an_endless_loop_ends_at_the_deadline_and_the_engine_still_runs() {
        hosted(|| {
            let (engine, _) = engine();
            let started = Instant::now();
            let outcome = engine.run(&before("while (true) {}"), Duration::from_millis(300));
            assert_eq!(outcome.failure.unwrap().kind, FailureKind::Timeout);
            assert!(started.elapsed() < Duration::from_secs(3));

            assert_eq!(engine.run(&before(""), SECONDS).failure, None);
        });
    }

    #[test]
    fn a_wait_past_the_deadline_ends_there() {
        hosted(|| {
            let started = Instant::now();
            let late = before("await new Promise((done) => setTimeout(done, 60000));");
            let outcome = engine().0.run(&late, Duration::from_millis(200));
            assert_eq!(outcome.failure.unwrap().kind, FailureKind::Timeout);
            assert!(started.elapsed() < Duration::from_secs(3));
        });
    }

    #[test]
    fn a_script_that_takes_all_memory_ends_as_a_memory_failure() {
        hosted(|| {
            let failure =
                failure("const kept = []; while (true) kept.push(new Array(1e6).fill(1));");
            assert_eq!(failure.kind, FailureKind::Memory);
        });
    }

    #[test]
    fn a_wait_nothing_ends_is_said_rather_than_waited_for() {
        hosted(|| {
            let failure = failure("await new Promise(() => {});");
            assert_eq!(failure.kind, FailureKind::Timeout);
            assert!(
                failure.message.contains("nothing settles"),
                "{}",
                failure.message
            );
        });
    }

    /// Private: the stack a failure is read from is the engine's, whatever its shape.
    #[test]
    fn a_stack_names_the_script_and_the_line() {
        for (stack, place) in [
            ("    at f (script-2:12:5)\n", Some((2, 12))),
            (
                "    at prelude:40\n    at <eval> (script-0:3)\n",
                Some((0, 3)),
            ),
            ("    at script-x:1\n    at script-1:7\n", Some((1, 7))),
            ("    at script-4\n", None),
            ("    at prelude:40\n", None),
            ("", None),
        ] {
            assert_eq!(place_in(stack), place, "{stack}");
        }
    }

    // ── What a script has around it ──

    /// A script is over when what it scheduled has run, by deadline.
    #[test]
    fn timers_run_before_the_phase_ends_and_in_their_order() {
        hosted(|| {
            let outcome = run(&before(
                "const order = [];
                 setTimeout(() => { order.push('late'); env.set('order', order.join(',')); }, 40);
                 setTimeout((word) => order.push(word), 10, 'soon');
                 const id = setInterval(() => { order.push('tick'); clearInterval(id); }, 5);
                 clearTimeout(setTimeout(() => order.push('cleared'), 1));
                 setImmediate(() => order.push('now'));
                 process.nextTick(() => order.push('tick0'));
                 const busy = Date.now() + 20;
                 while (Date.now() < busy) {}
                 await new Promise((resolve) => setTimeout(resolve, 1));",
            ));
            assert_eq!(outcome.failure, None);
            assert_eq!(
                outcome.writes[0].value.as_deref(),
                Some("tick0,now,tick,soon,late")
            );
        });
    }

    #[test]
    fn a_timer_that_throws_or_is_given_no_function_stops_the_script() {
        hosted(|| {
            assert_eq!(
                failure("setTimeout(() => { throw new Error('late'); }, 1);").message,
                "Error: late"
            );
            assert_eq!(
                failure("setTimeout('code', 1);").message,
                "TypeError: The callback must be a function"
            );
        });
    }

    #[test]
    fn there_is_no_file_system_no_process_and_no_module_beyond_the_list() {
        hosted(|| {
            let outcome = run(&before(
                "for (const name of ['fs', 'child_process', 'net', 'os', 'http', 'node:fs']) {
                   try { require(name); throw new Error(name + ' was found'); }
                   catch (error) { if (error.code !== 'MODULE_NOT_FOUND') throw error; }
                 }
                 if (typeof std !== 'undefined' || typeof os !== 'undefined') throw new Error('quickjs-libc');
                 if (typeof __native !== 'undefined') throw new Error('native');
                 if (Object.keys(process.env).length !== 0) throw new Error('env');",
            ));
            assert_eq!(outcome.failure, None);
        });
    }

    #[test]
    fn every_library_a_postman_script_requires_loads_and_works() {
        hold(
            before,
            &[
                (
                    "[require('lodash').chunk([1, 2, 3], 2).length, _.chunk([1, 2, 3], 2).length]",
                    "[2,2]",
                ),
                (
                    "[require('moment')('2026-10-19').format('DD/MM/YYYY'), typeof moment]",
                    r#"["19/10/2026","function"]"#,
                ),
                (
                    "require('chai').expect(1).to.equal(1) !== undefined",
                    "true",
                ),
                (
                    "CryptoJS.SHA256('abc').toString() === require('crypto-js').SHA256('abc').toString()",
                    "true",
                ),
                (
                    "CryptoJS.SHA256('abc').toString()",
                    r#""ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad""#,
                ),
                ("/^[0-9a-f-]{36}$/.test(require('uuid').v4())", "true"),
                (
                    "new (require('ajv'))().validate({ type: 'object', required: ['id'] }, { id: 1 })",
                    "true",
                ),
                (
                    "[tv4.validate({ id: 1 }, { type: 'object' }), tv4.validate(1, { type: 'object' })]",
                    "[true,false]",
                ),
                (
                    "(() => { let read; require('xml2js').parseString('<a><b>1</b></a>', { async: false }, (error, result) => { read = result; }); return read; })()",
                    r#"{"a":{"b":["1"]}}"#,
                ),
                (
                    "[require('cheerio').load('<p class=\"x\">Bonjour</p>')('.x').text(), typeof cheerio.load]",
                    r#"["Bonjour","function"]"#,
                ),
                (
                    "require('csv-parse/lib/sync')('a,b\\n1,2', { columns: true })",
                    r#"[{"a":"1","b":"2"}]"#,
                ),
                (
                    "require('csv-parse/sync').parse('a,b\\n1,2')",
                    r#"[["a","b"],["1","2"]]"#,
                ),
                (
                    "[Buffer.from('DevNotes').toString('base64'), require('node:buffer').Buffer === Buffer]",
                    r#"["RGV2Tm90ZXM=",true]"#,
                ),
                (
                    "(() => { const events = new (require('events'))(); let heard = 0; events.on('x', (n) => { heard = n; }); events.emit('x', 3); return heard; })()",
                    "3",
                ),
                (
                    "[require('path').join('/a', 'b', '../c'), require('path-browserify') === require('path/')]",
                    r#"["/a/c",true]"#,
                ),
                (
                    "require('querystring').stringify({ a: 1, b: 'x y' })",
                    r#""a=1&b=x%20y""#,
                ),
                (
                    "require('url').parse('https://example.com:8080/p?q=1').port",
                    r#""8080""#,
                ),
                ("require('util').format('%s=%d', 'a', 1)", r#""a=1""#),
                (
                    "require('assert').deepStrictEqual({ a: [1] }, { a: [1] })",
                    "undefined",
                ),
                (
                    "require('punycode').toASCII('mañana.com')",
                    r#""xn--maana-pta.com""#,
                ),
                (
                    "new (require('string_decoder').StringDecoder)('utf8').write(Buffer.from('é'))",
                    r#""é""#,
                ),
                (
                    "[typeof require('stream').Readable, typeof require('timers').setTimeout]",
                    r#"["function","function"]"#,
                ),
                (
                    "[require('atob')('YQ=='), require('btoa')('a')]",
                    r#"["a","YQ=="]"#,
                ),
            ],
        );
    }

    /// lodash reads `_` while it loads, and was given itself half made (#1769).
    #[test]
    fn a_library_s_global_is_what_its_require_answers() {
        hosted(|| {
            for (global, library) in [
                ("_", "lodash"),
                ("CryptoJS", "crypto-js"),
                ("tv4", "tv4"),
                ("cheerio", "cheerio"),
                ("moment", "moment"),
            ] {
                for same in [
                    format!("require('{library}') === {global}"),
                    format!("{global} === require('{library}')"),
                ] {
                    let outcome = run(&before(&format!(
                        "if (!({same})) throw new Error('not the same');"
                    )));
                    assert_eq!(outcome.failure, None, "{same}");
                }
            }
        });
    }

    #[test]
    fn text_and_bytes_are_read_and_written() {
        hold(
            before,
            &[
                (
                    "[btoa('é'), atob(btoa('é')), btoa(''), btoa('ab'), btoa('abc')]",
                    r#"["6Q==","é","","YWI=","YWJj"]"#,
                ),
                (
                    "(() => { try { require('btoa')('€'); } catch (error) { return error.message; } })()",
                    r#""btoa: the string holds a character outside Latin-1""#,
                ),
                (
                    "(() => { try { require('atob')('*'); } catch (error) { return error.message; } })()",
                    r#""atob: the string is not Base64""#,
                ),
                (
                    "[[...new TextEncoder().encode('é')], new TextDecoder().decode(new Uint8Array([195, 169])), new TextDecoder().decode(new Uint8Array([195, 169]).buffer), new TextDecoder().decode()]",
                    r#"[[195,169],"é","é",""]"#,
                ),
                (
                    "[new TextEncoder().encoding, new TextDecoder().encoding, new TextEncoder().encode().length]",
                    r#"["utf-8","utf-8",0]"#,
                ),
                (
                    "[crypto.getRandomValues(new Uint8Array(4)).length, crypto.getRandomValues(new Uint16Array(64)).some((value) => value !== 0)]",
                    "[4,true]",
                ),
                (
                    "(() => { try { crypto.getRandomValues([]); } catch (error) { return error.message; } })()",
                    r#""Expected a typed array""#,
                ),
            ],
        );
    }

    #[test]
    fn a_script_knows_where_it_runs() {
        hold(
            before,
            &[
                (
                    "pm.info",
                    r#"{"eventName":"prerequest","iteration":2,"iterationCount":5,"requestName":"Pay","requestId":"r1"}"#,
                ),
                ("[iteration, pm.execution.location]", r#"[2,["Pay"]]"#),
            ],
        );
        hold(after, &[("pm.info.eventName", r#""test""#)]);
    }

    /// Postman's own services, none of which is here: they answer rather than break a script.
    #[test]
    fn what_postman_has_and_this_has_not_is_said_or_answers_nothing() {
        hosted(|| {
            let (engine, seen) = engine();
            let outcome = engine.run(
                &before(
                    "pm.visualizer.set('<p>'); pm.visualizer.clear();
                     env.set('vault', String(await pm.vault.get('a'))); await pm.vault.set('a', 1); await pm.vault.unset('a');
                     try { pm.require('@team/a'); } catch (error) { env.set('require', error.message); }",
                ),
                SECONDS,
            );
            assert_eq!(outcome.failure, None);
            assert_eq!(outcome.writes[0].value.as_deref(), Some("undefined"));
            assert!(
                outcome.writes[1]
                    .value
                    .as_deref()
                    .unwrap()
                    .contains("not available here")
            );
            assert!(seen.borrow().logs[0].text.contains("not supported"));
        });
    }

    #[test]
    fn console_lines_reach_the_host_with_their_level_and_their_script() {
        use crate::http::scripts::model::LogLevel;
        hosted(|| {
            let (engine, seen) = engine();
            engine.run(
                &before(
                    "console.log('signé', { a: 1 }, 2); console.error(new TypeError('x')); console.info(undefined);
                     console.debug(null); console.warn('w'); console.trace('t'); console.dir([1]); console.table({ a: 1 });
                     console.assert(true, 'held'); console.assert(false, 'not held');
                     console.time('a'); console.timeEnd('a'); console.group('g'); console.groupEnd(); console.clear();",
                ),
                SECONDS,
            );
            let said: Vec<_> = seen
                .borrow()
                .logs
                .iter()
                .map(|log| (log.level, log.text.clone()))
                .collect();
            let expected = [
                (LogLevel::Log, "signé {\"a\":1} 2"),
                (LogLevel::Error, "TypeError: x"),
                (LogLevel::Info, "undefined"),
                (LogLevel::Debug, "null"),
                (LogLevel::Warn, "w"),
                (LogLevel::Debug, "t"),
                (LogLevel::Log, "[1]"),
                (LogLevel::Log, "{\"a\":1}"),
                (LogLevel::Error, "Assertion failed not held"),
            ];
            assert_eq!(
                said,
                expected.map(|(level, text)| (level, text.to_string()))
            );
            assert!(
                seen.borrow()
                    .logs
                    .iter()
                    .all(|log| log.script.as_deref() == Some("request:before"))
            );
        });
    }

    // ── What a script asks ──

    #[test]
    fn send_request_goes_to_the_host_and_answers_by_callback_or_promise() {
        hosted(|| {
            let (engine, seen) = engine();
            let outcome = engine.run(
                &before(
                    "pm.sendRequest('https://example.com/a', (error, response) => {
                       if (error) throw error;
                       env.set('callback', response.json().url);
                     });
                     const second = await pm.sendRequest({
                       url: 'https://example.com/b', method: 'POST',
                       header: { 'Content-Type': 'application/json' },
                       body: { mode: 'raw', raw: '{}' },
                     });
                     env.set('promise', second.code);",
                ),
                SECONDS,
            );
            assert_eq!(outcome.failure, None);
            let values: Vec<_> = outcome
                .writes
                .iter()
                .map(|write| write.value.as_deref())
                .collect();
            assert_eq!(values, [Some("https://example.com/a"), Some("200")]);
            let calls = &seen.borrow().calls;
            assert_eq!(
                (calls[0].1["method"].as_str(), calls[0].1["script"].as_str()),
                (Some("GET"), Some("request:before"))
            );
            assert_eq!(calls[1].1["headers"][0]["key"], "Content-Type");
            assert_eq!(calls[1].1["body"]["raw"], "{}");
        });
    }

    #[test]
    fn a_send_refused_is_an_error_with_its_code_by_callback_or_promise() {
        hosted(|| {
            let outcome = run(&before(
                "const asked = { url: 'https://example.com/c', method: 'DELETE' };
                 pm.sendRequest(asked, (error, response) => env.set('callback', error.code + ' ' + response));
                 try { await pm.sendRequest(asked); } catch (error) { env.set('promise', error.message); }",
            ));
            let values: Vec<_> = outcome
                .writes
                .iter()
                .map(|write| write.value.as_deref())
                .collect();
            assert_eq!(
                values,
                [Some("httpScriptProtected undefined"), Some("refused")]
            );
        });
    }

    #[test]
    fn a_jar_s_calls_name_their_url_and_their_cookie() {
        hosted(|| {
            let (engine, seen) = engine();
            engine.run(
                &before(
                    "const jar = pm.cookies.jar();
                     jar.get('https://a.test', 'one', () => {});
                     jar.getAll('https://a.test', { any: 1 }, () => {});
                     jar.set('https://a.test', 'two', 2);
                     jar.set('https://a.test', { name: 'three', value: { a: 1 }, httpOnly: true, path: '/p' }, () => {});
                     jar.unset('https://a.test', 'four');
                     jar.clear('https://a.test');",
                ),
                SECONDS,
            );
            let calls = &seen.borrow().calls;
            let kinds: Vec<_> = calls.iter().map(|(kind, _)| kind.as_str()).collect();
            assert_eq!(
                kinds,
                [
                    "jarGet", "jarAll", "jarSet", "jarSet", "jarUnset", "jarClear"
                ]
            );
            assert!(
                calls
                    .iter()
                    .all(|(_, payload)| payload["url"] == "https://a.test")
            );
            assert_eq!(calls[2].1["cookie"], json!({ "name": "two", "value": "2" }));
            assert_eq!(
                calls[3].1["cookie"],
                json!({ "name": "three", "value": "{\"a\":1}", "httpOnly": true, "path": "/p" })
            );
            assert_eq!(calls[4].1["name"], "four");
        });
    }

    #[test]
    fn a_script_can_skip_the_request_before_it_leaves_alone() {
        hosted(|| {
            assert!(run(&before("pm.execution.skipRequest();")).skip);
            assert!(!run(&before("")).skip);
            let failure = run(&after("pm.execution.skipRequest();")).failure.unwrap();
            assert!(
                failure.message.contains("only before the request is sent"),
                "{}",
                failure.message
            );
        });
    }

    #[test]
    fn a_script_names_the_next_request_or_none_to_end_the_run() {
        hosted(|| {
            let next = |source: &str| {
                let next = run(&after(source)).next;
                (next.set, next.name)
            };
            assert_eq!(next(""), (false, None));
            assert_eq!(
                next("pm.execution.setNextRequest('Reçu');"),
                (true, Some("Reçu".to_string()))
            );
            assert_eq!(next("pm.execution.setNextRequest(null);"), (true, None));
        });
    }

    /// A phase starts afresh: what one left to Rust is not left again by the next.
    #[test]
    fn a_phase_leaves_only_what_it_did() {
        hosted(|| {
            let (engine, _) = engine();
            engine.run(&before("env.set('a', 1); test('t', () => {}); pm.execution.skipRequest(); pm.execution.setNextRequest('x');"), SECONDS);
            let outcome = engine.run(&before(""), SECONDS);
            assert!(
                outcome.writes.is_empty()
                    && outcome.tests.is_empty()
                    && !outcome.skip
                    && !outcome.next.set
            );
        });
    }

    /// As Postman's: a name assigned without being declared is a variable of the script.
    #[test]
    fn a_script_runs_in_sloppy_mode() {
        let outcome = run(&before("undeclared = 3; console.log(String(undeclared));"));

        assert!(outcome.failure.is_none(), "{:?}", outcome.failure);
    }
}
