//! What the interface's tests share: a harness that draws with the application's fonts.

use egui_kittest::HarnessBuilder;

use crate::theme::fonts;

pub(crate) fn harness<State>() -> HarnessBuilder<State> {
    HarnessBuilder::default().with_context_setup(|ctx| ctx.set_fonts(fonts::definitions()))
}

/// One frame of `ctx` at `time`, outside a harness.
pub(crate) fn frame(ctx: &egui::Context, time: f64, draw: impl FnMut(&mut egui::Ui)) {
    let input = egui::RawInput { time: Some(time), ..Default::default() };
    let mut output = ctx.run_ui(input, draw);
    // Nothing renders here: the textures are not uploaded anywhere.
    output.textures_delta.clear();
}

/// Until the core has nothing left to do and the window has drawn everything it answered: a
/// condition, never a number of frames. Every answer is in before the window draws; drawing may
/// ask the core again, and then the two go round once more. Drawn with nothing launched, all is
/// on screen — and a window still repainting then repaints forever, which fails.
pub(crate) fn settle<State>(
    harness: &mut egui_kittest::Harness<'_, State>,
    backend: impl Fn(&State) -> &crate::backend::Backend,
) {
    loop {
        backend(harness.state()).settle();
        let launched = backend(harness.state()).launched();
        let drawn = harness.try_run();
        if backend(harness.state()).launched() == launched {
            // A thread of its own, as the colouring's, answers when it can: frames more, not forever.
            if let Err(error) = drawn
                && error.steps_to_settle.is_none()
            {
                panic!("the window keeps repainting with nothing left to do: {error}");
            }
            return;
        }
    }
}

/// A real core over an empty profile, its events kept. The directory goes with the guard.
pub(crate) fn backend() -> (crate::backend::Backend, tempfile::TempDir) {
    let profile = tempfile::tempdir().unwrap();
    let backend = backend_on(profile.path());
    (backend, profile)
}

/// A real core over `profile`, as a later launch finds it.
pub(crate) fn backend_on(profile: &std::path::Path) -> crate::backend::Backend {
    let paths = engine::Paths { profile: profile.to_path_buf() };
    crate::backend::Backend::start(
        paths,
        std::sync::Arc::new(engine::RecordingSink::default()),
        crate::inputs::Waker::default(),
    )
    .unwrap()
}

/// A test value, never anyone's phrase.
pub(crate) const PASSPHRASE: &str = "correct horse battery staple";

/// A real library, created and open, through the same calls the gate makes.
pub(crate) fn unlocked() -> (crate::backend::Backend, tempfile::TempDir) {
    let (backend, profile) = backend();
    let mut created = crate::api::vault::create(&backend, zeroize::Zeroizing::new(PASSPHRASE.to_string()));
    backend.settle();
    created.poll().unwrap().unwrap();
    (backend, profile)
}

/// A snippet titled `title` in `space_id`, as the core takes it.
pub(crate) fn snippet(space_id: String, title: String) -> engine::notes::model::NoteDraft {
    use engine::notes::model::{NoteDraft, NoteLifecycle};
    NoteDraft {
        space_id,
        folder_id: None,
        title,
        language: engine::notes::language::Language::Sql,
        content: "SELECT 1;".to_string(),
        source: String::new(),
        tags: Vec::new(),
        pinned: false,
        lifecycle: NoteLifecycle::Permanent,
        kind: engine::notes::kind::NoteKind::Snippet,
        priority: engine::notes::priority::Priority::None,
        items: Vec::new(),
    }
}

/// A snippet titled `title` in the library's first space, made if there is none, written through the core.
pub(crate) fn note(backend: &crate::backend::Backend, title: &str) -> engine::notes::model::DisplayNote {
    let title = title.to_string();
    let mut created = backend.db(move |engine| {
        let space = match engine::spaces::list_spaces(engine)?.into_iter().next() {
            Some(space) => space,
            None => engine::spaces::create_space(
                engine,
                &engine::spaces::model::SpaceDraft { name: "Home".to_string() },
            )?,
        };
        engine::notes::create_note(engine, snippet(space.id, title))
    });
    backend.settle();
    created.poll().unwrap().unwrap()
}

/// Every text the last frame painted, one entry a galley.
pub(crate) fn painted<State>(harness: &egui_kittest::Harness<'_, State>) -> Vec<String> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

/// `count` snippets in a space of their own, in one transaction: a corpus, quickly.
pub(crate) fn corpus(backend: &crate::backend::Backend, count: usize) {
    let notes = (0..count)
        .map(|index| engine::notes::model::SampleNote {
            folder: None,
            draft: snippet(String::new(), format!("note {index}")),
        })
        .collect();
    let mut seeded = backend
        .db(move |engine| engine::notes::seed_samples(engine, "Corpus".to_string(), &Vec::new(), notes));
    backend.settle();
    seeded.poll().unwrap().unwrap();
}

/// A real library, created then closed: what a later launch finds on the profile.
pub(crate) fn locked() -> tempfile::TempDir {
    let (backend, profile) = unlocked();
    close_library(&backend);
    profile
}

/// Closes the open library on the db queue, as a process that ends leaves it. ⚠️ Dropping the
/// backend is not enough: the index it began filling may still hold the core on another thread,
/// and the file with it — a second core on the profile then finds `database is locked`.
pub(crate) fn close_library(backend: &crate::backend::Backend) {
    let open = engine::libraries::list_libraries(backend.engine())
        .open
        .expect("a library is open");
    let mut closed = backend.db(move |engine| engine::libraries::open_library(engine, &open));
    backend.settle();
    closed.poll().unwrap().unwrap();
}

/// The ports whose server a `/slow` send has reached.
static SLOW_ARRIVED: std::sync::Mutex<Vec<u16>> = std::sync::Mutex::new(Vec::new());

/// Whether a `/slow` send has reached the server on `port`: until then, a cancel has nothing to
/// cancel.
pub(crate) fn slow_arrived(port: u16) -> bool {
    SLOW_ARRIVED.lock().unwrap().contains(&port)
}

/// A server on this machine for the sends of a test: `/json` answers a small JSON, `/slow` the
/// same after five seconds, `/empty` no body, anything else a 404. Each connection is answered once, then closed.
pub(crate) fn serve() -> u16 {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a local port is free");
    let port = listener.local_addr().expect("the port is known").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut byte = [0_u8; 1];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head);
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                // A body sent is read whole: closing over it unread resets the connection.
                let length = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())?
                    })
                    .unwrap_or(0);
                let mut sent = vec![0_u8; length];
                let _ = stream.read_exact(&mut sent);
                if path.starts_with("/slow") {
                    SLOW_ARRIVED.lock().unwrap().push(port);
                    std::thread::sleep(std::time::Duration::from_secs(5));
                }
                let (status, body) = if path.starts_with("/big") {
                    // A megabyte of JSON, laid out on one line: the budget's answer.
                    let rows: Vec<String> = (0..14_000)
                        .map(|at| format!(r#"{{"id":{at},"name":"row {at}","tags":["a","b"],"on":true}}"#))
                        .collect();
                    ("200 OK", format!("[{}]", rows.join(",")))
                } else if path.starts_with("/json") || path.starts_with("/slow") || path.starts_with("/image")
                {
                    ("200 OK", r#"{"name":"Ada","languages":["fr","en"],"admin":true}"#.to_owned())
                } else {
                    ("404 Not Found", "missing".to_owned())
                };
                if path.starts_with("/empty") {
                    let answer = "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\
                                  Content-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(answer.as_bytes());
                    return;
                }
                if path.starts_with("/redirect") {
                    let answer = "HTTP/1.1 302 Found\r\nLocation: /json\r\n\
                                  Content-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = stream.write_all(answer.as_bytes());
                    return;
                }
                let (kind, body) = if path.starts_with("/image") {
                    ("image/png", picture())
                } else {
                    ("application/json", body.into_bytes())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\n\
                     Set-Cookie: session=abc; Path=/\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            });
        }
    });
    port
}

/// A line our crates logged.
#[derive(Clone)]
pub(crate) struct Line {
    pub(crate) thread: std::thread::ThreadId,
    pub(crate) level: log::Level,
    pub(crate) target: String,
    pub(crate) text: String,
}

/// The one logger of the crate's tests, set by the first that listens: tests run side by side, so
/// a test reads its own thread's lines, or looks for what it alone could have written.
pub(crate) struct Heard(std::sync::Mutex<Vec<Line>>);

static HEARD: Heard = Heard(std::sync::Mutex::new(Vec::new()));

/// The crates of the workspace this one runs, whose lines are heard.
const OURS: [&str; 8] = ["ui", "engine", "platform", "text", "richtext", "drawing", "i18n", "brand"];

impl log::Log for Heard {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        let target = metadata.target();
        OURS.iter()
            .any(|ours| target == *ours || target.starts_with(&format!("{ours}::")))
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            self.0.lock().unwrap().push(Line {
                thread: std::thread::current().id(),
                level: record.level(),
                target: record.target().to_owned(),
                text: record.args().to_string(),
            });
        }
    }

    fn flush(&self) {}
}

impl Heard {
    /// Every line since the first test listened, whatever the thread.
    pub(crate) fn lines(&self) -> Vec<Line> {
        self.0.lock().unwrap().clone()
    }

    /// What `target` was told on this thread, at its level.
    pub(crate) fn here(&self, target: &str) -> Vec<(log::Level, String)> {
        let thread = std::thread::current().id();
        let lines = self.0.lock().unwrap();
        let here = lines.iter().filter(|line| line.thread == thread && line.target == target);
        here.map(|line| (line.level, line.text.clone())).collect()
    }
}

/// Every level of our crates, from now on.
pub(crate) fn listen() -> &'static Heard {
    if log::set_logger(&HEARD).is_ok() {
        log::set_max_level(log::LevelFilter::Trace);
    }
    &HEARD
}

/// A 4 × 4 PNG: what `/image` answers.
fn picture() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba([240, 160, 40, 255]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("a PNG is written");
    bytes.into_inner()
}

mod tests {
    #[test]
    #[should_panic(expected = "lack accessible name")]
    fn the_harness_refuses_a_control_without_a_name() {
        let mut harness = super::harness().build_ui(|ui| {
            ui.add(egui::Button::new(""));
        });
        harness.run();
    }
}
