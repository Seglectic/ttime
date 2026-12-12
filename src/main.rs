mod config;
use chrono::{Local, Timelike};
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, queue,
    style::{Attribute, Color, Print, ResetColor, SetAttribute, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

// Each row uses three bits, from the left pixel to the right.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            SetAttribute(Attribute::Reset),
            ResetColor,
            Show,
            LeaveAlternateScreen
        );
        let _ = terminal::disable_raw_mode();
    }
}

// Four dot rows keep each Braille digit within one terminal line.
const BRAILLE_DIGITS: [[u8; 4]; 10] = [
    [7, 5, 5, 7],
    [2, 6, 2, 7],
    [6, 1, 2, 7],
    [7, 3, 1, 7],
    [5, 5, 7, 1],
    [7, 6, 1, 6],
    [4, 6, 5, 7],
    [7, 1, 2, 2],
    [7, 5, 7, 7],
    [7, 5, 3, 1],
];

fn braille_row(time: &str) -> String {
    // Unicode numbers dots down each column, with dots 7 and 8 on the bottom.
    const DOTS: [[u8; 2]; 4] = [[1, 8], [2, 16], [4, 32], [64, 128]];
    let mut line = String::new();
    for digit in time.bytes() {
        if digit == b':' {
            line.push('⠅');
            continue;
        }
        let glyph = BRAILLE_DIGITS[(digit - b'0') as usize];
        for left in [0, 2] {
            let mut cell = 0u8;
            for (y, dots) in DOTS.iter().enumerate() {
                for (x, dot) in dots.iter().enumerate() {
                    let column = left + x;
                    if column < 3 && glyph[y] & (4 >> column) != 0 {
                        cell |= dot;
                    }
                }
            }
            line.push(char::from_u32(0x2800 + u32::from(cell)).unwrap());
        }
    }
    line
}

fn narrow_time(time: &str, cols: usize) -> String {
    if time.len() <= cols {
        return time.to_owned();
    }
    let digits = time.replace(':', "");
    if digits.len() <= cols {
        return digits;
    }
    if cols >= 5 {
        return time[..5].to_owned();
    }
    if cols == 4 {
        return digits[..4].to_owned();
    }
    time[..cols.min(2)].to_owned()
}

fn face(time: &str, braille: bool, cols: u16, rows: u16) -> Vec<String> {
    let pixels = time
        .bytes()
        .map(|b| if b == b':' { 1 } else { 3 })
        .sum::<u16>();
    let gaps = time.len() as u16 - 1;
    let compact = cols < pixels * 2 + gaps || rows < 5;
    let (width, height) = if compact {
        (pixels + gaps, 3)
    } else {
        (pixels * 2 + gaps, 5)
    };
    let mut lines = Vec::new();
    if cols < width || rows < height {
        let dot_width = (pixels + gaps).div_ceil(2);
        if braille && cols >= dot_width && rows > 0 {
            lines.push(braille_row(time));
        } else if rows > 0 && cols > 0 {
            lines.push(narrow_time(time, usize::from(cols)));
        }
    } else {
        for row in 0..height {
            let mut line = String::new();
            for digit in time.bytes() {
                let colon = digit == b':';
                let glyph = if colon {
                    [0, 1, 0, 1, 0]
                } else {
                    DIGITS[(digit - b'0') as usize]
                };
                let top = usize::from(if compact { row * 2 } else { row });
                for bit in (0..if colon { 1 } else { 3 }).rev() {
                    let upper = glyph[top] & (1 << bit) != 0;
                    if compact {
                        // Two vertical pixels share a terminal cell in the small face.
                        let lower = glyph
                            .get(top + 1)
                            .is_some_and(|bits| bits & (1 << bit) != 0);
                        line.push(match (upper, lower) {
                            (true, true) => '█',
                            (true, false) => '▀',
                            (false, true) => '▄',
                            (false, false) => ' ',
                        });
                    } else {
                        line.push_str(if upper { "██" } else { "  " });
                    }
                }
                line.push(' ');
            }
            line.pop();
            lines.push(line);
        }
    }
    lines
}

const HELP: &str = "ttime [OPTIONS]
  -s, --seconds             Show seconds (default)
      --no-seconds          Hide seconds and milliseconds
  -m, --milliseconds        Show experimental milliseconds (implies seconds)
      --fps N               Millisecond refresh rate, 1–120 (default 30)
  -C, --color N             ANSI color, 0–7
  -b, --bold                Bold digits
  -c, --center              Center clock (default)
      --free                Start at the upper left
  -r, --rebound             Bounce around the terminal
  -x, --box                 Draw a border
  -t, --twelve              Use 12-hour time
      --no-braille          Use text for tiny digits
  -h, --help                Show help
  -v, --version             Show version

Config: $XDG_CONFIG_HOME/ttime/config.toml or ~/.config/ttime/config.toml
CLI options override saved values. Changes are saved automatically.

Keys (case insensitive)
  0–7 color    B bold     C center    R rebound    X box
  H/J/K/L or arrows move when uncentered    T 12/24-hour
  S seconds    M milliseconds    G Braille    Q/Esc/Ctrl-C quit";

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    x: u16,
    y: u16,
    seconds: bool,
    millis: bool,
    braille: bool,
    center: bool,
    rebound: bool,
    border: bool,
    twelve: bool,
    bold: bool,
    color: Option<u8>,
    fps: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            seconds: true,
            millis: false,
            braille: true,
            center: true,
            rebound: false,
            border: false,
            twelve: false,
            bold: false,
            color: None,
            fps: 30,
        }
    }
}

impl Options {
    fn parse(mut o: Self) -> Result<Self, String> {
        let mut args: std::collections::VecDeque<_> = std::env::args().skip(1).collect();
        while let Some(mut arg) = args.pop_front() {
            // Short flags may be grouped. -C consumes the rest of its group as a value.
            if arg.starts_with('-') && !arg.starts_with("--") && arg.is_ascii() && arg.len() > 2 {
                let tail = arg.split_off(2);
                args.push_front(if arg == "-C" {
                    tail
                } else {
                    format!("-{tail}")
                });
            }
            let (flag, value) = arg
                .split_once('=')
                .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
            if value.is_some() && !matches!(flag, "--color" | "--fps") {
                return Err(format!("{flag} does not take an attached value"));
            }
            match flag {
                "--help" | "-h" => {
                    println!("{HELP}");
                    std::process::exit(0);
                }
                "--version" | "-v" => {
                    println!("ttime {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0);
                }
                "--seconds" | "-s" => o.seconds = true,
                "--no-seconds" => {
                    o.seconds = false;
                    o.millis = false;
                }
                "--milliseconds" | "-m" => {
                    o.millis = true;
                    o.seconds = true;
                }
                "--center" | "-c" => {
                    o.center = true;
                    o.rebound = false;
                }
                "--free" => {
                    o.center = false;
                    o.rebound = false;
                }
                "--rebound" | "-r" => {
                    o.center = false;
                    o.rebound = true;
                }
                "--bold" | "-b" => o.bold = true,
                "--twelve" | "-t" => o.twelve = true,
                "--box" | "-x" => o.border = true,
                "--no-braille" => o.braille = false,
                "--color" | "-C" | "--fps" => {
                    let n = value
                        .map(str::to_owned)
                        .or_else(|| args.pop_front())
                        .and_then(|s| s.parse::<u32>().ok());
                    match (flag, n) {
                        ("--fps", Some(v @ 1..=120)) => o.fps = v,
                        ("--fps", _) => {
                            return Err("--fps requires an integer from 1 to 120".into());
                        }
                        (_, Some(v @ 0..=7)) => o.color = Some(v as u8),
                        _ => return Err("--color requires an integer from 0 to 7".into()),
                    }
                }
                _ => return Err(format!("unknown option {arg}")),
            }
        }
        Ok(o)
    }
}

#[derive(Default)]
struct Position {
    x: u16,
    y: u16,
    left: bool,
    up: bool,
}

fn bounce(pos: &mut u16, backwards: &mut bool, limit: u16) {
    if *pos >= limit {
        *backwards = true;
    }
    if *pos == 0 {
        *backwards = false;
    }
    *pos = pos
        .saturating_add_signed(if *backwards { -1 } else { 1 })
        .min(limit);
}

struct Fraction {
    x: u16,
    y: u16,
    dots: bool,
}

fn draw(
    out: &mut impl Write,
    o: &Options,
    pos: &mut Position,
    size: (u16, u16),
    time: &str,
    pm: bool,
    moving: bool,
) -> io::Result<Option<Fraction>> {
    let (cols, rows) = size;
    let pad = u16::from(o.border && cols >= 6 && rows >= 3);
    let available = cols - 2 * pad;
    let height = rows - 2 * pad;
    let mut lines = face(time, o.braille, available, height);
    let mut w = lines.first().map_or(0, |s| s.chars().count() as u16);
    let mut h = lines.len() as u16;
    if o.twelve && h < height && available >= 2 {
        lines.push(if pm { "PM".into() } else { "AM".into() });
        h += 1;
        w = w.max(2);
    }
    let fraction = if o.millis && w >= 4 && h < height {
        let dots = o.braille && h >= 3 && w >= 7;
        let slot = Fraction {
            x: w - if dots { 7 } else { 4 },
            y: h,
            dots,
        };
        h += 1;
        Some(slot)
    } else {
        None
    };
    let outer_w = w + 2 * pad;
    let outer_h = h + 2 * pad;
    let xmax = cols - outer_w;
    let ymax = rows - outer_h;
    if o.center {
        pos.x = xmax / 2;
        pos.y = ymax / 2;
    } else if moving && o.rebound {
        bounce(&mut pos.x, &mut pos.left, xmax);
        bounce(&mut pos.y, &mut pos.up, ymax);
    } else {
        pos.x = pos.x.min(xmax);
        pos.y = pos.y.min(ymax);
    }
    queue!(out, Clear(ClearType::All), SetAttribute(Attribute::Reset))?;
    if let Some(c) = o.color {
        queue!(out, SetForegroundColor(Color::AnsiValue(c)))?;
    }
    if o.bold {
        queue!(out, SetAttribute(Attribute::Bold))?;
    }
    let x = pos.x + pad;
    let y = pos.y + pad;
    if pad == 1 {
        let edge = "─".repeat(w as usize);
        queue!(
            out,
            MoveTo(pos.x, pos.y),
            Print(format!("┌{edge}┐")),
            MoveTo(pos.x, y + h),
            Print(format!("└{edge}┘"))
        )?;
        for row in y..y + h {
            queue!(
                out,
                MoveTo(pos.x, row),
                Print("│"),
                MoveTo(x + w, row),
                Print("│")
            )?;
        }
    }
    for (i, line) in lines.iter().enumerate() {
        queue!(out, MoveTo(x, y + i as u16), Print(line))?;
    }
    Ok(fraction.map(|f| Fraction {
        x: x + f.x,
        y: y + f.y,
        ..f
    }))
}

fn main() -> io::Result<()> {
    let (mut config, saved) = config::Config::load();
    let mut o = Options::parse(saved).unwrap_or_else(|e| {
        eprintln!("ttime: {e}\nTry --help for usage.");
        std::process::exit(2)
    });
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other("ttime requires an interactive terminal"));
    }
    config.save(&o);
    let result = run(&mut o, &mut config);
    if let Some(warning) = config.warning {
        eprintln!("ttime: {warning}");
    }
    result
}

fn run(o: &mut Options, config: &mut config::Config) -> io::Result<()> {
    terminal::enable_raw_mode()?;
    let _screen = Screen;
    let mut out = io::stdout().lock();
    execute!(out, EnterAlternateScreen, Hide)?;
    let mut pos = Position {
        x: o.x,
        y: o.y,
        ..Position::default()
    };
    let mut moved = false;
    let mut size = terminal::size()?;
    let mut dirty = true;
    let mut previous = -1;
    let mut slot = None;
    let mut last_fraction = None;
    let mut next_move = Instant::now() + Duration::from_secs(1);
    loop {
        let sampled_at = Instant::now();
        let now = chrono::Utc::now();
        let period = if o.seconds { 1 } else { 60 };
        let tick = now.timestamp().div_euclid(period);
        let moving = o.rebound && Instant::now() >= next_move;
        if moving {
            next_move = Instant::now() + Duration::from_secs(1);
        }
        let full = dirty || previous != tick || moving;
        if full {
            let local = now.with_timezone(&Local);
            let hour = if o.twelve {
                local.hour12().1
            } else {
                local.hour()
            };
            let mut time = format!("{hour:02}:{:02}", local.minute());
            if o.seconds {
                time.push_str(&format!(":{:02}", local.second()));
            }
            slot = draw(
                &mut out,
                o,
                &mut pos,
                size,
                &time,
                local.hour() >= 12,
                moving,
            )?;
            if moved {
                (o.x, o.y) = (pos.x, pos.y);
                moved = false;
            }
            if dirty {
                config.save(o);
            }
            last_fraction = None;
            previous = tick;
            dirty = false;
        }
        if let Some(f) = &slot {
            let ms = now.timestamp_subsec_millis();
            if last_fraction != Some(ms) {
                let digits = format!("{ms:03}");
                if f.dots {
                    queue!(
                        out,
                        MoveTo(f.x, f.y),
                        Print("⡀"),
                        Print(braille_row(&digits))
                    )?;
                } else {
                    queue!(out, MoveTo(f.x, f.y), Print("."), Print(digits))?;
                }
                last_fraction = Some(ms);
            }
        }
        out.flush()?;
        let interval = if slot.is_some() {
            1_000_000_000 / i64::from(o.fps)
        } else {
            period * 1_000_000_000
        };
        let epoch = now.timestamp() * 1_000_000_000 + i64::from(now.timestamp_subsec_nanos());
        let mut wait = Duration::from_nanos((interval - epoch.rem_euclid(interval)) as u64);
        wait = wait.saturating_sub(sampled_at.elapsed());
        if o.rebound {
            wait = wait.min(next_move.saturating_duration_since(Instant::now()));
        }
        if !event::poll(wait)? {
            continue;
        }
        match event::read()? {
            Event::Resize(w, h) => {
                size = (w, h);
                dirty = true;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                let code = match k.code {
                    KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
                    other => other,
                };
                match code {
                    KeyCode::Esc | KeyCode::Char('q') => break,
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Char(c @ '0'..='7') => o.color = Some(c as u8 - b'0'),
                    KeyCode::Char('b') => o.bold = !o.bold,
                    KeyCode::Char('g') => o.braille = !o.braille,
                    KeyCode::Char('x') => o.border = !o.border,
                    KeyCode::Char('t') => o.twelve = !o.twelve,
                    KeyCode::Char('s') => {
                        o.seconds = !o.seconds;
                        if !o.seconds {
                            o.millis = false;
                        }
                    }
                    KeyCode::Char('m') => {
                        o.millis = !o.millis;
                        if o.millis {
                            o.seconds = true;
                        }
                    }
                    KeyCode::Char('c') => {
                        o.center = !o.center;
                        if o.center {
                            o.rebound = false;
                        }
                    }
                    KeyCode::Char('r') => {
                        o.rebound = !o.rebound;
                        if o.rebound {
                            o.center = false;
                            next_move = Instant::now() + Duration::from_secs(1);
                        }
                    }
                    KeyCode::Left | KeyCode::Char('h') if !o.center => {
                        moved = true;
                        pos.x = pos.x.saturating_sub(1)
                    }
                    KeyCode::Right | KeyCode::Char('l') if !o.center => {
                        moved = true;
                        pos.x = pos.x.saturating_add(1)
                    }
                    KeyCode::Up | KeyCode::Char('k') if !o.center => {
                        moved = true;
                        pos.y = pos.y.saturating_sub(1)
                    }
                    KeyCode::Down | KeyCode::Char('j') if !o.center => {
                        moved = true;
                        pos.y = pos.y.saturating_add(1)
                    }
                    _ => continue,
                }
                dirty = true;
            }
            _ => {}
        }
    }
    Ok(())
}
