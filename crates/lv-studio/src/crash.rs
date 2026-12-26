//! Crash reports for the desktop editor. They are written to this computer only; the user decides whether to share one.
//!
//! A panic writes a report from the panic hook. What kills the process without running any code (out of memory, a
//! crash inside the graphics driver, being ended from outside) is found on the next start instead: every running editor
//! keeps a locked `session-<pid>.log` with its recent actions and memory use, and removes it when it closes normally.
//! An unlocked one therefore belongs to a run that died.
//!
//! Reports are `new-<time>-<pid>.txt` until they have been shown, then `crash-<time>-<pid>.txt`.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const KEEP_REPORTS: usize = 10;
const KEEP_NOTES: usize = 40;
/// Line of a session log that says a panic report was already written for this run.
const PANICKED: &str = "ended by an error: see its own report";

static LOG: Mutex<Option<Log>> = Mutex::new(None);

pub fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("lv-studio").join("crashes"))
}

struct Note {
    secs: u64,
    text: String,
    times: u32,
}

struct Log {
    dir: PathBuf,
    path: PathBuf,
    file: File,
    started: Instant,
    started_unix: u64,
    notes: VecDeque<Note>,
    facts: BTreeMap<&'static str, String>,
    memory: usize,
    peak: usize,
    panicked: bool,
}

impl Log {
    fn create(dir: &Path, pid: u32) -> std::io::Result<Log> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("session-{pid}.log"));
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        // Another editor starting right now may hold it for a moment; it leaves an empty log alone.
        file.lock()?;
        let mut log = Log {
            dir: dir.to_path_buf(),
            path,
            file,
            started: Instant::now(),
            started_unix: unix_now(),
            notes: VecDeque::new(),
            facts: BTreeMap::new(),
            memory: 0,
            peak: 0,
            panicked: false,
        };
        log.sample_memory();
        log.write();
        Ok(log)
    }

    fn sample_memory(&mut self) {
        if let Some(m) = memory_stats::memory_stats() {
            self.memory = m.physical_mem;
            self.peak = self.peak.max(m.physical_mem);
        }
    }

    fn note(&mut self, text: &str) {
        let secs = self.started.elapsed().as_secs();
        match self.notes.back_mut() {
            Some(n) if n.text == text => {
                n.secs = secs;
                n.times += 1;
            }
            _ => {
                self.notes.push_back(Note { secs, text: text.to_string(), times: 1 });
                if self.notes.len() > KEEP_NOTES {
                    self.notes.pop_front();
                }
            }
        }
    }

    /// Everything known about this run.
    fn body(&self) -> String {
        let run = self.started.elapsed().as_secs();
        let mut out = format!(
            "version: {}\nsystem: {}\nstarted: {}\nrunning for: {} min {} s\nmemory: {} MB, at most {} MB\n",
            env!("CARGO_PKG_VERSION"),
            system(),
            utc(self.started_unix),
            run / 60,
            run % 60,
            self.memory / 1_000_000,
            self.peak / 1_000_000,
        );
        for (key, value) in &self.facts {
            out.push_str(&format!("{key}: {value}\n"));
        }
        out.push_str("\nRecent actions (minutes:seconds after start):\n");
        for n in &self.notes {
            let times = if n.times > 1 { format!(" (x{})", n.times) } else { String::new() };
            out.push_str(&format!("{:>5}:{:02}  {}{times}\n", n.secs / 60, n.secs % 60, n.text));
        }
        out
    }

    fn write(&mut self) {
        let mut text = self.body();
        if self.panicked {
            text.push_str(PANICKED);
            text.push('\n');
        }
        let _ = self.file.set_len(0);
        let _ = self.file.seek(SeekFrom::Start(0));
        let _ = self.file.write_all(text.as_bytes());
    }

    fn close(self) {
        drop(self.file);
        let _ = std::fs::remove_file(self.path);
    }
}

/// Start logging this run: turn what dead runs left behind into reports, then catch panics.
pub fn start() {
    let Some(dir) = dir() else { return };
    let pid = std::process::id();
    collect_dead(&dir);
    let Ok(log) = Log::create(&dir, pid) else { return };
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(log);
    install_hook();
    let _ = std::thread::Builder::new().name("crash-log".into()).spawn(heartbeat);
}

/// Keeps the memory figures current, so a run that is killed says how large it had grown.
fn heartbeat() {
    let mut written = (0usize, Instant::now());
    loop {
        std::thread::sleep(Duration::from_secs(5));
        let Ok(mut log) = LOG.lock() else { return };
        let Some(log) = log.as_mut() else { return };
        log.sample_memory();
        if log.memory.abs_diff(written.0) > 5_000_000 || written.1.elapsed() > Duration::from_secs(60) {
            log.write();
            written = (log.memory, Instant::now());
        }
    }
}

/// Record something the user did. Names of actions only: no file names or project contents.
pub fn note(text: &str) {
    if let Ok(mut log) = LOG.lock() {
        if let Some(log) = log.as_mut() {
            log.note(text);
            log.write();
        }
    }
}

/// Set a `key: value` line of the report (written with the next note or heartbeat).
pub fn fact(key: &'static str, value: String) {
    if let Ok(mut log) = LOG.lock() {
        if let Some(log) = log.as_mut() {
            log.facts.insert(key, value);
        }
    }
}

/// The editor is closing normally.
pub fn finish() {
    if let Some(log) = LOG.lock().unwrap_or_else(|e| e.into_inner()).take() {
        log.close();
    }
}

/// Write a report for a failure that is not a panic (the window could not be opened).
pub fn report_error(what: &str) {
    // `try_lock`: never hang while failing
    let Ok(mut log) = LOG.try_lock() else { return };
    let Some(log) = log.as_mut() else { return };
    log.sample_memory();
    let text = format!("error: {what}\n\n{}", log.body());
    save_report(&log.dir, unix_now(), &text);
}

fn install_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let message = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into());
        let at = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let Ok(mut log) = LOG.try_lock() else { return };
        let Some(log) = log.as_mut() else { return };
        log.sample_memory();
        let text = format!("error: {message}\nat: {at}\nthread: {thread}\n\n{}\nBacktrace:\n{backtrace}", log.body());
        save_report(&log.dir, unix_now(), &text);
        // Only a panic on the main thread ends the program; after any other one, a later silent death still counts.
        if thread == "main" {
            log.panicked = true;
            log.write();
        }
    }));
}

/// Turn the session logs of runs that died into reports.
fn collect_dead(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let Some(pid) = name.strip_prefix("session-").and_then(|n| n.strip_suffix(".log")) else { continue };
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) else { continue };
        // locked = that editor is still running (or locks are not supported here: then never guess)
        if file.try_lock().is_err() {
            continue;
        }
        let mut body = String::new();
        if file.read_to_string(&mut body).is_err() || body.is_empty() {
            continue;
        }
        if !body.lines().any(|l| l == PANICKED) {
            let died = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or_else(unix_now, |d| d.as_secs());
            let text = format!(
                "LV Studio stopped without closing normally, and no error was caught inside it. Usual causes: the system ran out of memory and ended it, the graphics driver crashed, or it was ended from outside (Task Manager, kill, shutting down).\npid: {pid}\n\n{body}"
            );
            save_report(dir, died, &text);
        }
        drop(file);
        let _ = std::fs::remove_file(&path);
    }
}

fn save_report(dir: &Path, time: u64, text: &str) {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let text = format!("LV Studio crash report\n\n{}", scrub(text, dirs::home_dir().as_deref()));
    let _ = std::fs::write(dir.join(format!("new-{time:012}-{}-{n}.txt", std::process::id())), text);
    for (_, path) in reports(dir).into_iter().skip(KEEP_REPORTS) {
        let _ = std::fs::remove_file(path);
    }
}

/// The home folder usually holds the user's name.
fn scrub(text: &str, home: Option<&Path>) -> String {
    match home.map(|h| h.to_string_lossy().to_string()).filter(|h| h.len() > 1) {
        Some(home) => text.replace(&home, "~"),
        None => text.to_string(),
    }
}

/// Every report, newest first, as `(time and id, path)`.
fn reports(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut list: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let id = name.strip_suffix(".txt")?;
            let id = id.strip_prefix("new-").or_else(|| id.strip_prefix("crash-"))?.to_string();
            Some((id, e.path()))
        })
        .collect();
    list.sort_by(|a, b| b.0.cmp(&a.0));
    list
}

/// The newest report that has not been shown yet. All of them count as shown afterwards.
pub fn take_new(dir: &Path) -> Option<(PathBuf, String)> {
    let mut newest = None;
    for (id, path) in reports(dir) {
        if path.file_name().is_some_and(|n| n.to_string_lossy().starts_with("new-")) {
            let seen = dir.join(format!("crash-{id}.txt"));
            let path = if std::fs::rename(&path, &seen).is_ok() { seen } else { path };
            if newest.is_none() {
                newest = std::fs::read_to_string(&path).ok().map(|t| (path, t));
            }
        }
    }
    newest
}

/// The newest report, shown before or not.
pub fn latest(dir: &Path) -> Option<(PathBuf, String)> {
    reports(dir).into_iter().find_map(|(_, path)| std::fs::read_to_string(&path).ok().map(|t| (path, t)))
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `2026-01-31 13:05:09 UTC`
fn utc(unix: u64) -> String {
    let (days, secs) = ((unix / 86_400) as i64, unix % 86_400);
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", secs / 3600, secs / 60 % 60, secs % 60)
}

fn system() -> String {
    let base = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let release = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_string()));
    match release {
        Some(r) => format!("{base} ({r})"),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lvs-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_run_that_died_is_reported_and_a_running_one_is_not() {
        let dir = scratch("dead");
        let mut running = Log::create(&dir, 1).unwrap();
        running.note("Save");
        running.write();
        let mut dead = Log::create(&dir, 2).unwrap();
        dead.note("Undo");
        dead.note("Undo");
        dead.facts.insert("project", "3 screens".into());
        dead.write();
        drop(dead); // the process is gone: its lock is released, its log stays

        collect_dead(&dir);
        assert!(dir.join("session-1.log").exists(), "a running editor keeps its log");
        assert!(!dir.join("session-2.log").exists());
        let (path, text) = take_new(&dir).expect("a report for the dead run");
        for part in ["LV Studio crash report", "without closing normally", "pid: 2", "Undo (x2)", "project: 3 screens", "memory: "] {
            assert!(text.contains(part), "missing `{part}`:\n{text}");
        }
        assert!(!text.contains("Save"));
        assert!(path.file_name().unwrap().to_string_lossy().starts_with("crash-"));
        assert!(take_new(&dir).is_none(), "shown once");
        assert_eq!(latest(&dir).unwrap().1, text);

        running.close();
        assert!(!dir.join("session-1.log").exists(), "a normal exit leaves nothing");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_panic_is_not_reported_twice() {
        let dir = scratch("panic");
        let mut log = Log::create(&dir, 3).unwrap();
        log.panicked = true;
        log.write();
        drop(log);
        collect_dead(&dir);
        assert!(latest(&dir).is_none());
        assert!(!dir.join("session-3.log").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_the_newest_reports_are_kept() {
        let dir = scratch("prune");
        for time in 0..15 {
            save_report(&dir, time, &format!("number {time}"));
        }
        assert_eq!(reports(&dir).len(), KEEP_REPORTS);
        assert!(take_new(&dir).unwrap().1.contains("number 14"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn home_folder_and_dates() {
        assert_eq!(scrub("/home/ann/x.rs and /home/ann", Some(Path::new("/home/ann"))), "~/x.rs and ~");
        assert_eq!(scrub("/x", Some(Path::new("/"))), "/x");
        assert_eq!(utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc(1_709_210_096), "2024-02-29 12:34:56 UTC");
    }
}
