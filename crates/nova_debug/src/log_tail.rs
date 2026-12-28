//! The last lines of this run's log, kept for a report.
//!
//! The log otherwise goes only to the terminal that started the game.

use std::{
    collections::VecDeque,
    fmt::{Debug, Write as _},
    sync::{Arc, Mutex},
};

use bevy::{
    log::{
        tracing::{
            field::{Field, Visit},
            Event, Subscriber,
        },
        tracing_subscriber::layer::{Context, Layer},
        BoxedLayer,
    },
    platform::time::Instant,
    prelude::*,
};

/// How many lines stay. The oldest go first.
const LINES: usize = 2000;

/// The longest line kept, in characters.
const LINE_CHARS: usize = 2000;

/// The last lines of the log, each with the seconds since the start of the run,
/// its level and its target.
#[derive(Resource, Clone, Default)]
pub struct LogTail(Arc<Mutex<VecDeque<String>>>);

impl LogTail {
    /// The kept lines as one text, the oldest first.
    pub fn text(&self) -> String {
        let mut text = String::new();
        if let Ok(lines) = self.0.lock() {
            for line in lines.iter() {
                let _ = writeln!(text, "{line}");
            }
        }
        text
    }

    fn push(&self, line: String) {
        if let Ok(mut lines) = self.0.lock() {
            if lines.len() == LINES {
                lines.pop_front();
            }
            lines.push_back(line);
        }
    }
}

/// The log layer that fills [`LogTail`]. It inserts the resource, so only the
/// app whose `LogPlugin` has this layer has a tail.
pub fn log_tail_layer(app: &mut App) -> BoxedLayer {
    let tail = LogTail::default();
    app.insert_resource(tail.clone());
    Box::new(TailLayer {
        tail,
        start: Instant::now(),
    })
}

struct TailLayer {
    tail: LogTail,
    start: Instant,
}

impl<S: Subscriber> Layer<S> for TailLayer {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let mut line = format!(
            "{:9.3} {:>5} {}:",
            self.start.elapsed().as_secs_f64(),
            event.metadata().level().as_str(),
            event.metadata().target(),
        );
        event.record(&mut Fields(&mut line));
        self.tail.push(line.chars().take(LINE_CHARS).collect());
    }
}

/// Writes the message as it is, and each other field with its name.
struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let _ = if field.name() == "message" {
            write!(self.0, " {value:?}")
        } else {
            write!(self.0, " {}={value:?}", field.name())
        };
    }
}

#[cfg(test)]
mod tests {
    use bevy::log::{
        tracing::subscriber::with_default,
        tracing_subscriber::{layer::SubscriberExt, Registry},
    };

    use super::*;

    #[test]
    fn the_tail_keeps_the_last_lines_with_their_level() {
        let mut app = App::new();
        let layer = log_tail_layer(&mut app);
        with_default(Registry::default().with(layer), || {
            for number in 0..LINES {
                debug!("line {number}");
            }
            warn!(ship = 7, "the hull is gone");
        });
        let text = app.world().resource::<LogTail>().text();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), LINES);
        assert!(lines[0].ends_with("line 1"), "{}", lines[0]);
        let last = lines[LINES - 1];
        assert!(
            last.contains(" WARN nova_debug::log_tail::tests:"),
            "{last}"
        );
        assert!(last.contains("the hull is gone") && last.contains("ship=7"));
    }
}
