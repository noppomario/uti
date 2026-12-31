use std::path::{Path, PathBuf};
use std::process::{exit, Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use std::{env, fs, io};
use uti_e2e::{run, set_screen, wait_for};

/// How long a scenario may take.
const LIMIT: Duration = Duration::from_secs(180);
/// Where the fixtures are.
const TOOLS: &str = "tools/e2e";
/// Adds an app "E2E Editor" to the Start menu, which ends at once, without a
/// window; prints its id there.
const ADD_EDITOR: &str = r#"
    $link = "$([Environment]::GetFolderPath('Programs'))\E2E Editor.lnk"
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    $shortcut.TargetPath = "$env:SystemRoot\System32\rundll32.exe"
    $shortcut.Save()
    for ($i = 0; $i -lt 60; $i++) {
        $app = Get-StartApps | Where-Object Name -eq "E2E Editor"
        if ($app) { $app.AppID; break }
        Start-Sleep -Milliseconds 500
    }"#;

fn powershell(script: &str) -> String {
    let options = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script];
    run("powershell.exe", &options).trim().into()
}

/// `path` with slashes, for JSON and links.
fn slashes(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// Tries until it works: the virus scanner opens files for a moment.
fn retry(mut change: impl FnMut() -> io::Result<()>) {
    let mut last = Ok(());
    wait_for(|| {
        last = change();
        last.is_ok()
    });
    last.expect("a change of files");
}

/// Removes `folder`, if it is there.
fn remove(folder: &Path) {
    retry(|| match fs::remove_dir_all(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    });
}

struct Runner {
    /// What starts uti, and the folder with its settings.
    exe: PathBuf,
    settings: PathBuf,
    /// The family name, if it is a package.
    package: String,
    out: PathBuf,
    editor: String,
    monitor: String,
}

impl Runner {
    /// Puts fixture `name`, with the paths of `work`, at `to`.
    fn fixture(&self, name: &str, to: &Path, work: &Path) {
        let editor = serde_json::to_string(&self.editor).expect("JSON");
        let text = fs::read_to_string(Path::new(TOOLS).join("fixtures").join(name))
            .expect("a fixture: run this in the repository")
            .replace("@DATA@", &slashes(&work.join("data")))
            .replace("uti-e2e-editor.desktop", editor.trim_matches('"'));
        fs::write(to, text).expect("a fixture");
    }

    /// The folder of scenario `name` and of uti as at its start.
    fn prepare(&self, name: &str, work: &Path) -> io::Result<()> {
        let (data, settings) = (work.join("data"), &self.settings);
        for folder in [work, settings] {
            remove(folder);
        }
        retry(|| fs::create_dir_all(settings));
        fs::create_dir_all(data.join("tree/Docs/Sub"))?;
        fs::create_dir_all(data.join("tree/Big"))?;
        for file in [".hidden", "notes~", "b.txt", "a.pdf", "Sub/c.txt"] {
            fs::write(data.join("tree/Docs").join(file), "")?;
        }
        for i in 1..=205 {
            fs::write(data.join(format!("tree/Big/f{i:03}.txt")), "")?;
        }
        for file in ["recently-used.xbel", "files.xbel"] {
            self.fixture(file, &data.join(file), work);
        }
        // The files in them: only those that are there are listed.
        fs::create_dir_all("/tmp/e2e")?;
        for file in ["notes.txt", "report.odt"] {
            fs::write(Path::new("/tmp/e2e").join(file), "")?;
        }
        // What Explorer writes for a file opened last, and an app for the links
        // `utitest:`.
        fs::write(env::temp_dir().join("draft.txt"), "")?;
        powershell(&format!(
            r#"$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$([Environment]::GetFolderPath('Recent'))\uti-e2e.lnk")
            $link.TargetPath = '%TEMP%\draft.txt'; $link.Save()
            $key = 'HKCU:\Software\Classes\utitest'
            New-Item -Force "$key\shell\open\command" -Value '"{}\Git\usr\bin\touch.exe" "{}/opened-link"' | Out-Null
            Set-ItemProperty $key 'URL Protocol' ''"#,
            env::var("ProgramFiles").unwrap_or_default(),
            slashes(&data),
        ));
        let own = format!("{name}.launcher.json");
        let has_own = Path::new(TOOLS).join("fixtures").join(&own).exists();
        let launcher = if has_own { &own } else { "launcher.json" };
        self.fixture(launcher, &settings.join("launcher.json"), work);
        self.fixture("snippets.json", &settings.join("snippets.json"), work);
        let config = r#"{"theme": {"size": "normal"}, "language": "en"}"#;
        fs::write(settings.join("config.json"), config)
    }

    /// Runs `name` once; its checks go to `<name>.txt`. True when all passed.
    fn scenario(&self, name: &str) -> bool {
        let (work, result) = (self.out.join(name), self.out.join(format!("{name}.txt")));
        self.prepare(name, &work).expect("the files of the scenario");
        fs::write(&result, "").expect("the results");
        let (log, commands) = (work.join("uti.log"), work.join("commands"));
        // `true` and `touch` for the fixtures.
        let path = format!(
            r"{};{}\Git\usr\bin",
            env::var("PATH").unwrap_or_default(),
            env::var("ProgramFiles").unwrap_or_default()
        );
        // Also for what the scenario starts: the runner must not shut down.
        let with_env = |mut command: Command| {
            command
                .env("PATH", &path)
                .env("XDG_DATA_HOME", work.join("data"))
                .env("UTI_DEBUG_KEYS", "1")
                .env("UTI_DEBUG_COMMANDS", &commands)
                .env("UTI_DEBUG_SNAPSHOT", work.join("last.png"))
                .env("UTI_DRY_POWER", "1")
                .env("UTI_DEBUG_FAIL", work.join("fail"))
                .env("UTI_DRY_OPEN", "1")
                .stdin(Stdio::null());
            command
        };
        let start = |args: &str| {
            let log = fs::File::options().create(true).append(true).open(&log).expect("uti's log");
            let uti = with_env(Command::new(&self.exe))
                .args(args.split_whitespace())
                .stdout(log.try_clone().expect("uti's log"))
                .stderr(log)
                .spawn()
                .expect("uti starts");
            fs::write(work.join("uti.pid"), uti.id().to_string()).expect("its number");
            uti
        };
        let mut uti = start("--minimized");

        let settings = &self.settings;
        let test = name.replace('-', "_");
        let mut scenario = with_env(Command::new(env::var("E2E_TEST").expect("E2E_TEST is set")))
            .args(["--ignored", "--exact", &format!("{test}::{test}"), "--nocapture"])
            .env("E2E_DESKTOP", "windows")
            .env("E2E_SCREEN", &self.monitor)
            .env("E2E_MONITOR", &self.monitor)
            .env("E2E_WORK", slashes(&work))
            .env("E2E_CONFIG", slashes(settings))
            .env("E2E_HISTORY", slashes(&settings.join("clipboard.json")))
            .env("E2E_EDITOR", &self.editor)
            .env("E2E_LOG", &log)
            .env("E2E_UTI", &self.exe)
            .env("E2E_PACKAGE", &self.package)
            .env("E2E_COMMANDS", &commands)
            .env("E2E_RESULTS", &result)
            .env("E2E_SCRIPTS", fs::canonicalize(TOOLS).map(plain).expect("the tools"))
            .stdout(Stdio::null())
            .stderr(fs::File::create(work.join("stderr.log")).expect("its log"))
            .spawn()
            .expect("the scenario starts");

        // uti starts again when it ends after restart-uti was made.
        let restart = work.join("restart-uti");
        let started = Instant::now();
        let status = loop {
            if let Some(status) = scenario.try_wait().expect("its state") {
                break status.success().then_some(()).ok_or(status.to_string());
            }
            if started.elapsed() > LIMIT {
                break Err("takes too long".into());
            }
            let ended = uti.try_wait().expect("uti's state");
            if let Some(status) = ended {
                let code = status.code().unwrap_or(-1).to_string();
                fs::write(work.join("uti.status"), code).expect("its status");
            }
            if ended.is_some() && restart.exists() {
                let mut args = String::new();
                retry(|| fs::read_to_string(&restart).map(|text| args = text));
                retry(|| fs::remove_file(&restart));
                uti = start(&args);
            }
            sleep(Duration::from_millis(20));
        };
        for child in [&mut scenario, &mut uti] {
            stop(child);
        }
        let mut checks = fs::read_to_string(&result).expect("the results");
        // `cargo test` is content with a name that no test has.
        if checks.is_empty() {
            checks = format!("FAIL {name} checked nothing\n");
        }
        if let Err(why) = status {
            checks += &format!("FAIL {name} did not pass ({why})\n");
        }
        fs::write(&result, &checks).expect("the results");
        failed(&checks).is_empty()
    }

    /// What helps to find out why `name` failed, for the job's log.
    fn report(&self, name: &str) {
        let work = self.out.join(name);
        for file in ["stderr.log", "uti.log", "text-app.log", "drag-source.log"] {
            let Ok(log) = fs::read(work.join(file)) else {
                continue;
            };
            println!("-- {name}: {file}");
            let log = String::from_utf8_lossy(&log);
            let lines: Vec<&str> =
                log.lines().filter(|l| !l.is_empty() && !l.contains("msg=DebugState")).collect();
            println!("{}", lines[lines.len().saturating_sub(300)..].join("\n"));
        }
        for picture in (1..=3).map(|i| work.join(format!("fail-{i}.png"))).filter(|p| p.exists()) {
            let text = picture.with_extension("txt");
            let paths = [picture.display().to_string(), text.display().to_string()];
            // An empty one, of a scenario that took too long, cannot be encoded.
            let encoded = Command::new("certutil").args(["-f", "-encode"]).args(&paths).output();
            if encoded.is_ok_and(|out| out.status.success()) {
                println!("::group::{}", paths[0]);
                println!("{}", fs::read_to_string(&text).unwrap_or_default());
                println!("::endgroup::");
            }
        }
    }

    /// Runs `name`, once more if it fails; whether it passed the first time.
    fn check(&self, name: &str, times: usize) -> bool {
        let started = Instant::now();
        let result = self.out.join(format!("{name}.txt"));
        let read = || fs::read_to_string(&result).expect("the results");
        let passed = (0..times).all(|_| self.scenario(name));
        let mut again = true;
        if !passed {
            let first = read();
            first.lines().for_each(|line| println!("first try: {line}"));
            self.report(name);
            let kept = self.out.join(format!("first-try-{name}"));
            fs::write(kept.with_extension("log"), &first).expect("the first results");
            remove(&kept); // of an earlier run
            retry(|| fs::rename(self.out.join(name), &kept));
            again = self.scenario(name);
            let retried: String = failed(&first)
                .iter()
                .map(|l| format!("{}\n", l.replacen("FAIL", "retry", 1)))
                .collect();
            fs::write(&result, read() + &retried).expect("the results");
        }
        println!("== {name} ({} s)\n{}", started.elapsed().as_secs(), read());
        if !again {
            self.report(name);
        }
        passed
    }
}

fn failed(checks: &str) -> Vec<&str> {
    checks.lines().filter(|l| l.starts_with("FAIL")).collect()
}

/// `path` without the prefix that PowerShell does not know.
fn plain(path: PathBuf) -> PathBuf {
    path.to_str()
        .and_then(|p| p.strip_prefix(r"\\?\"))
        .map(PathBuf::from)
        .unwrap_or(path)
}

/// Ends `child` and all it started, unless it has ended.
fn stop(child: &mut Child) {
    if child.try_wait().is_ok_and(|status| status.is_none()) {
        let id = child.id().to_string();
        Command::new("taskkill")
            .args(["/f", "/t", "/pid", &id])
            .output()
            .expect("taskkill");
    }
}

pub fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [app, out, scenarios @ ..] = &args[..] else {
        eprintln!("usage: uti-e2e APP_DIR|PACKAGE_FAMILY OUT_DIR SCENARIO..");
        exit(1);
    };
    let folder = |path: &str| {
        fs::create_dir_all(path)?;
        fs::canonicalize(path).map(plain)
    };
    let (exe, settings, package) = if Path::new(app).is_dir() {
        let app = folder(app).expect("the folder of uti");
        (app.join("uti.exe"), app.join("data"), String::new())
    } else {
        // The command that the package adds, and the folder Windows gives it.
        let local = PathBuf::from(env::var("LOCALAPPDATA").expect("LOCALAPPDATA"));
        let settings = local.join("Packages").join(app).join("LocalState");
        assert!(settings.is_dir(), "neither a folder nor an installed package: {app}");
        (local.join(r"Microsoft\WindowsApps\uti.exe"), settings, app.clone())
    };
    let runner = Runner {
        exe,
        settings,
        package,
        out: folder(out).expect("the output folder"),
        monitor: set_screen(1600, 900),
        editor: powershell(ADD_EDITOR),
    };
    assert!(!runner.editor.is_empty(), "the Start menu does not list E2E Editor");
    println!("{} on {}", scenarios.join(" "), runner.monitor);
    println!("E2E Editor is {}", runner.editor);
    let times = env::var("E2E_REPEAT").map_or(1, |n| n.parse().expect("E2E_REPEAT is a number"));
    let failed = scenarios.iter().filter(|name| !runner.check(name, times)).count();
    exit(i32::from(failed > 0));
}
