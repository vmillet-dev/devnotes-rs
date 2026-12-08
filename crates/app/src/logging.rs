//! The log: what each build writes to the terminal and to the file (D35), and what a panic
//! leaves in it.

use std::collections::VecDeque;
use std::io::Write;
use std::panic::PanicHookInfo;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use flexi_logger::writers::{FileLogWriter, LogWriter};
use flexi_logger::{
    Cleanup, Criterion, DeferredNow, Duplicate, FileSpec, LogSpecification, Logger, LoggerHandle, Naming,
};
use log::{Level, LevelFilter, Record};

/// Replaces the levels for one run, in any build, in `flexi_logger`'s syntax
/// (`engine=trace,ui::backend=debug`).
pub(crate) const LEVELS: &str = "DEVNOTES_LOG";

/// Our crates, this binary's own included: every other one stays at `warn`.
const OURS: [&str; 8] =
    [env!("CARGO_CRATE_NAME"), "ui", "engine", "platform", "text", "richtext", "drawing", "i18n"];

/// Two dependencies log an error they also return, which our own line already says: left out, or
/// the log would read each failure twice.
const ECHOES: [&str; 2] = ["cargo_packager_updater", "eframe::native::run"];

/// Which build runs: each has its levels, its terminal and its file (D35).
#[derive(Clone, Copy)]
enum Build {
    Debug,
    Release,
    E2e,
}

impl Build {
    const RUNNING: Self = if cfg!(feature = "e2e") {
        Self::E2e
    } else if cfg!(debug_assertions) {
        Self::Debug
    } else {
        Self::Release
    };

    fn ours(self) -> LevelFilter {
        match self {
            Self::Debug | Self::E2e => LevelFilter::Debug,
            Self::Release => LevelFilter::Info,
        }
    }

    /// The e2e flavour's terminal is a file the driver keeps beside a failed journey, with its
    /// log: errors alone, as before, so that nothing it writes reads twice.
    fn terminal(self) -> Duplicate {
        match self {
            Self::Debug | Self::Release => Duplicate::All,
            Self::E2e => Duplicate::Error,
        }
    }

    /// The file a person sends us holds warnings and errors; the e2e flavour's, kept beside a
    /// failed journey, holds all the levels let through.
    fn file(self) -> LevelFilter {
        match self {
            Self::Debug | Self::Release => LevelFilter::Warn,
            Self::E2e => LevelFilter::Trace,
        }
    }

    /// How many lines below the file's level are kept for the next warning. None in a debug
    /// build: its terminal shows what a person wrote, which must not reach the disk.
    fn kept_before(self) -> usize {
        match self {
            Self::Debug => 0,
            Self::Release | Self::E2e => BEFORE,
        }
    }

    /// Whether what a person wrote is shown whole: in a debug build's terminal alone.
    fn reveals(self) -> bool {
        matches!(self, Self::Debug)
    }
}

/// Kept by `main` until the end: dropping the handle stops the logger. `None` when the
/// directory cannot be written, and the application runs without a log.
pub(crate) fn start(directory: &Path) -> Option<LoggerHandle> {
    start_as(directory, Build::RUNNING)
}

/// Shows what a person wrote whole, in a debug build: the binary's call alone, so that its
/// tests, which start the log too, never do.
pub(crate) fn reveal_in_development() {
    if Build::RUNNING.reveals() {
        engine::sensitive::reveal();
    }
}

fn start_as(directory: &Path, build: Build) -> Option<LoggerHandle> {
    let asked = std::env::var_os(LEVELS).map(|asked| asked.to_str().map(LogSpecification::parse));
    let unreadable = matches!(asked, Some(None | Some(Err(_))));
    let levels = match asked {
        Some(Some(Ok(levels))) => levels,
        _ => levels(build),
    };
    let file = FileSpec::default()
        .directory(directory)
        .basename(brand::SLUG)
        .suppress_timestamp();
    let handle = FileLogWriter::builder(file)
        .append()
        .rotate(Criterion::Size(5_000_000), Naming::Numbers, Cleanup::KeepLogFiles(3))
        .format(verbatim)
        .try_build()
        .and_then(|file| {
            Logger::with(levels.clone())
                .log_to_writer(Box::new(Kept::new(file, build.file(), build.kept_before())))
                .duplicate_to_stderr(build.terminal())
                .format_for_stderr(line)
                .start()
        })
        .inspect_err(|error| eprintln!("{}: no log file: {error}", brand::SLUG))
        .ok()?;
    if unreadable {
        log::warn!("{LEVELS} is no log specification: the levels of the build apply");
    }
    log::debug!("Logging at {levels}");
    Some(handle)
}

fn levels(build: Build) -> LogSpecification {
    let mut levels = LogSpecification::builder();
    levels.default(LevelFilter::Warn);
    for ours in OURS {
        levels.module(ours, build.ours());
    }
    for echo in ECHOES {
        levels.module(echo, LevelFilter::Off);
    }
    levels.build()
}

/// Whether `target` is one of our crates, or a module of one.
fn ours(target: &str) -> bool {
    OURS.iter().any(|ours| {
        target
            .strip_prefix(ours)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
    })
}

/// The lines below what the file keeps, the last ones at most, written before the next warning.
const BEFORE: usize = 200;

/// The file, and the last lines below what it keeps: a warning, an error or a panic is filed after
/// the lines that led to it, under one line that says so, and the next one after those that came
/// since. Our crates' lines alone: a dependency's `debug` may hold a path or a URL.
struct Kept {
    file: FileLogWriter,
    keeps: LevelFilter,
    /// How many lines `before` holds at most.
    room: usize,
    before: Mutex<VecDeque<String>>,
}

impl Kept {
    fn new(file: FileLogWriter, keeps: LevelFilter, room: usize) -> Self {
        Self { file, keeps, room, before: Mutex::new(VecDeque::with_capacity(room)) }
    }

    /// The file's writer writes what it is handed: the lines are formatted as they come.
    fn write_line(&self, now: &mut DeferredNow, text: &str) -> std::io::Result<()> {
        self.file.write(now, &Record::builder().args(format_args!("{text}")).build())
    }
}

impl LogWriter for Kept {
    fn write(&self, now: &mut DeferredNow, record: &Record<'_>) -> std::io::Result<()> {
        let below = record.level() > self.keeps;
        if below && (self.room == 0 || !ours(record.target())) {
            return Ok(());
        }
        let mut text = Vec::new();
        line(&mut text, now, record)?;
        let text = String::from_utf8_lossy(&text).into_owned();
        // Held until written: another thread's lines come before or after these, never between.
        let mut before = self.before.lock().unwrap_or_else(PoisonError::into_inner);
        if below {
            if before.len() == self.room {
                before.pop_front();
            }
            before.push_back(text);
            return Ok(());
        }
        if record.level() <= Level::Warn && !before.is_empty() {
            self.write_line(now, &leading(before.len()))?;
            for kept in before.drain(..) {
                self.write_line(now, &kept)?;
            }
        }
        self.write_line(now, &text)
    }

    fn flush(&self) -> std::io::Result<()> {
        self.file.flush()
    }

    fn shutdown(&self) {
        self.file.shutdown();
    }
}

fn leading(count: usize) -> String {
    if count == 1 {
        "— the line before —".to_owned()
    } else {
        format!("— the {count} lines before —")
    }
}

/// What the file's writer is handed, a line already formatted.
fn verbatim(out: &mut dyn Write, _: &mut DeferredNow, record: &Record<'_>) -> std::io::Result<()> {
    write!(out, "{}", record.args())
}

/// One line, on the terminal and in the file alike.
fn line(out: &mut dyn Write, now: &mut DeferredNow, record: &Record<'_>) -> std::io::Result<()> {
    let thread = std::thread::current();
    let action = ui::current_action().map_or_else(String::new, |number| format!("#{number} "));
    write!(
        out,
        "{} {:<5} [{}] {}: {action}{}",
        now.format("%Y-%m-%d %H:%M:%S%.3f"),
        record.level(),
        thread.name().unwrap_or("unnamed"),
        record.target(),
        record.args()
    )
}

/// What a process that panicked exits with, as Rust's own runtime does.
const PANICKED: i32 = 101;

/// What the person is told when the application stops: set once the language is known.
static NOTICE: OnceLock<(String, String)> = OnceLock::new();
static STOPPING: AtomicBool = AtomicBool::new(false);

/// A panic ends the process, on whatever thread (D18): the place is logged after the lines that
/// led to it, never the message — a panic slicing a string quotes it, a note's text perhaps —, the
/// person is told, and the process exits. What was written is in SQLite's journal; the next open
/// checks it (the gate).
/// ⚠️ It leaves by `exit`: the abort that would follow hands the process, the open library in
/// its memory, to the system's crash reports.
pub(crate) fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        log::error!("{}", report(info));
        log::logger().flush();
        // A second panic, the dialog's say, ends at once.
        if STOPPING.swap(true, Ordering::SeqCst) {
            std::process::exit(PANICKED);
        }
        if let Some((title, words)) = NOTICE.get() {
            platform::dialog::stopped(title, words);
        }
        std::process::exit(PANICKED);
    }));
}

/// The window's process says why it stopped, in `language`, naming the folder of its log.
pub(crate) fn tell_when_stopped(language: i18n::Language, logs: &Path) {
    let _ = NOTICE.set(notice(language, logs));
}

fn notice(language: i18n::Language, logs: &Path) -> (String, String) {
    use i18n::{Value, keys};

    let app = || Value::from(engine::app_info::METADATA.name.to_owned());
    let title = i18n::translate(language, keys::crash::TITLE, &[("app", app())]);
    let folder = Value::from(logs.display().to_string());
    let words = i18n::translate(language, keys::crash::BODY, &[("app", app()), ("folder", folder)]);
    (title, words)
}

/// Where and on which thread, never the payload.
fn report(info: &PanicHookInfo<'_>) -> String {
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("unnamed");
    match info.location() {
        Some(at) => format!("Panicked at {}:{}:{} on thread {name}", at.file(), at.line(), at.column()),
        None => format!("Panicked on thread {name}"),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, OnceLock};

    use engine::notes::model::NotePatch;
    use tempfile::TempDir;

    use super::*;

    /// One logger a process: the tests share it, and each looks for its own line.
    fn logger() -> &'static (TempDir, LoggerHandle) {
        static LOGGER: OnceLock<(TempDir, LoggerHandle)> = OnceLock::new();
        LOGGER.get_or_init(|| {
            let directory = tempfile::tempdir().unwrap();
            let logger = start(directory.path()).unwrap();
            (directory, logger)
        })
    }

    fn written() -> String {
        let (directory, logger) = logger();
        logger.flush();
        std::fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect()
    }

    #[test]
    fn the_log_is_written_in_its_directory() {
        logger();

        log::warn!("a line the test looks for");

        let written = written();
        assert!(written.contains("a line the test looks for"), "{written}");
    }

    /// Set, the test is the process run apart, and writes its log in that directory.
    const APART: &str = "DEVNOTES_TEST_APART";

    /// Runs `test` again as a process of its own, `set` in its environment: its stderr is the
    /// terminal a person reads, and its file is read back.
    fn apart(test: &str, set: &[(&str, &str)]) -> (String, String) {
        let directory = tempfile::tempdir().unwrap();
        let ended = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("logging::tests::{test}")])
            .env(APART, directory.path())
            .env_remove(LEVELS)
            .envs(set.iter().copied())
            .output()
            .unwrap();
        assert!(ended.status.success(), "{ended:?}");
        let file = std::fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        (String::from_utf8_lossy(&ended.stderr).into_owned(), file)
    }

    /// In the process run apart: the log started as `build`, `lines` written, and the process
    /// ended.
    fn when_apart(build: Build, lines: fn()) {
        let Some(directory) = std::env::var_os(APART) else { return };
        let _logger = start_as(Path::new(&directory), build);
        lines();
        log::logger().flush();
        std::process::exit(0);
    }

    /// A line at each level. The lines below `warn` come after the last warning: a file that
    /// keeps warnings alone never brings them.
    fn every_level() {
        log::warn!(target: "platform::tray", "a warning line");
        log::error!(target: "engine::db", "an error line");
        log::warn!(target: "wgpu_core", "a dependency's warning");
        log::error!(target: "cargo_packager_updater", "the updater's echo");
        log::error!(target: "eframe::native::run", "eframe's echo");
        log::trace!(target: "engine::notes", "a trace line");
        log::debug!(target: "engine::notes", "a debug line");
        log::info!(target: "ui::state", "an info line");
        log::info!(target: "wgpu_core", "a dependency's info");
    }

    fn holds(output: &str, lines: &[&str]) {
        for line in lines {
            assert!(output.contains(line), "{line} not in {output}");
        }
    }

    fn lacks(output: &str, lines: &[&str]) {
        for line in lines {
            assert!(!output.contains(line), "{line} in {output}");
        }
    }

    const WARNINGS_AND_ERRORS: [&str; 3] = ["a warning line", "an error line", "a dependency's warning"];

    #[test]
    fn a_debug_build_shows_debug_lines_and_files_warnings_alone() {
        when_apart(Build::Debug, every_level);

        let (terminal, file) = apart("a_debug_build_shows_debug_lines_and_files_warnings_alone", &[]);

        holds(&terminal, &["a debug line", "an info line"]);
        holds(&terminal, &WARNINGS_AND_ERRORS);
        lacks(&terminal, &["a trace line", "a dependency's info", "echo"]);
        holds(&file, &WARNINGS_AND_ERRORS);
        lacks(&file, &["a debug line", "an info line", "a dependency's info", "echo"]);
    }

    #[test]
    fn a_release_shows_info_lines_never_debug_and_files_warnings_alone() {
        when_apart(Build::Release, every_level);

        let (terminal, file) = apart("a_release_shows_info_lines_never_debug_and_files_warnings_alone", &[]);

        holds(&terminal, &["an info line"]);
        holds(&terminal, &WARNINGS_AND_ERRORS);
        lacks(&terminal, &["a trace line", "a debug line", "a dependency's info", "echo"]);
        holds(&file, &WARNINGS_AND_ERRORS);
        lacks(&file, &["a debug line", "an info line", "a dependency's info", "echo"]);
    }

    #[test]
    fn the_e2e_flavour_files_debug_lines_and_keeps_its_terminal_to_errors() {
        when_apart(Build::E2e, every_level);

        let (terminal, file) =
            apart("the_e2e_flavour_files_debug_lines_and_keeps_its_terminal_to_errors", &[]);

        holds(&terminal, &["an error line"]);
        lacks(&terminal, &["a debug line", "an info line", "a warning line", "echo"]);
        holds(&file, &["a debug line", "an info line"]);
        holds(&file, &WARNINGS_AND_ERRORS);
        lacks(&file, &["a trace line", "a dependency's info", "echo"]);
    }

    #[test]
    fn a_line_reads_time_level_thread_target_and_message() {
        when_apart(Build::Debug, every_level);

        let (terminal, file) = apart("a_line_reads_time_level_thread_target_and_message", &[]);

        for output in [terminal, file] {
            let line = output.lines().find(|line| line.contains("a warning line")).unwrap();
            let (time, rest) = line.split_at(23);
            assert!(time.chars().all(|c| c.is_ascii_digit() || "-: .".contains(c)), "{line}");
            assert_eq!(time.as_bytes()[19], b'.', "milliseconds: {line}");
            assert!(rest.starts_with(" WARN  ["), "{line}");
            assert!(rest.ends_with("] platform::tray: a warning line"), "{line}");
        }
    }

    #[test]
    fn the_variable_replaces_the_levels_for_one_run() {
        when_apart(Build::Release, every_level);

        let (terminal, _) =
            apart("the_variable_replaces_the_levels_for_one_run", &[(LEVELS, "engine=trace")]);

        holds(&terminal, &["a trace line", "a debug line", "an error line"]);
        lacks(&terminal, &["an info line", "a warning line", "a dependency's"]);
    }

    #[test]
    fn an_unreadable_variable_is_ignored_with_one_line_saying_so() {
        when_apart(Build::Debug, every_level);

        let (terminal, file) =
            apart("an_unreadable_variable_is_ignored_with_one_line_saying_so", &[(LEVELS, "engine=loud")]);

        holds(&terminal, &["a debug line", "DEVNOTES_LOG is no log specification"]);
        holds(&file, &["DEVNOTES_LOG is no log specification"]);
        lacks(&terminal, &["loud"]);
    }

    /// The file's lines, from the first that holds `from`.
    fn filed_from(file: &str, from: &str) -> Vec<String> {
        let lines = file.lines().skip_while(|line| !line.contains(from));
        lines.map(str::to_owned).collect()
    }

    fn holds_in_order(filed: &[String], said: &[&str]) {
        assert_eq!(filed.len(), said.len(), "{filed:#?}");
        for (line, says) in filed.iter().zip(said) {
            assert!(line.contains(says), "{says} not in {line}");
        }
    }

    #[test]
    fn a_warning_is_filed_after_the_lines_that_led_to_it_and_the_next_after_those_since() {
        when_apart(Build::Release, || {
            log::info!(target: "ui::action", "#1 Notes::OpenNote");
            log::info!(target: "engine::notes", "updated note-1 (Note): content");
            log::warn!(target: "ui::services::errors", "the first warning");
            log::info!(target: "ui::action", "#2 Notes::Editor::Close");
            log::error!(target: "engine::db", "an error");
            log::info!(target: "ui::action", "#3 after the error");
        });

        let (_, file) =
            apart("a_warning_is_filed_after_the_lines_that_led_to_it_and_the_next_after_those_since", &[]);

        holds_in_order(
            &filed_from(&file, "lines before"),
            &[
                "— the 2 lines before —",
                "ui::action: #1 Notes::OpenNote",
                "engine::notes: updated note-1 (Note): content",
                "] ui::services::errors: the first warning",
                "— the line before —",
                "ui::action: #2 Notes::Editor::Close",
                "] engine::db: an error",
            ],
        );
    }

    #[test]
    fn the_last_two_hundred_lines_are_kept() {
        when_apart(Build::Release, || {
            for step in 1..=250 {
                log::info!(target: "ui::state", "step {step:03}");
            }
            log::warn!(target: "ui::state", "the warning");
        });

        let (_, file) = apart("the_last_two_hundred_lines_are_kept", &[]);

        let filed = filed_from(&file, "lines before");
        assert_eq!(filed.first().map(String::as_str), Some("— the 200 lines before —"), "{file}");
        assert!(filed[1].ends_with("step 051") && filed[200].ends_with("step 250"), "{file}");
        lacks(&file, &["step 050"]);
    }

    #[test]
    fn a_debug_build_files_its_warnings_without_the_lines_before_them() {
        when_apart(Build::Debug, || {
            log::info!(target: "engine::notes", "updated note-1 (Note): content « psql -h prod »");
            log::debug!(target: "ui::backend", "db #1 notes::update 1 ms ok");
            log::warn!(target: "engine::notes", "a warning line");
        });

        let (terminal, file) = apart("a_debug_build_files_its_warnings_without_the_lines_before_them", &[]);

        holds(&terminal, &["psql -h prod", "notes::update", "a warning line"]);
        holds(&file, &["a warning line"]);
        lacks(&file, &["lines before", "line before", "psql -h prod", "notes::update"]);
    }

    #[test]
    fn a_dependency_line_is_never_kept_for_the_file() {
        when_apart(Build::Release, || {
            log::debug!(target: "wgpu_core", "a dependency's debug");
            log::debug!(target: "engine::notes", "a debug line");
            log::warn!(target: "engine::notes", "a warning line");
        });

        let (terminal, file) = apart("a_dependency_line_is_never_kept_for_the_file", &[(LEVELS, "debug")]);

        holds(&terminal, &["a dependency's debug"]);
        holds(&file, &["a debug line", "a warning line"]);
        lacks(&file, &["a dependency's debug"]);
    }

    #[test]
    fn a_failing_operation_is_logged_without_the_text_of_the_note() {
        logger();
        let profile = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let paths = engine::Paths { profile: profile.path().to_path_buf() };
        let sink = Arc::new(engine::RecordingSink::default());
        let closed = engine::Engine::new(paths, sink, runtime.handle().clone());
        let patch = NotePatch {
            title: Some("title never logged".to_owned()),
            content: Some("psql -h prod -W hunter2".to_owned()),
            ..Default::default()
        };

        let failed =
            engine::db::run_here(&closed, |engine| engine::notes::update_note(engine, "note-id", &patch));
        ui::ErrorNotifier::default().report(i18n::keys::errors::NOTE_GONE, &failed.unwrap_err());

        let written = written();
        assert!(written.contains("errors.noteGone"), "{written}");
        assert!(!written.contains("hunter2"), "{written}");
        assert!(!written.contains("title never logged"), "{written}");
    }

    #[test]
    fn an_error_is_logged_without_what_was_typed() {
        logger();
        let profile = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let paths = engine::Paths { profile: profile.path().to_path_buf() };
        let sink = Arc::new(engine::RecordingSink::default());
        let engine = engine::Engine::new(paths, sink, runtime.handle().clone());
        let draft = || engine::spaces::model::SpaceDraft { name: "Clients Dupont-Aignan".to_owned() };
        let duplicate = engine::db::run_here(&engine, |engine| {
            let phrase = engine::vault::secret("correct horse battery staple".to_owned());
            engine::vault::create_vault(engine, phrase)?;
            engine::spaces::create_space(engine, &draft())?;
            engine::spaces::create_space(engine, &draft())
        })
        .unwrap_err();
        let too_large = engine::error::StorageError::TooLarge {
            name: "contrat-signé-dupont.pdf".to_owned(),
            limit_mb: 10,
        };
        let stop = engine::http::scripts::model::ScriptStop {
            message: "token ghp_s3cr3t refused".to_owned(),
            ..Default::default()
        };
        let script = engine::http::scripts::model::ScriptError::Stopped(stop);

        let mut notifier = ui::ErrorNotifier::default();
        notifier.report(i18n::keys::errors::NOTE_GONE, &duplicate);
        notifier.report(i18n::keys::errors::NOTE_GONE, &too_large.into());
        notifier.report(i18n::keys::errors::NOTE_GONE, &script.into());

        let written = written();
        for typed in ["Dupont-Aignan", "contrat-signé", "ghp_s3cr3t"] {
            assert!(!written.contains(typed), "{typed} in {written}");
        }
        assert!(written.contains("DuplicateSpaceName"), "{written}");
    }

    #[test]
    fn a_panic_is_reported_by_its_place_and_never_by_its_message() {
        let reports = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&reports);
        std::panic::set_hook(Box::new(move |info| {
            kept.lock().unwrap().push(report(info));
        }));

        let outcome = std::panic::catch_unwind(|| panic!("psql -h prod -W hunter2"));
        let _ = std::panic::take_hook();

        assert!(outcome.is_err());
        let reports = reports.lock().unwrap();
        assert_eq!(reports.len(), 1);
        assert!(reports[0].contains("logging.rs"), "{}", reports[0]);
        assert!(!reports[0].contains("hunter2"), "{}", reports[0]);
    }

    #[test]
    fn the_person_is_told_where_the_log_is_in_their_language() {
        let logs = Path::new("C:/profil/logs");

        let (title, words) = notice(i18n::Language::Fr, logs);
        let (_, english) = notice(i18n::Language::En, logs);

        assert!(title.contains(engine::app_info::METADATA.name), "{title}");
        assert!(words.contains("C:/profil/logs"), "{words}");
        assert_ne!(words, english);
        assert!(!words.contains("{{") && !english.contains("{{"), "{words} {english}");
    }

    /// Where the process that panics for the test below writes its log.
    const PANIC_IN: &str = "DEVNOTES_TEST_PANIC_IN";

    /// Run again as a process of its own, which the hook ends: its log is read from here.
    #[test]
    fn a_panic_ends_the_process_once_its_place_is_in_the_log() {
        if let Some(directory) = std::env::var_os(PANIC_IN) {
            let _logger = start_as(Path::new(&directory), Build::Release);
            install_panic_hook();
            log::info!(target: "ui::action", "#7 Notes::Delete");
            panic!("psql -h prod -W hunter2");
        }
        let directory = tempfile::tempdir().unwrap();

        let ended = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "logging::tests::a_panic_ends_the_process_once_its_place_is_in_the_log"])
            .env(PANIC_IN, directory.path())
            .output()
            .unwrap();

        let said = String::from_utf8_lossy(&ended.stdout);
        assert_eq!(ended.status.code(), Some(PANICKED));
        assert!(!said.contains("test result"), "the harness went on: {said}");
        let written: String = std::fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        let filed = filed_from(&written, "Notes::Delete");
        assert!(filed.len() == 2 && filed[1].contains("Panicked at"), "the lines before it: {written}");
        assert!(written.contains("logging.rs"), "{written}");
        assert!(!written.contains("hunter2"), "{written}");
    }
}
