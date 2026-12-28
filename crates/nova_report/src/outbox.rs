//! The thread that writes reports to disk and sends them to the Office.
//!
//! A report that the Office does not take now stays on disk. The thread tries
//! again every [`RETRY`] and at the next start of the game.

use std::{
    collections::HashSet,
    fmt, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

use bevy::prelude::*;
use flate2::{write::GzEncoder, Compression};
use image::{codecs::png::PngEncoder, imageops, ImageEncoder, RgbaImage};
use nova_world_base::prelude::{encode_world, WorldFolder, WorldSaveHeader, WorldSaveState};
use serde_json::Value;

use crate::{
    folder::StoredReport,
    marks::{marked, Mark},
    office::{Answer, Office},
};

/// How often a waiting report looks for its office.
const RETRY: Duration = Duration::from_secs(10);

/// The Office takes no larger file.
const FILE_MAX: usize = 8 << 20;

/// A report as the box gives it. The thread makes the files.
pub struct NewReport {
    /// The message for the Office, without its files.
    pub message: Value,
    /// The screen when the user pressed F10.
    pub picture: RgbaImage,
    /// What the user drew on it.
    pub marks: Vec<Mark>,
    /// The world as `nova_probe` reads it.
    pub world: Value,
    /// The last lines of the log.
    pub log: String,
    /// The open world, if there is one.
    pub save: Option<ReportSave>,
}

/// The save in a report. The name of its file tells which one it is.
pub enum ReportSave {
    /// The world at the moment of the report: `save.tar.gz`.
    Now {
        /// The name of its folder.
        slug: String,
        /// The header and the state of the copy.
        world: Box<(WorldSaveHeader, WorldSaveState)>,
    },
    /// The world cannot be saved at this moment, so its last save:
    /// `last-save.tar.gz`.
    Last(WorldFolder),
}

/// What became of a report. Its text is the line that the user sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboxNews {
    /// It is a ticket now.
    Created {
        /// The number of the ticket.
        ticket: u64,
        /// The name of the office.
        office: String,
    },
    /// Its office is not open. It is on disk and goes out later.
    Waiting,
    /// It is not a ticket, and it does not go out by itself.
    Failed(String),
}

impl fmt::Display for OutboxNews {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Created { ticket, office } => write!(f, "Ticket #{ticket} created in {office}"),
            Self::Waiting => {
                f.write_str("Report saved. It goes out when the office of this project is open.")
            }
            Self::Failed(error) => write!(f, "The report failed: {error}"),
        }
    }
}

/// The game's end of the thread.
#[derive(Resource)]
pub struct Outbox {
    /// `None` only while the resource goes away: that ends the thread.
    reports: Option<Sender<NewReport>>,
    news: Mutex<Receiver<OutboxNews>>,
    thread: Option<JoinHandle<()>>,
}

impl Outbox {
    /// Start the thread. `root` has the reports, `state` is the state folder of
    /// the Office.
    pub fn start(root: PathBuf, state: PathBuf) -> Self {
        let (reports, inbox) = channel();
        let (tell, news) = channel();
        let worker = Worker {
            root,
            state,
            tell,
            refused: HashSet::new(),
        };
        Self {
            reports: Some(reports),
            news: Mutex::new(news),
            thread: Some(std::thread::spawn(move || worker.run(&inbox))),
        }
    }

    /// Write a report to disk and send it.
    pub fn send(&self, report: NewReport) {
        if let Some(reports) = &self.reports {
            // The thread ends only after this sender is gone.
            let _ = reports.send(report);
        }
    }

    /// The next news, if there is any.
    pub fn news(&self) -> Option<OutboxNews> {
        self.news.lock().ok()?.try_recv().ok()
    }
}

impl Drop for Outbox {
    /// A report that the user sent just before the game ends must reach the
    /// disk, so wait for the thread.
    fn drop(&mut self) {
        self.reports = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    root: PathBuf,
    state: PathBuf,
    tell: Sender<OutboxNews>,
    /// The reports that the Office refused. They stay on disk, and the next
    /// start of the game tries them once more.
    refused: HashSet<String>,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<NewReport>) {
        self.send_waiting();
        loop {
            match inbox.recv_timeout(RETRY) {
                Ok(report) => {
                    let written = write(&self.root, report);
                    let nonce = match written {
                        Ok(report) => report.nonce().to_owned(),
                        Err(error) => {
                            self.say(OutboxNews::Failed(error.to_string()));
                            continue;
                        }
                    };
                    self.send_waiting();
                    let waits = |report: &StoredReport| report.nonce() == nonce;
                    if !self.refused.contains(&nonce)
                        && StoredReport::waiting(&self.root).iter().any(waits)
                    {
                        self.say(OutboxNews::Waiting);
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.send_waiting(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Send every report on disk. Without an Office, all of them stay.
    fn send_waiting(&mut self) {
        let mut waiting = StoredReport::waiting(&self.root);
        waiting.retain(|report| !self.refused.contains(report.nonce()));
        for report in waiting {
            // A rejected header can leave one failure reply per attachment.
            // A fresh connection keeps those replies out of the next report.
            let Ok(mut office) = Office::connect(&self.state) else {
                return;
            };
            match office.send(&report) {
                Ok(Answer::Created { ticket, office }) => {
                    if let Err(error) = report.remove() {
                        warn!("nova_report: a sent report stays on disk: {error}");
                    }
                    self.say(OutboxNews::Created { ticket, office });
                }
                Ok(Answer::Closed) => {}
                Ok(Answer::Refused(error)) => {
                    self.refused.insert(report.nonce().to_owned());
                    self.say(OutboxNews::Failed(error));
                }
                // The connection is in an unknown state. Try again later.
                Err(error) => {
                    warn!("nova_report: the Office did not take the report: {error}");
                    return;
                }
            }
        }
    }

    fn say(&self, news: OutboxNews) {
        // Nobody listens while the game ends.
        let _ = self.tell.send(news);
    }
}

fn write(root: &Path, report: NewReport) -> io::Result<StoredReport> {
    let mut files = Vec::new();
    // The Office shows the pictures in this order.
    if !report.marks.is_empty() {
        let picture = marked(&report.picture, &report.marks);
        files.push(("marked.png", small_png(picture)?));
    }
    files.push(("screenshot.png", small_png(report.picture)?));
    files.push(("log.txt", report.log.into_bytes()));
    let world = serde_json::to_vec_pretty(&report.world)?;
    files.push(("world.json.gz", gzip(&world)?));
    match report.save.map(pack) {
        Some(Ok(save)) => files.push(save),
        // The rest of the report is still worth a ticket.
        Some(Err(error)) => warn!("nova_report: the report has no save: {error}"),
        None => {}
    }
    files.retain(|(name, data)| {
        let fits = data.len() <= FILE_MAX;
        if !fits {
            warn!(
                "nova_report: {name} is too large for a report: {} bytes",
                data.len()
            );
        }
        fits
    });
    let files: Vec<_> = files
        .into_iter()
        .map(|(name, data)| (name.to_owned(), data))
        .collect();
    StoredReport::write(root, report.message, &files)
}

fn gzip(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data)?;
    encoder.finish()
}

/// Pack a save as the folder that it has below the worlds root.
fn pack(save: ReportSave) -> io::Result<(&'static str, Vec<u8>)> {
    let (name, slug, files) = match save {
        ReportSave::Now { slug, world } => {
            let files = encode_world(&world.0, &world.1).map_err(io::Error::other)?;
            let files = files.map(|(name, text)| (name, text.into_bytes()));
            ("save.tar.gz", slug, files.to_vec())
        }
        ReportSave::Last(folder) => {
            let mut files = Vec::new();
            for entry in fs::read_dir(&folder.path)? {
                let name = entry?.file_name().to_string_lossy().into_owned();
                // Not the lock, and not a file that a writer still makes.
                if name.ends_with(".ron") {
                    files.push((name.clone(), fs::read(folder.path.join(name))?));
                }
            }
            ("last-save.tar.gz", folder.slug, files)
        }
    };
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::default()));
    for (name, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        archive.append_data(&mut header, format!("{slug}/{name}"), data.as_slice())?;
    }
    Ok((name, archive.into_inner()?.finish()?))
}

/// The picture as a PNG that the Office takes. A large screen with much detail
/// can need a smaller picture.
fn small_png(mut picture: RgbaImage) -> io::Result<Vec<u8>> {
    loop {
        let data = png(&picture)?;
        if data.len() <= FILE_MAX {
            return Ok(data);
        }
        let (width, height) = (picture.width() / 2, picture.height() / 2);
        picture = imageops::resize(&picture, width, height, imageops::FilterType::Triangle);
    }
}

/// The picture as PNG, without the alpha of the window.
fn png(picture: &RgbaImage) -> io::Result<Vec<u8>> {
    let rgb: Vec<u8> = picture
        .pixels()
        .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
        .collect();
    let mut data = Vec::new();
    PngEncoder::new(&mut data)
        .write_image(
            &rgb,
            picture.width(),
            picture.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(io::Error::other)?;
    Ok(data)
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        time::Instant,
    };

    use serde_json::json;

    use super::*;

    fn next_news(outbox: &Outbox) -> OutboxNews {
        let start = Instant::now();
        loop {
            if let Some(news) = outbox.news() {
                return news;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "no news");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn report(nonce: &str) -> NewReport {
        let mut message = crate::report_message(Path::new("/work/nova"), "Red", "Editor".into());
        message["nonce"] = json!(nonce);
        NewReport {
            message,
            picture: RgbaImage::new(2, 1),
            marks: Vec::new(),
            world: json!({}),
            log: String::new(),
            save: None,
        }
    }

    fn read(stream: &mut TcpStream) -> Value {
        let mut length = [0; 4];
        stream.read_exact(&mut length).unwrap();
        let mut data = vec![0; u32::from_le_bytes(length) as usize];
        stream.read_exact(&mut data).unwrap();
        serde_json::from_slice(&data).unwrap()
    }

    /// An Office that gives `answers`, one for each report, and returns what it
    /// received.
    fn office(state: &Path, answers: Vec<Value>) -> JoinHandle<Vec<Value>> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let address = json!({"port": port, "token": "t"}).to_string();
        std::fs::write(state.join("bridge.json"), address).unwrap();
        std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut received = vec![read(&mut stream)];
            for answer in answers {
                let report = read(&mut stream);
                let files = report["files"].as_array().unwrap().len();
                received.push(report);
                received.extend((0..files).map(|_| read(&mut stream)));
                let answer = answer.to_string();
                let length = u32::try_from(answer.len()).unwrap();
                stream.write_all(&length.to_le_bytes()).unwrap();
                stream.write_all(answer.as_bytes()).unwrap();
            }
            received
        })
    }

    #[test]
    fn a_report_waits_for_the_office_and_goes_out_once() {
        let (root, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let outbox = Outbox::start(root.path().into(), state.path().into());
        outbox.send(report("one"));
        assert_eq!(next_news(&outbox), OutboxNews::Waiting);
        drop(outbox);
        assert_eq!(StoredReport::waiting(root.path()).len(), 1);

        // The next start of the game finds the Office.
        let created = json!({"type": "status", "status": "created", "ticket": 7, "office": "nova"});
        let server = office(state.path(), vec![created]);
        let outbox = Outbox::start(root.path().into(), state.path().into());
        let news = next_news(&outbox);
        assert_eq!(news.to_string(), "Ticket #7 created in nova");
        assert!(StoredReport::waiting(root.path()).is_empty());
        let received = server.join().unwrap();
        assert_eq!(received[0], json!({"type": "hello", "token": "t"}));
        let files = ["screenshot.png", "log.txt", "world.json.gz"];
        assert_eq!(
            received[1],
            json!({
                "type": "ticket.create",
                "nonce": "one",
                "path": "/work/nova",
                "source": "Game",
                "title": "Red",
                "body": "Red\n\n![screenshot.png](attachment:screenshot.png)",
                "fields": [["Game", format!("Nova Protocol {}", nova_info::APP_VERSION)], ["Scene", "Editor"]],
                "files": files,
            })
        );
        use base64::{engine::general_purpose::STANDARD, Engine};
        let data = [
            small_png(RgbaImage::new(2, 1)).unwrap(),
            vec![],
            gzip(b"{}").unwrap(),
        ];
        assert_eq!(received.len(), 2 + files.len());
        for ((name, data), frame) in files.into_iter().zip(data).zip(&received[2..]) {
            assert_eq!(
                *frame,
                json!({"type": "ticket.file", "nonce": "one", "name": name, "data": STANDARD.encode(data)})
            );
        }
    }

    #[test]
    fn the_last_save_goes_along_without_its_lock() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["world.ron", "state.4.ron", "world.lock"] {
            fs::write(folder.path().join(name), name).unwrap();
        }
        let save = ReportSave::Last(WorldFolder {
            path: folder.path().into(),
            slug: "new-world".into(),
        });
        let (name, data) = pack(save).unwrap();
        assert_eq!(name, "last-save.tar.gz");
        let archive = folder.path().join(name);
        fs::write(&archive, data).unwrap();
        let root = crate::unpack_save(&archive).unwrap();
        let world = root.join("worlds/new-world");
        assert_eq!(fs::read(world.join("state.4.ron")).unwrap(), b"state.4.ron");
        assert_eq!(fs::read_dir(world).unwrap().count(), 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_picture_that_is_too_large_gets_smaller() {
        // Noise, which PNG cannot make smaller.
        let mut value = 1_u32;
        let picture = RgbaImage::from_fn(2400, 1600, |_, _| {
            value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgba(value.to_le_bytes().map(|byte| byte ^ (value >> 13) as u8))
        });
        assert!(png(&picture).unwrap().len() > FILE_MAX);
        assert!(small_png(picture).unwrap().len() <= FILE_MAX);
    }

    #[test]
    fn a_refused_report_stays_and_does_not_stop_the_next_one() {
        let (root, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        StoredReport::write(root.path(), report("old").message, &[("a".into(), vec![])]).unwrap();
        let failed = json!({"type": "error", "error": "No."});
        let server = office(state.path(), vec![failed]);
        let outbox = Outbox::start(root.path().into(), state.path().into());
        assert_eq!(next_news(&outbox), OutboxNews::Failed("No.".into()));
        server.join().unwrap();

        let created = json!({"type": "status", "status": "created", "ticket": 1, "office": "nova"});
        let server = office(state.path(), vec![created]);
        outbox.send(report("new"));
        assert!(matches!(
            next_news(&outbox),
            OutboxNews::Created { ticket: 1, .. }
        ));
        assert_eq!(server.join().unwrap()[1]["nonce"], "new");
        assert_eq!(StoredReport::waiting(root.path())[0].nonce(), "old");
    }
}
