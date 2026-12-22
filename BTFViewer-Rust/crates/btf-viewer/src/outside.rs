//! What leaves the window: file dialogs, web pages and AI requests. Tests
//! stay inside.

use std::path::PathBuf;

#[cfg(test)]
thread_local! {
    /// What the next save dialog of a test answers.
    pub static SAVE_AS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub fn pick_file(dialog: rfd::FileDialog) -> Option<PathBuf> {
    if cfg!(test) { None } else { dialog.pick_file() }
}

pub fn save_file(dialog: rfd::FileDialog) -> Option<PathBuf> {
    #[cfg(test)]
    {
        let _ = dialog;
        SAVE_AS.take()
    }
    #[cfg(not(test))]
    dialog.save_file()
}

/// The address an AI request goes to.
pub fn ai_url(url: String) -> String {
    if cfg!(test) { "http://127.0.0.1:9".into() } else { url }
}

/// `QDesktopServices.openUrl`: a web page, or a file of this computer.
pub fn open(target: &str) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let mut cmd = if cfg!(windows) {
        // Not `cmd /C start`: a shell would run what follows a "&" in a link.
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
    };
    let mut child = cmd.arg(target).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
