//! RetroAchievements without a network, as spruce's RAOfflineProxy does it: what the server
//! answered for an account, a game and its badges is kept on the card, and answers for them
//! again when it can't be reached; an unlock earned meanwhile is kept in a queue, answered as
//! awarded, and sent, signed for the time since it was earned, once back online.

use std::collections::HashSet;
use std::ffi::{c_char, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ffi::RETRYABLE_CLIENT_ERROR;
use crate::transport::{Request, Response, Transport};

/// Where the answers and the queue are kept, under the card's root.
pub const OFFLINE_DIR: &str = "Config/cheevos";
const PENDING: &str = "pending.txt";
const BADGES: &str = "badges";
const URLENCODED: &str = "application/x-www-form-urlencoded";

/// An unlock the server has not been told of yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unlock {
    pub user: String,
    pub achievement: u32,
    pub hash: String,
    /// When it was earned, in seconds since 1970.
    pub when: u64,
    pub url: String,
}

impl Unlock {
    fn line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\n",
            self.user, self.achievement, self.hash, self.when, self.url
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let mut f = line.split('\t');
        let unlock = Unlock {
            user: f.next()?.to_string(),
            achievement: f.next()?.parse().ok()?,
            hash: f.next()?.to_string(),
            when: f.next()?.parse().ok()?,
            url: f.next()?.trim_end().to_string(),
        };
        (!unlock.user.is_empty() && unlock.achievement != 0).then_some(unlock)
    }

    fn same(&self, other: &Unlock) -> bool {
        self.achievement == other.achievement && self.user.eq_ignore_ascii_case(&other.user)
    }
}

/// What caching one game ahead of time did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cached {
    /// Its achievements, the account's unlocks and the badges are on the card.
    Game { title: String, achievements: usize },
    /// RetroAchievements knows no game by its hash.
    Unknown,
    /// The server could not be reached.
    Unreachable,
    /// The server turned the account's token down.
    Refused,
}

/// The server's address for the API, as rcheevos makes it of the card's `host`.
pub fn dorequest_url(host: Option<&str>) -> String {
    match host.map(str::trim).filter(|h| !h.is_empty()) {
        None => "https://retroachievements.org/dorequest.php".into(),
        Some(h) if h.contains("://") => format!("{h}/dorequest.php"),
        Some(h) => format!("http://{h}/dorequest.php"),
    }
}

/// What a round of sending the queue did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    /// Unlocks the server took, or already had.
    pub sent: usize,
    /// Unlocks still waiting: the server could not be reached, or the account's token was
    /// turned down.
    pub left: usize,
}

pub struct Offline {
    dir: PathBuf,
    /// The card's root, to read whether bonus sets are wanted when a game's sets arrive; none
    /// keeps every set.
    root: Option<PathBuf>,
    online: Box<dyn Fn() -> bool + Send + Sync>,
    queue: Mutex<()>,
    queued: AtomicBool,
    fetching: Mutex<HashSet<String>>,
}

impl Offline {
    /// Answers kept in `root`'s Config/cheevos; `online` says whether a network is joined, so
    /// that without one the server isn't waited for.
    pub fn new(root: &Path, online: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let mut this = Self::at(root.join(OFFLINE_DIR), online);
        this.root = Some(root.to_path_buf());
        this
    }

    pub fn at(dir: PathBuf, online: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let this = Offline {
            dir,
            root: None,
            online: Box::new(online),
            queue: Mutex::new(()),
            queued: AtomicBool::new(false),
            fetching: Mutex::new(HashSet::new()),
        };
        this.queued
            .store(!this.read_queue().is_empty(), Ordering::Release);
        this
    }

    fn online(&self) -> bool {
        (self.online)()
    }

    /// Whether `user` could sign in with `token` with no network: the server let them in with
    /// it before.
    pub fn knows(&self, user: &str, token: &str) -> bool {
        self.read(&login_key(user))
            .is_some_and(|body| field_str(&body, "Token").as_deref() == Some(token))
    }

    /// Sends `request` through `inner`, or answers it from the card when the server can't be
    /// reached; `remaining` is how many achievements of the game loaded are still locked.
    pub fn send(
        self: &Arc<Self>,
        inner: &Arc<dyn Transport>,
        request: &Request,
        remaining: &dyn Fn() -> Option<u32>,
    ) -> Response {
        let post = request.post.as_deref().unwrap_or_default();
        let get = |k: &str| param(post, k);
        let api = get("r").unwrap_or_default();
        let user = get("u").unwrap_or_default();
        match api.as_str() {
            "login2" => {
                let key = login_key(&user);
                let cached = || {
                    let body = self.read(&key)?;
                    let token = get("t")?;
                    (field_str(&body, "Token").as_deref() == Some(token.as_str())).then_some(body)
                };
                self.kept(inner, request, &key, cached)
            }
            "achievementsets" | "patch" | "gameid" => {
                let Some(game) = get("m").or_else(|| get("g")) else {
                    return self.pass(inner, request);
                };
                let key = format!("{api}-{}", safe(&game));
                let mut response = self.kept(inner, request, &key, || self.read(&key));
                if ok(&response) && self.online() {
                    self.fetch_badges(inner, &response.body);
                }
                // the card keeps every set; rcheevos is handed only those wanted
                let bonus = self
                    .root
                    .as_deref()
                    .map_or(true, |root| crate::config::account(root).bonus_sets);
                if api == "achievementsets" && ok(&response) && !bonus {
                    response.body = without_bonus_sets(&response.body);
                }
                response
            }
            "startsession" => {
                let key = format!(
                    "session-{}-{}",
                    safe(&user.to_lowercase()),
                    get("g").unwrap_or_default()
                );
                let mut response = self.kept(inner, request, &key, || {
                    Some(self.read(&key).unwrap_or_else(|| {
                        format!(
                            r#"{{"Success":true,"Unlocks":[],"HardcoreUnlocks":[],"ServerNow":{}}}"#,
                            now()
                        )
                    }))
                });
                if ok(&response) {
                    let queued: Vec<_> = self
                        .read_queue()
                        .into_iter()
                        .filter(|u| u.user.eq_ignore_ascii_case(&user))
                        .collect();
                    response.body = with_unlocks(&response.body, &queued);
                }
                response
            }
            "awardachievement" => {
                if self.online() {
                    let response = inner.send(request);
                    if response.status != RETRYABLE_CLIENT_ERROR {
                        return response;
                    }
                }
                let id: u32 = get("a").and_then(|a| a.parse().ok()).unwrap_or(0);
                let ago: u64 = get("o").and_then(|o| o.parse().ok()).unwrap_or(0);
                self.enqueue(Unlock {
                    user: user.clone(),
                    achievement: id,
                    hash: get("m").unwrap_or_default(),
                    when: now().saturating_sub(ago),
                    url: request.url.clone(),
                });
                let login = self.read(&login_key(&user)).unwrap_or_default();
                let mut body = format!(r#"{{"Success":true,"AchievementID":{id}"#);
                for k in ["Score", "SoftcoreScore"] {
                    if let Some(n) = field_num(&login, k) {
                        body += &format!(r#","{k}":{n}"#);
                    }
                }
                if let Some(n) = remaining() {
                    body += &format!(r#","AchievementsRemaining":{n}"#);
                }
                body.push('}');
                reply(body)
            }
            "ping" if !self.online() => reply(r#"{"Success":true}"#.into()),
            _ => self.pass(inner, request),
        }
    }

    /// A badge or game icon, from the card when it was fetched before.
    pub fn fetch(&self, inner: &dyn Transport, url: &str) -> Option<Vec<u8>> {
        let path = self.badge_path(url)?;
        if let Ok(png) = std::fs::read(&path) {
            return Some(png);
        }
        if !self.online() {
            return None;
        }
        let png = inner.fetch(url)?;
        self.write(&path, &png);
        Some(png)
    }

    /// Whether any unlock is waiting to be sent.
    pub fn queued(&self) -> bool {
        self.queued.load(Ordering::Acquire)
    }

    pub fn pending(&self) -> Vec<Unlock> {
        self.read_queue()
    }

    /// Sends the waiting unlocks through `inner`, oldest first, each signed for how long ago it
    /// was earned, with the token the server last gave its account.
    pub fn flush(&self, inner: &dyn Transport) -> Sent {
        let waiting = self.read_queue();
        let mut done = Vec::new();
        let mut result = Sent::default();
        for unlock in &waiting {
            let Some(token) = self
                .read(&login_key(&unlock.user))
                .and_then(|b| field_str(&b, "Token"))
            else {
                continue;
            };
            let seconds = now().saturating_sub(unlock.when).min(u32::MAX as u64) as u32;
            let Some(post) = award_post(
                &unlock.user,
                &token,
                unlock.achievement,
                &unlock.hash,
                seconds,
            ) else {
                done.push(unlock.clone());
                continue;
            };
            let response = inner.send(&Request {
                url: unlock.url.clone(),
                post: Some(post),
                content_type: Some(URLENCODED.into()),
            });
            let body = String::from_utf8_lossy(&response.body);
            if response.status == RETRYABLE_CLIENT_ERROR || response.status >= 500 {
                break;
            }
            if response.status == 401 || response.status == 403 {
                eprintln!(
                    "omega-zero: cheevos: queued unlock {} turned down: {body}",
                    unlock.achievement
                );
                continue;
            }
            if ok(&response) || body.contains("User already has") {
                result.sent += 1;
            } else {
                eprintln!(
                    "omega-zero: cheevos: dropping queued unlock {}: {body}",
                    unlock.achievement
                );
            }
            done.push(unlock.clone());
        }
        let _queue = self.queue.lock().unwrap();
        let left: Vec<_> = self
            .read_queue()
            .into_iter()
            .filter(|u| !done.iter().any(|d| d.same(u)))
            .collect();
        self.write_queue(&left);
        result.left = left.len();
        result
    }

    /// Asks the server at `url` now, as `user` signed in with `token`, what a game with the
    /// RetroAchievements `hash` would ask it once loaded, and keeps the answers and the badges
    /// as playing it online would: its achievements, and the account's unlocks of them, kept as
    /// the start of a session so offline they show as earned. No session is started, so the
    /// account's recently played games are left alone.
    pub fn prefetch(
        &self,
        inner: &dyn Transport,
        url: &str,
        user: &str,
        token: &str,
        hash: &str,
    ) -> Cached {
        let ask = |fields: &[(&str, &str)]| {
            let mut post = format!("r={}&u={}&t={}", fields[0].1, encode(user), encode(token));
            for (k, v) in &fields[1..] {
                post += &format!("&{k}={}", encode(v));
            }
            inner.send(&Request {
                url: url.to_string(),
                post: Some(post),
                content_type: Some(URLENCODED.into()),
            })
        };
        let sets = ask(&[("r", "achievementsets"), ("m", hash)]);
        if sets.status == RETRYABLE_CLIENT_ERROR || sets.status >= 500 {
            return Cached::Unreachable;
        }
        if sets.status == 401 || sets.status == 403 {
            return Cached::Refused;
        }
        if !ok(&sets) {
            return Cached::Unknown;
        }
        let body = String::from_utf8_lossy(&sets.body).into_owned();
        let game = field_num(&body, "GameId").filter(|&g| g > 0);
        self.write(
            &self
                .dir
                .join(format!("achievementsets-{}.json", safe(hash))),
            &sets.body,
        );
        let Some(game) = game else {
            return Cached::Unknown;
        };
        let game = game.to_string();
        // the account's unlocks, softcore and hardcore; a server that will not say leaves the
        // session to be started online, or offline with none
        let mut unlocks = Vec::new();
        for hardcore in ["0", "1"] {
            let got = ask(&[("r", "unlocks"), ("g", &game), ("h", hardcore)]);
            match got.status {
                RETRYABLE_CLIENT_ERROR => return Cached::Unreachable,
                401 | 403 => return Cached::Refused,
                _ if ok(&got) => {
                    unlocks.push(numbers(&String::from_utf8_lossy(&got.body), "UserUnlocks"))
                }
                _ => break,
            }
        }
        if let [soft, hard] = &unlocks[..] {
            let when = now();
            let list = |ids: &[u32]| -> String {
                ids.iter()
                    .map(|id| format!(r#"{{"ID":{id},"When":{when}}}"#))
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let session = format!(
                r#"{{"Success":true,"Unlocks":[{}],"HardcoreUnlocks":[{}],"ServerNow":{when}}}"#,
                list(soft),
                list(hard)
            );
            let key = format!("session-{}-{game}", safe(&user.to_lowercase()));
            self.write(&self.dir.join(format!("{key}.json")), session.as_bytes());
        }
        for url in badge_urls(&body) {
            if let Some(path) = self.badge_path(&url).filter(|p| !p.exists()) {
                if let Some(png) = inner.fetch(&url) {
                    self.write(&path, &png);
                }
            }
        }
        Cached::Game {
            title: field_str(&body, "Title").unwrap_or_default(),
            achievements: all_str(&body, "MemAddr").len(),
        }
    }

    fn pass(&self, inner: &Arc<dyn Transport>, request: &Request) -> Response {
        if self.online() {
            inner.send(request)
        } else {
            Response::unreachable()
        }
    }

    /// The server's answer, kept under `key` when it is a success; or, when the server can't
    /// be reached, what `cached` finds.
    fn kept(
        &self,
        inner: &Arc<dyn Transport>,
        request: &Request,
        key: &str,
        cached: impl FnOnce() -> Option<String>,
    ) -> Response {
        if self.online() {
            let response = inner.send(request);
            if ok(&response) {
                self.write(&self.dir.join(format!("{key}.json")), &response.body);
            }
            if response.status != RETRYABLE_CLIENT_ERROR {
                return response;
            }
        }
        match cached() {
            Some(body) => reply(body),
            None => Response::unreachable(),
        }
    }

    /// Fetches, one at a time and away from the server's thread, the badges of a game's
    /// achievements not on the card yet, so an unlock earned offline shows its own.
    fn fetch_badges(self: &Arc<Self>, inner: &Arc<dyn Transport>, body: &[u8]) {
        let mut urls = badge_urls(&String::from_utf8_lossy(body));
        let mut fetching = self.fetching.lock().unwrap();
        urls.retain(|u| {
            self.badge_path(u).is_some_and(|p| !p.exists()) && fetching.insert(u.clone())
        });
        drop(fetching);
        if urls.is_empty() {
            return;
        }
        let (this, inner) = (self.clone(), inner.clone());
        let thread = std::thread::Builder::new()
            .name("omega-cheevos-badges".into())
            .stack_size(crate::THREAD_STACK)
            .spawn(move || {
                for url in urls {
                    let png = inner.fetch(&url);
                    if let (Some(png), Some(path)) = (png, this.badge_path(&url)) {
                        this.write(&path, &png);
                    }
                    this.fetching.lock().unwrap().remove(&url);
                }
            });
        if let Err(e) = thread {
            eprintln!("omega-zero: cheevos: {e}");
        }
    }

    fn badge_path(&self, url: &str) -> Option<PathBuf> {
        let name = url.rsplit('/').next().filter(|n| !n.is_empty())?;
        Some(self.dir.join(BADGES).join(safe(name)))
    }

    fn read(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(format!("{key}.json"))).ok()
    }

    fn write(&self, path: &Path, bytes: &[u8]) {
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| omega_store::atomic_write(path, bytes));
        if let Err(e) = written {
            eprintln!("omega-zero: cheevos: {}: {e}", path.display());
        }
    }

    fn enqueue(&self, unlock: Unlock) {
        if unlock.achievement == 0 {
            return;
        }
        let _queue = self.queue.lock().unwrap();
        let mut queue = self.read_queue();
        if queue.iter().any(|u| u.same(&unlock)) {
            return;
        }
        eprintln!(
            "omega-zero: cheevos: offline, keeping unlock {} to send later",
            unlock.achievement
        );
        queue.push(unlock);
        self.write_queue(&queue);
    }

    fn read_queue(&self) -> Vec<Unlock> {
        std::fs::read_to_string(self.dir.join(PENDING))
            .unwrap_or_default()
            .lines()
            .filter_map(Unlock::parse)
            .collect()
    }

    fn write_queue(&self, queue: &[Unlock]) {
        let path = self.dir.join(PENDING);
        if queue.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            let text: String = queue.iter().map(Unlock::line).collect();
            self.write(&path, text.as_bytes());
        }
        self.queued.store(!queue.is_empty(), Ordering::Release);
    }
}

/// The badges of a game's achievements and its icon, as an achievement set answer names them.
fn badge_urls(body: &str) -> Vec<String> {
    let mut urls: Vec<String> = all_str(body, "BadgeURL");
    if urls.is_empty() {
        urls = all_str(body, "BadgeName")
            .into_iter()
            .map(|n| format!("https://media.retroachievements.org/Badge/{n}.png"))
            .collect();
    }
    urls.extend(all_str(body, "ImageIconUrl"));
    urls
}

/// A form value, percent-encoded.
fn encode(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The numbers in the array `"key": [..]` of `json`.
fn numbers(json: &str, key: &str) -> Vec<u32> {
    let Some(at) = value_at(json, key) else {
        return Vec::new();
    };
    let Some(rest) = json[at..].strip_prefix('[') else {
        return Vec::new();
    };
    let end = rest.find(']').unwrap_or(rest.len());
    rest[..end]
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect()
}

fn login_key(user: &str) -> String {
    format!("login-{}", safe(&user.to_lowercase()))
}

fn reply(body: String) -> Response {
    Response {
        status: 200,
        body: body.into_bytes(),
    }
}

fn ok(response: &Response) -> bool {
    response.status == 200
        && field_raw(&String::from_utf8_lossy(&response.body), "Success") == Some("true")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Only what a file name can hold, so a hash or username never leaves the folder.
fn safe(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' => c,
            _ => '_',
        })
        .collect::<String>()
        .trim_start_matches('.')
        .to_string()
}

fn award_post(
    user: &str,
    token: &str,
    achievement: u32,
    hash: &str,
    seconds: u32,
) -> Option<String> {
    let (user, token, hash) = (
        CString::new(user).ok()?,
        CString::new(token).ok()?,
        CString::new(hash).ok()?,
    );
    let mut out = [0 as c_char; 512];
    let len = unsafe {
        crate::ffi::omega_award_post(
            user.as_ptr(),
            token.as_ptr(),
            achievement,
            hash.as_ptr(),
            seconds,
            out.as_mut_ptr(),
            out.len(),
        )
    };
    (len > 0).then(|| unsafe { crate::ffi::text(out.as_ptr()) })
}

/// A form field of `post`, decoded.
pub fn param(post: &str, key: &str) -> Option<String> {
    post.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| decode(v))
    })
}

fn decode(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(x) => {
                        out.push(x);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where the value of the first `"key":` in `json` starts, past any spaces.
fn value_at(json: &str, key: &str) -> Option<usize> {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(i) = json[from..].find(&needle) {
        let after = from + i + needle.len();
        let rest = json[after..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            return Some(json.len() - rest.trim_start().len());
        }
        from = after;
    }
    None
}

/// The bare value (a number, true, false) of the first `"key":` in `json`.
fn field_raw<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let rest = &json[value_at(json, key)?..];
    let end = rest
        .find(|c: char| c == ',' || c == '}' || c == ']' || c.is_whitespace())
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

fn field_num(json: &str, key: &str) -> Option<i64> {
    field_raw(json, key)?.parse().ok()
}

fn field_str(json: &str, key: &str) -> Option<String> {
    string_at(json, value_at(json, key)?)
}

/// Every string value of `"key":` in `json`, empty ones left out.
fn all_str(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = json[from..].find(&needle) {
        let here = &json[from + i..];
        from += i + needle.len();
        if let Some(s) = value_at(here, key).and_then(|at| string_at(here, at)) {
            if !s.is_empty() {
                out.push(s);
            }
        }
    }
    out
}

/// The JSON string starting at `at` in `json`, unescaped as far as URLs and names need.
fn string_at(json: &str, at: usize) -> Option<String> {
    let rest = json[at..].strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?).unwrap_or('?'));
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
    None
}

/// A startsession answer with the queued unlocks added to its softcore ones, so an
/// achievement earned offline isn't earned again before the server hears of it.
fn with_unlocks(body: &[u8], queued: &[Unlock]) -> Vec<u8> {
    let json = String::from_utf8_lossy(body).into_owned();
    if queued.is_empty() {
        return json.into_bytes();
    }
    let entries: Vec<String> = queued
        .iter()
        .map(|u| format!(r#"{{"ID":{},"When":{}}}"#, u.achievement, u.when))
        .collect();
    let entries = entries.join(",");
    let out = match value_at(&json, "Unlocks").filter(|&i| json[i..].starts_with('[')) {
        Some(i) => {
            let rest = json[i + 1..].trim_start();
            let sep = if rest.starts_with(']') { "" } else { "," };
            format!("{}{entries}{sep}{}", &json[..i + 1], &json[i + 1..])
        }
        None => match json.find('{') {
            Some(i) => format!(
                r#"{}"Unlocks":[{entries}],{}"#,
                &json[..i + 1],
                &json[i + 1..]
            ),
            None => json,
        },
    };
    out.into_bytes()
}

/// `body`, an achievementsets answer, with the sets whose Type is "bonus" taken out of its
/// Sets: a game's subsets beside its main set. Left as it is when it cannot be read, or when
/// that would leave no set.
pub fn without_bonus_sets(body: &[u8]) -> Vec<u8> {
    match bonus_sets_out(body) {
        Some(out) => out,
        None => body.to_vec(),
    }
}

/// Where the JSON value starting at `at` ends (one past its last byte).
fn value_end(b: &[u8], mut at: usize) -> Option<usize> {
    match *b.get(at)? {
        b'"' => {
            at += 1;
            while at < b.len() {
                match b[at] {
                    b'\\' => at += 2,
                    b'"' => return Some(at + 1),
                    _ => at += 1,
                }
            }
            None
        }
        b'{' | b'[' => {
            let mut depth = 0usize;
            while at < b.len() {
                match b[at] {
                    b'"' => {
                        at = value_end(b, at)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(at + 1);
                        }
                    }
                    _ => {}
                }
                at += 1;
            }
            None
        }
        _ => {
            while at < b.len() && !matches!(b[at], b',' | b'}' | b']') {
                at += 1;
            }
            Some(at)
        }
    }
}

fn skip_space(b: &[u8], mut at: usize) -> usize {
    while at < b.len() && b[at].is_ascii_whitespace() {
        at += 1;
    }
    at
}

/// The members of the object at `at` (its `{`): each key's text and where its value lies.
fn members(b: &[u8], at: usize) -> Option<Vec<(&[u8], std::ops::Range<usize>)>> {
    let mut out = Vec::new();
    let mut i = skip_space(b, at + 1);
    if b.get(i) == Some(&b'}') {
        return Some(out);
    }
    loop {
        let key_end = value_end(b, i)?;
        let key = b.get(i + 1..key_end - 1)?;
        i = skip_space(b, key_end);
        (b.get(i) == Some(&b':')).then_some(())?;
        let start = skip_space(b, i + 1);
        let end = value_end(b, start)?;
        out.push((key, start..end));
        i = skip_space(b, end);
        match b.get(i)? {
            b',' => i = skip_space(b, i + 1),
            b'}' => return Some(out),
            _ => return None,
        }
    }
}

fn bonus_sets_out(b: &[u8]) -> Option<Vec<u8>> {
    let root = skip_space(b, 0);
    let (_, sets) = members(b, root)?.into_iter().find(|(k, _)| *k == b"Sets")?;
    (b.get(sets.start) == Some(&b'[')).then_some(())?;
    let mut kept: Vec<&[u8]> = Vec::new();
    let mut dropped = 0;
    let mut i = skip_space(b, sets.start + 1);
    while i < sets.end - 1 {
        let end = value_end(b, i)?;
        let set = &b[i..end];
        let bonus = members(b, i)?
            .into_iter()
            .any(|(k, v)| k == b"Type" && &b[v] == b"\"bonus\"");
        if bonus {
            dropped += 1;
        } else {
            kept.push(set);
        }
        i = skip_space(b, end);
        if b.get(i) == Some(&b',') {
            i = skip_space(b, i + 1);
        }
    }
    if dropped == 0 || kept.is_empty() {
        return None;
    }
    let mut out = b[..sets.start].to_vec();
    out.push(b'[');
    out.extend_from_slice(&kept.join(&b","[..]));
    out.push(b']');
    out.extend_from_slice(&b[sets.end..]);
    Some(out)
}

#[cfg(test)]
mod bonus_tests {
    use super::*;

    const SETS: &str = r#"{"Success":true,"Title":"Game {x}","Sets":[
        {"Title":null,"Type":"core","Achievements":[{"ID":1,"Type":"progression","MemAddr":"0xH1=1"}]},
        {"Title":"Bonus \"one\" {","Type":"bonus","Achievements":[{"ID":2,"Type":null}]},
        {"Title":"Hard","Type": "bonus" ,"Achievements":[]}
    ],"RichPresencePatch":"Display:\nHi"}"#;

    #[test]
    fn bonus_sets_are_taken_out_and_the_rest_kept() {
        let out = String::from_utf8(without_bonus_sets(SETS.as_bytes())).unwrap();
        assert!(out.contains(r#""Type":"core""#));
        assert!(out.contains(r#""ID":1"#));
        assert!(!out.contains(r#""ID":2"#));
        assert!(!out.contains("Hard"));
        assert!(out.contains(r#""RichPresencePatch":"Display:\nHi"}"#));
        assert_eq!(field_str(&out, "Title").as_deref(), Some("Game {x}"));
    }

    #[test]
    fn an_achievement_s_own_type_is_not_its_set_s() {
        let body = r#"{"Sets":[{"Type":"core","Achievements":[{"Type":"bonus"}]}]}"#;
        assert_eq!(without_bonus_sets(body.as_bytes()), body.as_bytes());
    }

    #[test]
    fn a_game_with_only_bonus_sets_or_unreadable_sets_is_left_alone() {
        let only = r#"{"Sets":[{"Type":"bonus"}]}"#;
        assert_eq!(without_bonus_sets(only.as_bytes()), only.as_bytes());
        let broken = r#"{"Sets":[{"Type":"core"},{"Type":"bonus""#;
        assert_eq!(without_bonus_sets(broken.as_bytes()), broken.as_bytes());
        let none = r#"{"Success":true,"PatchData":{}}"#;
        assert_eq!(without_bonus_sets(none.as_bytes()), none.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_read_off_compact_and_spaced_json() {
        let j =
            r#"{"Success": true,"Token":"abc\/d","Score":15,"HardcoreUnlocks":[],"Unlocks" : []}"#;
        assert_eq!(field_raw(j, "Success"), Some("true"));
        assert_eq!(field_str(j, "Token").as_deref(), Some("abc/d"));
        assert_eq!(field_num(j, "Score"), Some(15));
        assert_eq!(value_at(j, "Unlocks").map(|i| &j[i..i + 1]), Some("["));
    }

    #[test]
    fn queued_unlocks_join_the_softcore_ones_not_the_hardcore_ones() {
        let q = |id| Unlock {
            user: "P".into(),
            achievement: id,
            hash: String::new(),
            when: 7,
            url: String::new(),
        };
        let empty = br#"{"Success":true,"HardcoreUnlocks":[],"Unlocks":[]}"#;
        assert_eq!(
            String::from_utf8(with_unlocks(empty, &[q(5)])).unwrap(),
            r#"{"Success":true,"HardcoreUnlocks":[],"Unlocks":[{"ID":5,"When":7}]}"#
        );
        let some = br#"{"Success":true,"Unlocks":[{"ID":1,"When":2}]}"#;
        assert_eq!(
            String::from_utf8(with_unlocks(some, &[q(5)])).unwrap(),
            r#"{"Success":true,"Unlocks":[{"ID":5,"When":7},{"ID":1,"When":2}]}"#
        );
        let none = br#"{"Success":true}"#;
        assert_eq!(
            String::from_utf8(with_unlocks(none, &[q(5)])).unwrap(),
            r#"{"Unlocks":[{"ID":5,"When":7}],"Success":true}"#
        );
    }

    #[test]
    fn form_fields_are_decoded_and_names_kept_in_the_folder() {
        assert_eq!(param("r=login2&u=A%20b&t=x", "u").as_deref(), Some("A b"));
        assert_eq!(param("r=login2&u=a", "t"), None);
        assert_eq!(safe("../x/y"), "_x_y");
    }

    #[test]
    fn badge_urls_come_from_badge_names_when_none_are_given() {
        let j = r#"{"ImageIconUrl":"http:\/\/s\/Images\/1.png","Achievements":[{"BadgeName":"00234"},{"BadgeName":""}]}"#;
        assert_eq!(all_str(j, "BadgeName"), vec!["00234"]);
        assert_eq!(all_str(j, "ImageIconUrl"), vec!["http://s/Images/1.png"]);
    }
}
