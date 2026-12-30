//! Run external commands with a timeout.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub ok: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcError {
    NotFound(String),
    Timeout(String),
    Io(String),
}

/// Run `cmd` with `LC_ALL=C`, collecting output. Kills it after `timeout`.
pub fn run(mut cmd: Command, timeout: Duration) -> Result<Output, ProcError> {
    let name = format!("{:?}", cmd.get_program());
    cmd.env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            ProcError::NotFound(name.clone())
        } else {
            ProcError::Io(e.to_string())
        }
    })?;
    let mut out = child.stdout.take().expect("piped");
    let mut err = child.stderr.take().expect("piped");
    let t_out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = out.read_to_end(&mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = err.read_to_end(&mut b);
        b
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ProcError::Timeout(name));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(ProcError::Io(e.to_string())),
        }
    };
    let stdout = t_out.join().unwrap_or_default();
    let stderr = String::from_utf8_lossy(&t_err.join().unwrap_or_default())
        .trim()
        .to_string();
    Ok(Output {
        ok: status.success(),
        stdout,
        stderr,
    })
}

/// True if `prog` is found in PATH.
pub fn in_path(prog: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_stdout() {
        let mut c = Command::new("sh");
        c.args(["-c", "echo hi"]);
        let o = run(c, Duration::from_secs(5)).unwrap();
        assert!(o.ok);
        assert_eq!(o.stdout, b"hi\n");
    }

    #[test]
    fn times_out() {
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 5"]);
        assert!(matches!(
            run(c, Duration::from_millis(100)),
            Err(ProcError::Timeout(_))
        ));
    }

    #[test]
    fn missing_program() {
        let c = Command::new("definitely-not-a-program-xyz");
        assert!(matches!(
            run(c, Duration::from_secs(1)),
            Err(ProcError::NotFound(_))
        ));
    }
}
