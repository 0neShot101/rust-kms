//! Log output to the terminal and, optionally, to a file of limited size.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use log::LevelFilter;

/// Starts logging. Must be called once, before anything is logged.
///
/// `limit` is the size in bytes at which the file is set aside as `<path>.1`,
/// replacing the previous one.
///
/// # Errors
///
/// Fails when the log file cannot be opened.
pub fn start(level: LevelFilter, path: Option<&Path>, limit: Option<u64>) -> io::Result<()> {
    let mut builder = env_logger::Builder::new();
    builder.filter_level(level);

    if let Some(path) = path {
        let output = TerminalAndFile(LogFile::open(path, limit)?);
        builder.target(env_logger::Target::Pipe(Box::new(output)));
    }

    builder.init();
    Ok(())
}

/// Parses a level by its usual name or by the one Py-KMS uses.
pub(crate) fn parse_level(name: &str) -> Result<LevelFilter, String> {
    match name.to_ascii_lowercase().as_str() {
        "critical" => Ok(LevelFilter::Error),
        "warning" => Ok(LevelFilter::Warn),
        "mininfo" => Ok(LevelFilter::Info),
        name => name
            .parse()
            .map_err(|_| "expected off, error, warn, info, debug or trace".to_owned()),
    }
}

struct TerminalAndFile(LogFile);

impl Write for TerminalAndFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write_all(bytes)?;
        io::stderr().write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()?;
        io::stderr().flush()
    }
}

struct LogFile {
    file: File,
    path: PathBuf,
    size: u64,
    limit: Option<u64>,
}

impl LogFile {
    fn open(path: &Path, limit: Option<u64>) -> io::Result<Self> {
        let file = append_to(path)?;
        let size = file.metadata()?.len();

        Ok(Self {
            file,
            path: path.to_owned(),
            size,
            limit,
        })
    }

    fn set_aside(&mut self) -> io::Result<()> {
        let mut old = self.path.clone().into_os_string();
        old.push(".1");

        fs::rename(&self.path, old)?;
        self.file = append_to(&self.path)?;
        self.size = 0;
        Ok(())
    }
}

impl Write for LogFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let is_full = self
            .limit
            .is_some_and(|limit| self.size > 0 && self.size + bytes.len() as u64 > limit);
        if is_full {
            self.set_aside()?;
        }

        self.file.write_all(bytes)?;
        self.size += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn append_to(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn py_kms_level_names_are_understood() {
        assert_eq!(parse_level("CRITICAL"), Ok(LevelFilter::Error));
        assert_eq!(parse_level("WARNING"), Ok(LevelFilter::Warn));
        assert_eq!(parse_level("MININFO"), Ok(LevelFilter::Info));
        assert_eq!(parse_level("DEBUG"), Ok(LevelFilter::Debug));
        assert!(parse_level("loud").is_err());
    }

    #[test]
    fn a_full_log_is_set_aside_once() {
        let folder = std::env::temp_dir().join(format!("rust-kms-log-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("server.log");
        let old = folder.join("server.log.1");

        let mut log = LogFile::open(&path, Some(10)).unwrap();
        for line in ["first\n", "second\n", "third\n"] {
            log.write_all(line.as_bytes()).unwrap();
        }
        assert_eq!(fs::read_to_string(&old).unwrap(), "second\n");
        assert_eq!(fs::read_to_string(&path).unwrap(), "third\n");

        drop(log);
        let mut reopened = LogFile::open(&path, None).unwrap();
        reopened.write_all(b"after a restart\n").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, "third\nafter a restart\n");

        drop(reopened);
        fs::remove_dir_all(&folder).unwrap();
    }
}
