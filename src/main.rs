mod campaign;
mod data;
mod game;
mod gfx;
mod input;
mod levels;
mod save;
mod sprites;
mod startup;
mod waves;
mod world;

use game::Game;
use gfx::Screen;
use input::{handle_event, parse_input, parse_input_flush};
use std::io::{BufWriter, IsTerminal, Write};
use std::time::{Duration, Instant};

// Terminal raw-mode via libc

#[cfg(unix)]
mod term {
    use libc::{
        fd_set, select, tcgetattr, tcsetattr, termios, timeval, ECHO, FD_ISSET, FD_SET, FD_ZERO,
        ICANON, ISIG, STDIN_FILENO, TCSADRAIN,
    };
    use std::mem::MaybeUninit;
    use std::time::Duration;

    pub struct RawMode {
        old: termios,
    }

    impl RawMode {
        pub fn enter() -> Option<Self> {
            unsafe {
                let mut t = MaybeUninit::<termios>::zeroed().assume_init();
                if tcgetattr(STDIN_FILENO, &mut t) != 0 {
                    return None;
                }
                let old = t;
                t.c_lflag &= !(ICANON | ECHO | ISIG);
                t.c_cc[libc::VMIN] = 1;
                t.c_cc[libc::VTIME] = 0;
                tcsetattr(STDIN_FILENO, TCSADRAIN, &t);
                Some(Self { old })
            }
        }
    }
    impl Drop for RawMode {
        fn drop(&mut self) {
            unsafe {
                tcsetattr(STDIN_FILENO, TCSADRAIN, &self.old);
            }
        }
    }

    /// Non-blocking read from stdin. Returns bytes read (0 if none available).
    pub fn read_stdin_nonblock(buf: &mut [u8]) -> usize {
        unsafe {
            let mut fds: fd_set = std::mem::zeroed();
            FD_ZERO(&mut fds);
            FD_SET(STDIN_FILENO, &mut fds);
            let mut tv = timeval {
                tv_sec: 0,
                tv_usec: 0,
            };
            let r = select(
                STDIN_FILENO + 1,
                &mut fds,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut tv,
            );
            if r <= 0 || !FD_ISSET(STDIN_FILENO, &fds) {
                return 0;
            }
            let n = libc::read(
                STDIN_FILENO,
                buf.as_mut_ptr() as *mut libc::c_void,
                buf.len(),
            );
            if n <= 0 {
                0
            } else {
                n as usize
            }
        }
    }

    /// Sleep up to `dur`, waking early if stdin becomes readable.
    pub fn sleep_or_input(dur: Duration) {
        unsafe {
            let mut fds: fd_set = std::mem::zeroed();
            FD_ZERO(&mut fds);
            FD_SET(STDIN_FILENO, &mut fds);
            let mut tv = timeval {
                tv_sec: dur.as_secs().try_into().unwrap_or(libc::time_t::MAX),
                tv_usec: dur.subsec_micros() as _,
            };
            select(
                STDIN_FILENO + 1,
                &mut fds,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut tv,
            );
        }
    }
}

#[cfg(unix)]
use term::*;

/// Set the initial frame rate with `TERMIGATE_TD_FPS`. A non-positive value
/// uncaps the loop. Changing the limit in Settings replaces the override.
fn fps_override() -> Option<f64> {
    match std::env::var("TERMIGATE_TD_FPS")
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
    {
        Some(fps) if fps.is_finite() => Some(fps.max(0.0)),
        _ => None,
    }
}

fn terminal_size() -> (usize, usize) {
    #[cfg(unix)]
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) == 0 {
            if ws.ws_col > 0 && ws.ws_row > 0 {
                return (ws.ws_col as usize, ws.ws_row as usize);
            }
        }
    }
    (160, 50)
}

#[cfg(target_os = "linux")]
fn launch_in_terminal() -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    let executable = std::env::current_exe()?;
    for (program, separator) in [
        ("xdg-terminal-exec", "--"),
        ("x-terminal-emulator", "-e"),
        ("gnome-terminal", "--"),
        ("konsole", "-e"),
        ("kitty", "--"),
        ("foot", "--"),
        ("alacritty", "-e"),
        ("xterm", "-e"),
    ] {
        let error = std::process::Command::new(program)
            .arg(separator)
            .arg(&executable)
            .args(std::env::args_os().skip(1))
            .env("TERMIGATE_TD_TERMINAL_LAUNCHED", "1")
            .exec();
        if error.kind() != std::io::ErrorKind::NotFound {
            return Err(error);
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "No terminal launcher found. Open a terminal and run ./termigate-td.",
    ))
}

fn run_terminal(level: Option<usize>) -> i32 {
    let input_tty = std::io::stdin().is_terminal();
    let output_tty = std::io::stdout().is_terminal();
    if !input_tty || !output_tty {
        #[cfg(target_os = "linux")]
        if !input_tty
            && !output_tty
            && (std::env::var_os("DISPLAY").is_some()
                || std::env::var_os("WAYLAND_DISPLAY").is_some())
            && std::env::var_os("TERMIGATE_TD_TERMINAL_LAUNCHED").is_none()
        {
            if let Err(error) = launch_in_terminal() {
                eprintln!("Could not open the game in a terminal: {error}");
            }
            return 1;
        }
        eprintln!("Run this in a real terminal.");
        return 1;
    }

    let _raw = match RawMode::enter() {
        Some(r) => r,
        None => {
            eprintln!("Failed to set raw mode.");
            return 1;
        }
    };

    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    // Enter alt screen, hide cursor, enable mouse. Turn off alternate scroll so
    // terminals that reserve Shift (foot) don't translate Shift+wheel into
    // arrow keys; wheel input belongs to the game.
    out.write_all(
        b"\x1b[?1049h\x1b[?25l\x1b[?7l\x1b[?1000h\x1b[?1003h\x1b[?1006h\x1b[?1007l\x1b[2J",
    )
    .unwrap();
    out.flush().unwrap();

    let (cols, rows) = terminal_size();
    let mut screen = Screen::new(cols, rows);
    let mut scene_screen = Screen::new_scaled(cols, rows, 2);
    let mut sprites = sprites::load_all();
    let mut game = Game::new(cols, rows);
    game.load_progress();
    match level {
        Some(index) => game.begin_run(index),
        None => {
            game.open_kingdom();
            game.frame_startup_fountain(cols, rows);
        }
    }

    game.fps_override = fps_override();
    let mut last = Instant::now();
    let mut intro_elapsed = level.is_none().then_some(Duration::ZERO);
    let mut intro_speed = 1.0;
    let mut fps_acc = 0u32;
    let mut fps_t = Instant::now();
    let mut ibuf = Vec::<u8>::new();
    let mut ibuf_touched = Instant::now();
    let mut read_buf = [0u8; 4096];
    let mut running = true;
    let mut render_failed = false;

    while running {
        let (nc, nr) = terminal_size();
        if nc != screen.cols || nr != screen.rows {
            screen.resize(nc, nr);
            scene_screen.resize(nc, nr);
            if intro_elapsed.is_some() {
                game.frame_startup_fountain(nc, nr);
            } else {
                game.layout(nc, nr);
            }
            out.write_all(b"\x1b[2J").unwrap();
        }

        let mut got_input = false;
        loop {
            let n = read_stdin_nonblock(&mut read_buf);
            if n == 0 {
                break;
            }
            got_input = true;
            ibuf.extend_from_slice(&read_buf[..n]);
        }
        if got_input {
            ibuf_touched = Instant::now();
        }
        // A lone ESC is ambiguous: it may be the Esc key or the start of an
        // escape sequence split across reads. Give sequences a moment to
        // arrive, then treat the remaining byte as Esc.
        let flush_lone_esc =
            !ibuf.is_empty() && ibuf_touched.elapsed() >= Duration::from_millis(25);
        let (evs, leftover) = if flush_lone_esc {
            parse_input_flush(&ibuf)
        } else {
            parse_input(&ibuf)
        };
        ibuf = leftover;
        for ev in &evs {
            if intro_elapsed.is_some() && !game.menu_open() {
                match ev {
                    input::Event::Key(key) if key.eq_ignore_ascii_case("q") || key == "ctrl+c" => {}
                    input::Event::Key(_) => {
                        intro_speed = 2.5;
                        continue;
                    }
                    input::Event::Mouse { .. } => continue,
                }
            }
            if !handle_event(&mut game, ev) {
                running = false;
                break;
            }
        }

        if !running {
            break;
        }
        let fps_cap = game.fps_override.unwrap_or(f64::from(game.fps_limit));
        if let Some(wait) = (fps_cap > 0.0)
            .then(|| Duration::try_from_secs_f64(1.0 / fps_cap).ok())
            .flatten()
            .and_then(|period| last.checked_add(period))
            .and_then(|deadline| deadline.checked_duration_since(Instant::now()))
        {
            sleep_or_input(wait);
            continue;
        }
        let now = Instant::now();
        let frame_time = now - last;
        let dt = frame_time.as_secs_f32().min(0.1);
        let intro_was_playing = intro_elapsed.is_some();
        intro_elapsed = intro_elapsed
            .map(|elapsed| elapsed + frame_time.mul_f64(intro_speed))
            .filter(|elapsed| *elapsed < startup::DURATION);
        if intro_was_playing && intro_elapsed.is_none() {
            game.first_run_tutorial();
        }
        last = now;
        game.update(dt);
        if let Some(elapsed) = intro_elapsed.filter(|_| !game.too_small) {
            game.draw_startup(
                &mut screen,
                &mut scene_screen,
                &mut sprites,
                elapsed.as_secs_f32(),
            );
            game.draw_menu(&mut screen);
        } else {
            game.draw(&mut screen, &mut scene_screen, &mut sprites);
        }
        if let Err(error) = screen.present(&mut out) {
            eprintln!("Failed to render terminal frame: {error}");
            render_failed = true;
            break;
        }

        fps_acc += 1;
        let elapsed = fps_t.elapsed().as_secs_f32();
        if elapsed >= 0.5 {
            game.fps = fps_acc as f32 / elapsed;
            fps_acc = 0;
            fps_t = Instant::now();
        }
    }

    game.finish_endless();
    game.save_progress();
    let restore_result = out
        .write_all(
            b"\x1b[0m\x1b[?1006l\x1b[?1003l\x1b[?1000l\x1b[?1007h\x1b[?7h\x1b[?25h\x1b[?1049l",
        )
        .and_then(|()| out.flush());
    let restore_failed = restore_result.is_err();
    if let Err(error) = restore_result {
        eprintln!("Failed to restore terminal output: {error}");
    }
    if render_failed || restore_failed {
        1
    } else {
        0
    }
}

fn main() {
    let mut level = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("Termigate TD - terminal tower defense");
                println!(
                    "Usage: termigate-td [--level N]\n       termigate-td --help\n\n\
                     --level N begins campaign level N (1-{}) in its Prepare phase.\n\
                     Without it the game opens in the kingdom hub.\n\
                     \n\
                     Progress is saved to $XDG_DATA_HOME/termigate-td/progress.txt\n\
                     (or ~/.local/share/termigate-td/progress.txt). Set TERMIGATE_TD_SAVE to\n\
                     override the path. The Settings menu can reset all progress after a\n\
                     confirmation step.\n\
                     \n\
                     Run in a truecolor terminal. Map: 40x20 tiles. Mouse: click a tower card,",
                    crate::levels::LEVELS.len()
                );
                println!(
                    "click the battlefield to build, right-click to cancel build and observe,"
                );
                println!("right-drag or two-finger scroll / mouse wheel to pan. Alt+wheel or a");
                println!("sideways two-finger swipe pans horizontally.");
                println!("Re-select the current tower card to inspect towers and their targets;");
                println!("click a tower or press Enter on it to show its range and open its menu.");
                println!("The tower menu upgrades towers through Lv 3, sets target priority");
                println!("(First/Last/Strongest/Weakest/Closest; not for Barracks), and sells");
                println!("for 50% of the gold invested after confirmation. Use the mouse, or");
                println!("arrows + Enter;");
                println!("[◀] backs out (Esc) and [▶] confirms (Enter).");
                println!("Esc backs out or closes. The battle keeps running while it is open.");
                println!(
                    "Click the [menu] button (bottom-left) or press Esc for Continue/Restart/"
                );
                println!("Kingdom Hub/Settings/Tutorial/Quit.");
                println!("Open the War Map with M or from the gate (Enter or click).");
                println!(
                    "In Campaign, click a battlefield or scroll over the list, then [Defend]."
                );
                println!("Left/Right switch Campaign and Endless. Tab moves keyboard focus.");
                println!("Leaving a battle for the hub ends that run; campaign progress is kept.");
                println!("A new run starts in the Prepare phase; wave 1 arrives only when you");
                println!("press e / click the wave bar, so you can build and upgrade first.");
                println!("Hub keys: 1-4 plots, G gate, M War Map, Tab next affordable upgrade,");
                println!("Enter opens the focused plot, arrow keys move, Esc opens the menu.");
                println!("Tree keys: arrows move (left/right = parent/child), Enter unlocks, Tab");
                println!(
                    "or U jumps to the next affordable node (tower and kingdom share one list)."
                );
                println!("The first click selects a node, the second click or [Unlock] buys it.");
                println!("Battle keys: arrow keys move, Shift+arrows pan, Space/Enter build.");
                println!("W/A/S/D work like Up/Left/Down/Right everywhere, including with Shift.");
                println!("1-4 select a tower. Press its number again to switch to inspection,");
                println!("then press Enter on a built tower to open its menu.");
                println!("E starts the first wave or calls the next Campaign wave.");
                println!("n switches day/night, p pauses, and Tab cycles through views.");
                println!("On results, Up/Down or Tab select, Enter confirms, M opens the War Map,");
                println!("and R replays the level.");
                println!("Q opens the quit confirmation. Ctrl+C exits immediately.");
                println!(
                    "Start with 200 gold, defend the gate, and clear the level's waves to win."
                );
                println!("Levels, maps, and waves are hand-editable text files under levels/.");
                return;
            }
            "--level" => {
                let Some(value) = args.next() else {
                    eprintln!("--level needs a number (1-{})", crate::levels::LEVELS.len());
                    std::process::exit(2);
                };
                level = Some(parse_level_arg(&value));
            }
            _ if arg.starts_with("--level=") => {
                level = Some(parse_level_arg(&arg["--level=".len()..]));
            }
            _ => {
                eprintln!("Unknown argument: {arg}\nRun with --help for usage.");
                std::process::exit(2);
            }
        }
    }
    std::process::exit(run_terminal(level));
}

fn parse_level_arg(value: &str) -> usize {
    let count = crate::levels::LEVELS.len();
    match value.parse::<usize>() {
        Ok(n) if (1..=count).contains(&n) => n - 1,
        _ => {
            eprintln!("Invalid level '{value}': expected 1-{count}");
            std::process::exit(2);
        }
    }
}
