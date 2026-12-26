//! Sending songs straight to another computer or phone in the same house, without any server.
//!
//! Devices find each other only while the screen for it is open. The two agree on keys that nobody else
//! knows, and both show a six-digit number made from them. When the people see the same number on both,
//! nobody sits in between, and only then can songs be sent. A song that arrives never replaces another.
use crate::songs;
use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, KeyInit};
use descant_engine::file;
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use x25519_dalek::{PublicKey, StaticSecret};

/// Where devices look for each other, and answer.
pub const PORT: u16 = 47474;
const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 71, 74);
const HELLO: &[u8; 8] = b"DESCANT1";
/// Larger than any song, small enough to keep in memory.
const LARGEST: usize = 64 << 20;
/// Before both have agreed there is nothing long to say.
const SMALL: usize = 4096;
const QUIET: Duration = Duration::from_secs(20);

type Res<T> = Result<T, String>;
fn say(e: impl ToString) -> String {
    e.to_string()
}
/// What another device calls itself, made safe to show.
fn tidy(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    match s.trim() {
        "" => "A device".into(),
        s => s.into(),
    }
}

#[derive(Serialize, Deserialize)]
struct Beacon {
    descant: u8,
    id: u64,
    name: String,
    port: u16,
    /// An answer to somebody else's, which needs no answer.
    #[serde(default)]
    reply: bool,
}
struct Seen {
    id: u64,
    name: String,
    at: SocketAddr,
    when: Instant,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "snake_case")]
enum Word {
    Name { name: String },
    Agree,
    Song { name: String },
    Got { name: String },
    Refused { name: String, why: String },
    Here,
    Bye,
}
enum Job {
    Say(Word),
    Song(PathBuf),
}
struct Link {
    n: u64,
    name: String,
    number: String,
    agreed: bool,
    they_agreed: bool,
    /// Songs asked to be sent, and how many of them the other device has.
    asked: usize,
    sent: usize,
    got: Vec<String>,
    /// Songs that arrived but were here already.
    same: usize,
    trouble: Vec<String>,
    jobs: mpsc::Sender<Job>,
    wire: TcpStream,
}
#[derive(Default)]
struct Shared {
    seen: Vec<Seen>,
    link: Option<Link>,
    calling: bool,
    /// Why the last connection ended, if it did not end as asked.
    error: Option<String>,
    count: u64,
}
struct Common {
    id: u64,
    name: String,
    folder: PathBuf,
    off: AtomicBool,
    /// Goes up whenever there is something new to show.
    news: AtomicU64,
    s: Mutex<Shared>,
}
impl Common {
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.s.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn told(&self) {
        self.news.fetch_add(1, Ordering::Relaxed);
    }
    fn off(&self) -> bool {
        self.off.load(Ordering::Relaxed)
    }
}

/// The screen for sending songs is open. Everything ends when this is dropped.
pub struct Near {
    c: Arc<Common>,
    port: u16,
    known: u64,
}
impl Drop for Near {
    fn drop(&mut self) {
        self.c.off.store(true, Ordering::Relaxed);
        self.leave();
    }
}
impl Near {
    pub fn open(name: &str, folder: &Path) -> Res<Near> {
        let door = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
            .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))
            .map_err(|e| format!("the network cannot be used: {e}"))?;
        door.set_nonblocking(true).map_err(say)?;
        let port = door.local_addr().map_err(say)?.port();
        let mut id = [0; 8];
        getrandom::fill(&mut id).map_err(say)?;
        let c = Arc::new(Common {
            id: u64::from_le_bytes(id),
            name: tidy(name),
            folder: folder.into(),
            off: AtomicBool::new(false),
            news: AtomicU64::new(1),
            s: Mutex::default(),
        });
        let d = c.clone();
        std::thread::spawn(move || answer(&d, &door));
        let d = c.clone();
        // Without this, an address can still be typed.
        std::thread::spawn(move || drop(look_around(&d, port)));
        Ok(Near { c, port, known: 0 })
    }
    /// What to type on the other device when it does not show up by itself.
    pub fn address(&self) -> Option<String> {
        let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        // Nothing is sent: this only asks which way it would go.
        s.connect((GROUP, PORT)).ok()?;
        let ip = s.local_addr().ok()?.ip();
        if ip.is_unspecified() {
            None
        } else if self.port == PORT {
            Some(ip.to_string())
        } else {
            Some(format!("{ip}:{}", self.port))
        }
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    /// Whether anything happened since this was last asked.
    pub fn news(&mut self) -> bool {
        let n = self.c.news.load(Ordering::Relaxed);
        std::mem::replace(&mut self.known, n) != n
    }
    pub fn state(&self) -> Value {
        let address = self.address();
        let s = self.c.lock();
        json!({
            "name": self.c.name,
            "address": address,
            "calling": s.calling,
            "error": s.error,
            "seen": s.seen.iter().map(|x| json!({"name": x.name, "address": x.at.to_string()})).collect::<Vec<_>>(),
            "link": s.link.as_ref().map(|l| json!({
                "name": l.name, "number": l.number, "agreed": l.agreed, "ready": l.agreed && l.they_agreed,
                "asked": l.asked, "sent": l.sent, "got": l.got, "same": l.same, "trouble": l.trouble,
            })),
        })
    }
    pub fn call(&self, address: &str) -> Res<()> {
        let a = address.trim().to_string();
        let to = if a.parse::<IpAddr>().is_ok() || !a.contains(':') {
            (a.as_str(), PORT).to_socket_addrs()
        } else {
            a.as_str().to_socket_addrs()
        };
        let to = to
            .ok()
            .and_then(|mut x| x.next())
            .ok_or("that is not an address; it looks like 192.168.1.20")?;
        {
            let mut s = self.c.lock();
            if s.calling || s.link.is_some() {
                return Err("already connected; leave that first".into());
            }
            s.calling = true;
            s.error = None;
        }
        self.c.told();
        let c = self.c.clone();
        std::thread::spawn(move || {
            let r = TcpStream::connect_timeout(&to, Duration::from_secs(6))
                .map_err(|_| {
                    "The other device did not answer. Is this screen open there too? If a firewall is on, connect from the other device instead.".to_string()
                })
                .and_then(|w| talk(&c, w, true));
            ended(&c, r);
        });
        Ok(())
    }
    /// The person here saw the same number on both.
    pub fn agree(&self) -> Res<()> {
        let mut s = self.c.lock();
        let l = s.link.as_mut().ok_or("not connected")?;
        if !l.agreed {
            l.agreed = true;
            let _ = l.jobs.send(Job::Say(Word::Agree));
        }
        drop(s);
        self.c.told();
        Ok(())
    }
    pub fn send(&self, songs: Vec<PathBuf>) -> Res<()> {
        let mut s = self.c.lock();
        let l = s.link.as_mut().ok_or("not connected")?;
        if !(l.agreed && l.they_agreed) {
            return Err("first say on both devices that the numbers are the same".into());
        }
        for p in songs {
            l.asked += 1;
            let _ = l.jobs.send(Job::Song(p));
        }
        drop(s);
        self.c.told();
        Ok(())
    }
    pub fn leave(&self) {
        let l = self.c.lock().link.take();
        if let Some(l) = l {
            let _ = l.jobs.send(Job::Say(Word::Bye));
            self.c.told();
        }
    }
}

/// Tell others we are here, and listen for them.
fn look_around(c: &Common, port: u16) -> Res<()> {
    let u = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))
        .or_else(|_| UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)))
        .map_err(say)?;
    u.set_broadcast(true).map_err(say)?;
    let _ = u.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED);
    u.set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(say)?;
    let beacon = |reply| {
        serde_json::to_vec(&Beacon {
            descant: 1,
            id: c.id,
            name: c.name.clone(),
            port,
            reply,
        })
        .unwrap_or_default()
    };
    let (ours, back) = (beacon(false), beacon(true));
    let mut last: Option<Instant> = None;
    let mut buf = [0; 1024];
    while !c.off() {
        if last.is_none_or(|t| t.elapsed() > Duration::from_millis(1500)) {
            last = Some(Instant::now());
            let _ = u.send_to(&ours, (Ipv4Addr::BROADCAST, PORT));
            let _ = u.send_to(&ours, (GROUP, PORT));
            let mut s = c.lock();
            let n = s.seen.len();
            s.seen.retain(|x| x.when.elapsed() < Duration::from_secs(7));
            if s.seen.len() != n {
                c.told();
            }
        }
        let Ok((n, from)) = u.recv_from(&mut buf) else {
            continue;
        };
        let Ok(b) = serde_json::from_slice::<Beacon>(&buf[..n]) else {
            continue;
        };
        if b.descant != 1 || b.id == c.id {
            continue;
        }
        if !b.reply {
            let _ = u.send_to(&back, from);
        }
        let at = SocketAddr::new(from.ip(), b.port);
        let name = tidy(&b.name);
        let mut s = c.lock();
        if let Some(x) = s.seen.iter_mut().find(|x| x.id == b.id) {
            x.when = Instant::now();
            // One device can be reached in several ways; the first will do.
            if x.name != name {
                x.name = name;
                c.told();
            }
        } else if s.seen.len() < 30 {
            s.seen.push(Seen {
                id: b.id,
                name,
                at,
                when: Instant::now(),
            });
            c.told();
        }
    }
    Ok(())
}
fn answer(c: &Arc<Common>, door: &TcpListener) {
    while !c.off() {
        let Ok((w, _)) = door.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        // One at a time. Whoever comes meanwhile is turned away.
        {
            let mut s = c.lock();
            if s.calling || s.link.is_some() {
                continue;
            }
            s.calling = true;
        }
        let c = c.clone();
        std::thread::spawn(move || {
            let r = w
                .set_nonblocking(false)
                .map_err(say)
                .and_then(|_| talk(&c, w, false));
            ended(&c, r);
        });
    }
}
fn ended(c: &Common, r: Res<()>) {
    let mut s = c.lock();
    s.calling = false;
    if let Err(e) = r {
        s.error = Some(e);
    }
    drop(s);
    c.told();
}

struct Keys {
    ours: ChaCha20Poly1305,
    theirs: ChaCha20Poly1305,
    number: String,
}
/// Agree on keys. The caller is bound to its half before it sees the other's, so that somebody in between
/// gets one guess at the number and cannot search for a pair of keys that shows the same one.
fn keys(w: &mut TcpStream, caller: bool) -> Res<Keys> {
    let lost = |_| "The other device went away.".to_string();
    let mut secret = [0; 32];
    let mut nonce = [0; 32];
    getrandom::fill(&mut secret).map_err(say)?;
    getrandom::fill(&mut nonce).map_err(say)?;
    let secret = StaticSecret::from(secret);
    let ours = [*PublicKey::from(&secret).as_bytes(), nonce].concat();
    let promise = |half: &[u8]| {
        Sha256::new()
            .chain_update(b"descant promise")
            .chain_update(half)
            .finalize()
    };
    let mut hello = [0; 8];
    w.write_all(HELLO).map_err(lost)?;
    w.read_exact(&mut hello).map_err(lost)?;
    if &hello != HELLO {
        return Err("The other device has a different version of Descant.".into());
    }
    let mut theirs = [0; 64];
    if caller {
        w.write_all(&promise(&ours)).map_err(lost)?;
        w.read_exact(&mut theirs).map_err(lost)?;
        w.write_all(&ours).map_err(lost)?;
    } else {
        let mut promised = [0; 32];
        w.read_exact(&mut promised).map_err(lost)?;
        w.write_all(&ours).map_err(lost)?;
        w.read_exact(&mut theirs).map_err(lost)?;
        if promise(&theirs)[..] != promised[..] {
            return Err("The connection was tampered with.".into());
        }
    }
    let key: [u8; 32] = theirs[..32].try_into().unwrap();
    let shared = secret.diffie_hellman(&PublicKey::from(key));
    if !shared.was_contributory() {
        return Err("The connection was tampered with.".into());
    }
    let (a, b) = if caller {
        (&ours[..], &theirs[..])
    } else {
        (&theirs[..], &ours[..])
    };
    let all = Sha256::new()
        .chain_update(HELLO)
        .chain_update(a)
        .chain_update(b)
        .finalize();
    let h = Hkdf::<Sha256>::new(Some(&all), shared.as_bytes());
    let make = |what: &[u8]| {
        let mut k = [0; 32];
        h.expand(what, &mut k).expect("a short key");
        k
    };
    let (ab, ba, n) = (make(b"caller"), make(b"called"), make(b"number"));
    let n = u64::from_le_bytes(n[..8].try_into().unwrap()) % 1_000_000;
    let cipher = |k: [u8; 32]| ChaCha20Poly1305::new(&k.into());
    let (ours, theirs) = if caller { (ab, ba) } else { (ba, ab) };
    Ok(Keys {
        ours: cipher(ours),
        theirs: cipher(theirs),
        number: format!("{:03} {:03}", n / 1000, n % 1000),
    })
}
fn count(n: &mut u64) -> [u8; 12] {
    let mut b = [0; 12];
    b[..8].copy_from_slice(&n.to_le_bytes());
    *n += 1;
    b
}
fn put(w: &mut TcpStream, k: &ChaCha20Poly1305, n: &mut u64, word: &Word, body: &[u8]) -> Res<()> {
    let head = serde_json::to_vec(word).map_err(say)?;
    let mut b = (head.len() as u32).to_le_bytes().to_vec();
    b.extend(head);
    b.extend(body);
    let b = k
        .encrypt(&count(n).into(), &b[..])
        .map_err(|_| "could not be sent")?;
    w.write_all(&(b.len() as u32).to_le_bytes()).map_err(say)?;
    w.write_all(&b).map_err(say)
}
fn get(
    w: &mut TcpStream,
    k: &ChaCha20Poly1305,
    n: &mut u64,
    most: impl Fn() -> usize,
) -> Res<(Word, Vec<u8>)> {
    let lost = "The other device went away.";
    let odd = "The connection was tampered with.";
    let mut len = [0; 4];
    w.read_exact(&mut len).map_err(|_| lost)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > most() {
        return Err(odd.into());
    }
    // Grows as it arrives, so that a large number alone takes no memory.
    let mut b = vec![];
    w.take(len as u64).read_to_end(&mut b).map_err(|_| lost)?;
    if b.len() < len {
        return Err(lost.into());
    }
    let b = k.decrypt(&count(n).into(), &b[..]).map_err(|_| odd)?;
    let head = b
        .get(..4)
        .map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize)
        .ok_or(odd)?;
    let rest = &b[4..];
    if head > rest.len() {
        return Err(odd.into());
    }
    let word = serde_json::from_slice(&rest[..head])
        .map_err(|_| "The other device has a different version of Descant.")?;
    Ok((word, rest[head..].to_vec()))
}

/// One connection, from beginning to end.
fn talk(c: &Arc<Common>, mut w: TcpStream, caller: bool) -> Res<()> {
    let _ = w.set_nodelay(true);
    w.set_read_timeout(Some(QUIET)).map_err(say)?;
    w.set_write_timeout(Some(QUIET)).map_err(say)?;
    let k = keys(&mut w, caller)?;
    let (jobs, todo) = mpsc::channel();
    let mut out = w.try_clone().map_err(say)?;
    let spare = w.try_clone().map_err(say)?;
    let ours = k.ours;
    let me = c.name.clone();
    std::thread::spawn(move || {
        let mut n = 0;
        let go = || -> Res<()> {
            put(&mut out, &ours, &mut n, &Word::Name { name: me }, &[])?;
            loop {
                match todo.recv_timeout(Duration::from_secs(5)) {
                    Ok(Job::Say(word)) => {
                        put(&mut out, &ours, &mut n, &word, &[])?;
                        if matches!(word, Word::Bye) {
                            return Ok(());
                        }
                    }
                    Ok(Job::Song(p)) => {
                        let name = p
                            .file_stem()
                            .map_or(String::new(), |x| x.to_string_lossy().into());
                        let b = std::fs::read(&p).unwrap_or_default();
                        put(&mut out, &ours, &mut n, &Word::Song { name }, &b)?;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        put(&mut out, &ours, &mut n, &Word::Here, &[])?
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                }
            }
        };
        let _ = go();
        let _ = out.shutdown(std::net::Shutdown::Both);
    });
    let mut n = 0;
    let Word::Name { name } = get(&mut w, &k.theirs, &mut n, || SMALL)?.0 else {
        return Err("The other device has a different version of Descant.".into());
    };
    let me = {
        let mut s = c.lock();
        if c.off() {
            return Ok(());
        }
        s.calling = false;
        s.error = None;
        s.count += 1;
        let me = s.count;
        s.link = Some(Link {
            n: me,
            name: tidy(&name),
            number: k.number,
            agreed: false,
            they_agreed: false,
            asked: 0,
            sent: 0,
            got: vec![],
            same: 0,
            trouble: vec![],
            jobs,
            wire: spare,
        });
        me
    };
    c.told();
    let r = listen(c, &mut w, &k.theirs, &mut n, me);
    let mut s = c.lock();
    if s.link.as_ref().is_some_and(|l| l.n == me) {
        if let Some(l) = s.link.take() {
            let _ = l.wire.shutdown(std::net::Shutdown::Both);
        }
        r
    } else {
        // Left from here, so there is nothing to report.
        Ok(())
    }
}
fn listen(c: &Common, w: &mut TcpStream, k: &ChaCha20Poly1305, n: &mut u64, me: u64) -> Res<()> {
    loop {
        // Asked when something arrives: the person here may have agreed meanwhile.
        let most = || match &c.lock().link {
            Some(l) if l.n == me && l.agreed => LARGEST,
            _ => SMALL,
        };
        let (word, body) = get(w, k, n, most)?;
        let mut s = c.lock();
        let Some(l) = s.link.as_mut().filter(|l| l.n == me) else {
            return Ok(());
        };
        match word {
            Word::Agree => l.they_agreed = true,
            Word::Got { .. } => l.sent += 1,
            Word::Refused { name, why } => {
                l.trouble.push(format!("{}: {}", tidy(&name), tidy(&why)));
            }
            Word::Song { name } => {
                if !(l.agreed && l.they_agreed) {
                    return Err("The other device sent something nobody here agreed to.".into());
                }
                drop(s);
                let kept = keep(&c.folder, &name, &body);
                let mut s = c.lock();
                let Some(l) = s.link.as_mut().filter(|l| l.n == me) else {
                    return Ok(());
                };
                let _ = l.jobs.send(Job::Say(match kept {
                    Ok(Some(title)) => {
                        l.got.push(title);
                        Word::Got { name }
                    }
                    Ok(None) => {
                        l.same += 1;
                        Word::Got { name }
                    }
                    Err(why) => Word::Refused { name, why },
                }));
            }
            Word::Bye => return Err("The other device left.".into()),
            Word::Here | Word::Name { .. } => continue,
        }
        c.told();
    }
}
/// Put a song that arrived beside the others. `None` when the very same one is here already.
fn keep(folder: &Path, name: &str, b: &[u8]) -> Res<Option<String>> {
    let song = file::from_bytes(b).map_err(say)?;
    let here = std::fs::read_dir(folder).map_err(say)?;
    let same = here
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "descant"))
        .filter(|e| e.metadata().is_ok_and(|m| m.len() == b.len() as u64))
        .any(|e| std::fs::read(e.path()).is_ok_and(|x| x == b));
    if same {
        return Ok(None);
    }
    let to = songs::free_name(folder, name);
    file::save(&to, &song).map_err(say)?;
    let name = to
        .file_stem()
        .map_or(String::new(), |x| x.to_string_lossy().into());
    Ok(Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn pair() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        (a, l.accept().unwrap().0)
    }
    #[test]
    fn both_ends_show_one_number_and_understand_each_other() {
        let (mut a, mut b) = pair();
        let t = std::thread::spawn(move || (keys(&mut b, false).unwrap(), b));
        let ka = keys(&mut a, true).unwrap();
        let (kb, mut b) = t.join().unwrap();
        assert_eq!(ka.number, kb.number);
        put(&mut a, &ka.ours, &mut 0, &Word::Agree, b"xyz").unwrap();
        let (word, body) = get(&mut b, &kb.theirs, &mut 0, || SMALL).unwrap();
        assert!(matches!(word, Word::Agree) && body == b"xyz");
        // The same bytes a second time are not taken.
        put(&mut a, &ka.ours, &mut 0, &Word::Agree, b"xyz").unwrap();
        assert!(get(&mut b, &kb.theirs, &mut 1, || SMALL).is_err());
    }
    #[test]
    fn somebody_in_between_makes_the_numbers_differ() {
        let (mut a, mut ma) = pair();
        let (mut mb, mut b) = pair();
        let ta = std::thread::spawn(move || keys(&mut a, true).unwrap().number);
        let tb = std::thread::spawn(move || keys(&mut b, false).unwrap().number);
        let m1 = keys(&mut ma, false).unwrap().number;
        let m2 = keys(&mut mb, true).unwrap().number;
        let (na, nb) = (ta.join().unwrap(), tb.join().unwrap());
        assert_eq!((&na, &nb), (&m1, &m2));
        assert_ne!(na, nb);
    }
    #[test]
    fn a_caller_that_changes_its_mind_is_refused() {
        let (mut a, mut b) = pair();
        let t = std::thread::spawn(move || keys(&mut b, false).err());
        let mut buf = [0; 8 + 64];
        a.write_all(HELLO).unwrap();
        a.write_all(&[7; 32]).unwrap();
        a.read_exact(&mut buf).unwrap();
        a.write_all(&[9; 64]).unwrap();
        assert!(t.join().unwrap().unwrap().contains("tampered"));
    }
    #[test]
    fn nothing_long_is_taken_from_strangers() {
        let (mut a, mut b) = pair();
        let t = std::thread::spawn(move || {
            let k = keys(&mut b, false).unwrap();
            get(&mut b, &k.theirs, &mut 0, || SMALL).err()
        });
        keys(&mut a, true).unwrap();
        a.write_all(&u32::MAX.to_le_bytes()).unwrap();
        assert!(t.join().unwrap().is_some());
    }
}
