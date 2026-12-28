//! The connection to a running clanker-office on this machine.
//!
//! The Office writes its port and a token into its state folder. A message is a
//! 32-bit little-endian length and then JSON.

use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

use crate::folder::StoredReport;

const APP_FOLDER: &str = "clanker-office-v2";
const ADDRESS_FILE: &str = "bridge.json";
/// The Office answers after the ticket is on its disk.
const LIMIT: Duration = Duration::from_secs(15);
/// An answer is one short object.
const ANSWER_MAX: u32 = 1 << 20;

/// An Office from before the game reports does not know the messages.
fn too_old() -> io::Error {
    io::Error::other("this Office is too old for game reports")
}

/// The folder where the Office keeps its state.
pub fn state_folder() -> Option<PathBuf> {
    // Linux has a state folder, Windows puts the state into the local data.
    Some(
        dirs::state_dir()
            .or_else(dirs::data_local_dir)?
            .join(APP_FOLDER),
    )
}

/// What the Office did with a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// It is a ticket.
    Created {
        /// The number of the ticket.
        ticket: u64,
        /// The name of the office.
        office: String,
    },
    /// The Office runs, but the office of this project is not open.
    Closed,
    /// The Office refused it, and it would refuse it again.
    Refused(String),
}

/// What the Office heard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Nothing since the last call.
    Nothing,
    /// Some words.
    Text(String),
    /// The recording failed.
    Error(String),
    /// All words are there.
    End,
}

/// How long [`Office::hear`] waits for the start of a message.
const HEAR: Duration = Duration::from_millis(50);

/// An open connection.
pub struct Office(TcpStream);

impl Office {
    /// Connect to the Office whose state is in `state`. An error means that
    /// none runs.
    pub fn connect(state: &Path) -> io::Result<Self> {
        let address: Value = serde_json::from_slice(&fs::read(state.join(ADDRESS_FILE))?)?;
        let port = address["port"]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
        stream.set_read_timeout(Some(LIMIT))?;
        stream.set_write_timeout(Some(LIMIT))?;
        let mut office = Self(stream);
        office.write(&json!({"type": "hello", "token": address["token"]}))?;
        Ok(office)
    }

    /// Send a report with its files, and wait for the answer. An error can come
    /// after the ticket is made. Send the report again then: its nonce gives
    /// the same ticket.
    pub fn send(&mut self, report: &StoredReport) -> io::Result<Answer> {
        if report.message["type"] != "ticket.create" {
            return Ok(Answer::Refused(
                "The saved report uses an unsupported Office protocol.".to_owned(),
            ));
        }
        self.write(&report.message)?;
        for name in report.files() {
            let data = STANDARD.encode(report.read(name)?);
            self.write(
                &json!({"type": "ticket.file", "nonce": report.nonce(), "name": name, "data": data}),
            )?;
        }
        let answer = self.read()?;
        let text = |key: &str| answer[key].as_str().unwrap_or_default().to_owned();
        Ok(match (answer["type"].as_str(), answer["status"].as_str()) {
            (Some("status"), Some("created")) => Answer::Created {
                ticket: answer["ticket"].as_u64().unwrap_or_default(),
                office: text("office"),
            },
            (Some("status"), Some("closed")) => Answer::Closed,
            (Some("status" | "error"), _) => Answer::Refused(text("error")),
            _ => return Err(too_old()),
        })
    }

    /// Start the microphone. A connection has one recording, and its end cancels
    /// the recording.
    pub fn start_speech(&mut self) -> io::Result<()> {
        self.write(&json!({"type": "voice.start"}))
    }

    /// End the recording. The rest of the text still comes.
    pub fn stop_speech(&mut self) -> io::Result<()> {
        self.write(&json!({"type": "voice.stop"}))
    }

    /// The next part of the speech, after a short wait.
    pub fn hear(&mut self) -> io::Result<Heard> {
        self.0.set_read_timeout(Some(HEAR))?;
        let begins = self.0.peek(&mut [0]);
        self.0.set_read_timeout(Some(LIMIT))?;
        match begins {
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(Heard::Nothing)
            }
            Err(error) => return Err(error),
        }
        let answer = self.read()?;
        if answer["type"] != "voice" {
            return Err(too_old());
        }
        Ok(match (answer["text"].as_str(), answer["error"].as_str()) {
            (Some(text), _) => Heard::Text(text.to_owned()),
            (None, Some(error)) => Heard::Error(error.to_owned()),
            (None, None) => Heard::End,
        })
    }

    fn write(&mut self, message: &Value) -> io::Result<()> {
        let text = message.to_string();
        let length = u32::try_from(text.len()).map_err(io::Error::other)?;
        self.0.write_all(&length.to_le_bytes())?;
        self.0.write_all(text.as_bytes())
    }

    fn read(&mut self) -> io::Result<Value> {
        let mut length = [0; 4];
        self.0.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length);
        if length > ANSWER_MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut data = vec![0; length as usize];
        self.0.read_exact(&mut data)?;
        Ok(serde_json::from_slice(&data)?)
    }
}
