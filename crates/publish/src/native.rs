//! On a desktop: sending requests one at a time, waiting for each answer, and
//! keeping the account that was connected.

use std::{
    collections::BTreeMap,
    fs::{File, TryLockError},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::{
    Account, Drawer, Problem, Put, base64,
    http::{Method, Request, Response, Step, VERSION, answers_again},
};

/// Sends a request and waits for the answer. An answer that says no is still
/// an answer: only having none is a problem here.
pub fn send(request: &Request) -> Result<Response, Problem> {
    let offline = |error: ureq::Error| Problem::Offline(error.to_string());
    let agent = agent(Duration::from_secs(30));
    let method = match request.method {
        Method::Get => ureq::http::Method::GET,
        Method::Post => ureq::http::Method::POST,
        Method::Put => ureq::http::Method::PUT,
        Method::Patch => ureq::http::Method::PATCH,
        Method::Delete => ureq::http::Method::DELETE,
    };
    let mut builder = ureq::http::Request::builder()
        .method(method)
        .uri(&request.url)
        .header("Accept", request.accept)
        .header(VERSION.0, VERSION.1);
    if let Some(token) = &request.token {
        builder = builder.header("Authorization", format!("Bearer {token}"));
    }
    if let Some(body) = &request.body {
        builder = builder.header("Content-Type", body.kind());
    }
    let text = request.body.as_ref().map(|body| body.text().to_owned());
    let built = builder.body(text.unwrap_or_default());
    let built = built.map_err(|error| Problem::Offline(error.to_string()))?;
    let mut answer = agent.run(built).map_err(offline)?;
    let status = answer.status().as_u16();
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let header = |name: &str| Some(answer.headers().get(name)?.to_str().ok()?.to_owned());
    let again = answers_again(header, now.map_or(0, |since| since.as_secs()));
    if let Some(most) = request.most_bytes().filter(|_| status == 200) {
        // Bytes, and no more of them than what is asked for has: whoever
        // owns the repository may have put anything under that name.
        let limited = answer.body_mut().with_config().limit(most);
        let body = base64::encode(&limited.read_to_vec().map_err(offline)?);
        return Ok(Response {
            status,
            body,
            again,
        });
    }
    let body = answer.body_mut().read_to_string().map_err(offline)?;
    Ok(Response {
        status,
        body,
        again,
    })
}

/// What sends a request, and gives up on it after that long.
fn agent(patience: Duration) -> ureq::Agent {
    // rustls would rather have aws-lc, for its post-quantum key exchange. That
    // one needs CMake, and NASM on Windows, to build; GitHub asks for neither.
    #[allow(deprecated)]
    let ring = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(ring))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        // A repository that was renamed is answered for at another address
        // of the same host, and what signs the request goes along there: to
        // no other host, and never in the clear.
        .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
        .timeout_global(Some(patience))
        .user_agent("protobench")
        .build()
        .into()
}

/// Posts something to an address that is not GitHub's, and answers the status
/// it was met with. It signs nothing, follows nobody to another address, and
/// gives up soon.
pub fn post(url: &str, kind: &str, body: &[u8]) -> Result<u16, String> {
    let asked = agent(Duration::from_secs(10)).post(url);
    let asked = asked.config().max_redirects(0).build();
    let answer = asked.header("Content-Type", kind).send(body);
    let answer = answer.map_err(|error| error.to_string())?;
    Ok(answer.status().as_u16())
}

/// Gets what is at an address into a file, and answers its SHA-256, in
/// hexadecimal: whoever asked knows which file it expected. It signs
/// nothing, and an answer that says no leaves no file. This one is not for
/// GitHub alone, so what went wrong is told in words.
pub fn download(url: &str, file: &Path) -> Result<String, String> {
    let broken = |error: io::Error| format!("{url}: {error}");
    // A compiler is tens of megabytes, on any connection.
    let agent = agent(Duration::from_mins(30));
    let mut answer = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let status = answer.status().as_u16();
    if status != 200 {
        return Err(format!("{url} answered {status}"));
    }
    let mut from = answer.body_mut().as_reader();
    let mut to = std::fs::File::create(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut sum = ring::digest::Context::new(&ring::digest::SHA256);
    let mut piece = vec![0; 64 * 1024];
    let read = loop {
        match io::Read::read(&mut from, &mut piece) {
            Ok(0) => break Ok(()),
            Ok(n) => {
                sum.update(&piece[..n]);
                if let Err(error) = to.write_all(&piece[..n]) {
                    break Err(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => break Err(error),
        }
    };
    if let Err(error) = read {
        drop(to);
        // Half a file is of no use to anyone.
        let _ = std::fs::remove_file(file);
        return Err(broken(error));
    }
    Ok(hex(sum.finish().as_ref()))
}

/// The SHA-256 of some bytes, in hexadecimal.
pub fn sha256(bytes: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref())
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Runs a flow of requests to its end: `answer` is given each answer and says
/// what comes next.
pub fn run<T>(
    first: Request,
    mut answer: impl FnMut(&Response) -> Result<Step<T>, Problem>,
) -> Result<T, Problem> {
    let mut request = first;
    loop {
        match answer(&send(&request)?)? {
            Step::Send(next) => request = next,
            Step::Wait(seconds, next) => {
                std::thread::sleep(Duration::from_secs(u64::from(seconds)));
                request = next;
            }
            Step::Done(done) => return Ok(done),
        }
    }
}

/// The folder the system gives a person's settings, and Protobench's in it.
/// The account is kept there, and whatever else is remembered between runs.
pub fn folder() -> Option<PathBuf> {
    let named = |name: &str| {
        let value = std::env::var_os(name).filter(|value| !value.is_empty());
        value.map(PathBuf::from)
    };
    let settings = if cfg!(windows) {
        named("APPDATA")
    } else if cfg!(target_os = "macos") {
        named("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        named("XDG_CONFIG_HOME").or_else(|| named("HOME").map(|home| home.join(".config")))
    };
    settings.map(|settings| settings.join("protobench"))
}

/// A folder that keeps the versions of the projects of this computer, a file
/// for each project.
#[derive(Debug, Clone)]
pub struct Folder(PathBuf);

impl Folder {
    /// The one at that path. It is made when there is something to go in it.
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}.json"))
    }
}

impl Drawer for Folder {
    fn names(&self) -> Vec<String> {
        let files = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        let names = files.filter_map(|file| file.file_name().into_string().ok());
        names
            .filter_map(|name| Some(name.strip_suffix(".json")?.to_owned()))
            .collect()
    }

    fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.file(name)).ok()
    }

    fn write(&mut self, name: &str, text: &str) -> Put {
        // Another window may be reading it: it finds the one or the other.
        let beside = self
            .0
            .join(format!(".{name}.{}.writing", std::process::id()));
        let written = std::fs::create_dir_all(&self.0)
            .and_then(|()| std::fs::write(&beside, text))
            .and_then(|()| std::fs::rename(&beside, self.file(name)));
        let Err(error) = written else {
            return Put::There;
        };
        let _ = std::fs::remove_file(&beside);
        match error.kind() {
            io::ErrorKind::StorageFull
            | io::ErrorKind::QuotaExceeded
            | io::ErrorKind::FileTooLarge => Put::NoRoom,
            _ => Put::Refused,
        }
    }

    fn remove(&mut self, name: &str) {
        let _ = std::fs::remove_file(self.file(name));
    }

    /// Another window has it for a moment at most. One that keeps it longer
    /// is not waited for: what is on the bench matters more.
    fn hold(&self) -> Option<File> {
        std::fs::create_dir_all(&self.0).ok()?;
        let mut options = File::options();
        options.create(true).truncate(false).write(true);
        let lock = options.open(self.0.join(".lock")).ok()?;
        for _ in 0..40 {
            match lock.try_lock() {
                Ok(()) => return Some(lock),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
                Err(TryLockError::Error(_)) => return None,
            }
        }
        None
    }
}

/// The account that was connected on this computer, if one was.
pub fn kept_account() -> Option<Account> {
    read_account(&folder()?.join(ACCOUNT))
}

/// Keeps the account for the next time, or forgets it. It goes in a file
/// only the person can read: the token in it speaks for them on GitHub.
pub fn keep_account(account: Option<&Account>) -> io::Result<()> {
    let folder = folder().ok_or_else(|| io::Error::other("no folder for settings"))?;
    write_account(&folder.join(ACCOUNT), account)
}

/// The keys that read private libraries on this computer, by the name of each.
pub fn kept_library_keys() -> BTreeMap<String, String> {
    let read = || std::fs::read_to_string(folder()?.join(LIBRARY_KEYS)).ok();
    let kept = read().and_then(|text| serde_json::from_str(&text).ok());
    kept.unwrap_or_default()
}

/// Keeps them for the next time, as the account is, or forgets them when there
/// is none.
pub fn keep_library_keys(keys: &BTreeMap<String, String>) -> io::Result<()> {
    let folder = folder().ok_or_else(|| io::Error::other("no folder for settings"))?;
    let file = folder.join(LIBRARY_KEYS);
    if keys.is_empty() {
        return match std::fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    write_private(&file, &serde_json::to_string(keys)?)
}

const ACCOUNT: &str = "account.json";
const LIBRARY_KEYS: &str = "library-keys.json";

fn read_account(file: &Path) -> Option<Account> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

fn write_account(file: &Path, account: Option<&Account>) -> io::Result<()> {
    let Some(account) = account else {
        return match std::fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    let text = serde_json::to_string(account).map_err(io::Error::other)?;
    write_private(file, &text)
}

/// Writes a file that only the person can read, and the folder it is in.
pub fn write_private(file: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut kept = options.open(file)?;
    #[cfg(unix)]
    {
        // One that was already there keeps the permissions it had.
        use std::os::unix::fs::PermissionsExt;
        kept.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    kept.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Read as _};

    use super::*;
    use crate::{Fetch, Repository, http::Body};

    /// A server on this machine that takes one request, says no to it with
    /// `answer`, and hands over what it was asked, in lowercase.
    fn server(answer: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let serving = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut asked, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let line = line.to_lowercase();
                if let Some(value) = line.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                asked.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            asked.push_str(&String::from_utf8(body).unwrap());
            let head = "HTTP/1.1 404 Not Found\r\nConnection: close\r\n";
            let length = answer.len();
            write!(stream, "{head}Content-Length: {length}\r\n\r\n{answer}").unwrap();
            asked
        });
        (url, serving)
    }

    #[test]
    fn a_request_goes_out_whole_and_a_no_is_still_an_answer() {
        let (url, serving) = server("{\"message\":\"Not Found\"}");
        let request = Request {
            method: Method::Patch,
            url: format!("{url}/repos/ada/blink/git/refs/heads/main"),
            token: Some("ghp_1".to_owned()),
            accept: "application/vnd.github+json",
            body: Some(Body::Json("{\"sha\":\"abc\"}".to_owned())),
        };
        let answer = send(&request).unwrap();
        assert_eq!(answer.status, 404);
        assert_eq!(answer.body, "{\"message\":\"Not Found\"}");
        let asked = serving.join().unwrap();
        for line in [
            "patch /repos/ada/blink/git/refs/heads/main http/1.1\r\n",
            "authorization: bearer ghp_1\r\n",
            "accept: application/vnd.github+json\r\n",
            "x-github-api-version: 2022-11-28\r\n",
            "content-type: application/json\r\n",
            "user-agent: protobench\r\n",
            "\r\n{\"sha\":\"abc\"}",
        ] {
            assert!(asked.contains(line), "{line:?} is not in {asked:?}");
        }
    }

    #[test]
    fn what_is_posted_elsewhere_goes_as_it_is_and_signs_nothing() {
        let (url, serving) = server("no");
        let status = post(
            &format!("{url}/api/7/envelope/?k=1"),
            "text/x-kind",
            b"{}\n{}",
        );
        assert_eq!(status, Ok(404));
        let asked = serving.join().unwrap();
        for line in [
            "post /api/7/envelope/?k=1 http/1.1\r\n",
            "content-type: text/x-kind\r\n",
            "user-agent: protobench\r\n",
            "\r\n{}\n{}",
        ] {
            assert!(asked.contains(line), "{line:?} is not in {asked:?}");
        }
        assert!(!asked.contains("authorization") && !asked.contains("cookie"));
        // Nobody listens there any more.
        assert!(post(&url, "text/x-kind", b"").is_err());
    }

    #[test]
    fn with_nobody_there_it_is_offline() {
        // A port that was just given back: nobody listens on it.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/user", listener.local_addr().unwrap());
        drop(listener);
        let request = Request {
            method: Method::Get,
            url,
            token: None,
            accept: "application/vnd.github+json",
            body: None,
        };
        assert!(matches!(send(&request), Err(Problem::Offline(_))));
    }

    /// A server on this machine that answers one request with a status and
    /// some bytes.
    fn file_server(status: &'static str, body: &'static [u8]) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let head = format!("HTTP/1.1 {status}\r\nConnection: close\r\n");
            write!(stream, "{head}Content-Length: {}\r\n\r\n", body.len()).unwrap();
            stream.write_all(body).unwrap();
        });
        url
    }

    /// A folder of this test's own, empty.
    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("protobench-publish-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_file_is_fetched_whole_and_its_sum_is_told() {
        let url = file_server("200 OK", b"abc");
        let file = scratch("fetched").join("file");
        let sum = download(&format!("{url}/file"), &file).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"abc");
        // The one every description of SHA-256 gives for these three letters.
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sum, abc);
        assert_eq!(sha256(b"abc"), abc);
    }

    #[test]
    fn a_file_that_is_not_there_leaves_none() {
        let url = file_server("404 Not Found", b"no such file");
        let file = scratch("missing").join("file");
        let error = download(&format!("{url}/file"), &file).unwrap_err();
        assert!(error.contains("answered 404"), "{error}");
        assert!(!file.exists());
    }

    #[test]
    fn a_folder_keeps_the_versions_of_each_project_in_a_file() {
        use crate::{Fetched, History, Limits, Saved, Saves};
        use protobench_project::Project;

        let folder = scratch("history").join("deep");
        let limits = Limits {
            versions: 3,
            project: 100_000,
            all: 1_000_000,
        };
        let open = || Saves::new(Box::new(Folder::new(folder.clone())), limits);
        // Nothing is made before there is something to keep.
        assert_eq!(open().versions("lamp"), History::default());
        assert!(!folder.exists());
        let mut work = Fetched {
            project: Project::empty("Lamp", "lamp.hex"),
            program: vec![0xcfff],
            source: None,
        };
        for (when, of) in [(1, "lamp"), (2, "/home/ada/lamp.json"), (3, "lamp")] {
            work.program.push(0);
            assert!(
                matches!(open().save(of, &work, when), Saved::New(_)),
                "{of}"
            );
        }
        // Another window finds them, and a file is all there is of each,
        // beside the one by which a window holds the folder.
        assert_eq!(open().versions("lamp").versions.len(), 2);
        assert_eq!(open().open("lamp", "1"), Ok(work));
        let mut names = Folder::new(folder.clone()).names();
        names.sort();
        assert_eq!(names.len(), 2);
        assert!(names[0].starts_with("home-ada-lamp-json-"), "{names:?}");
        assert!(names[1].starts_with("lamp-"), "{names:?}");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
        // A folder that cannot be made keeps nothing, and says so.
        let file = folder.join(format!("{}.json", names[0]));
        let mut nowhere = Folder::new(file.join("history"));
        assert_eq!(nowhere.write("lamp", "{}"), Put::Refused);
        assert_eq!(nowhere.names(), [""; 0]);
    }

    // It leaves the machine, so it waits to be asked for. It signs nothing
    // and reads a repository that is public and has no project in it.
    #[test]
    #[ignore = "talks to GitHub itself"]
    fn github_itself_answers_and_has_no_project_where_there_is_none() {
        let at = Repository::parse("octocat/Hello-World").unwrap();
        let mut fetch = Fetch::new(at, None);
        let first = fetch.start();
        let fetched = run(first, |answer| fetch.answer(answer));
        assert!(matches!(fetched, Err(Problem::NotFound(_))), "{fetched:?}");
    }

    #[test]
    fn an_account_is_kept_where_only_its_owner_reads_it() {
        let folder = std::env::temp_dir().join(format!("protobench-{}", std::process::id()));
        let file = folder.join("deep").join(ACCOUNT);
        assert_eq!(read_account(&file), None);
        let account = Account {
            login: "ada".to_owned(),
            token: "ghp_1".to_owned(),
            refresh: None,
            expires: None,
        };
        write_account(&file, Some(&account)).unwrap();
        assert_eq!(read_account(&file), Some(account.clone()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Even one that was left open to everyone.
            let open = std::fs::Permissions::from_mode(0o644);
            std::fs::set_permissions(&file, open).unwrap();
            write_account(&file, Some(&account)).unwrap();
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Forgotten, and forgotten again.
        write_account(&file, None).unwrap();
        write_account(&file, None).unwrap();
        assert_eq!(read_account(&file), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_folder_is_held_by_one_window_at_a_time() {
        let path = std::env::temp_dir().join(format!("protobench-hold-{}", std::process::id()));
        let mut folder = Folder::new(path.clone());
        let held = folder.hold();
        assert!(held.is_some());
        // Another one does not wait for ever.
        assert!(Folder::new(path.clone()).hold().is_none());
        drop(held);
        assert!(Folder::new(path.clone()).hold().is_some());
        assert_eq!(folder.write("lamp", "text"), Put::There);
        assert_eq!(folder.names(), ["lamp"]);
        // Something is where the file would be written.
        let way = path.join(format!(".fan.{}.writing", std::process::id()));
        std::fs::create_dir(way).unwrap();
        assert_eq!(folder.write("fan", "text"), Put::Refused);
        assert_eq!(folder.names(), ["lamp"]);
        std::fs::remove_dir_all(path).unwrap();
    }
}
