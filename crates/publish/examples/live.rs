//! A check against GitHub itself, run by hand. Everything else in this crate
//! is tested against a GitHub in memory; this says whether that one tells the
//! truth. It connects an account with a code, renews the key, publishes a
//! project to a public repository of that account, publishes it again with
//! nothing changed, and opens it with nothing signed.
//!
//! ```sh
//! cargo run -p protobench-publish --example live [-- --keep] [-- --connect]
//! ```
//!
//! It makes a public repository, `protobench-live-check`, and leaves it
//! there. An account the window already connected is used as it is; with
//! `--connect` a code is asked for anyway. With `--keep` an account connected
//! here stays connected for the window.

use std::{
    thread::sleep,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use protobench_engine_avr::parse_hex;
use protobench_project::Project;
use protobench_publish::{
    Account, Fetch, Fetched, Problem, Publish, Published, Repository, Search, Work,
    device::{self, Grant, Poll},
    explore, native, read_found, read_who, who,
};

const NAME: &str = "Protobench live check";

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn account(login: &str, grant: Grant) -> Account {
    Account {
        login: login.to_owned(),
        token: grant.token,
        refresh: grant.refresh,
        expires: grant.lasts.map(|lasts| now().saturating_add(lasts)),
    }
}

/// Shows a code and waits for it to be typed on GitHub.
fn connect(client: &str) -> Result<Grant, Problem> {
    let code = device::read_code(&native::send(&device::ask(client))?)?;
    println!("Type {} at {}", code.user, code.page);
    let mut interval = u64::from(code.interval);
    let until = now() + u64::from(code.lasts);
    while now() < until {
        sleep(Duration::from_secs(interval));
        match device::read_poll(&native::send(&device::poll(client, &code))?)? {
            Poll::Pending => {}
            Poll::SlowDown => interval += 5,
            Poll::Granted(grant) => return Ok(grant),
        }
    }
    Err(Problem::Expired)
}

fn publish(account: &Account, work: Work) -> Result<Published, Problem> {
    let mut flow = Publish::new(account, work);
    let first = flow.start();
    native::run(first, |answer| flow.answer(answer))
}

fn fetch(at: &Repository, account: Option<&Account>) -> Result<Fetched, Problem> {
    let mut flow = Fetch::new(at.clone(), account);
    let first = flow.start();
    native::run(first, |answer| flow.answer(answer))
}

/// The blink that comes with Protobench, under a name of its own.
fn work() -> Result<Work, Problem> {
    let wrong = |why: String| Problem::NotAProject(why);
    let project = include_str!("../../../examples/blink/blink.json");
    let mut project = Project::read(project).map_err(|e| wrong(e.to_string()))?;
    NAME.clone_into(&mut project.name);
    project.source = Some("blink.c".to_owned());
    let program = include_str!("../../../examples/blink/blink.hex");
    let program = parse_hex(program).map_err(|e| wrong(e.to_string()))?;
    let source = include_str!("../../../examples/blink/blink.c");
    Ok(Work {
        project,
        program,
        source: Some(source.to_owned()),
        picture: None,
    })
}

fn main() -> Result<(), Problem> {
    let asked = |flag: &str| std::env::args().any(|arg| arg == flag);
    let client = device::PROTOBENCH;
    let kept = native::kept_account().filter(|_| !asked("--connect"));
    let was_kept = kept.is_some();
    let mut account = if let Some(kept) = kept {
        kept
    } else {
        let grant = connect(client)?;
        let login = read_who(&native::send(&who(&grant.token))?)?;
        account(&login, grant)
    };
    let login = read_who(&native::send(&who(&account.token))?)?;
    let runs_out = account.expires.is_some();
    println!("Connected as {login}. The key runs out: {runs_out}.");

    if let Some(refresh) = account.refresh.clone() {
        let answer = native::send(&device::refresh(client, &refresh))?;
        match device::read_poll(&answer) {
            Ok(Poll::Granted(grant)) => {
                account = self::account(&login, grant);
                let again = read_who(&native::send(&who(&account.token))?)?;
                println!("Renewed with no secret, and still {again}.");
            }
            other => println!("NOT renewed: {other:?}"),
        }
    }
    // A key that was renewed is the only one that still works: an account
    // the window had is written back.
    if was_kept || asked("--keep") {
        let kept = native::keep_account(Some(&account));
        println!("Kept for the window: {}.", kept.is_ok());
    }

    let mut work = work()?;
    // One that is there from another run is written over, not made again.
    // This is asked signed: what GitHub says to nobody in particular it may
    // go on saying for a minute, and the read below is one of those.
    let at = Repository::parse(&format!("{login}/{}", protobench_publish::slug(NAME)))?;
    if fetch(&at, Some(&account)).is_ok() {
        work.project.repository = Some(at.to_string());
    }
    let first = publish(&account, work.clone())?;
    println!(
        "Published to {}. New: {}. Changed: {}.",
        first.repository.page(),
        first.is_new,
        first.changed
    );

    work.project = first.project.clone();
    let again = publish(&account, work.clone())?;
    let same = again.repository == first.repository && !again.is_new && !again.changed;
    println!("Published again with nothing changed, and nothing was: {same}.");

    let fetched = fetch(&first.repository, None)?;
    println!(
        "Opened with nothing signed. The same project: {}. Program: {}. Source: {}.",
        fetched.project == first.project,
        fetched.program == work.program,
        fetched.source == work.source
    );

    let found = read_found(&native::send(&explore(
        Some(&account),
        &Search {
            of: Some(login.clone()),
            ..Search::default()
        },
    ))?)?
    .found;
    let listed = found
        .iter()
        .any(|found| found.repository == first.repository);
    println!(
        "Search lists {} of this account. This one among them: {listed}.",
        found.len()
    );
    Ok(())
}
