# Caret


<img width="266" height="266" alt="Official Icon" src="https://github.com/user-attachments/assets/7e1da1af-cfde-40dc-966b-a1e5a00518d1" />

A tabbed text and code editor for Windows 10 and 11. Caret uses Rust and Tauri for the desktop app, file operations, session recovery, language detection and encrypted backups. A TypeScript interface embeds Monaco Editor and its language workers in the executable.

## Why does this exist?

In early 2026, [Kaspersky reported](https://securelist.com/notepad-supply-chain-attack/118708/) that the Notepad++ update infrastructure had been compromised for months — from roughly June through December 2025. Attackers pushed malicious updates to real users, targeting government orgs, financial institutions, and individuals across multiple countries. The infection chains rotated constantly, making the whole thing hard to detect.

After reading that, I didn't feel great about running Notepad++ anymore. So I built my own replacement. Caret does everything I actually used Notepad++ for, without depending on someone else's update pipeline.

## Features

**Editor**
- Syntax highlighting for 80+ languages and formats, including Rust, JavaScript, TypeScript, Python, C#, Go, Kotlin, Swift, JSON, YAML, TOML, Markdown, Dockerfile and PowerShell
- Auto-detects the language from file content when there's no file extension to go on
- Code folding, bracket pair colors, multiple cursors and an optional minimap
- Find & Replace with regex support, match case, whole word, wrap around
- Go to line
- Line operations — duplicate, move up/down, toggle comment
- Multi-tab editing with drag-and-drop file opening
- Ctrl+scroll zoom per tab
- Word wrap, whitespace/EOL visualization, indent guides, line numbers

**Session persistence**
- Restores tabs, drafts, cursor positions, scroll offsets, per-tab zoom, window placement and editor settings when you reopen Caret
- Imports WPF sessions and recent files on first launch. The original files stay in place. The Rust app stores its session and last good copy under `%APPDATA%\Caret\session-v2.json` and `session-v2.backup.json`.
- Closing a modified tab offers Save, Discard and Cancel. Closing the window keeps drafts in the local session as plain text. If the session cannot be written, Caret keeps the window open.

**File handling**
- Detect UTF-8, UTF-8 BOM, UTF-16 LE/BE with BOM and Windows-1252 (ANSI)
- Click the encoding or line ending in the status bar to change how the file will be saved. Saving normalizes line endings to the selected CRLF, LF or CR format.
- Large files over 10 MB start in plain text mode
- Recent files list
- Print support

**Encrypted backups** *(optional — requires MongoDB)*
- Back up any open document to a local MongoDB instance with AES-256-GCM authenticated encryption
- Encryption key derived from your password using PBKDF2-SHA512 with 600,000 iterations and a random salt
- Each backup gets its own salt and nonce — identical files produce different ciphertext
- Browse, restore, and delete backups from the built-in Backup Manager (`Ctrl+B`)
- Uses the same MongoDB collection and encryption format as the WPF version. The password stays out of the session file.

**Editing tools**
- Upper/lowercase conversion
- Trim trailing whitespace
- Tab ↔ space conversion
- Select all, cut, copy, paste, undo, redo

**UI**
- Choose Light, Dark or System from the title bar. The editor, syntax palette, menus and in-app dialogs change together. Dark is the default.
- Toggle a sidebar with open and recent files
- Status bar showing position, selection info, language, encoding, line endings, zoom, and file stats
- Right-click tab context menu (close, close others, close to left/right, copy path, open folder)
- Always on top option

**Keyboard shortcuts**
- `Ctrl+N/O/S/W` — new, open, save, close
- `Ctrl+Shift+S` — save as
- `Ctrl+F/H/G` — find, replace, go to line
- `Ctrl+D` — duplicate line
- `Alt+Up/Down` — move line
- `Ctrl+/` — toggle comment
- `Ctrl+Shift+U / Ctrl+U` — uppercase / lowercase
- `Ctrl+Tab / Ctrl+Shift+Tab` — switch tabs
- `Ctrl+Mousewheel` — zoom
- `Ctrl+0` — reset zoom
- `Ctrl+B` — backup manager
- `Ctrl+K` — search for a language or enable auto detection
- `Ctrl+Shift+E` — toggle file sidebar
- `Alt+Z` — toggle word wrap
- `F1` — editor commands
- `F3 / Shift+F3` — find next / previous

**Installer**
- Native Rust installer and uninstaller with a Windows dialog that follows the system theme
- Desktop shortcut
- Start menu entry
- Explorer integration for opening files and selecting files from a folder
- Add/Remove Programs registration with full uninstaller
- Silent uninstall support (`/uninstall /quiet`)

## Build

Use a current stable Rust MSVC toolchain, Visual Studio C++ Build Tools with a Windows SDK, Node.js 22 or newer with npm, and the Microsoft Edge WebView2 Runtime. Run these commands at the repository root.

```powershell
npm ci --prefix Caret --ignore-scripts
cargo run --locked
```

Cargo type-checks and bundles the UI when you build. The release executable is `target\release\Caret.exe`. It uses WebView2 at runtime. You can pass file paths on the command line.

```powershell
cargo build --locked --release
.\target\release\Caret.exe README.md Caret\src\main.rs
```

### Tests

```powershell
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
npm test --prefix Caret
```

The UI tests use installed Edge in a temporary headless profile. Set `CARET_BROWSER=chrome` to use Chrome. For manual testing, set `CARET_PROFILE` to a separate directory before starting the app. Close any running instance first.

With `mongod` on PATH or `CARET_MONGOD` set to its executable, run `cargo test --release mongo_roundtrip -- --ignored` to test against a disposable database on loopback.

### Windows installer

The Rust setup project uses the same toolchain as the editor. Build the versioned installer from the repository root.

```powershell
.\Caret\build-installer.ps1
```

Distribute `Caret\Output\Caret_Setup_<version>.exe`. The Rust packager embeds the editor and uninstaller, then verifies both against the release builds. The smaller `target\release\CaretSetup.exe` is the unbundled template.

Setup requires administrator approval to install for all users. It creates a Start menu shortcut and offers a desktop shortcut and File Explorer actions. Running setup again updates the registered installation in place. Close the editor before updating or removing it.

Remove Caret through Windows Installed Apps or run the installed `uninstall.exe /uninstall /quiet` for unattended removal. The uninstaller keeps unrelated files and user sessions. Windows cleans up the running uninstaller's temporary file at the next restart.

Run `cargo test --locked -p caret-installer isolated_install_upgrade_and_uninstall -- --ignored` to exercise installation, upgrade and removal with a temporary current-user registry key and shortcuts in a temporary folder.

After packaging, run `cargo test --locked -p caret-installer packaged_dialog -- --ignored` to check the embedded files and the install, update and removal screens without starting an installation.

## Encrypted backups (optional)

The backup feature requires a local MongoDB instance. MongoDB is **not** required to use Caret — it's only needed if you want encrypted backups.

### Install MongoDB

**Option 1 — MSI installer (recommended)**

1. Download the MongoDB Community Server installer from [mongodb.com/try/download/community](https://www.mongodb.com/try/download/community)
2. Choose "Complete" during setup
3. Leave "Install MongoDB as a Service" checked — it will start automatically on boot
4. Finish the installer. That's it.

**Option 2 — winget**

```
winget install MongoDB.Server
```

**Option 3 — Docker**

```
docker run -d -p 27017:27017 --name mongodb mongo:latest
```

### Using backups

1. Open Caret and press `Ctrl+B` (or File → Backup Manager)
2. The default connection string `mongodb://localhost:27017` works out of the box if MongoDB is running locally
3. Enter an encryption password (minimum 8 characters) — this is never stored anywhere
4. Click "Backup Current Document" to create an encrypted backup
5. Select any backup from the list to restore or delete it

Your password is used to derive the encryption key. If you lose it, your backups cannot be recovered. This is by design.

## License

[GPL-3.0](LICENSE)
