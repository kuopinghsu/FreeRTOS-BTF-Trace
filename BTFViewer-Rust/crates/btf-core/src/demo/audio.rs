//! Demo narration: one clip at a time through a system player, like the
//! subprocess fallback of `InAppDemoRunner._start_audio_gui`.
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

pub trait Audio: Send {
    /// Starts `path`; `Err` is the message to show.
    fn start(&mut self, path: &Path) -> Result<(), String>;
    fn stop(&mut self);
    fn pause(&mut self);
    fn resume(&mut self);
    /// Nothing is playing (any more).
    fn finished(&mut self) -> bool;
}

/// Players tried in order, with the arguments before the file name.
const PLAYERS: [(&str, &[&str]); 4] = [
    ("afplay", &[]),
    ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
    ("mpv", &["--no-video", "--really-quiet"]),
    ("paplay", &[]),
];

fn which(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(&file)).find(|p| p.is_file())
}

/// `afplay` / `ffplay` / … as a child process.
#[derive(Default)]
pub struct SystemAudio {
    child: Option<Child>,
}

impl SystemAudio {
    /// Pausing stops the player process and resuming continues it.
    #[cfg(unix)]
    fn signal(&mut self, sig: libc::c_int) {
        if let Some(c) = &mut self.child {
            if let Ok(None) = c.try_wait() {
                // SAFETY: a signal to our own child, which has not been reaped.
                unsafe { libc::kill(c.id() as libc::pid_t, sig) };
            }
        }
    }
}

impl Audio for SystemAudio {
    fn start(&mut self, path: &Path) -> Result<(), String> {
        self.stop();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let Some((exe, args)) = PLAYERS.iter().find_map(|(n, a)| Some((which(n)?, a))) else {
            return Err(format!("Demo audio missing player: {name}"));
        };
        let child = Command::new(exe).args(*args).arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        self.child = Some(child.map_err(|e| e.to_string())?);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn pause(&mut self) {
        #[cfg(unix)]
        self.signal(libc::SIGSTOP);
    }

    fn resume(&mut self) {
        #[cfg(unix)]
        self.signal(libc::SIGCONT);
    }

    fn finished(&mut self) -> bool {
        match self.child.as_mut().map(Child::try_wait) {
            None => true,
            Some(Ok(None)) => false,
            Some(_) => {
                self.child = None;
                true
            }
        }
    }
}

impl Drop for SystemAudio {
    fn drop(&mut self) {
        self.stop();
    }
}
