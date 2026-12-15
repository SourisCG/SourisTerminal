//! Development-only interactive TUI probe fixture for automated compatibility testing.
//!
//! Exercises alternate screen, keyboard input reporting, mouse capture, resize
//! redraws, and clean terminal teardown. Not distributed in end-user packages.

#![forbid(unsafe_code)]

use std::io;
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, Borders, Paragraph};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        println!("TUI_PROBE_OK");
        return Ok(());
    }

    let enable_mouse = args.iter().any(|a| a == "--mouse");
    let enable_paste = args.iter().any(|a| a == "--bracketed-paste");
    let enable_focus = args.iter().any(|a| a == "--focus");

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    if enable_mouse {
        execute!(stdout, EnableMouseCapture)?;
    }
    if enable_paste {
        execute!(stdout, EnableBracketedPaste)?;
    }
    if enable_focus {
        execute!(stdout, EnableFocusChange)?;
    }

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let run_result = run_loop(&mut terminal);

    disable_raw_mode()?;
    if enable_focus {
        let _ = execute!(terminal.backend_mut(), DisableFocusChange);
    }
    if enable_paste {
        let _ = execute!(terminal.backend_mut(), DisableBracketedPaste);
    }
    if enable_mouse {
        let _ = execute!(terminal.backend_mut(), DisableMouseCapture);
    }
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    run_result
}

fn run_loop(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> io::Result<()> {
    let mut last_event = String::from("READY");
    let mut event_count: u64 = 0;

    loop {
        let area = terminal.size()?;
        terminal.draw(|frame| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(3)])
                .split(frame.area());

            let header = Paragraph::new(format!(
                "SOURIS_TUI_PROBE size={}x{} events={event_count}",
                area.width, area.height
            ))
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL).title("Probe"));

            let body = Paragraph::new(format!("LAST_EVENT: {last_event}\nPress 'q' to exit."))
                .block(Block::default().borders(Borders::ALL).title("Events"));

            frame.render_widget(header, chunks[0]);
            frame.render_widget(body, chunks[1]);
        })?;

        if event::poll(Duration::from_millis(50))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    event_count += 1;
                    if key.code == KeyCode::Char('q')
                        || (key.code == KeyCode::Char('c')
                            && key.modifiers.contains(KeyModifiers::CONTROL))
                    {
                        break;
                    }
                    last_event = format!("KEY({:?},{:?})", key.code, key.modifiers);
                }
                Event::Mouse(mouse) => {
                    event_count += 1;
                    last_event = format!("MOUSE({:?},{},{})", mouse.kind, mouse.column, mouse.row);
                }
                Event::Paste(text) => {
                    event_count += 1;
                    last_event = format!("PASTE({})", text.len());
                }
                Event::Resize(cols, rows) => {
                    event_count += 1;
                    last_event = format!("RESIZE({cols}x{rows})");
                }
                Event::FocusGained => {
                    event_count += 1;
                    last_event = String::from("FOCUS_GAINED");
                }
                Event::FocusLost => {
                    event_count += 1;
                    last_event = String::from("FOCUS_LOST");
                }
                _ => {}
            }
        }
    }

    Ok(())
}
