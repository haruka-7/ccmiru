# Installation

## Requirements

- **OS**: Linux, macOS or Windows (x86_64; ARM64 on Linux and macOS). Windows binaries run natively; under WSL, ccmiru can watch either the Linux or the Windows `.claude` folder.
- **Rust 1.82 or newer** to build from source (not needed for the prebuilt binaries).
- **`curl`** for the OAuth usage source and the new-version check (both optional, see [Usage limits](Usage-Limits.md) and [Updating](#updating)).
- An existing **Claude Code** installation with a `.claude` folder.

## One-line installers

On Linux and macOS (x86_64 and ARM):

```sh
curl --proto =https --tlsv1.2 -LsSf https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.sh | sh
```

On Windows:

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/haruka-7/ccmiru/releases/latest/download/ccmiru-installer.ps1 | iex"
```

The scripts (in [`install/`](https://github.com/haruka-7/ccmiru/tree/main/install)) download the archive for your platform, check its SHA-256 checksum and install `ccmiru` in `$XDG_BIN_HOME`, `$XDG_DATA_HOME/../bin` or `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows). They never edit your profile or `PATH`: if the folder is not in your `PATH`, they print the line to add. Set `CCMIRU_INSTALL_DIR` to install somewhere else.

## Prebuilt binaries

The `.tar.gz` (Linux, macOS) and `.zip` (Windows) archives for x86_64 and ARM64, with their `.sha256` files, are attached to each [release](https://github.com/haruka-7/ccmiru/releases).

```bash
sha256sum -c ccmiru-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf ccmiru-x86_64-unknown-linux-gnu.tar.gz
./ccmiru --version
```

## From crates.io

```bash
cargo install ccmiru
ccmiru
```

`cargo install` puts the binary in `~/.cargo/bin`; make sure that directory is in your `PATH`.

## From a clone of the repository

```bash
git clone https://github.com/haruka-7/ccmiru.git
cd ccmiru
cargo install --path .
```

To update later: `git pull` then `cargo install --path .` again.

## Native Windows binary

The code has no platform-specific dependency. With Rust installed on Windows:

```powershell
cargo install --path .
```

## Under WSL, to watch Windows sessions

Nothing to configure: under WSL, ccmiru automatically finds the Windows `.claude` folder (`/mnt/c/Users/<name>/.claude`) and checks PIDs with `tasklist.exe`.

If several Windows profiles have a `.claude` folder, ccmiru picks the one whose `sessions/` directory was modified most recently. You can always override the choice:

```bash
ccmiru --claude-dir /mnt/c/Users/Alice/.claude
```

## Which `.claude` folder is used?

In order:

1. `--claude-dir <path>`;
2. the `CCMIRU_CLAUDE_DIR` environment variable;
3. the `CLAUDE_CONFIG_DIR` environment variable;
4. under WSL, the most recently used Windows `.claude` under `/mnt/c/Users/*`;
5. `~/.claude`.

The folder must contain a `projects/` or a `sessions/` directory, otherwise ccmiru refuses to start with an explicit error.

## Updating

When a newer release exists, the header shows `⬆ x.y.z available · ccmiru update`. ccmiru makes **one request to GitHub at startup** (the `releases/latest` page, in the background; a failure is silent). Disable it with `--no-update-check` or `CCMIRU_NO_UPDATE_CHECK=1`.

```sh
ccmiru update       # asks for confirmation first
ccmiru update -y    # no question, for scripts
```

A binary installed with `cargo install` is updated with `cargo install ccmiru --locked`; otherwise ccmiru reruns the installer script in the folder of the current binary. Versions 0.1.6 and earlier cannot do this: rerun the installation command once.

## Uninstall

```bash
cargo uninstall ccmiru
```

or simply delete the binary (`~/.local/bin/ccmiru` for the installers).
