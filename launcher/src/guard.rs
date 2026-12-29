//! What the game may not write to: its own folder, the user's documents, and the saves of the
//! host before this one. macOS refuses it (`sandbox-exec`) to Wine, its server and all they
//! start, whichever library writes; the system's log names each file, and it is said here.
//! The network is closed to them as well, names of servers included: the host tells the game
//! that there is none.
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Lines};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::JoinHandle;

pub struct Guard {
    refused: Vec<PathBuf>,
    run: PathBuf,
    /// Nothing can be made or removed there. The library that reads them opens them for
    /// writing too, so that alone cannot be refused.
    light_packs: Option<PathBuf>,
    /// Behind every refusal in the system's log. The same for every run of a folder: Wine's
    /// server outlives a run by seconds and serves the next one with the rules it has.
    mark: String,
}

/// The kind of write and the file, from a line of the log.
fn refused_write(line: &str) -> Option<(&str, &str)> {
    let (_, said) = line.split_once(" deny(1) ")?;
    said.split_once(' ')
}

/// The listener ends when its input does, so also when this process is ended from outside. Alone it
/// would stay for days and cost half a percent of a core, and the system's log as much again.
const LISTENS_WHILE_WE_LIVE: &str = r#"/usr/bin/log stream --style compact --predicate "$1" & /bin/cat > /dev/null; kill $!"#;

/// The refusals of a run as they come, until `end`.
pub struct Refusals {
    log: Child,
    told: Option<JoinHandle<BTreeMap<String, u64>>>,
}

impl Guard {
    /// `run` stays free, also where it lies in one of the others.
    pub fn new(game: &Path, run: &Path, light_packs: Option<&Path>) -> Result<Self, &'static str> {
        if run.starts_with(game) {
            return Err("the run folder lies in the game's folder, which nothing is written to");
        }
        let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME names no folder")?);
        let others = ["Documents", "Library/Application Support/WinMac"].map(|folder| home.join(folder));
        // The rules are for the path a file has without links.
        let others = others.into_iter().filter_map(|folder| folder.canonicalize().ok());
        let refused = std::iter::once(game.to_path_buf()).chain(others).collect();
        let mut hash = DefaultHasher::new();
        run.hash(&mut hash);
        Ok(Self {
            refused,
            run: run.to_path_buf(),
            light_packs: light_packs.map(Path::to_path_buf),
            mark: format!("host-run-{:016x}", hash.finish()),
        })
    }

    /// `program` with the rules around it. The last rule that fits a file holds.
    pub fn around(&self, program: &Path) -> Command {
        let mut rules =
            String::from("(version 1)(allow default)(deny network-outbound (remote ip) (literal \"/private/var/run/mDNSResponder\"))");
        let mut command = Command::new("/usr/bin/sandbox-exec");
        for (index, folder) in self.refused.iter().enumerate() {
            rules += &format!("(deny file-write* (subpath (param \"REFUSED{index}\")) (with message \"{}\"))", self.mark);
            command.arg("-D").arg(definition(&format!("REFUSED{index}"), folder));
        }
        if let Some(folder) = &self.light_packs {
            // They may lie in the game's folder, which is refused above.
            rules += "(allow file-write* (subpath (param \"PACKS\")))";
            rules += &format!("(deny file-write-create file-write-unlink (subpath (param \"PACKS\")) (with message \"{}\"))", self.mark);
            command.arg("-D").arg(definition("PACKS", folder));
        }
        rules += "(allow file-write* (subpath (param \"RUN\")))";
        command.arg("-D").arg(definition("RUN", &self.run)).arg("-p").arg(rules).arg(program);
        command
    }

    /// Before the first write: comes back when the log is listened to.
    pub fn listen(&self) -> io::Result<Refusals> {
        let mut log = Command::new("/bin/sh")
            .args(["-c", LISTENS_WHILE_WE_LIVE, "sh"])
            .arg(format!("eventMessage CONTAINS \"{}\"", self.mark))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut lines = BufReader::new(log.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?).lines();
        // Its first line says what it listens for.
        lines.next().ok_or(io::ErrorKind::UnexpectedEof)??;
        Ok(Refusals { log, told: Some(std::thread::spawn(move || tell(lines))) })
    }
}

fn definition(name: &str, folder: &Path) -> std::ffi::OsString {
    let mut definition = std::ffi::OsString::from(format!("{name}="));
    definition.push(folder);
    definition
}

/// Says each file once and counts.
fn tell(lines: Lines<BufReader<ChildStdout>>) -> BTreeMap<String, u64> {
    let mut counted = BTreeMap::new();
    for line in lines.map_while(Result::ok) {
        let Some((kind, file)) = refused_write(&line) else { continue };
        let times = counted.entry(format!("{kind} {file}")).or_default();
        *times += 1;
        if *times == 1 {
            eprintln!("host: refused a write: {kind} {file}");
        }
    }
    counted
}

impl Refusals {
    /// Every refused write with how often, one line each.
    pub fn end(mut self) -> io::Result<String> {
        // The log comes a moment behind.
        std::thread::sleep(std::time::Duration::from_millis(500));
        drop(self.log.stdin.take());
        self.log.wait()?;
        let told = self.told.take().map_or_else(|| Ok(BTreeMap::new()), JoinHandle::join);
        let counted = told.map_err(|_| io::Error::other("the thread that reads the log has failed"))?;
        Ok(counted.iter().map(|(write, times)| format!("{times:>8}  {write}\n")).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_write_is_named_the_run_folder_is_free_and_no_server_is_reached() {
        let folder = std::env::temp_dir().canonicalize().unwrap().join(format!("host-guard-{}", std::process::id()));
        let game = folder.join("the game");
        std::fs::create_dir_all(&game).unwrap();
        let guard = Guard {
            refused: vec![folder.clone()],
            run: folder.join("run"),
            light_packs: None,
            mark: format!("host-test-{}", std::process::id()),
        };
        std::fs::create_dir_all(&guard.run).unwrap();
        let refusals = guard.listen().unwrap();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let script = format!(
            "cd '{}'; echo 1 > 'the game/new file'; echo 1 > run/fine; nc -z -w 1 127.0.0.1 {port} && echo 1 > run/connected",
            folder.display()
        );
        guard.around(Path::new("/bin/sh")).args(["-c", &script]).stderr(Stdio::null()).status().unwrap();
        let said = refusals.end().unwrap();
        let written = [game.join("new file"), guard.run.join("fine"), guard.run.join("connected")].map(|file| file.exists());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(written, [false, true, false]);
        assert_eq!(said, format!("       1  file-write-create {}\n", game.join("new file").display()));
        assert!(Guard::new(Path::new("/a/game"), Path::new("/a/game/run"), None).is_err());
    }

    /// Seventy of them were left on 28 December, from launchers that had been ended from outside.
    #[test]
    fn the_listener_does_not_outlive_who_listens() {
        let mark = format!("host-left-{}", std::process::id());
        let guard = Guard { refused: Vec::new(), run: PathBuf::from("/a/run"), light_packs: None, mark: mark.clone() };
        let listens = || Command::new("/usr/bin/pgrep").args(["-f", &format!("log stream .*{mark}")]).output().unwrap().status.success();
        let refusals = guard.listen().unwrap();
        assert!(listens());
        // What the system does with the pipes of a process that is killed.
        drop(refusals);
        let ended = (0..50).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            !listens()
        });
        assert!(ended, "the log is still listened to");
    }

    #[test]
    fn light_packs_in_the_games_folder_can_be_opened_for_writing_and_not_made_or_removed() {
        let game = std::env::temp_dir().canonicalize().unwrap().join(format!("host-guard-packs-{}", std::process::id()));
        let packs = game.join("light-packs");
        std::fs::create_dir_all(&packs).unwrap();
        for file in [game.join("levels"), packs.join("levels")] {
            std::fs::write(file, "as it was").unwrap();
        }
        let guard = Guard { refused: vec![game.clone()], run: game.with_extension("run"), light_packs: Some(packs.clone()), mark: "host-test".into() };
        let script = format!("cd '{}'; : >> light-packs/levels && echo opened; echo 1 > levels; echo 1 > light-packs/new; rm -f light-packs/levels", game.display());
        let said = guard.around(Path::new("/bin/sh")).args(["-c", &script]).stderr(Stdio::null()).output().unwrap();
        let stand = [game.join("levels"), packs.join("levels")].map(|file| std::fs::read(file).unwrap_or_default());
        let is_new_there = packs.join("new").exists();
        std::fs::remove_dir_all(&game).unwrap();
        assert_eq!(said.stdout, b"opened\n");
        assert_eq!((stand, is_new_there), ([b"as it was".to_vec(), b"as it was".to_vec()], false));
    }
}
