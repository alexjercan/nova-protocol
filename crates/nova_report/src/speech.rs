//! Speak the text of a report.
//!
//! The Office records and transcribes with its own settings, so the game needs
//! no microphone and no key. A recording has its own connection.

use std::{
    io,
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, Sender, TryRecvError},
        Mutex,
    },
};

use crate::office::{Heard, Office};

/// What the game asks of the thread.
#[derive(PartialEq, Eq)]
enum Request {
    Stop,
}

/// A recording. Drop it to cancel.
pub struct Speech {
    requests: Sender<Request>,
    heard: Mutex<Receiver<Result<String, String>>>,
    stopping: bool,
}

impl Speech {
    /// Start the microphone of the Office whose state is in `state`.
    pub fn start(state: PathBuf) -> Self {
        let (requests, inbox) = channel();
        let (tell, heard) = channel();
        std::thread::spawn(move || {
            if let Err(error) = listen(&state, &inbox, &tell) {
                // Without a receiver, the user canceled.
                let _ = tell.send(Err(error.to_string()));
            }
        });
        Self {
            requests,
            heard: Mutex::new(heard),
            stopping: false,
        }
    }

    /// End the recording. The rest of the text still comes.
    pub fn stop(&mut self) {
        self.stopping = true;
        // The thread can be at its end already.
        let _ = self.requests.send(Request::Stop);
    }

    /// Whether the recording ended and only text can come.
    pub fn is_stopping(&self) -> bool {
        self.stopping
    }

    /// The next text or error. `Err(Disconnected)` is the end.
    pub fn next(&self) -> Result<Result<String, String>, TryRecvError> {
        match self.heard.lock() {
            Ok(heard) => heard.try_recv(),
            Err(_) => Err(TryRecvError::Disconnected),
        }
    }
}

/// Move the text until the end, an error or the drop of the [`Speech`].
fn listen(
    state: &std::path::Path,
    inbox: &Receiver<Request>,
    tell: &Sender<Result<String, String>>,
) -> io::Result<()> {
    let mut office = Office::connect(state)
        .map_err(|_| io::Error::other("Open the Office to speak. It records and writes."))?;
    office.start_speech()?;
    loop {
        match inbox.try_recv() {
            Ok(Request::Stop) => office.stop_speech()?,
            Err(TryRecvError::Empty) => {}
            // The Office cancels when the connection closes.
            Err(TryRecvError::Disconnected) => return Ok(()),
        }
        match office.hear()? {
            Heard::Nothing => {}
            Heard::Text(text) => {
                let _ = tell.send(Ok(text));
            }
            Heard::Error(error) => return Err(io::Error::other(error)),
            Heard::End => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        time::Duration,
    };

    use serde_json::{json, Value};

    use super::*;

    fn read(stream: &mut TcpStream) -> Option<Value> {
        let mut length = [0; 4];
        stream.read_exact(&mut length).ok()?;
        let mut data = vec![0; u32::from_le_bytes(length) as usize];
        stream.read_exact(&mut data).ok()?;
        serde_json::from_slice(&data).ok()
    }

    fn write(stream: &mut TcpStream, message: &Value) {
        let text = message.to_string();
        let length = (text.len() as u32).to_le_bytes();
        // In two parts, with a wait inside the length: a slow message is no end.
        stream.write_all(&length[..2]).unwrap();
        std::thread::sleep(Duration::from_millis(120));
        stream.write_all(&length[2..]).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
    }

    /// Everything up to the end.
    fn all(speech: &Speech) -> Vec<Result<String, String>> {
        let heard = speech.heard.lock().unwrap();
        std::iter::from_fn(|| heard.recv_timeout(Duration::from_secs(5)).ok()).collect()
    }

    #[test]
    fn the_words_come_until_the_last_one_after_the_stop() {
        let state = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let address = json!({"port": port, "token": "t"}).to_string();
        fs::write(state.path().join("bridge.json"), address).unwrap();
        let office = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            assert_eq!(
                read(&mut stream).unwrap(),
                json!({"type": "hello", "token": "t"})
            );
            assert_eq!(read(&mut stream).unwrap(), json!({"type": "voice.start"}));
            write(&mut stream, &json!({"type": "voice", "text": "The"}));
            assert_eq!(read(&mut stream).unwrap(), json!({"type": "voice.stop"}));
            write(&mut stream, &json!({"type": "voice", "text": "door."}));
            write(&mut stream, &json!({"type": "voice"}));

            // The next one is canceled.
            let (mut stream, _) = listener.accept().unwrap();
            for _ in 0..2 {
                read(&mut stream).unwrap();
            }
            assert_eq!(read(&mut stream), None);
        });
        let mut speech = Speech::start(state.path().into());
        speech.stop();
        assert_eq!(all(&speech), [Ok("The".into()), Ok("door.".into())]);
        drop(Speech::start(state.path().into()));
        office.join().unwrap();
    }

    #[test]
    fn without_an_office_the_user_gets_the_reason() {
        let state = tempfile::tempdir().unwrap();
        let heard = all(&Speech::start(state.path().into()));
        assert!(matches!(&heard[..], [Err(error)] if error.contains("Open the Office")));
    }
}
