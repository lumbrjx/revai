//! The terminal viewer.

pub mod colors;
pub mod lookup;
pub mod render;
pub mod state;
pub mod view;

use colors::FileColors;
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use lookup::{Req, Resp};
use render::{Theme, draw};
use state::State;
use std::io::IsTerminal;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// Syntax colors coming from the background worker, and the file it
/// should color next.
pub type ColorFeed = (Receiver<(usize, FileColors)>, Arc<AtomicUsize>);

/// The lookup worker: where to send requests, and where answers come back.
pub type LookupFeed = (Sender<Req>, Receiver<Resp>);

/// While colors are still coming, wake up this often to show them.
const COLOR_TICK: Duration = Duration::from_millis(50);

/// How often we redraw while a flip is moving (about 60 frames a second).
const FRAME: Duration = Duration::from_millis(16);

/// Run the viewer until the user quits. The terminal is restored on exit
/// and on panic.
pub fn run(
    mut state: State,
    theme: Theme,
    colors: Option<ColorFeed>,
    lookup: Option<LookupFeed>,
    mouse: bool,
) -> anyhow::Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        anyhow::bail!("revai needs a terminal (stdin and stdout must be a terminal)");
    }
    let mut term = ratatui::init();
    if mouse {
        let _ = crossterm::execute!(std::io::stdout(), EnableMouseCapture);
        // ratatui's panic hook restores the screen but not the mouse.
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = crossterm::execute!(std::io::stdout(), DisableMouseCapture);
            prev(info);
        }));
    }
    let result = event_loop(&mut term, &mut state, &theme, colors, lookup);
    if mouse {
        let _ = crossterm::execute!(std::io::stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    result
}

fn event_loop(
    term: &mut ratatui::DefaultTerminal,
    state: &mut State,
    theme: &Theme,
    mut colors: Option<ColorFeed>,
    lookup: Option<LookupFeed>,
) -> anyhow::Result<()> {
    loop {
        if let Some((tx, rx)) = &lookup {
            for req in std::mem::take(&mut state.outbox) {
                let _ = tx.send(req);
            }
            while let Ok(resp) = rx.try_recv() {
                state.on_resp(resp);
            }
        }
        if let Some((rx, want)) = &colors {
            want.store(state.file, Ordering::Relaxed);
            loop {
                match rx.try_recv() {
                    Ok((file, c)) => state.set_colors(file, c),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        colors = None;
                        break;
                    }
                }
            }
        }
        let now = Instant::now();
        state.tick(now);
        term.draw(|f| draw(state, theme, f, now))?;
        if state.quit {
            return Ok(());
        }
        // Idle: wait for an event. Otherwise wake up in time for the next
        // frame, for colors or answers still coming, or for a pointer that
        // is about to have rested long enough.
        let mut wait: Option<Duration> = None;
        let mut want = |d: Duration| wait = Some(wait.map_or(d, |w| w.min(d)));
        if state.animating(now) {
            want(FRAME);
        }
        if colors.is_some() || state.waiting() {
            want(COLOR_TICK);
        }
        if let Some(d) = state.hover_due(now) {
            want(d);
        }
        if let Some(d) = wait
            && !event::poll(d)?
        {
            continue;
        }
        match event::read()? {
            Event::Key(key) => state.handle_key(key, Instant::now()),
            Event::Mouse(m) => state.handle_mouse(m, Instant::now()),
            _ => {}
        }
    }
}
