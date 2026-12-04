# Ilend

A small always-on-top "island" at the top of your Windows 10/11 screen that shows what **Claude Code** and **Codex** are doing right now, lets you **Allow / Deny** their permission requests without switching to the terminal, alerts you when they finish or need you, and has a robot, **Pip**, that you can drag onto any window to ask the AI about what's on screen.

## Features

- **Live activity**: prompts, files read and edited, commands run, searches, web fetches, sub-agents. Several sessions at once, with a timer for the current turn.
- **Approvals from the bar**: when Claude Code or Codex asks for permission, the bar opens with the exact command or file and **Allow** / **Deny** buttons. You can add a note when you deny. If you don't answer within the timeout (300 s by default), the normal terminal prompt takes over.
- **Alerts**: a short chime, a coloured glow (blue = working, amber = needs you, green = done, red = error) and a Windows notification.
- **Pip the robot**: idle (floats and blinks), thinking, working (eyes scan, antenna ripples), waiting (head tilts, amber antenna flashes), done (happy eyes, hop), error (X eyes, shake), sleeping (after 5 idle minutes).
- **Ask about a window**: drag Pip out of the bar and drop it on any window. Ilend screenshots that window, and you can type a question. The answer comes from your own `claude` (or `codex`) CLI, so you don't need an API key.
- Tray icon: show/hide, connect/disconnect hooks, quit.

## How it works

```
Claude Code / Codex ──hook──▶ ilend.exe --hook claude|codex ──HTTP 127.0.0.1:47821──▶ Ilend app
                     ◀─ allow/deny JSON ─┘                                         (bar UI)
```

- Ilend adds command hooks to `~/.claude/settings.json` (Claude Code) and `~/.codex/hooks.json` (Codex). The hook runs the Ilend exe itself in a tiny "bridge" mode that forwards the event to the running app.
- If Ilend isn't running, the bridge exits right away with no output, so Claude Code and Codex behave exactly as before.
- Only entries that run Ilend's own bridge are added or removed. A backup of each file is saved next to it as `*.json.ilend-backup`.
- Claude Code events used: `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `PostToolUse`, `PostToolUseFailure`, `Notification`, `Stop`, `SubagentStop`, `SessionEnd`.
- Codex events used: `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `PostToolUse`, `Stop`, `SessionEnd`. Codex asks you to review new hooks once with `/hooks` before they run.

## Build and run (Windows)

You need Rust (stable), Node 18+, and the WebView2 runtime (already on Windows 10/11).

```powershell
npm install
npm run dev      # run in development
npm run build    # installer in src-tauri\target\release\bundle\nsis\
```

Then hover the bar, open **Settings**, and click **Connect**. Restart any open Claude Code or Codex sessions so they load the hooks.

Every push also builds the installer on GitHub Actions (see the "Build Windows installer" workflow artifacts).

## Project layout

- `src-tauri/src/main.rs`: window, tray, commands
- `src-tauri/src/server.rs`: local hook server, approvals, event summaries
- `src-tauri/src/bridge.rs`: `--hook` bridge mode
- `src-tauri/src/install.rs`: add/remove hooks for Claude Code and Codex
- `src-tauri/src/capture.rs`: window screenshot and "ask about it"
- `ui/`: the bar (plain HTML/CSS/JS), `ui/robot.js` is Pip

## Privacy

Everything stays on your machine. Hook data goes only to `127.0.0.1`. Screenshots are saved in `%TEMP%\ilend-shots` (the last 5 are kept) and are sent to the AI only when you ask a question.
