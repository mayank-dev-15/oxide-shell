# Oxide Shell

A Windows shell replacement written in Rust, styled with a macOS/iOS feel:
frosted glass surfaces, rounded shapes, eased animations, a floating dock, and
a Finder-style file explorer with traffic-light controls.

Two executables:

| Binary | Role |
| --- | --- |
| `oxide-shell.exe` | Desktop window, floating dock taskbar, start menu popup |
| `oxide-explorer.exe` | File explorer window with sidebar, sorting and file operations |

## Download and run

Grab `oxide-shell.exe` and `oxide-explorer.exe` from
[Releases](https://github.com/mayank-dev-15/oxide-shell/releases). They are
statically linked: no installer, no runtime, no dependencies beyond Windows
itself. Double-click or run from a terminal.

## Look and feel

- Frosted glass panels: Windows 11 acrylic/mica via the DWM backdrop API,
  with alpha-blended tints on top. Rounded window corners through DWM.
- The explorer is frameless with macOS-style traffic lights (close, minimize,
  zoom), a draggable title strip, and a places sidebar.
- The taskbar is a floating rounded dock with a start orb, per-window buttons
  and a clock; the start menu slides up and fades in.
- Motion runs on an in-house animation engine (eased curves: out-cubic,
  in-out-cubic, out-quint, out-back, out-elastic) driven by a 16 ms timer that
  only runs while something is animating.

## Speed

- Directory listings, sorting and history in a portable core with zero-copy
  UTF-16 conversion.
- Copies go through `CopyFileExW`, so Windows can use server-side copy on
  shares, block cloning on ReFS, and sequential read hints; a 4 MB buffered
  fallback covers other hosts.
- Double-buffered painting: every window draws off-screen and blits once.
- Release builds: `opt-level = 3`, thin LTO, stripped symbols.

## Layout

```
crates/
  shellcore/   portable model (entries, history, config, animation, file ops)
               + Win32 glue (glass, gradients, blending, drawing)
  explorer/    oxide-explorer.exe
  desktop/     oxide-shell.exe (desktop, dock, start menu)
```

`shellcore` builds and is unit-tested on any host. The GUI crates are Windows
programs; on other hosts they compile to a stub that explains this.

## Build from source

```powershell
cargo test
cargo build --release
```

Cross-compile from Linux (compile check only):

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## Explorer

- Double-click a folder to navigate, a file to open it with its default app.
- Back/forward/up toolbar buttons; `Alt+Left`/`Alt+Right`; `Backspace` up.
- Click column headers to sort by name, size or modified time.
- `Enter` opens, `Delete` deletes (with confirmation), `F5` refreshes.
- Right-click: New folder / Refresh / Duplicate / Delete.
- Arrow keys, Home/End, Page Up/Down, mouse wheel (animated scrolling).

## Desktop, dock and start menu

- Desktop icons from your Desktop and Public Desktop folders; double-click to
  launch. Refreshes every 5 seconds.
- The dock is an appbar that reserves screen space; it lists every top-level
  window and activates it on click.
- Start menu lists programs from your Start Menu folders; `Ctrl+Esc` toggles.
- `[taskbar] height = 64` in `%APPDATA%\OxideShell\config.ini` sizes the dock.

### Using it as the real shell

```powershell
.\oxide-shell.exe --register-shell     # sets HKCU Winlogon Shell to this exe
.\oxide-shell.exe --unregister-shell   # restores explorer.exe
```

Sign out and back in to apply. Keep a way back: `Ctrl+Shift+Esc` opens Task
Manager, where you can start `explorer.exe` and undo the registry value
(`HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon`, `Shell`). Test in
a VM first.

## Verification status

- `shellcore` logic (sorting, history, config, animation curves, UTF-16, file
  copy safety) is covered by 20 unit tests and runs on Linux.
- The Win32 GUI code is compile-verified for `x86_64-pc-windows-gnu` and the
  executables are dependency-checked (Windows system DLLs only), but the GUI
  was not executed in the development environment. Run it on a Windows machine
  or VM before relying on it, especially before registering it as your shell.

## License

MIT. See [LICENSE](LICENSE).
