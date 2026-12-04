//! Screenshot of the window under a screen point (where the robot was
//! dropped), and asking the AI about it.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use base64::Engine;
use serde::Serialize;
use xcap::image::{imageops::FilterType, DynamicImage, ImageFormat};

#[derive(Serialize, Clone)]
pub struct Capture {
    pub path: String,
    pub title: String,
    pub app: String,
    pub thumb: String,
}

fn shots_dir() -> PathBuf {
    std::env::temp_dir().join("ilend-shots")
}

pub fn capture_at(x: i32, y: i32) -> Result<Capture, String> {
    let me = std::process::id();
    let windows = xcap::Window::all().map_err(|e| e.to_string())?;
    // Window::all() lists top-level windows from the top of the z-order down.
    let hit = windows.into_iter().find(|w| {
        let ok = || -> xcap::XCapResult<bool> {
            if w.pid()? == me || w.is_minimized()? {
                return Ok(false);
            }
            let (wx, wy, ww, wh) = (w.x()?, w.y()?, w.width()? as i32, w.height()? as i32);
            Ok(ww > 40 && wh > 40 && x >= wx && x < wx + ww && y >= wy && y < wy + wh)
        };
        ok().unwrap_or(false)
    });

    let (img, title, app) = match hit {
        Some(w) => (
            w.capture_image().map_err(|e| e.to_string())?,
            w.title().unwrap_or_default(),
            w.app_name().unwrap_or_default(),
        ),
        None => {
            let m = xcap::Monitor::from_point(x, y).map_err(|e| e.to_string())?;
            (m.capture_image().map_err(|e| e.to_string())?, "Screen".into(), String::new())
        }
    };

    let dir = shots_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Keep only the last few shots.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        let n = files.len();
        for f in files.into_iter().take(n.saturating_sub(5)) {
            let _ = std::fs::remove_file(f);
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("shot-{stamp}.png"));
    let dynimg = DynamicImage::ImageRgba8(img);
    dynimg.save_with_format(&path, ImageFormat::Png).map_err(|e| e.to_string())?;

    let thumb = dynimg.resize(360, 220, FilterType::Triangle);
    let mut buf = std::io::Cursor::new(Vec::new());
    thumb.write_to(&mut buf, ImageFormat::Png).map_err(|e| e.to_string())?;
    let thumb = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(buf.into_inner())
    );

    Ok(Capture { path: path.to_string_lossy().to_string(), title, app, thumb })
}

/// Runs the user's own Claude Code or Codex CLI headless, so no API key is
/// needed in Ilend.
pub fn ask(provider: &str, question: &str, cap: &Capture) -> Result<String, String> {
    let shot = PathBuf::from(&cap.path);
    let dir = shot.parent().ok_or("bad path")?.to_path_buf();
    let file = shot.file_name().ok_or("bad path")?.to_string_lossy().to_string();
    let what = if cap.app.is_empty() {
        format!("the window \"{}\"", cap.title)
    } else {
        format!("the window \"{}\" ({})", cap.title, cap.app)
    };

    let (args, prompt): (Vec<String>, String) = match provider {
        "codex" => (
            vec!["codex".into(), "exec".into(), "--skip-git-repo-check".into(), "-i".into(), file, "-".into()],
            format!(
                "The attached image is a screenshot of {what} on the user's screen.\n\
                 Answer the user's question about it. Be concise and practical.\n\nQuestion: {question}"
            ),
        ),
        _ => (
            vec![
                "claude".into(),
                "-p".into(),
                "--allowedTools".into(),
                "Read".into(),
                "--output-format".into(),
                "text".into(),
            ],
            format!(
                "A screenshot of {what} on the user's screen is saved at:\n{}\n\
                 Read that image, then answer the user's question about it. Be concise and practical.\n\n\
                 Question: {question}",
                cap.path
            ),
        ),
    };

    let mut cmd = if cfg!(windows) {
        // cmd resolves claude.exe, claude.cmd (npm) and codex.cmd alike.
        let mut c = Command::new("cmd");
        c.arg("/C").args(&args);
        c
    } else {
        let mut c = Command::new(&args[0]);
        c.args(&args[1..]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .current_dir(&dir)
        .env("ILEND_SKIP", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start {}: {e}", args[0]))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(prompt.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() && !text.is_empty() {
        Ok(text)
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("{} returned no answer. Is it installed and signed in?", args[0])
        } else {
            err.chars().take(600).collect()
        })
    }
}
