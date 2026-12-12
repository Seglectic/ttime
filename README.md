# ttime

A Rust terminal clock inspired by [tty-clock](https://github.com/xorg62/tty-clock). Leave it in a big window for block digits, or shrink it into a corner. The face switches to half blocks, Braille, and finally plain text as space gets tight. Keypresses wake the clock between ticks.

![ttime showing 22:16:39 in blue block digits](docs/ttime.png)

## Install

With Rust and Cargo installed, build and launch the clock from a shell.

```sh
git clone https://github.com/Seglectic/ttime.git
cd ttime
./install.sh
ttime
```

The script installs the release binary in `~/.cargo/bin` by default. To try it from the checkout first, run `cargo run --release --locked`.

## At the keyboard

| Key | Action |
| --- | --- |
| `0`–`7` | Pick a color from your terminal palette |
| `b` / `x` | Toggle bold / border |
| `s` / `m` | Toggle seconds / experimental milliseconds |
| `t` | Switch between 12- and 24-hour time |
| `c` | Toggle centering |
| Arrow keys or `h` `j` `k` `l` | Move the clock when centering is off |
| `r` | Bounce the clock off the edges |
| `g` | Toggle Braille if the dots look odd in your font |
| `q`, Esc, or Ctrl-C | Quit |

## Settings

Start with `ttime --no-seconds` for hours and minutes, or `ttime -m --fps 30` for a small millisecond readout at the lower right of the digits. The fraction updates independently of the main face. Its refresh rate defaults to 30 FPS and accepts 1–120. Run `ttime --help` for all options.

The first launch creates `~/.config/ttime/config.toml`, or `$XDG_CONFIG_HOME/ttime/config.toml` if you set an absolute XDG config path. Command-line options override saved settings. Both CLI and keyboard changes carry over to the next run.
