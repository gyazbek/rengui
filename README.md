# RenGUI

Rename a batch of files on Windows, Linux or macOS by highlighting text in one filename.
RenGUI shows the matching text and proposed names side by side before changing anything.

![RenGUI highlighting different take numbers in a fictional sound library and previewing six shorter filenames](preview.png)

## Install

Download the archive for Windows x64, Linux x64 or macOS (Intel or Apple Silicon)
from [GitHub Releases](https://github.com/gyazbek/rengui/releases) and extract it.
No Rust installation is needed. On macOS, launch the executable from Terminal;
it is not a notarized app bundle.

Alternatively, with Rust 1.89 or newer and the [build prerequisites](#build-from-source),
install from crates.io:

```sh
cargo install rengui --locked
```

## Try it

1. Run `rengui` after installing with Cargo, or launch the extracted
   `rengui.exe` on Windows or `./rengui` on Linux and macOS. The app opens the working directory.
   Click **Open folder** or pass a folder as the first argument.
2. Drag over ` - take ` in a **Current name**, including both spaces. Click
   **To end \*** to include the take number, or type ` - take *` in **Find**.
3. Leave **Replace with** blank to remove the highlighted text, or enter a replacement.
4. Check the **Preview**, uncheck any files to skip, then click **Rename**.

### Examples

| Original name | Find | Replace with | Preview |
| --- | --- | --- | --- |
| `01 Moonrise - take 03.wav` | ` - take *` | *(empty)* | `01 Moonrise.wav` |
| `02 Paper Planets - take 12.wav` | ` - take *` | ` (mix)` | `02 Paper Planets (mix).wav` |
| `Blue Orbit - mix.2.wav` | ` - mix.2` | *(empty)* | `Blue Orbit.wav` |
| `Nightfall - take 04 by Nova.wav` | ` by *` | *(empty)* | `Nightfall - take 04.wav` |

`*` matches as much text as possible, including spaces. Everything else is literal.
Matching is case-sensitive and replaces all matches before the final extension.
Include a leading space in **Find** if you want to remove it too.

## Safety and undo

- Only regular files in the selected folder are listed. Subfolders are not scanned.
- Invalid names and conflicting targets block the batch. Existing files are never overwritten.
- If a move fails, RenGUI stops and reports how many files moved. A batch is not atomic.
- **Undo last rename** reverses the last batch, including a partially completed batch.
  Switching folders or closing the app clears undo.
- RenGUI checks file identity before undoing. Windows uses file IDs and handles.
  Linux and macOS check the device and inode again immediately before each move.
  Avoid changing files in another app during a batch: on Unix the source check
  and rename are separate operations. If the filesystem does not support
  exclusive renaming, the operation fails rather than overwriting a file.

## Build from source

Install [stable Rust](https://www.rust-lang.org/tools/install) and your platform's build tools:

- **Windows:** MSVC C++ build tools.
- **Linux:** a C compiler, `pkg-config` and desktop libraries. On Ubuntu, install
  `build-essential pkg-config libwayland-dev libxkbcommon-dev libx11-dev libegl-dev`.
  Run in a Wayland or X11 session with an XDG desktop portal for the folder picker.
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).

From the project directory:

```sh
cargo build --release --locked
cargo test --release --locked
```

Find the executable in `target/release`, or use `cargo install --path . --locked`
to run `rengui` from any folder with Cargo's bin directory on your PATH.

## License

[MIT](LICENSE)
