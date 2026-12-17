# Harbor

A remote desktop manager for people who look after a lot of servers. It does the job of Microsoft's RDCMan, runs on Windows and Linux (macOS builds too), and is a native Rust app with no Electron or web UI.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/servers-dark.png">
  <img alt="Harbor's server list with two live sessions previewed on top, and servers grouped below with their connection state" src="docs/servers-light.png">
</picture>

## Features

**Your servers**
- Nested groups you can drag around, favorites, recent connections and search
- Set the user, display or gateway once on a group and every server inside uses it
- Imports RDCMan `.rdg` files and `.rdp` files
- Type any address in the search box to connect without saving it

**Sessions**
- Tabs you can reorder, full screen, or a separate window per server
- The remote desktop changes resolution to match the window, or you can scale it or scroll
- Live previews of everything you have open
- Reconnects by itself when the network drops
- Errors that say what to check, with the technical details one click away

**Local resources**
- Clipboard, sound, microphone, shared folders, printers and smart cards
- RD Gateway

**Looking after your list**
- Every change is written safely to disk, with dated backups you can restore from Settings
- Passwords are encrypted, with the key in your system's keychain when there is one
- Harbor remembers each server's certificate and warns you if it changes

![A remote session in Harbor with several other servers open in tabs](docs/session.png)

## Install

Download the [latest build](https://github.com/x7/harbor/releases/latest):

- **Windows:** `harbor-windows.exe`, no installer needed.
- **Linux (x86-64):** unpack `harbor-linux.tar.gz` and run `harbor`, or `install.sh` to add it to your app menu.
- **macOS:** `harbor-macos-arm.zip` for Apple silicon, `harbor-macos-intel.zip` for Intel. The app isn't notarized, so macOS will ask you to allow it in Privacy & Security the first time.

### From source

You need a current stable Rust, CMake and NASM. On Debian or Ubuntu:

```sh
sudo apt install cmake nasm pkg-config libasound2-dev libdbus-1-dev
```

Then, on any system:

```sh
git clone https://github.com/x7/harbor
cd harbor
cargo build --release
```

The program ends up in `target/release`. On macOS, `packaging/macos/bundle.sh` turns it into `dist/Harbor.app`.

## Coming from RDCMan

Press Ctrl+O and pick your `.rdg` file. Groups, servers and their settings come across. Saved passwords come across too if you import on the same Windows account that saved them, because RDCMan locks them to that account. Anywhere else, Harbor asks for them when you connect.

## Shortcuts

| Key | Action |
| --- | --- |
| Ctrl+K | Find a server, or connect to an address |
| Ctrl+1, 2, 3 | All servers, favorites, recent |
| Ctrl+N, Ctrl+G | New server, new group |
| Enter | Connect to the selected server |
| Ctrl+E, Ctrl+D | Edit it, add it to favorites |
| Ctrl+Alt+Enter | Full screen |
| Ctrl+Alt+Left, Right | Previous or next session |
| Ctrl+Alt+Home | Give the keyboard back to your computer |

The full list is in Settings, under Shortcuts.

## Where things are kept

| System | Folder |
| --- | --- |
| Windows | `%APPDATA%\Harbor` |
| macOS | `~/Library/Application Support/Harbor` |
| Linux | `~/.config/harbor` |

Set `HARBOR_HOME` to use another folder.

## What has been tested

Harbor is new. Everyday use has been tested on Linux and Windows against Windows Server 2022. The macOS version compiles but nobody has run it yet, and RD Gateway, microphone, printers and smart cards still need testing on real setups. Bug reports are very welcome.

## How it's built

| Folder | What it does |
| --- | --- |
| `core` | The server list, inherited settings, imports, backups and password encryption |
| `engine` | Runs RDP sessions on top of [IronRDP](https://github.com/Devolutions/IronRDP) |
| `app` | The window, drawn with [egui](https://github.com/emilk/egui) |
| `vendor` | IronRDP's folder sharing, with a fix for listing folders on Linux and macOS |

## License

[MIT](LICENSE). The bundled fonts, Hanken Grotesk and Geist Mono, are under the SIL Open Font License.
