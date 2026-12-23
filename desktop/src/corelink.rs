use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::app::App;
use crate::util::*;
use crate::{platform, rt, store};

pub type Reply = Box<dyn FnOnce(&mut App, Obj)>;

const REPLY_MS: i64 = 60_000;

static IDS: AtomicU64 = AtomicU64::new(1);

struct Shared {
    id: u64,
    alive: AtomicBool,
    closed: AtomicBool,
    inbox: Mutex<Vec<Obj>>,
    child: Mutex<Option<Child>>,
    #[cfg(windows)]
    quit: Mutex<Option<Arc<rv_service::win::Event>>>,
}

impl Shared {
    fn push(self: &Arc<Self>, e: Obj) {
        let mut inbox = self.inbox.lock().unwrap();
        inbox.push(e);
        if inbox.len() == 1 {
            let me = self.clone();
            rt::post(move |app| {
                let all = std::mem::take(&mut *me.inbox.lock().unwrap());
                for e in all {
                    app.core_line(me.id, e);
                }
            });
        }
    }

    fn read(self: &Arc<Self>, from: impl Read) {
        let mut lines = BufReader::with_capacity(64 << 10, from);
        let mut line = Vec::new();
        while let Ok(n) = lines.read_until(b'\n', &mut line) {
            if n == 0 {
                break;
            }
            if let Ok(Value::Object(e)) = serde_json::from_slice(&line) {
                self.push(e);
            }
            line.clear();
        }
    }

    fn finish(self: &Arc<Self>) {
        self.alive.store(false, Ordering::SeqCst);
        self.push(object(json!({"ev": "exited"})));
    }

    #[cfg(windows)]
    fn refuse(self: &Arc<Self>, why: &str) {
        let message = t("Ядро с правами не запустилось: %1", "The elevated core didn't start: %1").replace("%1", why);
        self.push(object(json!({"ev": "error", "message": message, "elevatedFailed": true})));
        self.finish();
    }
}

fn pump(rx: Receiver<Vec<u8>>, mut to: impl Write) {
    while let Ok(mut line) = rx.recv() {
        while let Ok(more) = rx.try_recv() {
            line.extend(more);
        }
        if to.write_all(&line).and_then(|_| to.flush()).is_err() {
            break;
        }
    }
}

pub struct Core {
    pub elevated: bool,
    shared: Arc<Shared>,
    tx: Option<Sender<Vec<u8>>>,
    done: Receiver<()>,
    replies: HashMap<i64, (i64, Reply)>,
    next: i64,
}

impl Core {
    pub fn new(debug: bool, elevated: bool) -> Core {
        let shared = Arc::new(Shared {
            id: IDS.fetch_add(1, Ordering::Relaxed),
            alive: AtomicBool::new(true),
            closed: AtomicBool::new(false),
            inbox: Mutex::default(),
            child: Mutex::default(),
            #[cfg(windows)]
            quit: Mutex::default(),
        });
        let (tx, rx) = channel::<Vec<u8>>();
        let (over, done) = channel::<()>();
        let me = shared.clone();
        thread::spawn(move || {
            if elevated {
                run_elevated(&me, debug, rx);
            } else {
                run_child(&me, debug, rx);
            }
            let _ = over.send(());
        });
        Core { elevated, shared, tx: Some(tx), done, replies: HashMap::new(), next: 0 }
    }

    pub fn id(&self) -> u64 {
        self.shared.id
    }

    pub fn alive(&self) -> bool {
        self.tx.is_some() && self.shared.alive.load(Ordering::SeqCst)
    }

    fn write(&self, cmd: &Obj) {
        if let (Some(tx), Ok(mut line)) = (&self.tx, serde_json::to_vec(cmd)) {
            line.push(b'\n');
            let _ = tx.send(line);
        }
    }

    pub fn send(&mut self, cmd: Value) {
        self.send_obj(object(cmd));
    }

    fn send_obj(&mut self, cmd: Obj) {
        if self.alive() {
            self.write(&cmd);
            return;
        }
        let why = t("Не удалось отправить команду ядру", "Couldn't send a command to the core");
        let id = self.id();
        let reply = cmd.get("req").and_then(num).and_then(|r| self.replies.remove(&r));
        rt::later(0, move |app| {
            if let Some((_, reply)) = reply {
                reply(app, object(json!({"error": why})));
            }
            app.core_line(id, object(json!({"ev": "error", "message": why})));
        });
    }

    pub fn send_quiet(&self, cmd: Value) {
        if self.alive() {
            self.write(&object(cmd));
        }
    }

    pub fn request(&mut self, cmd: Value, reply: impl FnOnce(&mut App, Obj) + 'static) {
        self.request_in(REPLY_MS, cmd, reply);
    }

    pub fn request_in(&mut self, ms: i64, cmd: Value, reply: impl FnOnce(&mut App, Obj) + 'static) {
        self.next += 1;
        let id = self.next;
        self.replies.insert(id, (now_ms() + ms, Box::new(reply)));
        let mut cmd = object(cmd);
        cmd.insert("req".into(), json!(id));
        self.send_obj(cmd);
        let core = self.id();
        rt::later(ms as u64 + 50, move |app| app.core_overdue(core));
    }

    pub fn reply_for(&mut self, e: &Obj) -> Option<Reply> {
        let id = e.get("req").and_then(num)?;
        self.replies.remove(&id).map(|r| r.1)
    }

    pub fn overdue(&mut self) -> Vec<Reply> {
        let now = now_ms();
        let late: Vec<i64> = self.replies.iter().filter(|(_, (at, _))| *at <= now).map(|(id, _)| *id).collect();
        late.into_iter().filter_map(|id| self.replies.remove(&id)).map(|r| r.1).collect()
    }

    pub fn drain(&mut self) -> Vec<Reply> {
        std::mem::take(&mut self.replies).into_values().map(|r| r.1).collect()
    }

    pub fn close(mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
        self.tx = None;
        let (shared, done) = (self.shared.clone(), std::mem::replace(&mut self.done, channel().1));
        thread::spawn(move || {
            if done.recv_timeout(Duration::from_secs(3)).is_err() {
                kill(&shared);
            }
        });
    }

    pub fn shutdown(mut self) {
        let died = !self.elevated && !self.shared.alive.load(Ordering::SeqCst);
        self.shared.closed.store(true, Ordering::SeqCst);
        self.tx = None;
        if died {
            restore();
        } else if self.done.recv_timeout(Duration::from_secs(2)).is_err() {
            kill(&self.shared);
        }
    }
}

fn kill(shared: &Shared) {
    #[cfg(windows)]
    if let Some(quit) = shared.quit.lock().unwrap().as_ref() {
        quit.set();
    }
    if let Ok(mut c) = shared.child.try_lock()
        && let Some(c) = c.as_mut()
    {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn restore() {
    let Ok(mut c) = command(&binary()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(log_file()).spawn() else { return };
    for _ in 0..60 {
        if !matches!(c.try_wait(), Ok(None)) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = c.kill();
}

pub fn command(program: &Path) -> Command {
    let mut c = platform::quiet(program);
    if let Some(dir) = store::portable_dir() {
        c.env("RYNET_HOME", dir);
    }
    if !ru() {
        c.env("RYNET_LANG", "en");
    }
    c
}

fn log_file() -> Stdio {
    OpenOptions::new().create(true).append(true).open(store::path("core.log")).map_or_else(|_| Stdio::null(), Stdio::from)
}

fn trim_log(file: &Path) {
    const MAX: u64 = 8 << 20;
    const KEEP: u64 = 5 << 20;
    let work = || -> std::io::Result<()> {
        let size = fs::metadata(file)?.len();
        if size <= MAX {
            return Ok(());
        }
        let mut f = OpenOptions::new().read(true).write(true).open(file)?;
        f.seek(SeekFrom::Start(size - KEEP))?;
        let mut tail = Vec::new();
        (&mut f).take(KEEP).read_to_end(&mut tail)?;
        let from = tail.iter().position(|b| *b == b'\n').map_or(0, |n| n + 1);
        f.set_len(0)?;
        f.seek(SeekFrom::Start(0))?;
        f.write_all(&tail[from..])
    };
    let _ = work();
}

fn run_child(shared: &Arc<Shared>, debug: bool, rx: Receiver<Vec<u8>>) {
    trim_log(&store::path("core.log"));
    let mut c = command(&binary());
    if debug {
        c.env("RUST_LOG", "info,rv=debug");
    }
    let Ok(mut child) = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log_file()).spawn() else {
        shared.finish();
        return;
    };
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    *shared.child.lock().unwrap() = Some(child);
    if let Some(stdin) = stdin {
        thread::spawn(move || pump(rx, stdin));
    }
    if let Some(stdout) = stdout {
        shared.read(stdout);
    }
    if let Some(c) = shared.child.lock().unwrap().as_mut() {
        let _ = c.wait();
    }
    shared.finish();
}

#[cfg(not(windows))]
fn run_elevated(shared: &Arc<Shared>, debug: bool, rx: Receiver<Vec<u8>>) {
    run_child(shared, debug, rx);
}

#[cfg(windows)]
fn run_elevated(shared: &Arc<Shared>, debug: bool, rx: Receiver<Vec<u8>>) {
    use rv_service::{BYE, Hello, win};
    let old = if win::ready(&win::my_path()) { Ok(None) } else { run_task(shared, debug) };
    match old {
        Ok(Some((read, write))) => {
            thread::spawn(move || {
                pump(rx, &write);
                let _ = write.shutdown(std::net::Shutdown::Both);
            });
            shared.read(read);
            return shared.finish();
        }
        Ok(None) => {}
        Err(why) => return shared.refuse(&why),
    }
    let hello = Hello { english: !ru(), debug, portable: store::portable_dir().is_some() };
    let link = win::connect(hello, Duration::from_secs(20)).and_then(|p| Ok((p.end(None)?, p.end(None)?, p.quit.clone())));
    let (read, mut write, quit) = match link {
        Ok(l) => l,
        Err(e) => return shared.refuse(&e.to_string()),
    };
    *shared.quit.lock().unwrap() = Some(quit);
    thread::spawn(move || {
        pump(rx, &mut write);
        let _ = write.write_all(BYE.as_bytes());
    });
    shared.read(read);
    shared.finish();
}

#[cfg(windows)]
type Tcp = std::net::TcpStream;

#[cfg(windows)]
fn run_task(shared: &Arc<Shared>, debug: bool) -> Result<Option<(BufReader<Tcp>, Tcp)>, String> {
    let dir = store::user_dir();
    let port_file = dir.join("core.port");
    let _ = fs::remove_file(&port_file);
    for (name, value) in [("core.debug", debug.then_some("1")), ("core.lang", (!ru()).then_some("en"))] {
        let _ = match value {
            Some(v) => fs::write(dir.join(name), v),
            None => fs::remove_file(dir.join(name)),
        };
    }
    match platform::run_for("schtasks", &["/run", "/tn", rv_service::TASK], 15_000) {
        Some((0, _)) => {}
        Some((_, text)) if !text.is_empty() => return Err(text),
        _ => return Err(t("задача не запустилась", "the task did not start")),
    }
    let deadline = now_ms() + 20_000;
    let (port, token) = loop {
        let text = fs::read_to_string(&port_file).unwrap_or_default();
        let parts: Vec<&str> = text.split_whitespace().collect();
        if let [port, token] = parts[..]
            && let Ok(port) = port.parse::<u16>()
            && port > 0
        {
            break (port, token.to_string());
        }
        if now_ms() > deadline || shared.closed.load(Ordering::SeqCst) {
            return Err(t("ядро не ответило", "the core did not respond"));
        }
        thread::sleep(Duration::from_millis(100));
    };
    let talk = || {
        let mut write = Tcp::connect(("127.0.0.1", port))?;
        write.set_nodelay(true)?;
        write.write_all(format!("{token}\n{{\"cmd\":\"service\"}}\n").as_bytes())?;
        let mut read = BufReader::with_capacity(64 << 10, write.try_clone()?);
        let (mut early, mut line) = (Vec::new(), String::new());
        while read.read_line(&mut line)? > 0 {
            if let Ok(Value::Object(e)) = serde_json::from_str(&line) {
                if str_of(&e, "ev") != "service" {
                    early.push(e);
                } else if e.get("error").is_some_and(|e| !e.is_null()) {
                    early.into_iter().for_each(|e| shared.push(e));
                    return Ok(Some((read, write)));
                } else {
                    write.set_read_timeout(Some(Duration::from_secs(8)))?;
                    let _ = std::io::copy(&mut read, &mut std::io::sink());
                    return Ok(None);
                }
            }
            line.clear();
        }
        Err(std::io::ErrorKind::ConnectionReset.into())
    };
    talk().map_err(|e: std::io::Error| e.to_string())
}

pub fn core_name() -> &'static str {
    if cfg!(windows) { "rynet-core.exe" } else { "rynet-core" }
}

pub fn resource(name: &str, env: bool) -> Option<PathBuf> {
    let here = store::exe_dir().join(name);
    if here.exists() {
        return Some(here);
    }
    let set = env.then(|| std::env::var_os("RYNET_CORE")).flatten().filter(|e| !e.is_empty())?;
    Some(Path::new(&set).with_file_name(name)).filter(|p| p.exists())
}

fn stable_copy(src: &Path, base: &Path) -> PathBuf {
    let dir = base.join("rynet/bin");
    let _ = fs::create_dir_all(&dir);
    let copy = dir.join(core_name());
    if !same_file(src, &copy) {
        let tmp = dir.join(format!("{}.new", core_name()));
        let _ = fs::remove_file(&tmp);
        if fs::copy(src, &tmp).is_ok() {
            platform::make_executable(&tmp);
            let _ = fs::remove_file(&copy);
            let _ = fs::rename(&tmp, &copy);
        }
    }
    copy
}

pub fn same_file(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    if len(a).is_none() || len(a) != len(b) {
        return false;
    }
    let (Ok(mut a), Ok(mut b)) = (File::open(a), File::open(b)) else { return false };
    let (mut x, mut y) = (vec![0u8; 256 << 10], vec![0u8; 256 << 10]);
    loop {
        let n = a.read(&mut x).unwrap_or(0);
        if n == 0 {
            return b.read(&mut y).unwrap_or(1) == 0;
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return false;
        }
    }
}

#[cfg(target_os = "linux")]
pub const GRANTED: &str = "/usr/local/lib/rynet/rynet-core";

#[cfg(target_os = "linux")]
pub fn granted() -> bool {
    same_file(&bundled(), Path::new(GRANTED))
}

pub fn binary() -> PathBuf {
    if let Some(env) = std::env::var_os("RYNET_CORE").filter(|e| !e.is_empty()) {
        return env.into();
    }
    #[cfg(target_os = "linux")]
    if granted() {
        return GRANTED.into();
    }
    bundled()
}

pub fn bundled() -> PathBuf {
    if let Some(res) = resource(core_name(), false) {
        if std::env::var_os("APPIMAGE").is_some_and(|a| !a.is_empty()) {
            return stable_copy(&res, &store::xdg("XDG_DATA_HOME", ".local/share"));
        }
        if platform::executable(&res) || (platform::make_executable(&res) && platform::executable(&res)) {
            return res;
        }
        return stable_copy(&res, &store::xdg("XDG_CACHE_HOME", ".cache"));
    }
    let starts = [std::env::current_dir().ok(), Some(store::exe_dir())];
    for start in starts.into_iter().flatten() {
        for d in start.ancestors() {
            let f = d.join("core/target/release").join(core_name());
            if platform::executable(&f) {
                return f;
            }
        }
    }
    core_name().into()
}
