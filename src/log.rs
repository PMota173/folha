//! How long each page was read, one line per visit. Raw, so that what it means can be decided later.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};

use serde_json::Value;

/// Time with the page in sight. It stops while the computer sleeps.
#[derive(Default)]
pub struct Clock {
    since: Option<Instant>,
    spent: Duration,
}

impl Clock {
    pub fn run(&mut self, running: bool) {
        self.spent += self.since.take().map_or(Duration::ZERO, |since| since.elapsed());
        self.since = running.then(Instant::now);
    }

    /// The time so far, starting over.
    pub fn take(&mut self) -> Duration {
        self.run(self.since.is_some());
        std::mem::take(&mut self.spent)
    }
}

pub fn file() -> std::path::PathBuf {
    crate::state::file().with_file_name("reading.jsonl")
}

pub fn append(file: &Path, visit: &Value) -> io::Result<()> {
    fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
    OpenOptions::new().create(true).append(true).open(file)?.write_all(format!("{visit}\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;

    #[test]
    fn counts_only_while_running() {
        let wait = Duration::from_millis(40);
        let mut clock = Clock::default();
        sleep(wait);
        clock.run(true);
        sleep(wait);
        clock.run(true);
        clock.run(false);
        sleep(wait * 3);
        let spent = clock.take();
        assert!(spent >= wait && spent < wait * 3, "{spent:?}");
        assert_eq!(clock.take(), Duration::ZERO);
    }
}
