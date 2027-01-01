use crate::{
    APP, Result, accepted, files,
    system::{self, System},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, time::Instant};

const STATE: &str = "/var/lib/luma-home";
const CONFIG: &str = "/var/lib/luma-home/state.json";
const STAGE: &str = "/var/lib/luma-home/app";
/// The cold-boot hook. Homebrew Channel runs `init.d` in name order, one hook after another,
/// so a low number puts Luma before other apps' hooks (which can take tens of seconds).
const HOOK: &str = "/var/lib/webosbrew/init.d/10-luma-home";
/// Earlier names of the hook, removed when they still point at Luma's script.
const LEGACY_HOOKS: [&str; 1] = ["/var/lib/webosbrew/init.d/64-luma-home"];
/// How long the boot path waits for SAM to answer at all, and polls per second of a budget.
const SAM_WAIT_POLLS: usize = 200;
const POLLS_PER_SECOND: usize = 10;
const MARKER: &str = "/var/run/luma-home";
pub const HOME: &str = "com.webos.app.home";
pub const FULL_HOME: &str = "com.webos.app.fullhome";
fn default_home() -> String {
    HOME.into()
}
fn default_method() -> String {
    "manifest".into()
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub enabled: bool,
    #[serde(default = "default_method")]
    pub method: String,
    pub app_dir: String,
    pub stock: Value,
    #[serde(default = "default_home")]
    pub home_id: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
impl Config {
    fn validate(&self) -> Result<()> {
        if !matches!(self.method.as_str(), "manifest" | "executable") {
            return Err("Invalid Home method".into());
        }
        target(&self.home_id)?;
        if !Path::new(&self.app_dir).is_absolute()
            || Path::new(&self.app_dir)
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("Invalid installed directory".into());
        }
        if self.stock["id"] != self.home_id {
            return Err("Saved stock Home identity does not match target".into());
        }
        Ok(())
    }
}
fn target(id: &str) -> Result<()> {
    if matches!(id, HOME | FULL_HOME) {
        Ok(())
    } else {
        Err("Unsupported Home target".into())
    }
}
pub struct Home<'a, S: System> {
    system: &'a S,
    id: String,
    target: String,
    exe: String,
}
impl<'a, S: System> Home<'a, S> {
    pub fn new(system: &'a S, id: &str) -> Result<Self> {
        target(id)?;
        Ok(Self {
            system,
            id: id.into(),
            target: format!("/usr/palm/applications/{id}"),
            exe: format!("/usr/bin/{id}"),
        })
    }
    fn read(&self, path: impl AsRef<Path>) -> Result<Vec<u8>> {
        system::read(self.system, path, 2 * 1024 * 1024)
    }
    fn exists(&self, path: impl AsRef<Path>) -> bool {
        system::exists(self.system, path)
    }
    fn luna(&self, method: &str, payload: Value) -> Result<Value> {
        system::luna(
            self.system,
            "com.webos.applicationManager",
            method,
            &payload,
        )
    }
    fn foreground(&self) -> Result<String> {
        accepted(self.luna("getForegroundAppInfo", json!({}))?)?["appId"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "Invalid foreground app".into())
    }
    fn mounted(&self) -> bool {
        system::same_file(self.system, STAGE, &self.target)
    }
    fn mounts(&self) -> Result<Vec<(String, String)>> {
        Ok(String::from_utf8(self.read("/proc/self/mountinfo")?)
            .map_err(|e| e.to_string())?
            .lines()
            .filter_map(|line| {
                let fields: Vec<_> = line.split_whitespace().collect();
                (fields.len() > 4).then(|| (unescape(fields[3]), unescape(fields[4])))
            })
            .collect())
    }
    fn foreign_mount(&self) -> Result<bool> {
        Ok(!self.mounted()
            && self
                .mounts()?
                .iter()
                .any(|(_, p)| p == &self.target || p.starts_with(&format!("{}/", self.target))))
    }
    fn exe_mount(&self) -> Result<Option<String>> {
        Ok(self
            .mounts()?
            .into_iter()
            .filter(|(_, p)| p == &self.exe)
            .map(|(root, _)| root)
            .next_back())
    }
    fn exe_mounted(&self, app: &str) -> bool {
        system::same_file(self.system, Path::new(app).join("luma"), &self.exe)
    }
    fn owned_mount(&self) -> Result<Option<String>> {
        let root = self.exe_mount()?;
        if root.as_ref().is_some_and(|root| !exe_owned(root)) {
            return Err("Another integration is mounted over LG Home".into());
        }
        Ok(root)
    }
    fn unmount(&self, path: &str) -> Result<()> {
        if let Err(error) = system::command(self.system, "/bin/umount", &[path]) {
            eprintln!("Luma Home: {error}; detaching mount");
            system::command(self.system, "/bin/umount", &["-l", path])?;
        }
        Ok(())
    }
    fn stop_home(&self, app: &str) -> Result<()> {
        let mut stopped = vec![];
        for entry in fs::read_dir(self.system.path(Path::new("/proc")))
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|pid| *pid > 1 && *pid <= i32::MAX as u32)
            else {
                continue;
            };
            let proc = format!("/proc/{pid}");
            let Ok(bytes) = self.read(format!("{proc}/cmdline")) else {
                continue;
            };
            let args: Vec<_> = bytes
                .split(|b| *b == 0)
                .map(|b| String::from_utf8_lossy(b).into_owned())
                .collect();
            let executable =
                fs::read_link(self.system.path(Path::new(&format!("{proc}/exe")))).ok();
            if home_process(&args, executable.as_deref(), app, &self.id, self.system) {
                self.system.terminate(pid)?;
                stopped.push(proc);
            }
        }
        for _ in 0..5 * POLLS_PER_SECOND {
            if stopped.iter().all(|p| !self.exists(p)) {
                return Ok(());
            }
            self.system.poll();
        }
        Err("The previous Home process has not stopped".into())
    }
    fn launch(&self) -> Result<()> {
        accepted(self.luna("launch", json!({"id":self.id}))?).map(|_| ())
    }
    fn open_executable(&self) -> Result<()> {
        for i in 0..15 * POLLS_PER_SECOND {
            if (i == 0 || i == 6 * POLLS_PER_SECOND)
                && let Err(error) = self.launch()
            {
                eprintln!("Luma Home: {error}");
            }
            if self.foreground()? == self.id {
                return Ok(());
            }
            self.system.poll();
        }
        Err("Home did not come to the front".into())
    }
    fn reread(&self, expected: &Value) -> Result<()> {
        reread(self.system, &self.id, expected)
    }
    fn normal_running(&self) -> Result<bool> {
        let reply = accepted(self.luna("running", json!({}))?)?;
        Ok(reply["running"]
            .as_array()
            .is_some_and(|apps| apps.iter().any(|app| app["id"] == APP)))
    }
    fn close_normal(&self) -> Result<()> {
        if !self.normal_running()? {
            return Ok(());
        }
        if let Err(error) = self
            .luna("closeByAppId", json!({"id":APP}))
            .and_then(accepted)
        {
            if self.normal_running()? {
                return Err(error);
            }
            return Ok(());
        }
        for i in 0..=5 {
            if !self.normal_running()? {
                return Ok(());
            }
            if i < 5 {
                self.system.pause();
            }
        }
        Err("Close Luma before enabling Home integration".into())
    }
    pub fn restore(&self, config: &Config) -> Result<()> {
        let was_home = match self.foreground() {
            Ok(id) => id == self.id,
            Err(e) => {
                eprintln!("Luma Home: {e}; restoring files first");
                false
            }
        };
        if config.method == "executable" {
            let root = self.owned_mount()?;
            system::remove(self.system, MARKER)?;
            system::remove(self.system, format!("{MARKER}-target"))?;
            if root.is_some() {
                self.unmount(&self.exe)?;
                if self.exe_mount()?.is_some() {
                    return Err("The Home bind mount is still active".into());
                }
            }
        } else {
            if self.foreign_mount()? {
                return Err("Another integration is mounted over LG Home".into());
            }
            if self.mounted() {
                self.unmount(&self.target)?;
                if self.mounted() {
                    return Err("The Home bind mount is still active".into());
                }
            }
            self.reread(&system::json(
                self.system,
                format!("{}/appinfo.json", self.target),
            )?)?;
        }
        self.stop_home(&config.app_dir)?;
        if was_home {
            self.launch()?;
        }
        Ok(())
    }
    /// Waits (briefly, at boot) until SAM answers at all; Homebrew Channel's startup hooks run
    /// once LG's services are up, so this normally returns at the first check.
    fn wait_for_sam(&self) -> Result<()> {
        let mut last = String::new();
        for _ in 0..SAM_WAIT_POLLS {
            match self.foreground() {
                Ok(_) => return Ok(()),
                Err(error) => last = error,
            }
            self.system.poll();
        }
        Err(format!("SAM did not answer: {last}"))
    }
    pub fn apply(&self, config: &Config, open: bool) -> Result<()> {
        let steps = Steps::new(self.system);
        self.wait_for_sam()?;
        steps.log("SAM answered");
        let result = self.apply_now(config, open, &steps);
        steps.log(if result.is_ok() { "done" } else { "failed" });
        // Memory compression (Settings › System) is set up by the same apply, after Home is up.
        match crate::memory::apply(self.system) {
            Ok(done) => steps.log(&format!("memory compression: {done}")),
            Err(error) => steps.log(&format!("memory compression not applied: {error}")),
        }
        // The Stadia pad bridge (Settings › System) must run before a game starts: from here,
        // at every cold boot and enable.
        match crate::pad::start(self.system, &Path::new(STATE).join("luma-helper")) {
            Ok(done) => steps.log(&format!("pad bridge: {done}")),
            Err(error) => steps.log(&format!("pad bridge not started: {error}")),
        }
        result
    }
    fn apply_now(&self, config: &Config, open: bool, steps: &Steps<'_, S>) -> Result<()> {
        if !self.exists(Path::new(&config.app_dir).join("luma")) {
            return Err("Luma is no longer installed".into());
        }
        let root = if config.method == "executable" {
            self.owned_mount()?
        } else {
            if self.foreign_mount()? {
                return Err("Another integration is mounted over LG Home".into());
            }
            None
        };
        if config.method != "executable"
            && let Err(e) = files::stage_splash(self.system, Path::new(&config.app_dir))
        {
            eprintln!("Luma Home: splash not staged: {e}");
        }
        steps.log("splash staged");
        // Luma's lifecycle latch lasts one boot at most: registration is tried again.
        if self.exists(LIFECYCLE_OFF) {
            let why = system::read(self.system, LIFECYCLE_OFF, 4096)
                .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
                .unwrap_or_default();
            match system::remove(self.system, LIFECYCLE_OFF) {
                Ok(()) => eprintln!(
                    "Luma Home: cleared the lifecycle latch ({}); Home registers again",
                    if why.is_empty() {
                        "set by an earlier version"
                    } else {
                        &why
                    }
                ),
                Err(error) => eprintln!("Luma Home: lifecycle latch not cleared: {error}"),
            }
        }
        // Every apply (cold boot, update, enable) writes the staged manifest from the installed
        // package, so a changed manifest takes effect without enabling again. SAM rereads it
        // below.
        if config.method != "executable" {
            match self.refresh_manifest(Path::new(&config.app_dir)) {
                Ok(true) => steps.log("staged manifest refreshed"),
                Ok(false) => {}
                Err(e) => eprintln!("Luma Home: staged manifest not refreshed: {e}"),
            }
        }
        let front = self.foreground()?;
        let result = (|| {
            if config.method == "executable" {
                if root.is_some() && !self.exe_mounted(&config.app_dir) {
                    self.unmount(&self.exe)?;
                }
                if !self.exe_mounted(&config.app_dir) {
                    system::command(
                        self.system,
                        "/bin/mount",
                        &["--bind", &format!("{}/luma", config.app_dir), &self.exe],
                    )?;
                }
                if !self.exe_mounted(&config.app_dir) {
                    return Err("The Home bind mount did not take".into());
                }
                system::write_public(
                    self.system,
                    format!("{MARKER}-target"),
                    format!("{}\n", self.id).as_bytes(),
                )?;
                system::write_public(self.system, MARKER, format!("{APP}\n").as_bytes())?;
                steps.log("executable mounted");
            } else {
                if !self.mounted() {
                    system::command(self.system, "/bin/mount", &["--bind", STAGE, &self.target])?;
                }
                if !self.mounted() {
                    return Err("The Home bind mount did not take".into());
                }
                steps.log("Home mounted");
                self.reread(&system::json(self.system, format!("{STAGE}/appinfo.json"))?)?;
                steps.log("SAM reread the Home manifest");
            }
            self.stop_home(&config.app_dir)?;
            steps.log("previous Home stopped");
            if open || (front == self.id && self.foreground()? == self.id) {
                if config.method == "executable" {
                    self.open_executable()?;
                } else {
                    self.launch()?;
                }
                steps.log("Luma launched as Home");
            }
            Ok(())
        })();
        if let Err(error) = result {
            return match self.restore(config) {
                Ok(()) => Err(error),
                Err(recovery) => Err(format!("{error}\nRestore also failed: {recovery}")),
            };
        }
        // After Home is up: the next cold boot runs the installed app's scripts, and the hook
        // carries its current name.
        self.refresh_scripts(Path::new(&config.app_dir));
        if let Err(error) = self.install_hook() {
            eprintln!("Luma Home: boot hook not updated: {error}");
        }
        Ok(())
    }
    /// Rewrites the staged manifest from the installed package's when it differs.
    fn refresh_manifest(&self, app: &Path) -> Result<bool> {
        let installed = system::json(self.system, app.join("appinfo.json"))?;
        if installed["id"] != APP || installed["main"] != "luma" {
            return Err("The installed package is not Luma".into());
        }
        let staged = staged_manifest(&installed, &self.id);
        let path = format!("{STAGE}/appinfo.json");
        // Files an earlier update left private (umask 077): the jailed tile reads the marker.
        system::make_public(self.system, STAGE, 0o755)?;
        for name in ["appinfo.json", ".luma-home"] {
            let file = format!("{STAGE}/{name}");
            if system::exists(self.system, &file) {
                system::make_public(self.system, &file, 0o644)?;
            }
        }
        if system::json(self.system, &path).ok().as_ref() == Some(&staged) {
            return Ok(false);
        }
        system::write_public(self.system, &path, &system::json_bytes(&staged)?)?;
        Ok(true)
    }
    /// Copies the installed app's `home.sh` and `luma-helper` over the state copies the boot
    /// hook runs when they differ, so an updated Luma takes effect at the next cold boot without
    /// enabling again. Only root-owned files that nobody else can write are copied, since root
    /// runs them at boot; otherwise enabling again picks them up.
    fn refresh_scripts(&self, app: &Path) {
        let names = ["home.sh", "luma-helper"];
        let differs = names.iter().any(|name| {
            system::read(self.system, app.join(name), 16 * 1024 * 1024).ok()
                != system::read(self.system, format!("{STATE}/{name}"), 16 * 1024 * 1024).ok()
        });
        if !differs {
            return;
        }
        if !names
            .iter()
            .all(|name| self.system.trusted(&app.join(name)))
        {
            eprintln!(
                "Luma Home: the installed scripts are newer but not root-owned; run home.sh enable to use them"
            );
            return;
        }
        match self.install_scripts(app) {
            Ok(()) => eprintln!("Luma Home: copied the installed app's newer boot scripts"),
            Err(error) => eprintln!("Luma Home: boot scripts not refreshed: {error}"),
        }
    }
    /// Links the boot hook under its current name and removes earlier names that still point
    /// at Luma's script. Homebrew Channel lists `init.d` once per boot, so changing it while
    /// hooks run affects only the next boot.
    fn install_hook(&self) -> Result<()> {
        system::mkdir(self.system, "/var/lib/webosbrew")?;
        system::mkdir(self.system, "/var/lib/webosbrew/init.d")?;
        if !hook_owned(self.system) {
            system::link(self.system, format!("{STATE}/home.sh"), HOOK)?;
        }
        remove_legacy_hooks(self.system)
    }
    fn install_scripts(&self, app: &Path) -> Result<()> {
        // The copied native helper lets disable/recovery work after an app package was removed.
        for (name, mode) in [("home.sh", 0o755), ("luma-helper", 0o755)] {
            let bytes = system::read(self.system, app.join(name), 16 * 1024 * 1024)?;
            system::write(self.system, format!("{STATE}/{name}"), &bytes, mode)?;
        }
        // Retire the former interpreter script only after both replacement files are available.
        system::remove(self.system, format!("{STATE}/home.cjs"))?;
        Ok(())
    }
    pub fn install(&self, app: &Path) -> Result<()> {
        let physical = fs::canonicalize(self.system.path(app)).map_err(|e| e.to_string())?;
        let base = self.system.path(Path::new("/"));
        let app = if base == Path::new("/") {
            physical
        } else {
            Path::new("/").join(
                physical
                    .strip_prefix(base)
                    .map_err(|_| "Installation escaped test root")?,
            )
        };
        let manifest = system::json(self.system, app.join("appinfo.json"))?;
        if manifest["id"] != APP || manifest["type"] != "native" || manifest["main"] != "luma" {
            return Err("Enable this from an installed native Luma package".into());
        }
        let previous = load(self.system)?;
        if previous
            .as_ref()
            .is_some_and(|c| c.enabled && c.home_id != self.id)
        {
            return Err("Disable the existing Home integration before changing its target".into());
        }
        let stock = if self.mounted() {
            previous
                .as_ref()
                .map(|c| c.stock.clone())
                .ok_or("Missing saved stock manifest")?
        } else {
            system::json(self.system, format!("{}/appinfo.json", self.target))?
        };
        let release =
            String::from_utf8(self.read("/etc/starfish-release")?).map_err(|e| e.to_string())?;
        let method = method(&release, &stock, &self.id)?;
        if self.foreign_mount()? {
            return Err("Another integration is mounted over LG Home".into());
        }
        self.owned_mount()?;
        if self.exists(HOOK) && !hook_owned(self.system) {
            return Err("10-luma-home is already in use".into());
        }
        if self.exists("/var/lib/webosbrew/init.d/65-luma") {
            return Err(
                "Disable the standalone cold-boot hook with autostart.sh disable first".into(),
            );
        }
        if stock["id"] != self.id || stock["main"] == "luma" {
            return Err("Could not identify the original LG Home manifest".into());
        }
        self.close_normal()?;
        if method == "manifest" {
            system::mkdir(self.system, STAGE)?;
            system::make_public(self.system, STAGE, 0o755)?;
            let mut links = vec![
                "luma".to_owned(),
                "assets".into(),
                "lib".into(),
                "splash".into(),
            ];
            for key in ["icon", "largeIcon"] {
                if let Some(name) = manifest[key].as_str() {
                    if Path::new(name).is_absolute()
                        || Path::new(name)
                            .components()
                            .any(|c| matches!(c, std::path::Component::ParentDir))
                    {
                        return Err("Invalid package artwork path".into());
                    }
                    links.push(name.into());
                }
            }
            links.sort();
            links.dedup();
            for name in links {
                let link = Path::new(STAGE).join(&name);
                let tmp = link.with_file_name(format!(
                    "{}.new",
                    link.file_name()
                        .ok_or("Invalid stage link")?
                        .to_string_lossy()
                ));
                system::remove(self.system, &tmp)?;
                system::link(self.system, app.join(&name), &tmp)?;
                fs::rename(self.system.path(&tmp), self.system.path(&link))
                    .map_err(|e| e.to_string())?;
            }
            system::write_public(
                self.system,
                format!("{STAGE}/appinfo.json"),
                &system::json_bytes(&staged_manifest(&manifest, &self.id))?,
            )?;
            system::write_public(
                self.system,
                format!("{STAGE}/.luma-home"),
                format!("{APP}\n").as_bytes(),
            )?;
        }
        self.install_scripts(&app)?;
        let mut config = Config {
            enabled: false,
            method: method.into(),
            app_dir: app.to_string_lossy().into_owned(),
            stock,
            home_id: self.id.clone(),
            extra: previous.map_or_else(BTreeMap::new, |c| c.extra),
        };
        system::write_json(self.system, CONFIG, &config)?;
        self.install_hook()?;
        self.apply(&config, true)?;
        config.enabled = true;
        system::write_json(self.system, CONFIG, &config)
    }
}
/// Created by Luma when a relaunch did not reach the front; Luma then stays unregistered (SAM
/// starts Home afresh per press). Luma tries again itself after a while; every apply (cold boot,
/// update, enable) clears it too.
pub const LIFECYCLE_OFF: &str = "/var/lib/luma-home/no-lifecycle";

/// Luma's own manifest as the staged Home: LG Home's id, hidden and in the home category. The
/// registered process gets SAM's `relaunch` per Home press (lifecycle v1). Without the spinner,
/// a cold start shows only the staged splash (the user's wallpaper) until Luma's window opens.
pub fn staged_manifest(installed: &Value, id: &str) -> Value {
    let mut manifest = installed.clone();
    manifest["id"] = json!(id);
    manifest["title"] = json!("Home");
    manifest["visible"] = json!(false);
    manifest["appCategory"] = json!(["home"]);
    manifest["spinnerOnLaunch"] = json!(false);
    manifest["noSplashOnLaunch"] = json!(false);
    manifest
}

pub(crate) fn app_manager(system: &impl System, method: &str, payload: Value) -> Result<Value> {
    system::luna(system, "com.webos.applicationManager", method, &payload)
}
pub(crate) fn release(system: &impl System, id: &str) -> Result<()> {
    let mut last = String::new();
    for _ in 0..3 {
        match app_manager(system, "releaseBlockSystemApp", json!({"id":id})) {
            Ok(reply) => {
                let text = reply["errorText"]
                    .as_str()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if reply["returnValue"] == true
                    || (text.contains("not") && text.contains("blocked"))
                {
                    return Ok(());
                }
                last = reply.to_string();
            }
            Err(error) => last = error,
        }
        for _ in 0..3 {
            system.poll();
        }
    }
    Err(format!("Could not release Home: {last}"))
}
/// Makes SAM read a system app's manifest again: block the app, release it, then wait until
/// `getAppInfo` reports the expected type and main file.
pub(crate) fn reread(system: &impl System, id: &str, expected: &Value) -> Result<()> {
    let mut payload = json!({"id":id});
    if system::read(
        system,
        "/etc/palm/schemas/sam/applicationManager.blockSystemApp.schema",
        2 * 1024 * 1024,
    )
    .is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains("\"forceBlockSystemApp\""))
    {
        payload["forceBlockSystemApp"] = json!(false);
    }
    // Release even if the request timed out after taking effect; preserve the original error.
    let blocked = app_manager(system, "blockSystemApp", payload).and_then(|reply| {
        let text = reply["errorText"]
            .as_str()
            .unwrap_or("")
            .to_ascii_lowercase();
        if text.contains("already") && text.contains("blocked") {
            Ok(reply)
        } else {
            accepted(reply)
        }
    });
    let released = release(system, id);
    match (blocked, released) {
        (Err(block), Err(release)) => {
            return Err(format!("{block}; release also failed: {release}"));
        }
        (Err(error), _) | (_, Err(error)) => return Err(error),
        _ => {}
    }
    // While SAM rescans after the release, the app can be briefly unknown ("Invalid appId"):
    // keep asking for the whole budget instead of failing at the first refusal.
    let mut last = String::new();
    for _ in 0..15 * POLLS_PER_SECOND {
        match app_manager(system, "getAppInfo", json!({"id":id})).and_then(accepted) {
            Ok(reply) => {
                let info = &reply["appInfo"];
                let main = expected["main"].as_str();
                if info.is_object()
                    && info["type"] == expected["type"]
                    && main.is_none_or(|main| {
                        Path::new(info["main"].as_str().unwrap_or("")).file_name()
                            == Path::new(main).file_name()
                    })
                    && (main != Some("luma")
                        || info["appCategory"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|v| v == "home")))
                {
                    return Ok(());
                }
                last = format!(
                    "SAM reports type {} and main {}",
                    info["type"], info["main"]
                );
            }
            Err(error) => last = error,
        }
        system.poll();
    }
    Err(format!(
        "SAM did not read the expected manifest of {id}: {last}"
    ))
}
pub(crate) fn unescape(s: &str) -> String {
    s.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}
pub fn exe_owned(root: &str) -> bool {
    root.strip_suffix("//deleted")
        .unwrap_or(root)
        .ends_with("/com.ecklf.luma/luma")
}
pub fn home_process(
    args: &[String],
    executable: Option<&Path>,
    app: &str,
    id: &str,
    system: &impl System,
) -> bool {
    let main = args.first().map(String::as_str).unwrap_or("");
    let native = main == format!("/usr/bin/{id}");
    let flutter = Path::new(main)
        .file_name()
        .is_some_and(|name| name == "flutter-client")
        && args.windows(2).any(|pair| pair[0] == "-i" && pair[1] == id);
    let luma = executable.is_some_and(|path| {
        Path::new(path.to_str().unwrap_or("").trim_end_matches(" (deleted)"))
            == system.path(&Path::new(app).join("luma"))
    });
    let metadata = args
        .get(1)
        .and_then(|arg| serde_json::from_str::<Value>(arg).ok());
    native || flutter || (luma && metadata.is_some_and(|m| m["nid"] == id || m["appId"] == id))
}
pub fn method<'a>(release: &str, stock: &Value, id: &str) -> Result<&'a str> {
    target(id)?;
    let version = release
        .split("release")
        .nth(1)
        .and_then(|s| s.trim_start().split('.').next())
        .and_then(|s| s.parse::<u32>().ok());
    if matches!(version, Some(10 | 11)) && id == HOME {
        return Ok("manifest");
    }
    // webOS 24 (9.x) behaves like 5/6 here, not like 10/11: its SAM has no
    // releaseBlockSystemApp, so a mounted Home manifest is never reread and the
    // takeover has to replace the Home executable instead. Verified on a 2024 G4
    // running 9.2.4-48, where the manifest method fails on that missing method.
    if matches!(version, Some(5 | 6 | 9))
        && stock["type"] == "native"
        && stock["main"] == format!("file:///usr/bin/{id}")
        && stock["nativeLifeCycleInterfaceVersion"] == 2
    {
        return Ok("executable");
    }
    Err("This Home integration currently targets webOS 5/6, 24 (9.x) and 25/26 (10.x/11.x)".into())
}
pub fn hook_owned(system: &impl System) -> bool {
    owned_link(system, HOOK)
}
fn owned_link(system: &impl System, hook: &str) -> bool {
    fs::read_link(system.path(Path::new(hook)))
        .is_ok_and(|p| p == system.path(Path::new("/var/lib/luma-home/home.sh")))
}
/// Removes hooks under earlier names that point at Luma's script (never anyone else's).
fn remove_legacy_hooks(system: &impl System) -> Result<()> {
    for hook in LEGACY_HOOKS {
        if owned_link(system, hook) {
            system::remove(system, hook)?;
        }
    }
    Ok(())
}
/// Timestamps of the apply steps in the boot log: time since apply started and the TV's
/// uptime, so a cold boot shows how long each step took.
struct Steps<'a, S: System> {
    system: &'a S,
    started: Instant,
}
impl<'a, S: System> Steps<'a, S> {
    fn new(system: &'a S) -> Self {
        let steps = Self {
            system,
            started: Instant::now(),
        };
        steps.log("apply started");
        steps
    }
    fn log(&self, step: &str) {
        let uptime = system::read(self.system, "/proc/uptime", 256)
            .ok()
            .and_then(|bytes| {
                String::from_utf8_lossy(&bytes)
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse::<f64>().ok())
            })
            .map_or_else(String::new, |seconds| format!(", uptime {seconds:.2} s"));
        eprintln!(
            "Luma Home apply: {step} (+{} ms{uptime})",
            self.started.elapsed().as_millis()
        );
    }
}
pub fn load(system: &impl System) -> Result<Option<Config>> {
    if !system::exists(system, CONFIG) {
        return Ok(None);
    }
    let config: Config =
        serde_json::from_value(system::json(system, CONFIG)?).map_err(|e| e.to_string())?;
    config.validate()?;
    Ok(Some(config))
}
pub fn dispatch(
    system: &impl System,
    command: &str,
    app: Option<&str>,
    selected: Option<&str>,
) -> Result<Value> {
    system::root(system)?;
    let saved = load(system)?;
    let id = selected
        .filter(|id| !id.is_empty())
        .or_else(|| saved.as_ref().map(|c| c.home_id.as_str()))
        .unwrap_or(HOME);
    let home = Home::new(system, id)?;
    match command {
        "status" => Ok(
            json!({"enabled":saved.as_ref().is_some_and(|c|c.enabled),"method":saved.as_ref().map(|c|c.method.as_str()),"homeId":id,"homeKeyVerified":null,"availableTargets":([HOME,FULL_HOME].into_iter().filter(|id|home.exists(format!("/usr/palm/applications/{id}/appinfo.json"))).collect::<Vec<_>>()),"mounted":saved.as_ref().is_some_and(|c|if c.method=="executable"{home.exe_mounted(&c.app_dir)}else{home.mounted()}),"bootHook":hook_owned(system),"appDir":saved.as_ref().map(|c|c.app_dir.as_str())}),
        ),
        "enable" => {
            home.install(Path::new(app.ok_or("Missing installation directory")?))?;
            Ok(json!({"returnValue":true}))
        }
        "apply" | "disable" | "restore" => {
            let mut config = saved.ok_or("Luma Home has not been enabled")?;
            if command == "apply" && config.enabled {
                home.apply(&config, false)?;
            } else {
                crate::pad::stop(system);
                config.enabled = false;
                system::write_json(system, CONFIG, &config)?;
                home.restore(&config)?;
                if hook_owned(system) {
                    system::remove(system, HOOK)?;
                }
                remove_legacy_hooks(system)?;
            }
            Ok(json!({"returnValue":true}))
        }
        _ => Err("Unknown Home integration command".into()),
    }
}
