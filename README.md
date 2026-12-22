<p align="center"><img src="ui/icon.svg" width="96" alt=""></p>
<h1 align="center">PortLens</h1>
<p align="center"><b>Port 3000 is taken. By which project?</b><br>
PortLens shows the project behind every port, not just "node.exe", and stops it in two clicks.<br>
Written in Rust, for Windows first.</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/dark.png">
  <img src="docs/light.png" alt="PortLens listing three ports with the project that uses each one">
</picture>

## What it does

- **Names the project.** It reads the folder a program was started from and finds your `package.json`, `Cargo.toml`, `pyproject.toml`, `go.mod`, `.git` and similar.
- **Stops the right thing.** It checks that the program is still the one you were shown before stopping it.
- **Leaves the system alone.** Windows' own programs, and ones it can't identify, have no Stop button.
- **Shows what is open to your network**, not only to your own computer.
- **Stays in the tray.** Closing the window keeps it running. Right-click the icon to quit.
- **Private.** No account and no tracking. Nothing is sent anywhere.

## Install

Download it from the [latest release](https://github.com/eregbene/portlens/releases/latest).

- **Windows (64-bit):** run the `-setup.exe` file. It is not code-signed, so Windows may show a SmartScreen warning.
- **Mac (untested):** the `.dmg` is for Apple chips only and does not run on Intel Macs. GitHub Actions builds it, but the app has not been tried on a Mac yet. It is not notarized, so macOS may refuse to open it.

To build it yourself you need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org):

```
npx @tauri-apps/cli@2 build
```

The installer appears in `target/release/bundle`.

## Command line

```
cargo install --path core

portlens              list the ports in use
portlens 3000         show what is using port 3000
portlens stop 3000    stop it, without asking again
```

Add `--all` to include system programs, or `--json` for scripts.

## Good to know

- Windows has no polite way to stop a background program, so Stop ends it immediately. Save your work first.
- Programs running as administrator can only be stopped if PortLens is too.
- Containers appear as Docker's own process. Stopping that affects every container, not just one.
- Only TCP ports are listed.

## Development

```
cargo test -p portlens    # finder and stop logic

# click through the real app (Windows)
npx @tauri-apps/cli@2 build --no-bundle --config docs/ui-check.json
node docs/ui-check.mjs target/release/portlens-app.exe
```

`core` finds and stops, `src-tauri` is the window and tray, and `ui` is plain HTML, CSS and JavaScript with no build step.

## License

[MIT](LICENSE)
