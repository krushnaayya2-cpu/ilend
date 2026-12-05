# AgentBar

A small island at the top of your Windows screen that shows what Claude Code is doing,
with **Bit**, a little robot whose eyes and mood follow the work. When Claude Code needs
permission, the island opens with **Allow** and **Deny**, so you don't have to switch to
the terminal.

- **Live activity:** reading, editing, running a command, searching, thinking, done. You
  see the project, how long it has run, and the last 10 steps.
- **Permission requests:** Allow, Deny or "In terminal". The keys are **Ctrl+Shift+Y** and
  **Ctrl+Shift+N**, and they are only taken while a request is waiting.
- **Bit:** 11 moods, plus blinking, glancing, following your cursor, happy eyes and confetti
  when work is done, x-eyes on errors. Click him, or double-click him to poke.
- **Several sessions:** each Claude Code window gets its own row and mini-Bit.
- **Quiet by design:**
  - soft sounds made in code (you can switch them off)
  - a Windows notification when Claude finishes
  - it hides itself when nothing has happened for 5 minutes

## Safety

- **It never approves anything on its own.** If you don't click within the time limit, the
  request goes back to Claude Code's normal terminal prompt. The same happens if you pause
  AgentBar, if it isn't running, or if anything goes wrong.
- **It never slows Claude Code down.** Activity hooks run asynchronously. If the app is
  closed, the hook program exits in a few milliseconds and prints nothing.
- **Only programs on your PC can talk to it.** The server listens on `127.0.0.1` only, and
  each request needs a random token. That token is in `%APPDATA%\AgentBar\bridge.json`,
  which only you can read. Requests with a wrong Host, or that come from a web page (they
  carry an Origin header), are refused.
- **Secrets are hidden before anything is shown.** API keys, tokens, passwords and
  `Authorization` headers are replaced with `[hidden]`. The log holds event names only.
- **Your Claude Code settings change only with your OK.** AgentBar shows you the exact
  change first and makes a backup (`settings.json.agentbar-backup-…`). "Disconnect" removes
  exactly its own hooks and nothing else.
- **No telemetry, and no network access beyond 127.0.0.1.**

## Install

1. Download **AgentBar-Setup.exe** and **double-click it**. That's all: it installs for your
   user only (no admin rights) and starts AgentBar. It also starts with Windows from then on,
   which you can switch off in the tray menu.
   - Windows may say "Windows protected your PC", because the app isn't code-signed yet.
     Click **More info → Run anyway**.
2. AgentBar asks once to **connect to Claude Code** and shows the hooks it will add.
   Click **Connect**, then restart Claude Code.

To uninstall, go to **Settings → Apps → AgentBar → Uninstall**. This also takes AgentBar's
hooks out of Claude Code's settings.

The installer is built by CI: **Actions → CI → "AgentBar-Setup (one click)"**. The usual
setup wizard and an .msi are there too, as **AgentBar-Windows-installer**.

Everything else is in the tray icon menu:
- show or hide the island
- pause
- sounds and notifications
- light or dark theme
- how long to wait for your answer (30 s to 5 min)
- start with Windows
- connect or disconnect
- the log folder

You can drag the island left or right; it remembers where you put it.

## Build it yourself

You need Rust (https://rustup.rs) and Node.js LTS.

```powershell
git clone https://github.com/krushnaayya2-cpu/ilend
cd ilend
npm ci --prefix ui
ui\node_modules\.bin\tauri dev      # run it
ui\node_modules\.bin\tauri build    # make the installer (target\release\bundle)
```

To see Bit and the island in a browser, without the app:
`npm --prefix ui run dev`, then open http://localhost:1420/preview.html.

## How it works

```
Claude Code ──hook──▶ agentbar-hook.exe ──HTTP 127.0.0.1 + token──▶ AgentBar (Tauri)
                ◀── allow / deny / nothing ──┘                       └──▶ island (Bit)
```

| Part | What it is |
|---|---|
| `crates/agentbar-core` | the bridge file, permission answers in Claude Code's hook format, the settings.json installer, redaction |
| `crates/agentbar-hook` | the 360 KB program Claude Code runs for each hook; uses only the standard library |
| `crates/agentbar-server` | the local server: token and Host checks, permission requests waiting for a click |
| `src-tauri` | the app: window, tray, shortcuts, notifications, settings |
| `ui` | the island and Bit (TypeScript, SVG and CSS, no framework) |

AgentBar installs these hooks:
- `PermissionRequest` waits for your answer. It fires only when Claude Code would ask you
  anyway.
- `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`,
  `Notification`, `Stop`, `SubagentStop` and `SessionEnd` are activity only, and asynchronous.

Tests: `cargo test --workspace` and `npm --prefix ui test`.

## License

MIT. Bit, the design and the sounds are original to this project.
