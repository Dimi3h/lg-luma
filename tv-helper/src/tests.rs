use super::*;
use crate::system::{Output, System};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
const DIR: &str = "/media/developer/apps/usr/palm/applications/com.ecklf.luma";
const EXE: &str = "/usr/bin/com.webos.app.home";
struct Fixture {
    root: PathBuf,
    calls: RefCell<Vec<String>>,
    replies: RefCell<HashMap<String, VecDeque<Result<Value>>>>,
    mounts: RefCell<BTreeMap<String, String>>,
    front: RefCell<String>,
    launch_front: Cell<bool>,
    normal: Cell<bool>,
    close_normal: Cell<bool>,
    uid: Cell<u32>,
    pauses: Cell<usize>,
    polls: Cell<usize>,
    trusted: Cell<bool>,
    fail_unmount: Cell<bool>,
    stuck: Cell<bool>,
    /// SAM rejects the screensaver's staged manifest: blocking it drops the app for good
    /// (until a restart), as observed on webOS 25.
    sam_drops: Cell<bool>,
    dropped: Cell<bool>,
    /// How many `getAppInfo` calls after a release still find no app (a rescan in progress).
    rescan_gap: Cell<usize>,
    missing: Cell<usize>,
    /// LG's preload policy (`getPreloadPolicy`/`setPreloadPolicy`) and other running apps.
    preload_policy: RefCell<BTreeMap<String, bool>>,
    running_ids: RefCell<Vec<String>>,
    /// The Stadia controller's connected profiles in LG's Bluetooth service.
    bt_profiles: RefCell<Vec<String>>,
    /// Whether `hid/connect` brings the HID profile back.
    bt_reconnects: Cell<bool>,
    /// Wi-Fi Direct `listenState`.
    listen_state: RefCell<String>,
    /// systemd-run without `ExecStopPost` support.
    refuse_stop_post: Cell<bool>,
}
impl Fixture {
    fn new() -> Self {
        Self::under(&std::env::temp_dir())
    }
    /// The root is canonical like the paths Home::install derives from it: macOS TMPDIR
    /// (/var/folders/...) is a symlinked parent of /private/var/folders/....
    fn under(parent: &Path) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = parent.join(format!(
            "luma-native-fixture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let root = fs::canonicalize(root).unwrap();
        let f = Self {
            root,
            calls: RefCell::new(vec![]),
            replies: RefCell::new(HashMap::new()),
            mounts: RefCell::new(BTreeMap::new()),
            front: RefCell::new("other.app".into()),
            launch_front: Cell::new(true),
            normal: Cell::new(false),
            close_normal: Cell::new(true),
            uid: Cell::new(0),
            pauses: Cell::new(0),
            polls: Cell::new(0),
            trusted: Cell::new(false),
            fail_unmount: Cell::new(false),
            stuck: Cell::new(false),
            sam_drops: Cell::new(false),
            dropped: Cell::new(false),
            rescan_gap: Cell::new(0),
            missing: Cell::new(0),
            preload_policy: RefCell::new(BTreeMap::new()),
            running_ids: RefCell::new(vec![]),
            bt_profiles: RefCell::new(vec!["gatt".into(), "hid".into()]),
            bt_reconnects: Cell::new(true),
            listen_state: RefCell::new("enabled".into()),
            refuse_stop_post: Cell::new(false),
        };
        for dir in [
            "/var/lib/luma-home/app",
            "/var/lib/webosbrew/init.d",
            "/var/run",
            "/proc/self",
        ] {
            fs::create_dir_all(f.p(dir)).unwrap();
        }
        f.put("/proc/self/mountinfo", b"");
        f.put("/etc/starfish-release", b"Rockhopper release 5.6.2-21");
        for id in [home::HOME, home::FULL_HOME] {
            f.put(&format!("/usr/bin/{id}"), format!("stock-{id}").as_bytes());
            f.put_json(
                &format!("/usr/palm/applications/{id}/appinfo.json"),
                stock(id),
            );
        }
        f.put_json(&format!("{DIR}/appinfo.json"),json!({"id":APP,"type":"native","main":"luma","icon":"app-icon.png","largeIcon":"app-icon-large.png","supportGIP":true}));
        f.put(&format!("{DIR}/luma"), b"native-luma");
        f.put(&format!("{DIR}/luma-helper"), b"native-helper");
        f.put(&format!("{DIR}/home.sh"), b"#!/bin/sh\n");
        f.put(&format!("{DIR}/splash.png"), b"default");
        for name in ["dunes", "forest", "prism"] {
            f.put(&format!("{DIR}/splash/{name}.png"), name.as_bytes());
        }
        f
    }
    fn p(&self, path: &str) -> PathBuf {
        self.path(Path::new(path))
    }
    fn put(&self, path: &str, bytes: &[u8]) {
        let p = self.p(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    fn put_json(&self, path: &str, value: Value) {
        self.put(path, value.to_string().as_bytes());
    }
    fn config(&self, method: &str, id: &str) -> home::Config {
        home::Config {
            enabled: true,
            method: method.into(),
            app_dir: DIR.into(),
            stock: stock(id),
            home_id: id.into(),
            extra: BTreeMap::new(),
        }
    }
    fn reply(&self, method: &str, value: Result<Value>) {
        self.replies
            .borrow_mut()
            .entry(method.into())
            .or_default()
            .push_back(value);
    }
    fn sync_mounts(&self) {
        let data = self
            .mounts
            .borrow()
            .iter()
            .map(|(target, source)| format!("1 0 0:1 {source} {target} rw - ext4 /dev/test rw\n"))
            .collect::<String>();
        self.put("/proc/self/mountinfo", data.as_bytes());
    }
    fn mount(&self, source: &str, target: &str) {
        let p = self.p(target);
        let backup = p.with_file_name(format!(
            "{}.stock",
            p.file_name().unwrap().to_string_lossy()
        ));
        fs::rename(&p, &backup).unwrap();
        if self.p(source).is_dir() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(self.p(source), &p).unwrap();
        } else {
            fs::hard_link(self.p(source), &p).unwrap();
        }
        self.mounts
            .borrow_mut()
            .insert(target.into(), source.into());
        self.sync_mounts();
    }
    fn unmount(&self, target: &str) {
        let p = self.p(target);
        fs::remove_file(&p).unwrap();
        let backup = p.with_file_name(format!(
            "{}.stock",
            p.file_name().unwrap().to_string_lossy()
        ));
        fs::rename(backup, p).unwrap();
        self.mounts.borrow_mut().remove(target);
        self.sync_mounts();
    }
    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
    fn read(&self, path: &str) -> Vec<u8> {
        fs::read(self.p(path)).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
impl System for Fixture {
    fn path(&self, p: &Path) -> PathBuf {
        self.root.join(p.strip_prefix("/").unwrap_or(p))
    }
    fn uid(&self) -> u32 {
        self.uid.get()
    }
    fn pause(&self) {
        self.pauses.set(self.pauses.get() + 1);
    }
    fn poll(&self) {
        self.polls.set(self.polls.get() + 1);
    }
    fn trusted(&self, _: &Path) -> bool {
        self.trusted.get()
    }
    fn terminate(&self, pid: u32) -> Result<()> {
        self.calls.borrow_mut().push(format!("kill {pid}"));
        if !self.stuck.get() {
            fs::remove_dir_all(self.p(&format!("/proc/{pid}"))).unwrap();
        }
        Ok(())
    }
    fn run(&self, program: &str, args: &[String], _: Duration, _: usize) -> Result<Output> {
        self.calls
            .borrow_mut()
            .push(format!("{program} {}", args.join(" ")));
        if program == "/bin/mount" {
            self.mount(&args[1], &args[2]);
            return Ok(ok(json!({})));
        }
        if program == "/bin/umount" {
            if self.fail_unmount.replace(false) {
                return Ok(Output {
                    stdout: vec![],
                    stderr: b"busy".to_vec(),
                    success: false,
                });
            }
            self.unmount(args.last().unwrap());
            return Ok(ok(json!({})));
        }
        if program == "systemd-run"
            && self.refuse_stop_post.get()
            && args.iter().any(|arg| arg.contains("ExecStopPost"))
        {
            return Ok(Output {
                stdout: vec![],
                stderr: b"Unknown assignment".to_vec(),
                success: false,
            });
        }
        if program == "/sbin/mkswap"
            || program == "systemd-run"
            || program == "systemctl"
            || program == "udevadm"
        {
            return Ok(ok(json!({})));
        }
        if program == "/sbin/swapon" {
            let device = args.last().unwrap();
            let size = system::read(self, "/sys/block/zram0/disksize", 64)
                .map(|bytes| {
                    String::from_utf8_lossy(&bytes)
                        .trim()
                        .parse::<u64>()
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            let mut swaps = String::from_utf8(self.read("/proc/swaps")).unwrap();
            swaps.push_str(&format!(
                "{device} partition {} 0 {}\n",
                size / 1024,
                args[1]
            ));
            self.put("/proc/swaps", swaps.as_bytes());
            return Ok(ok(json!({})));
        }
        if program != "/usr/bin/luna-send" {
            panic!("Unexpected system command: {program}");
        }
        let uri = &args[args.len() - 2];
        let method = uri.rsplit('/').next().unwrap();
        let payload: Value = serde_json::from_str(args.last().unwrap()).unwrap();
        if let Some(reply) = self
            .replies
            .borrow_mut()
            .get_mut(method)
            .and_then(VecDeque::pop_front)
        {
            return reply.map(ok);
        }
        if uri.starts_with("luna://com.webos.service.wifi/p2p/") {
            if uri.ends_with("/setstate") {
                *self.listen_state.borrow_mut() = payload["listenState"].as_str().unwrap().into();
            }
            return Ok(ok(json!({"subscribed":false,"returnValue":true,
                "persistentMode":"enabled","P2P":"enabled",
                "listenState":*self.listen_state.borrow()})));
        }
        if uri.starts_with("luna://com.webos.service.bluetooth2/") {
            let mut profiles = self.bt_profiles.borrow_mut();
            let mut set = |profile: &str, on: bool| {
                profiles.retain(|other| other != profile);
                if on {
                    profiles.push(profile.into());
                }
            };
            let path = uri.trim_start_matches("luna://com.webos.service.bluetooth2/");
            let reply = match path {
                "gatt/connect" => {
                    set("gatt", true);
                    json!({"returnValue":true,"subscribed":false,"clientId":"008"})
                }
                "hid/disconnect" => {
                    set("hid", false);
                    json!({"returnValue":true})
                }
                "hid/connect" => {
                    if self.bt_reconnects.get() {
                        set("hid", true);
                    }
                    json!({"returnValue":true})
                }
                "device/getStatus" => json!({"returnValue":true,"devices":[
                    {"classOfDevice":1288,"blocked":false,"connectedProfiles":*profiles,
                     "paired":true,"name":"StadiaQRQW-9c36","typeOfDevice":"ble",
                     "address":"fb:ff:bc:f7:9c:36"},
                    {"classOfDevice":1288,"connectedProfiles":["hid"],"paired":true,
                     "name":"LGE MR24","typeOfDevice":"ble","address":"aa:bb:cc:dd:ee:ff"}
                ]}),
                other => panic!("Unexpected Bluetooth call: {other}"),
            };
            return Ok(ok(reply));
        }
        let screensaver = payload["id"] == screensaver::ID;
        let unknown = json!({"returnValue":false,"errorCode":1,"errorText":"Invalid appId specified OR Unsupported Application Type: com.webos.app.screensaver"});
        if screensaver && method == "getAppInfo" && self.dropped.get() {
            return Ok(ok(unknown));
        }
        if screensaver && method == "getAppInfo" && self.missing.get() > 0 {
            self.missing.set(self.missing.get() - 1);
            return Ok(ok(unknown));
        }
        if screensaver && method == "blockSystemApp" {
            if self.dropped.get() {
                return Ok(ok(
                    json!({"returnValue":false,"errorCode":1,"errorText":"app isn't exist: com.webos.app.screensaver"}),
                ));
            }
            if self.sam_drops.get() {
                self.dropped.set(true);
            }
        }
        if screensaver && method == "releaseBlockSystemApp" {
            self.missing.set(self.rescan_gap.get());
        }
        let reply = match method {
            "getForegroundAppInfo" => json!({"returnValue":true,"appId":*self.front.borrow()}),
            "launch" => {
                if self.launch_front.get() {
                    *self.front.borrow_mut() = payload["id"].as_str().unwrap().into();
                }
                json!({"returnValue":true})
            }
            "running" => {
                let mut running: Vec<Value> = self
                    .running_ids
                    .borrow()
                    .iter()
                    .map(|id| json!({"id": id}))
                    .collect();
                if self.normal.get() {
                    running.push(json!({"id": APP}));
                }
                json!({"returnValue":true,"running":running})
            }
            "getPreloadPolicy" => {
                let apps: Vec<Value> = self
                    .preload_policy
                    .borrow()
                    .iter()
                    .map(|(id, enabled)| {
                        let kind = if id == "youtube.leanback.v4" { "periodic" } else { "oneshot" };
                        json!({"id": id, "type": "partial", "preloadType": kind, "isEnabled": enabled, "requiredMemory": 100})
                    })
                    .collect();
                json!({"returnValue":true,"policy":{"applications":apps}})
            }
            "setPreloadPolicy" => {
                let id = payload["application"]["id"].as_str().unwrap().to_owned();
                let mut policy = self.preload_policy.borrow_mut();
                match policy.get_mut(&id) {
                    Some(enabled) => {
                        *enabled = payload["application"]["isEnabled"].as_bool().unwrap();
                        json!({"returnValue":true})
                    }
                    None => json!({"returnValue":false,"errorText":format!("Cannot find {id}")}),
                }
            }
            "closeByAppId" if payload["id"] != APP => {
                let id = payload["id"].as_str().unwrap().to_owned();
                self.running_ids
                    .borrow_mut()
                    .retain(|running| *running != id);
                json!({"returnValue":true})
            }
            "closeByAppId" => {
                if self.close_normal.get() {
                    self.normal.set(false);
                    json!({"returnValue":true})
                } else {
                    json!({"returnValue":false,"errorText":"refused"})
                }
            }
            "getAppInfo" => {
                let app = system::json(
                    self,
                    format!(
                        "/usr/palm/applications/{}/appinfo.json",
                        payload["id"].as_str().unwrap()
                    ),
                )?;
                json!({"returnValue":true,"appInfo":app})
            }
            "blockSystemApp" | "releaseBlockSystemApp" | "addDevice" | "deleteDevice" => {
                json!({"returnValue":true})
            }
            _ => panic!("Unexpected Luna method: {method}"),
        };
        Ok(ok(reply))
    }
}
fn ok(reply: Value) -> Output {
    Output {
        stdout: reply.to_string().into_bytes(),
        stderr: vec![],
        success: true,
    }
}
fn stock(id: &str) -> Value {
    json!({"id":id,"type":"native","main":format!("file:///usr/bin/{id}"),"nativeLifeCycleInterfaceVersion":2})
}

#[test]
fn home_methods_reject_unknown_firmware_or_lifecycle() {
    for release in [
        "Rockhopper release 5.6.2",
        "Rockhopper release 6.5.0",
        "Rockhopper release 9.2.4-48 (ombre-okapi)",
    ] {
        assert_eq!(
            home::method(release, &stock(home::HOME), home::HOME).unwrap(),
            "executable"
        );
    }
    for release in ["Rockhopper release 10.1.0", "Rockhopper release 11.2.0"] {
        assert_eq!(
            home::method(release, &Value::Null, home::HOME).unwrap(),
            "manifest"
        );
    }
    for release in ["Rockhopper release 4.10.2", "Rockhopper release 7.3.0"] {
        assert!(home::method(release, &stock(home::HOME), home::HOME).is_err());
    }
    // webOS 24 has the executable method only, so it still needs a native Home.
    let mut bad24 = stock(home::HOME);
    bad24["nativeLifeCycleInterfaceVersion"] = json!(1);
    assert!(home::method("release 9.2.4-48", &bad24, home::HOME).is_err());
    let mut bad = stock(home::HOME);
    bad["nativeLifeCycleInterfaceVersion"] = json!(1);
    assert!(home::method("release 5.6.2", &bad, home::HOME).is_err());
    assert!(home::method("release 10.1.0", &stock(home::FULL_HOME), home::FULL_HOME).is_err());
    assert!(home::Home::new(&Fixture::new(), "../other").is_err());
}
#[test]
fn only_luma_mounts_are_owned_even_after_package_replacement() {
    for root in [
        "/developer/apps/usr/palm/applications/com.ecklf.luma/luma",
        "/cryptofs/apps/usr/palm/applications/com.ecklf.luma/luma//deleted",
    ] {
        assert!(home::exe_owned(root));
    }
    assert!(!home::exe_owned("/var/lib/other/launcher"));
    assert!(!home::exe_owned("/com.ecklf.luma/luma/../other"));
}
#[test]
fn executable_apply_mounts_marks_and_launches_then_restore_unmounts() {
    let f = Fixture::new();
    let h = home::Home::new(&f, home::HOME).unwrap();
    let c = f.config("executable", home::HOME);
    h.apply(&c, true).unwrap();
    assert!(system::same_file(&f, EXE, format!("{DIR}/luma")));
    assert_eq!(f.read("/var/run/luma-home"), format!("{APP}\n").as_bytes());
    assert_eq!(f.front.borrow().as_str(), home::HOME);
    h.restore(&c).unwrap();
    assert!(!system::exists(&f, "/var/run/luma-home"));
    assert_eq!(f.read(EXE), format!("stock-{}", home::HOME).as_bytes());
}
#[test]
fn fullhome_round_trip_and_persisted_target_keep_their_identity() {
    let f = Fixture::new();
    home::dispatch(&f, "enable", Some(DIR), Some(home::FULL_HOME)).unwrap();
    let c = home::load(&f).unwrap().unwrap();
    assert_eq!(c.home_id, home::FULL_HOME);
    assert!(c.enabled);
    assert_eq!(
        f.read("/var/run/luma-home-target"),
        format!("{}\n", home::FULL_HOME).as_bytes()
    );
    let status = home::dispatch(&f, "status", None, None).unwrap();
    assert_eq!(status["homeId"], home::FULL_HOME);
    assert_eq!(status["mounted"], true);
    home::dispatch(&f, "disable", None, None).unwrap();
    assert_eq!(
        f.read("/usr/bin/com.webos.app.fullhome"),
        b"stock-com.webos.app.fullhome"
    );
    assert!(!system::exists(&f, "/var/run/luma-home-target"));
}
#[test]
fn installation_under_a_symlinked_temporary_parent_stays_inside_the_root() {
    let real = std::env::temp_dir().join(format!("luma-native-real-{}", std::process::id()));
    let link = std::env::temp_dir().join(format!("luma-native-link-{}", std::process::id()));
    fs::create_dir_all(&real).unwrap();
    let _ = fs::remove_file(&link);
    std::os::unix::fs::symlink(&real, &link).unwrap();
    {
        let f = Fixture::under(&link);
        home::dispatch(&f, "enable", Some(DIR), None).unwrap();
        assert_eq!(home::load(&f).unwrap().unwrap().app_dir, DIR);
        home::dispatch(&f, "disable", None, None).unwrap();
    }
    fs::remove_file(&link).unwrap();
    fs::remove_dir_all(&real).unwrap();
}
#[test]
fn copied_recovery_binary_and_shell_survive_package_removal() {
    let f = Fixture::new();
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/luma-helper"), b"native-helper");
    fs::remove_dir_all(f.p(DIR)).unwrap();
    home::dispatch(&f, "disable", None, None).unwrap();
    assert_eq!(f.read(EXE), b"stock-com.webos.app.home");
}
#[test]
fn boot_apply_does_not_take_another_apps_screen() {
    let f = Fixture::new();
    home::Home::new(&f, home::HOME)
        .unwrap()
        .apply(&f.config("executable", home::HOME), false)
        .unwrap();
    assert_eq!(f.front.borrow().as_str(), "other.app");
    assert!(!f.calls().iter().any(|s| s.contains("/launch ")));
}
#[test]
fn package_update_replaces_the_old_bound_inode() {
    let f = Fixture::new();
    let h = home::Home::new(&f, home::HOME).unwrap();
    let c = f.config("executable", home::HOME);
    h.apply(&c, false).unwrap();
    let changed = f.p(&format!("{DIR}/luma.new"));
    fs::write(&changed, b"updated").unwrap();
    fs::rename(changed, f.p(&format!("{DIR}/luma"))).unwrap();
    h.apply(&c, false).unwrap();
    assert_eq!(f.read(EXE), b"updated");
    assert!(f.calls().iter().any(|s| s == &format!("/bin/umount {EXE}")));
}
#[test]
fn foreign_mounts_are_left_untouched() {
    let f = Fixture::new();
    f.put("/var/lib/other/launcher", b"foreign");
    f.mount("/var/lib/other/launcher", EXE);
    let h = home::Home::new(&f, home::HOME).unwrap();
    assert!(
        h.apply(&f.config("executable", home::HOME), true)
            .unwrap_err()
            .contains("Another integration")
    );
    assert_eq!(f.read(EXE), b"foreign");
    assert!(!f.calls().iter().any(|s| s.contains("umount")));
}
#[test]
fn failed_launch_retries_once_then_restores_stock_files() {
    let f = Fixture::new();
    f.launch_front.set(false);
    let h = home::Home::new(&f, home::HOME).unwrap();
    assert!(
        h.apply(&f.config("executable", home::HOME), true)
            .unwrap_err()
            .contains("did not come")
    );
    assert_eq!(f.read(EXE), b"stock-com.webos.app.home");
    assert!(!system::exists(&f, "/var/run/luma-home"));
    assert_eq!(
        f.calls().iter().filter(|s| s.contains("/launch ")).count(),
        2
    );
}
#[test]
fn restoration_works_even_when_foreground_query_fails() {
    let f = Fixture::new();
    let h = home::Home::new(&f, home::HOME).unwrap();
    let c = f.config("executable", home::HOME);
    h.apply(&c, true).unwrap();
    f.reply("getForegroundAppInfo", Err("offline".into()));
    h.restore(&c).unwrap();
    assert_eq!(f.read(EXE), b"stock-com.webos.app.home");
}
#[test]
fn busy_mounts_use_lazy_unmount_and_restore_reports_stuck_processes() {
    let f = Fixture::new();
    let h = home::Home::new(&f, home::HOME).unwrap();
    let c = f.config("executable", home::HOME);
    h.apply(&c, true).unwrap();
    f.fail_unmount.set(true);
    h.restore(&c).unwrap();
    assert!(
        f.calls()
            .iter()
            .any(|s| s == &format!("/bin/umount -l {EXE}"))
    );
}
#[test]
fn changing_an_enabled_target_or_using_a_foreign_hook_is_rejected() {
    let f = Fixture::new();
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert!(
        home::dispatch(&f, "enable", Some(DIR), Some(home::FULL_HOME))
            .unwrap_err()
            .contains("Disable")
    );
    home::dispatch(&f, "disable", None, None).unwrap();
    system::link(
        &f,
        "/other/home.sh",
        "/var/lib/webosbrew/init.d/10-luma-home",
    )
    .unwrap();
    assert!(
        home::dispatch(&f, "enable", Some(DIR), None)
            .unwrap_err()
            .contains("already in use")
    );
}
#[test]
fn old_configuration_without_method_or_target_is_readable() {
    let f = Fixture::new();
    f.put_json(
        "/var/lib/luma-home/state.json",
        json!({"enabled":false,"appDir":DIR,"stock":stock(home::HOME),"futureFlag":42}),
    );
    let c = home::load(&f).unwrap().unwrap();
    assert_eq!(c.method, "manifest");
    assert_eq!(c.home_id, home::HOME);
    assert_eq!(c.extra["futureFlag"], 42);
}
#[test]
#[cfg(unix)]
fn staged_files_stay_readable_under_the_updaters_umask_and_are_repaired() {
    use std::os::unix::fs::PermissionsExt;
    // umask is process-wide, so this test runs alone in a child with the self-updater's mask.
    const CHILD: &str = "LUMA_TEST_STAGE_UMASK";
    if std::env::var_os(CHILD).is_none() {
        let status = std::process::Command::new("/bin/sh")
            .args(["-c", "umask 077\nexec \"$@\"", "sh"])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap()])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let private = |p: &Path| fs::set_permissions(p, fs::Permissions::from_mode(0o600)).unwrap();
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 10.3.1");
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    let stage = f.p("/var/lib/luma-home/app");
    let files = ["appinfo.json", ".luma-home", "splash.png"].map(|name| stage.join(name));
    assert_eq!(files.each_ref().map(|file| mode(file)), [0o644; 3]);
    assert_eq!(mode(&stage), 0o755);
    assert_eq!(mode(&f.p("/var/lib/luma-home/state.json")), 0o600);
    // What an earlier version's update left behind is repaired at the next boot or update.
    private(&files[0]);
    private(&files[1]);
    home::dispatch(&f, "apply", None, None).unwrap();
    assert_eq!(files.each_ref().map(|file| mode(file)), [0o644; 3]);
    // The same for the screensaver's page, which LG's web runtime reads as another user.
    let f = screensaver_fixture();
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    let page = f.p(&format!("{}/index.html", screensaver::STAGE));
    assert_eq!(mode(&page), 0o644);
    private(&page);
    screensaver::dispatch(&f, "apply", None).unwrap();
    assert_eq!(mode(&page), 0o644);
}
#[test]
fn manifest_takeover_rereads_staged_metadata_and_restores_the_stock_manifest() {
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 11.2.0");
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert_eq!(
        system::json(&f, "/usr/palm/applications/com.webos.app.home/appinfo.json").unwrap()["main"],
        "luma"
    );
    home::dispatch(&f, "disable", None, None).unwrap();
    assert_eq!(
        system::json(&f, "/usr/palm/applications/com.webos.app.home/appinfo.json").unwrap()["main"],
        format!("file://{EXE}")
    );
}
#[test]
fn release_is_attempted_even_when_the_block_request_times_out() {
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 11.2.0");
    f.reply("blockSystemApp", Err("timeout after block".into()));
    assert!(home::dispatch(&f, "enable", Some(DIR), None).is_err());
    assert!(
        f.calls()
            .iter()
            .any(|s| s.contains("/releaseBlockSystemApp "))
    );
    assert!(
        !f.mounts
            .borrow()
            .contains_key("/usr/palm/applications/com.webos.app.home")
    );
}
#[test]
fn normal_tile_is_closed_by_app_id_and_an_exiting_instance_is_tolerated() {
    let f = Fixture::new();
    f.normal.set(true);
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert!(
        f.calls()
            .iter()
            .any(|s| s.contains("/closeByAppId ") && s.contains(APP))
    );
    assert!(!f.normal.get());
}
#[test]
fn normal_close_denials_and_stuck_instances_prevent_mounting() {
    let f = Fixture::new();
    f.normal.set(true);
    f.close_normal.set(false);
    assert!(home::dispatch(&f, "enable", Some(DIR), None).is_err());
    assert!(f.mounts.borrow().is_empty());
}
#[test]
fn process_matching_never_kills_a_normal_luma_or_unrelated_native_app() {
    let f = Fixture::new();
    let args = |main: &str, meta: Value| vec![main.into(), meta.to_string()];
    let exe = f.p(&format!("{DIR}/luma"));
    assert!(home::home_process(
        &args(EXE, json!({})),
        None,
        DIR,
        home::HOME,
        &f
    ));
    assert!(home::home_process(
        &args("luma", json!({"nid":home::HOME})),
        Some(&exe),
        DIR,
        home::HOME,
        &f
    ));
    assert!(!home::home_process(
        &args("luma", json!({"nid":APP})),
        Some(&exe),
        DIR,
        home::HOME,
        &f
    ));
    assert!(!home::home_process(
        &args("/usr/bin/com.webos.app.livetv", json!({})),
        None,
        DIR,
        home::HOME,
        &f
    ));
}

#[test]
fn icon_discovery_uses_live_installation_then_manifest_and_default_fallbacks() {
    let f = Fixture::new();
    let dir = "/mnt/otncabi/usr/palm/applications/sample";
    f.put_json(
        &format!("{dir}/appinfo.json"),
        json!({"id":"sample","largeIcon":"large.webp","icon":"normal.png"}),
    );
    f.put(&format!("{dir}/large.webp"), &vec![1; 512 * 1024 + 1]);
    f.put(&format!("{dir}/normal.png"), b"normal");
    f.put(&format!("{dir}/icon.png"), b"default");
    let source = files::IconSource {
        id: "sample".into(),
        directory: Some(dir.into()),
        large_icon: None,
        icon: None,
    };
    let reply = files::read_icons(&f, &source).unwrap();
    assert_eq!(reply["icons"], json!(["6e6f726d616c", "64656661756c74"]));
}
#[test]
fn icon_limits_are_aggregate_and_duplicate_paths_are_not_read_twice() {
    let f = Fixture::new();
    let dir = "/usr/palm/applications/sample";
    f.put_json(
        &format!("{dir}/appinfo.json"),
        json!({"id":"sample","largeIcon":"big.png","icon":"big.png"}),
    );
    f.put(&format!("{dir}/big.png"), &vec![7; 512 * 1024]);
    f.put(&format!("{dir}/icon.png"), b"not included");
    let source = files::IconSource {
        id: "sample".into(),
        directory: None,
        large_icon: None,
        icon: None,
    };
    let reply = files::read_icons(&f, &source).unwrap();
    assert_eq!(reply["icons"].as_array().unwrap().len(), 1);
    assert_eq!(reply["icons"][0].as_str().unwrap().len(), 1024 * 1024);
}
#[test]
fn icon_paths_cannot_escape_but_shell_punctuation_remains_literal() {
    let f = Fixture::new();
    let dir = "/usr/palm/applications/sample";
    let name = "safe;$(touch no).png";
    f.put(&format!("{dir}/{name}"), b"safe");
    for icon in [
        "../../etc/a.png",
        "file:///etc/a.png",
        "https://evil/a.png",
        "bad\n.png",
    ] {
        let source = files::IconSource {
            id: "sample".into(),
            directory: None,
            large_icon: None,
            icon: Some(icon.into()),
        };
        assert_eq!(files::read_icons(&f, &source).unwrap()["icons"], json!([]));
    }
    let source = files::IconSource {
        id: "sample".into(),
        directory: None,
        large_icon: None,
        icon: Some(name.into()),
    };
    assert_eq!(
        files::read_icons(&f, &source).unwrap()["icons"],
        json!(["73616665"])
    );
    assert!(f.calls().is_empty());
}
#[test]
fn invalid_ids_and_unrelated_manifests_cannot_select_private_artwork() {
    let f = Fixture::new();
    let mut s = files::IconSource {
        id: "../etc".into(),
        directory: None,
        large_icon: None,
        icon: None,
    };
    assert!(files::read_icons(&f, &s).is_err());
    s.id = "sample".into();
    f.put_json(
        "/usr/palm/applications/sample/appinfo.json",
        json!({"id":"other","icon":"private.png"}),
    );
    f.put("/usr/palm/applications/sample/private.png", b"private");
    assert_eq!(files::read_icons(&f, &s).unwrap()["icons"], json!([]));
}

#[test]
fn splash_updates_tile_and_only_the_enabled_own_manifest_stage() {
    let f = Fixture::new();
    f.put_json(
        "/var/lib/luma-home/state.json",
        json!({"enabled":true,"method":"manifest","appDir":DIR}),
    );
    f.put("/var/lib/luma-home/app/splash.png", b"old");
    files::sync_splash(&f, Path::new(DIR), "forest").unwrap();
    assert_eq!(f.read(&format!("{DIR}/splash.png")), b"forest");
    assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"forest");
    let before = fs::metadata(f.p(&format!("{DIR}/splash.png")))
        .unwrap()
        .modified()
        .unwrap();
    files::sync_splash(&f, Path::new(DIR), "forest").unwrap();
    assert_eq!(
        fs::metadata(f.p(&format!("{DIR}/splash.png")))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
}
#[test]
fn executable_other_or_disabled_stages_are_never_written() {
    for c in [
        json!({"enabled":true,"method":"executable","appDir":DIR}),
        json!({"enabled":false,"appDir":DIR}),
        json!({"enabled":true,"appDir":"/other/install"}),
    ] {
        let f = Fixture::new();
        f.put_json("/var/lib/luma-home/state.json", c);
        f.put("/var/lib/luma-home/app/splash.png", b"old");
        files::sync_splash(&f, Path::new(DIR), "prism").unwrap();
        assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"old");
    }
}
#[test]
fn missing_or_invalid_splash_sources_preserve_previous_images() {
    let f = Fixture::new();
    for background in ["../forest", "bad/name", "missing"] {
        assert!(files::sync_splash(&f, Path::new(DIR), background).is_err());
        assert_eq!(f.read(&format!("{DIR}/splash.png")), b"default");
    }
    assert!(files::sync_splash(&f, Path::new("/tmp/com.ecklf.luma"), "forest").is_err());
}
#[test]
fn failed_atomic_write_cleans_its_private_temporary_file() {
    let f = Fixture::new();
    fs::create_dir_all(f.p("/directory/destination")).unwrap();
    assert!(system::write(&f, "/directory/destination", b"bytes", 0o644).is_err());
    assert!(fs::read_dir(f.p("/directory")).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with('.')
    }));
}
#[test]
fn stage_uses_persistent_selection_and_retains_manual_background_over_rotation() {
    let f = Fixture::new();
    f.put_json(
        &format!("/media/developer/{APP}/preferences.json"),
        json!({"background":"prism","splash_background":"forest"}),
    );
    files::stage_splash(&f, Path::new(DIR)).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"forest");
}
#[test]
fn null_manual_selection_falls_back_to_saved_background() {
    let f = Fixture::new();
    f.put_json(
        &format!("/media/developer/{APP}/preferences.json"),
        json!({"background":"prism","splash_background":null}),
    );
    files::stage_splash(&f, Path::new(DIR)).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"prism");
}
#[test]
fn malformed_missing_and_unavailable_preferences_use_package_splash() {
    for preferences in [
        b"not-json".as_slice(),
        b"{}",
        b"{\"background\":\"missing\"}",
        b"{\"background\":\"../bad\"}",
    ] {
        let f = Fixture::new();
        f.put(
            &format!("/media/developer/{APP}/preferences.json"),
            preferences,
        );
        files::stage_splash(&f, Path::new(DIR)).unwrap();
        assert!(matches!(
            f.read("/var/lib/luma-home/app/splash.png").as_slice(),
            b"dunes" | b"default"
        ));
    }
}
#[test]
fn symlink_storage_directories_are_not_used_as_root_preferences() {
    let f = Fixture::new();
    f.put_json("/other/preferences.json", json!({"background":"prism"}));
    system::link(&f, "/other", format!("/media/developer/{APP}")).unwrap();
    f.put_json(
        &format!("/media/developer/temp/{APP}/preferences.json"),
        json!({"background":"forest"}),
    );
    files::stage_splash(&f, Path::new(DIR)).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"forest");
}

#[test]
fn uninstall_requires_matching_completion_not_just_acceptance() {
    let mut s = uninstall::Stream::default();
    assert!(!s.feed(br#"{"returnValue":true}"#, false, "sample").unwrap());
    assert!(s.feed(br#"{"returnValue":true,"statusValue":31,"id":"sample","details":{"packageId":"sample"}}"#,false,"sample").unwrap());
    assert_eq!(s.replies.len(), 2);
}
#[test]
fn uninstall_parser_handles_split_pretty_unicode_and_braces_in_strings() {
    let text = "{\n\"returnValue\":true,\"text\":\"Ä {quoted}\\\"\"}\n{\"statusValue\":31,\"id\":\"sample\"}";
    let mut s = uninstall::Stream::default();
    let mut done = false;
    for byte in text.bytes() {
        done = s.feed(&[byte], false, "sample").unwrap();
    }
    assert!(done);
    assert_eq!(s.replies.len(), 2);
}
#[test]
fn uninstall_rejects_failures_wrong_identity_and_resource_exhaustion() {
    for reply in [
        json!({"returnValue":false}),
        json!({"statusValue":25}),
        json!({"details":{"errorCode":1}}),
        json!({"statusValue":31,"id":"other"}),
        json!({"statusValue":31,"id":"sample","details":{"packageId":"other"}}),
    ] {
        assert!(uninstall::completed(&reply, "sample").is_err());
    }
    let mut s = uninstall::Stream::default();
    assert!(s.feed(&vec![0; 65537], true, "sample").is_err());
    let mut s = uninstall::Stream::default();
    for _ in 0..64 {
        s.feed(br#"{}"#, false, "sample").unwrap();
    }
    assert!(s.feed(br#"{}"#, false, "sample").is_err());
}
#[test]
fn uninstall_protects_system_apps_and_does_not_spawn_when_denied() {
    for id in [
        APP,
        "com.webos.app.home",
        "org.webosbrew.hbchannel",
        "bad/id",
        "",
    ] {
        assert!(!uninstall::allowed(id));
        assert_eq!(uninstall::remove(id, 0)["returnValue"], false);
    }
    assert!(uninstall::allowed("org.example.app"));
    assert_eq!(uninstall::remove("sample", 1000)["returnValue"], false);
}
#[test]
fn input_verification_failure_rolls_back_and_existing_registration_is_preserved() {
    let f = Fixture::new();
    f.reply(
        "getAllInputStatus",
        Ok(json!({"returnValue":true,"devices":[]})),
    );
    f.reply(
        "getAllInputStatus",
        Ok(json!({"returnValue":true,"devices":[]})),
    );
    assert!(
        input::configure(&f, "enable", Path::new(DIR))
            .unwrap_err()
            .contains("registration removed")
    );
    assert!(f.calls().iter().any(|s| s.contains("/deleteDevice ")));
    let f = Fixture::new();
    f.reply(
        "getAllInputStatus",
        Ok(json!({"returnValue":true,"devices":[{"appId":APP}]})),
    );
    assert_eq!(
        input::configure(&f, "enable", Path::new(DIR)).unwrap()["registered"],
        true
    );
    assert!(!f.calls().iter().any(|s| s.contains("/addDevice ")));
}
#[test]
fn root_mutations_reject_non_root_callers() {
    let f = Fixture::new();
    f.uid.set(1000);
    assert!(home::dispatch(&f, "enable", Some(DIR), None).is_err());
    assert!(input::configure(&f, "enable", Path::new(DIR)).is_err());
    assert!(f.calls().is_empty());
}
#[test]
fn process_runner_enforces_combined_output_and_deadline() {
    let out = system::run_bounded(
        "/bin/sh",
        &["-c".into(), "printf good; printf error >&2".into()],
        Duration::from_secs(2),
        32,
    )
    .unwrap();
    assert_eq!(out.stdout, b"good");
    assert_eq!(out.stderr, b"error");
    assert!(
        system::run_bounded(
            "/bin/sh",
            &["-c".into(), "printf 123456789".into()],
            Duration::from_secs(2),
            3
        )
        .is_err()
    );
    assert!(
        system::run_bounded("/bin/sleep", &["2".into()], Duration::from_millis(30), 32).is_err()
    );
}

#[test]
fn restoring_a_background_home_never_opens_over_another_app() {
    let f = Fixture::new();
    let h = home::Home::new(&f, home::HOME).unwrap();
    let c = f.config("executable", home::HOME);
    h.apply(&c, false).unwrap();
    h.restore(&c).unwrap();
    assert_eq!(f.front.borrow().as_str(), "other.app");
    assert!(!f.calls().iter().any(|s| s.contains("/launch ")));
}
#[test]
fn a_stuck_home_process_is_reported_after_unmount_recovery() {
    let f = Fixture::new();
    f.put("/proc/777/cmdline", format!("{EXE}\0{{}}\0").as_bytes());
    f.stuck.set(true);
    let error = home::Home::new(&f, home::HOME)
        .unwrap()
        .apply(&f.config("executable", home::HOME), true)
        .unwrap_err();
    assert!(error.contains("Restore also failed"));
    assert_eq!(f.read(EXE), b"stock-com.webos.app.home");
    assert!(!system::exists(&f, "/var/run/luma-home"));
}
#[test]
fn accepted_close_waits_boundedly_and_a_close_race_can_succeed() {
    let f = Fixture::new();
    f.normal.set(true);
    f.reply("closeByAppId", Ok(json!({"returnValue":true})));
    assert!(
        home::dispatch(&f, "enable", Some(DIR), None)
            .unwrap_err()
            .contains("Close Luma")
    );
    assert_eq!(f.pauses.get(), 5);
    assert!(f.mounts.borrow().is_empty());
    let f = Fixture::new();
    f.reply(
        "running",
        Ok(json!({"returnValue":true,"running":[{"id":APP}]})),
    );
    f.reply("running", Ok(json!({"returnValue":true,"running":[]})));
    f.reply("closeByAppId", Ok(json!({"returnValue":false})));
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
}
#[test]
fn developer_and_production_splash_precedence_matches_native_storage() {
    let f = Fixture::new();
    f.put_json(
        &format!("/media/developer/{APP}/preferences.json"),
        json!({"background":"forest"}),
    );
    f.put_json(
        &format!("/media/internal/.{APP}/preferences.json"),
        json!({"background":"prism"}),
    );
    files::stage_splash(&f, Path::new(DIR)).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"forest");
    let production = format!("/media/cryptofs/apps/usr/palm/applications/{APP}");
    f.put(&format!("{production}/splash/prism.png"), b"prism");
    files::stage_splash(&f, Path::new(&production)).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/app/splash.png"), b"prism");
}
#[test]
fn persistent_preferences_win_over_package_local_migration_and_active_stages_refresh() {
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 11.2.0");
    f.put_json(
        &format!("{DIR}/preferences.json"),
        json!({"background":"prism"}),
    );
    f.put_json(
        &format!("/media/developer/{APP}/preferences.json"),
        json!({"background":"forest"}),
    );
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert_eq!(
        f.read("/usr/palm/applications/com.webos.app.home/splash.png"),
        b"forest"
    );
    f.put_json(
        &format!("/media/developer/{APP}/preferences.json"),
        json!({"background":"prism"}),
    );
    home::dispatch(&f, "apply", None, None).unwrap();
    assert_eq!(
        f.read("/usr/palm/applications/com.webos.app.home/splash.png"),
        b"prism"
    );
}
#[test]
fn the_boot_hook_runs_first_and_stale_luma_hooks_are_removed() {
    const NEW: &str = "/var/lib/webosbrew/init.d/10-luma-home";
    const OLD: &str = "/var/lib/webosbrew/init.d/64-luma-home";
    let hook_target = |f: &Fixture, hook: &str| fs::read_link(f.p(hook)).ok();
    // An existing installation from before the rename: enable moves the hook to 10-.
    let f = Fixture::new();
    system::link(&f, "/var/lib/luma-home/home.sh", OLD).unwrap();
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert_eq!(
        hook_target(&f, NEW),
        Some(f.p("/var/lib/luma-home/home.sh"))
    );
    assert!(hook_target(&f, OLD).is_none());
    // A boot after updating also moves it; someone else's 64- hook is never touched.
    system::remove(&f, NEW).unwrap();
    system::link(&f, "/var/lib/luma-home/home.sh", OLD).unwrap();
    home::dispatch(&f, "apply", None, None).unwrap();
    assert!(hook_target(&f, NEW).is_some() && hook_target(&f, OLD).is_none());
    system::link(&f, "/other/home.sh", OLD).unwrap();
    home::dispatch(&f, "disable", None, None).unwrap();
    assert!(hook_target(&f, NEW).is_none());
    assert_eq!(hook_target(&f, OLD), Some(f.p("/other/home.sh")));
}
#[test]
fn boot_apply_polls_briefly_and_refreshes_only_trusted_newer_scripts() {
    let f = Fixture::new();
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    // A stuck previous Home is waited for in 100 ms steps (5 s in all), never 1 s pauses.
    f.put("/proc/777/cmdline", b"/usr/bin/com.webos.app.home\0");
    f.stuck.set(true);
    f.pauses.set(0);
    f.polls.set(0);
    assert!(home::dispatch(&f, "apply", None, None).is_err());
    assert_eq!(f.pauses.get(), 0);
    assert!(f.polls.get() >= 50, "{} polls", f.polls.get());
    f.stuck.set(false);
    fs::remove_dir_all(f.p("/proc/777")).unwrap();
    // An updated app: its scripts reach the boot copies only when root owns them.
    f.put(&format!("{DIR}/home.sh"), b"#!/bin/sh\n# 2.18.1\n");
    f.put(&format!("{DIR}/luma-helper"), b"native-helper 2.18.1");
    home::dispatch(&f, "apply", None, None).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/luma-helper"), b"native-helper");
    f.trusted.set(true);
    home::dispatch(&f, "apply", None, None).unwrap();
    assert_eq!(
        f.read("/var/lib/luma-home/luma-helper"),
        b"native-helper 2.18.1"
    );
    assert_eq!(
        f.read("/var/lib/luma-home/home.sh"),
        b"#!/bin/sh\n# 2.18.1\n"
    );
}

fn screensaver_fixture() -> Fixture {
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 10.3.2-6");
    f.put_json(
        &format!("{}/appinfo.json", screensaver::TARGET),
        json!({"id":screensaver::ID,"type":"flutter","main":"flutter-client","title":"Screen Saver","version":"2.0.1","icon":"icon.png"}),
    );
    f.put(&format!("{}/icon.png", screensaver::TARGET), b"lg-icon");
    f.put(
        &format!("{DIR}/screensaver/index.html"),
        b"<html>clock</html>",
    );
    f.put(&format!("{DIR}/screensaver/inter-clock.ttf"), b"font");
    f.put(&format!("{DIR}/screensaver.sh"), b"#!/bin/sh\n");
    f
}

#[test]
fn screensaver_enable_stages_a_hidden_web_app_and_disable_restores_lg_screensaver() {
    let f = screensaver_fixture();
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    assert!(screensaver::mounted(&f));
    let staged = system::json(&f, format!("{}/appinfo.json", screensaver::TARGET)).unwrap();
    assert_eq!(staged["id"], screensaver::ID);
    assert_eq!(staged["type"], "web");
    assert_eq!(staged["main"], "index.html");
    assert_eq!(staged["defaultWindowType"], "screenSaver");
    assert_eq!(staged["visible"], false);
    assert_eq!(staged["noSplashOnLaunch"], true);
    assert_eq!(staged["title"], "Screen Saver");
    assert_eq!(staged["icon"], "icon.png");
    // Copies, not links into the package: an update cannot leave the mount stale.
    let page = f.p(&format!("{}/index.html", screensaver::STAGE));
    assert!(
        !fs::symlink_metadata(&page)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read(&page).unwrap(), b"<html>clock</html>");
    assert_eq!(
        f.read(&format!("{}/icon.png", screensaver::STAGE)),
        b"lg-icon"
    );
    // SAM was made to reread the screensaver's manifest.
    let calls = f.calls().join("\n");
    assert!(calls.contains(&format!(
        "blockSystemApp {{\"id\":\"{}\"}}",
        screensaver::ID
    )));
    assert!(calls.contains("releaseBlockSystemApp"));
    assert_eq!(f.read(screensaver::MARKER), format!("{APP}\n").as_bytes());
    assert!(screensaver::hook_owned(&f));
    let status = screensaver::dispatch(&f, "status", None).unwrap();
    assert_eq!(
        (
            &status["enabled"],
            &status["mounted"],
            &status["applied"],
            &status["bootHook"],
            &status["supported"]
        ),
        (
            &json!(true),
            &json!(true),
            &json!(true),
            &json!(true),
            &json!(true)
        )
    );
    assert_eq!(status["stockType"], "flutter");

    screensaver::dispatch(&f, "disable", None).unwrap();
    assert!(!screensaver::mounted(&f));
    assert!(!system::exists(&f, screensaver::MARKER));
    assert!(!system::exists(&f, screensaver::HOOK));
    let lg = system::json(&f, format!("{}/appinfo.json", screensaver::TARGET)).unwrap();
    assert_eq!(lg["type"], "flutter");
    let status = screensaver::dispatch(&f, "status", None).unwrap();
    assert_eq!(
        (
            &status["enabled"],
            &status["mounted"],
            &status["registered"]
        ),
        (&json!(false), &json!(false), &json!(true))
    );
    // Enabling again works from LG's manifest.
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    assert!(screensaver::mounted(&f));
}

#[test]
fn screensaver_apply_at_boot_or_after_an_update_copies_the_new_page() {
    let f = screensaver_fixture();
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    // An app update while mounted: the next apply refreshes the stage in place.
    f.put(&format!("{DIR}/screensaver/index.html"), b"<html>v2</html>");
    screensaver::dispatch(&f, "apply", None).unwrap();
    assert_eq!(
        f.read(&format!("{}/index.html", screensaver::TARGET)),
        b"<html>v2</html>"
    );
    // A cold boot: no mount, no marker; the hook's apply mounts again.
    f.unmount(screensaver::TARGET);
    fs::remove_file(f.p(screensaver::MARKER)).unwrap();
    f.put(&format!("{DIR}/screensaver/index.html"), b"<html>v3</html>");
    screensaver::dispatch(&f, "apply", None).unwrap();
    assert!(screensaver::mounted(&f));
    assert!(system::exists(&f, screensaver::MARKER));
    assert_eq!(
        f.read(&format!("{}/index.html", screensaver::TARGET)),
        b"<html>v3</html>"
    );
    // With Luma removed, the copied page keeps working.
    fs::remove_dir_all(f.p(&format!("{DIR}/screensaver"))).unwrap();
    screensaver::dispatch(&f, "apply", None).unwrap();
    assert_eq!(
        f.read(&format!("{}/index.html", screensaver::TARGET)),
        b"<html>v3</html>"
    );
}

#[test]
fn screensaver_refuses_old_firmware_foreign_mounts_and_non_root() {
    let f = screensaver_fixture();
    f.put("/etc/starfish-release", b"Rockhopper release 9.2.4-48");
    assert!(screensaver::dispatch(&f, "enable", Some(DIR)).is_err());
    assert!(!screensaver::mounted(&f));
    assert!(!system::exists(&f, screensaver::HOOK));
    let status = screensaver::dispatch(&f, "status", None).unwrap();
    assert_eq!(status["supported"], false);

    let f = screensaver_fixture();
    f.mounts
        .borrow_mut()
        .insert(screensaver::TARGET.into(), "/var/lib/other".into());
    f.sync_mounts();
    let error = screensaver::dispatch(&f, "enable", Some(DIR)).unwrap_err();
    assert!(error.contains("Another integration"), "{error}");

    let f = screensaver_fixture();
    f.uid.set(501);
    assert!(screensaver::dispatch(&f, "enable", Some(DIR)).is_err());
    assert!(screensaver::dispatch(&f, "apply", None).is_err());
}

#[test]
fn screensaver_restores_lg_screensaver_when_sam_refuses_the_reread() {
    let f = screensaver_fixture();
    f.reply(
        "blockSystemApp",
        Ok(json!({"returnValue":false,"errorText":"denied"})),
    );
    let error = screensaver::dispatch(&f, "enable", Some(DIR)).unwrap_err();
    assert!(error.contains("denied"), "{error}");
    assert!(!screensaver::mounted(&f));
    assert!(!system::exists(&f, screensaver::MARKER));
    let status = screensaver::dispatch(&f, "status", None).unwrap();
    assert_eq!(status["enabled"], false);
    let lg = system::json(&f, format!("{}/appinfo.json", screensaver::TARGET)).unwrap();
    assert_eq!(lg["type"], "flutter");
}

#[test]
fn screensaver_waits_through_a_rescan_in_which_sam_briefly_does_not_know_the_app() {
    let f = screensaver_fixture();
    // Two seconds of "Invalid appId" after the release, then the staged manifest.
    f.rescan_gap.set(20);
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    assert!(screensaver::mounted(&f));
    assert!(screensaver::registered(&f));
    assert_eq!(
        screensaver::dispatch(&f, "status", None).unwrap()["registered"],
        true
    );
}

#[test]
fn a_rejected_staged_manifest_is_rolled_back_and_reports_that_a_restart_is_needed() {
    let f = screensaver_fixture();
    f.sam_drops.set(true);
    let error = screensaver::dispatch(&f, "enable", Some(DIR)).unwrap_err();
    // The first failure, then the restart notice: never a clean failure while unregistered.
    assert!(error.contains("Invalid appId"), "{error}");
    assert!(error.contains("restart the TV"), "{error}");
    assert!(!screensaver::mounted(&f));
    assert!(!system::exists(&f, screensaver::MARKER));
    assert!(!system::exists(&f, screensaver::HOOK));
    let status = screensaver::dispatch(&f, "status", None).unwrap();
    assert_eq!(
        (
            &status["enabled"],
            &status["mounted"],
            &status["registered"]
        ),
        (&json!(false), &json!(false), &json!(false))
    );
    // LG's files are untouched underneath.
    let lg = system::json(&f, format!("{}/appinfo.json", screensaver::TARGET)).unwrap();
    assert_eq!(lg["type"], "flutter");
    // While SAM does not know the app, nothing is attempted: no mount, no block.
    let blocks = f
        .calls()
        .iter()
        .filter(|c| c.contains("blockSystemApp"))
        .count();
    let error = screensaver::dispatch(&f, "enable", Some(DIR)).unwrap_err();
    assert!(error.starts_with("Nothing changed."), "{error}");
    assert!(!screensaver::mounted(&f));
    assert_eq!(
        f.calls()
            .iter()
            .filter(|c| c.contains("blockSystemApp"))
            .count(),
        blocks
    );
    // After a restart SAM knows LG's app again and disable is clean.
    f.dropped.set(false);
    f.sam_drops.set(false);
    screensaver::dispatch(&f, "disable", None).unwrap();
    assert!(screensaver::registered(&f));
}

#[test]
fn the_staged_manifest_follows_lg_screen_saver_web_app_and_has_every_required_field() {
    let f = screensaver_fixture();
    // LG's real manifest on webOS 25: a Flutter app whose icon field is empty.
    f.put_json(
        &format!("{}/appinfo.json", screensaver::TARGET),
        json!({"id":screensaver::ID,"version":"3.0.0","vendor":"LG Electronics, Inc.","type":"flutter",
            "main":"/usr/palm/applications/com.webos.app.screensaver/","title":"Screen Saver","icon":"",
            "visible":false,"supportRollingScreenMode":true,"defaultWindowType":"screenSaver",
            "noSplashOnLaunch":true,"requiredPermissions":["all"]}),
    );
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    let staged = system::json(&f, format!("{}/appinfo.json", screensaver::STAGE)).unwrap();
    // The field set of LG's com.webos.app.videoads, with LG's screensaver identity.
    assert_eq!(
        staged,
        json!({"id":screensaver::ID,"version":"3.0.0","uiRevision":2,"vendor":"LG Electronics, Inc.",
            "type":"web","main":"index.html","title":"Screen Saver","icon":"icon.png","visible":false,
            "defaultWindowType":"screenSaver","noSplashOnLaunch":true,"spinnerOnLaunch":false,
            "trustLevel":"trusted","accessibility":{"supportsAudioGuidance":true},
            "requiredPermissions":["all"]})
    );
    // LG's icon.png is copied; SAM's schema requires the icon and the file exists.
    assert_eq!(
        f.read(&format!("{}/icon.png", screensaver::STAGE)),
        b"lg-icon"
    );
    screensaver::validate(&f).unwrap();
}

#[test]
fn an_invalid_staged_app_is_refused_before_sam_is_touched() {
    // Without LG's icon or Luma's app icon there is nothing SAM would accept as the icon.
    let f = screensaver_fixture();
    fs::remove_file(f.p(&format!("{}/icon.png", screensaver::TARGET))).unwrap();
    let error = screensaver::dispatch(&f, "enable", Some(DIR)).unwrap_err();
    assert!(error.contains("icon"), "{error}");
    assert!(!f.calls().iter().any(|c| c.contains("blockSystemApp")));
    assert!(!screensaver::mounted(&f));
    // With Luma's app icon instead, the stage is complete.
    f.put(&format!("{DIR}/app-icon.png"), b"luma-icon");
    screensaver::dispatch(&f, "enable", Some(DIR)).unwrap();
    assert_eq!(
        f.read(&format!("{}/icon.png", screensaver::STAGE)),
        b"luma-icon"
    );
    // A manifest missing a field SAM requires, or a missing page, fails validation.
    screensaver::dispatch(&f, "disable", None).unwrap();
    for key in ["id", "main", "icon", "type", "title"] {
        let mut manifest = screensaver::manifest(&json!({}));
        manifest.as_object_mut().unwrap().remove(key);
        f.put_json(&format!("{}/appinfo.json", screensaver::STAGE), manifest);
        let error = screensaver::validate(&f).unwrap_err();
        assert!(error.contains(key), "{key}: {error}");
    }
    f.put_json(
        &format!("{}/appinfo.json", screensaver::STAGE),
        screensaver::manifest(&json!({})),
    );
    screensaver::validate(&f).unwrap();
    fs::remove_file(f.p(&format!("{}/index.html", screensaver::STAGE))).unwrap();
    assert!(screensaver::validate(&f).unwrap_err().contains("main"));
}

#[test]
fn the_staged_home_is_kept_running_across_home_presses_without_a_spinner() {
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 10.3.2-6");
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    let staged = system::json(&f, "/var/lib/luma-home/app/appinfo.json").unwrap();
    assert_eq!(staged["id"], home::HOME);
    assert_eq!(staged["main"], "luma");
    assert_eq!(staged["appCategory"], json!(["home"]));
    assert_eq!(staged["visible"], false);
    // Relaunches come from the registration; the stage adds no handlesRelaunch of its own.
    assert!(staged.get("handlesRelaunch").is_none());
    // A cold start shows the staged splash (the wallpaper) without LG's spinner.
    assert_eq!(staged["spinnerOnLaunch"], false);
    assert_eq!(staged["noSplashOnLaunch"], false);
    // What SAM reads through the mount is the same manifest.
    assert_eq!(
        system::json(&f, "/usr/palm/applications/com.webos.app.home/appinfo.json").unwrap(),
        staged
    );
}

#[test]
fn every_apply_refreshes_a_staged_manifest_from_an_older_install_and_sam_rereads_it() {
    let f = Fixture::new();
    f.put("/etc/starfish-release", b"Rockhopper release 10.3.2-6");
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    // An install enabled by an earlier version: its stage still shows LG's spinner.
    let mut old = system::json(&f, "/var/lib/luma-home/app/appinfo.json").unwrap();
    old.as_object_mut().unwrap().remove("spinnerOnLaunch");
    f.put_json("/var/lib/luma-home/app/appinfo.json", old);
    let blocks = f
        .calls()
        .iter()
        .filter(|c| c.contains("/blockSystemApp "))
        .count();
    // The cold-boot hook's apply (also run by the self-updater) brings it up to date.
    home::dispatch(&f, "apply", None, None).unwrap();
    let staged = system::json(&f, "/var/lib/luma-home/app/appinfo.json").unwrap();
    assert_eq!(staged["spinnerOnLaunch"], false);
    assert!(
        f.calls()
            .iter()
            .filter(|c| c.contains("/blockSystemApp "))
            .count()
            > blocks,
        "SAM rereads the refreshed manifest"
    );
    // An unchanged manifest is left alone.
    let before = f.read("/var/lib/luma-home/app/appinfo.json");
    home::dispatch(&f, "apply", None, None).unwrap();
    assert_eq!(f.read("/var/lib/luma-home/app/appinfo.json"), before);
    // Luma's lifecycle latch (a relaunch that never reached the front) lasts one boot at most:
    // the next apply clears it, so Home registers again.
    f.put(
        home::LIFECYCLE_OFF,
        b"2026-11-12 13:06:22: a relaunch did not reach the front\n",
    );
    home::dispatch(&f, "apply", None, None).unwrap();
    assert!(!system::exists(&f, home::LIFECYCLE_OFF));
    f.put(home::LIFECYCLE_OFF, b"");
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert!(!system::exists(&f, home::LIFECYCLE_OFF));
}

#[test]
fn lg_preloads_of_hidden_apps_go_off_and_only_those_come_back_on() {
    let f = Fixture::new();
    for (id, enabled) in [
        ("com.webos.app.lgchannels", true),
        ("com.webos.app.browser", true),
        ("com.webos.app.livetv", false),
        ("youtube.leanback.v4", true),
    ] {
        f.preload_policy.borrow_mut().insert(id.into(), enabled);
    }
    // LG already preloaded the browser hidden.
    f.running_ids
        .borrow_mut()
        .push("com.webos.app.browser".into());
    let request = json!({"disable": ["com.webos.app.lgchannels", "com.webos.app.browser",
        "com.webos.app.livetv", "be.vtmgo.app"], "enable": []});
    let reply = preload::dispatch(&f, &request.to_string()).unwrap();
    // Switched off: the two that were on. Live TV, already off in LG's policy, is not Luma's
    // to switch on later; the app LG's policy does not list is skipped.
    assert_eq!(
        reply["disabled"],
        json!(["com.webos.app.lgchannels", "com.webos.app.browser"])
    );
    let policy = f.preload_policy.borrow().clone();
    assert!(!policy["com.webos.app.lgchannels"]);
    assert!(!policy["com.webos.app.browser"]);
    // An entry for an app the user did not hide is untouched.
    assert!(policy["youtube.leanback.v4"]);
    // The hidden browser instance LG had preloaded is closed.
    assert!(f.running_ids.borrow().is_empty());
    assert!(
        !f.calls()
            .iter()
            .any(|c| c.contains("setPreloadPolicy") && c.contains("be.vtmgo.app"))
    );
    // Shown again (or the setting off): back on.
    let request = json!({"disable": [], "enable": ["com.webos.app.browser"]});
    let reply = preload::dispatch(&f, &request.to_string()).unwrap();
    assert_eq!(reply["disabled"], json!([]));
    assert_eq!(reply["enabled"], json!(["com.webos.app.browser"]));
    // Only periodic entries are left to LG; oneshot ones Luma preloads itself when listed.
    assert_eq!(reply["periodic"], json!(["youtube.leanback.v4"]));
    assert_eq!(
        reply["listed"],
        json!([
            "com.webos.app.browser",
            "com.webos.app.lgchannels",
            "com.webos.app.livetv",
            "youtube.leanback.v4"
        ])
    );
    assert!(f.preload_policy.borrow()["com.webos.app.browser"]);
    assert!(!f.preload_policy.borrow()["com.webos.app.lgchannels"]);
    // Bad requests and non-root callers change nothing.
    assert!(preload::dispatch(&f, r#"{"disable":["../x"],"enable":[]}"#).is_err());
    assert!(preload::dispatch(&f, "not json").is_err());
    f.uid.set(501);
    assert!(preload::dispatch(&f, r#"{"disable":[],"enable":[]}"#).is_err());
}

#[test]
fn preload_policy_entries_are_found_however_lg_nests_them() {
    let reply = json!({"returnValue": true, "preloadPolicy": [
        {"id": "netflix", "type": "partial", "isEnabled": true, "mode": {"periodic": true}},
        {"group": {"apps": [{"id": "amazon", "isEnabled": false}]}},
        {"id": "no-flag"}
    ]});
    let entries = preload::policy_entries(&reply);
    assert_eq!(entries.len(), 2);
    assert!(entries["netflix"]);
    assert!(!entries["amazon"]);
}

fn zram_fixture() -> Fixture {
    let f = Fixture::new();
    f.put("/sys/block/zram0/disksize", b"0\n");
    f.put(
        "/sys/block/zram0/comp_algorithm",
        b"[lzo] lzo-rle lz4 zstd\n",
    );
    f.put("/sys/block/zram0/mm_stat", b"0 0 0 0 0 0 0\n");
    f.put(
        "/proc/meminfo",
        b"MemTotal:        1748000 kB\nMemAvailable:     535000 kB\n",
    );
    f.put(
        "/proc/swaps",
        b"Filename\tType\tSize\tUsed\tPriority\n/dev/f2io0 partition 628732 389120 -2\n",
    );
    f.put("/proc/sys/vm/page-cluster", b"3\n");
    f.put("/proc/sys/vm/watermark_scale_factor", b"10\n");
    f
}

#[test]
fn memory_compression_sets_up_the_unused_zram0_once_and_tunes_reclaim() {
    let f = zram_fixture();
    let reply = memory::dispatch(&f, "apply").unwrap();
    // zstd, 45% of the RAM (768 MB here), a swap above LG's at priority 100.
    assert_eq!(f.read("/sys/block/zram0/comp_algorithm"), b"zstd");
    assert_eq!(
        f.read("/sys/block/zram0/disksize"),
        (768u64 * 1024 * 1024).to_string().as_bytes()
    );
    let calls = f.calls().join("\n");
    assert!(calls.contains("/sbin/mkswap /dev/zram0"));
    assert!(calls.contains("/sbin/swapon -p 100 /dev/zram0"));
    assert_eq!(f.read("/proc/sys/vm/page-cluster"), b"0");
    assert_eq!(f.read("/proc/sys/vm/watermark_scale_factor"), b"150");
    assert!(reply["result"].as_str().unwrap().contains("768 MB zstd"));
    // LG's flash swap is kept, and both show in the status.
    let swaps = reply["swaps"].as_array().unwrap();
    assert_eq!(swaps.len(), 2);
    assert_eq!(swaps[0]["device"], "/dev/f2io0");
    assert_eq!(swaps[1]["device"], "/dev/zram0");
    assert_eq!(swaps[1]["priority"], 100);
    // A second apply (the next boot of a running TV, an update) leaves the device alone.
    let mkswaps = |f: &Fixture| f.calls().iter().filter(|c| c.contains("mkswap")).count();
    assert_eq!(mkswaps(&f), 1);
    let reply = memory::dispatch(&f, "apply").unwrap();
    assert_eq!(mkswaps(&f), 1);
    assert!(reply["result"].as_str().unwrap().contains("already in use"));
}

#[test]
fn memory_compression_never_touches_a_zram_in_use_and_off_waits_for_the_next_boot() {
    // A zram device someone else set up is left as it is.
    let f = zram_fixture();
    f.put("/sys/block/zram0/disksize", b"536870912\n");
    f.put(
        "/sys/block/zram0/mm_stat",
        b"491782144 192937984 192937984 0 0 0 0\n",
    );
    let reply = memory::dispatch(&f, "apply").unwrap();
    assert!(
        !f.calls()
            .iter()
            .any(|c| c.contains("mkswap") || c.contains("swapon"))
    );
    assert!(reply["result"].as_str().unwrap().contains("left alone"));
    let zram = &reply["zram"][0];
    assert_eq!(zram["disksize_mb"], 512);
    assert_eq!(zram["data_mb"], 469);
    assert_eq!(zram["ram_mb"], 184);
    assert_eq!(zram["ratio"], 2.5);
    // Off: only a marker; nothing is swapped off (an unknown command would panic here).
    let f = zram_fixture();
    memory::dispatch(&f, "off").unwrap();
    assert!(system::exists(&f, memory::OFF));
    let reply = memory::dispatch(&f, "apply").unwrap();
    assert!(reply["result"].as_str().unwrap().contains("off"));
    assert!(!f.calls().iter().any(|c| c.contains("mkswap")));
    assert_eq!(reply["enabled"], false);
    // On again: applied at once.
    memory::dispatch(&f, "on").unwrap();
    assert!(!system::exists(&f, memory::OFF));
    assert!(f.calls().iter().any(|c| c.contains("swapon")));
    // Without a zram device nothing happens; non-root callers are refused.
    let f = Fixture::new();
    let reply = memory::dispatch(&f, "apply").unwrap();
    assert!(reply["result"].as_str().unwrap().contains("no zram0"));
    f.uid.set(501);
    assert!(memory::dispatch(&f, "on").is_err());
}

#[test]
fn memory_compression_sizes_and_algorithms() {
    assert_eq!(memory::size_bytes(1_748_000) / 1024 / 1024, 768);
    assert_eq!(memory::algorithm("[lzo] lzo-rle lz4 zstd"), Some("zstd"));
    assert_eq!(memory::algorithm("lzo [lz4]"), Some("lz4"));
    assert_eq!(memory::algorithm("deflate"), None);
}

#[test]
fn the_cold_boot_apply_also_sets_up_memory_compression() {
    let f = zram_fixture();
    f.put("/etc/starfish-release", b"Rockhopper release 10.3.2-6");
    home::dispatch(&f, "enable", Some(DIR), None).unwrap();
    assert!(
        f.calls()
            .iter()
            .any(|c| c.contains("/sbin/swapon -p 100 /dev/zram0"))
    );
}

const STADIA: &str = "fb:ff:bc:f7:9c:36";
const STADIA_CACHE: &str =
    "/mnt/lg/cmn_data/btsvc/fluoride-mtk/rec/bluetooth/gatt_cache_fbffbcf79c36";

#[test]
fn bluetooth_gamepads_are_ble_hid_gamepads_never_lgs_remote() {
    use crate::bluetooth::{Gamepad, gamepads, has_profile, valid_address};
    let entry = |name: &str, address: &str, class: u64, kind: &str, profiles: &[&str]| {
        json!({"classOfDevice": class, "blocked": false, "connectedProfiles": profiles,
               "paired": true, "name": name, "typeOfDevice": kind, "address": address})
    };
    // As measured on the TV, plus what must never count.
    let status = json!({"returnValue": true, "adapters": [{"address": "3c:f0:83:43:c0:71",
    "devices": [
        entry("StadiaQRQW-9c36", STADIA, 1288, "ble", &["gatt", "hid"]),
        entry("LGE MR24", "aa:bb:cc:dd:ee:ff", 1288, "ble", &["hid"]),
        entry("Pad without HID", "11:22:33:44:55:66", 1288, "ble", &["gatt"]),
        entry("Keyboard", "11:22:33:44:55:77", 1344, "ble", &["hid"]),
        entry("Classic pad", "11:22:33:44:55:88", 1288, "classic", &["hid"]),
        entry("Bad", "fb:ff:bc:f7:9c", 1288, "ble", &["hid"]),
    ]}]});
    assert_eq!(
        gamepads(&status),
        vec![Gamepad {
            address: STADIA.into(),
            name: "StadiaQRQW-9c36".into()
        }]
    );
    assert!(has_profile(&status, STADIA, "hid"));
    assert!(!has_profile(&status, "11:22:33:44:55:66", "hid"));
    assert!(valid_address(STADIA));
    assert!(!valid_address("fb:ff:bc:f7:9c:3g"));
    assert!(!valid_address("fb:ff:bc:f7:9c:36:00"));
}

#[test]
fn bluetooth_cache_file_follows_the_vendor_and_is_absent_without_a_tree() {
    use crate::bluetooth::{cache_mtime, cache_path};
    let f = Fixture::new();
    // No btsvc tree: the feature is inactive.
    assert_eq!(cache_path(&f, STADIA), None);
    assert_eq!(cache_mtime(&f, STADIA), None);
    f.put("/mnt/lg/cmn_data/btsvc/module.conf", b"vendor=mtk\n");
    f.put(STADIA_CACHE, b"cache");
    assert_eq!(cache_path(&f, STADIA), Some(PathBuf::from(STADIA_CACHE)));
    assert!(cache_mtime(&f, STADIA).is_some());
    // The other chip's tree, with or without module.conf.
    let g = Fixture::new();
    let rtk = "/mnt/lg/cmn_data/btsvc/fluoride-rtk/rec/bluetooth/gatt_cache_fbffbcf79c36";
    g.put(rtk, b"cache");
    assert_eq!(
        cache_path(&g, "FB:FF:BC:F7:9C:36"),
        Some(PathBuf::from(rtk))
    );
    assert_eq!(cache_path(&g, "../etc/passwd"), None);
}

#[test]
fn bluetooth_repair_follows_every_cache_rewrite_while_hid_stays_connected() {
    use crate::bluetooth::{Decision, MAX_REPAIRS, REPAIR_WINDOW, Watch};
    use std::time::Instant;
    let start = Instant::now();
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    let mut watch = Watch::default();
    let pad = |mtime: Option<u128>| vec![(STADIA.to_owned(), mtime)];
    let repair = vec![Decision::Repair(STADIA.to_owned())];
    // A new connection only takes a baseline (a plain connect does not rewrite the cache).
    assert!(watch.observe(&pad(Some(100)), at(0)).is_empty());
    assert!(watch.observe(&pad(Some(100)), at(1)).is_empty());
    assert_eq!(watch.watching(), vec![STADIA.to_owned()]);
    // The first press: the stack rewrites the cache after Service Changed.
    assert_eq!(watch.observe(&pad(Some(200)), at(14)), repair);
    assert!(watch.observe(&pad(Some(200)), at(15)).is_empty());
    // Idle on the same link, then Service Changed again (17 minutes later on the TV): repaired
    // again, with no connection event between.
    assert_eq!(watch.observe(&pad(Some(300)), at(1020)), repair);
    // A rewrite during or right after a repair (it dropped the link and the controller sent
    // Service Changed again) is repaired too: no repair is final.
    assert_eq!(watch.observe(&pad(Some(301)), at(1026)), repair);
    // An unreadable read never triggers, and keeps the baseline.
    assert!(watch.observe(&pad(None), at(1027)).is_empty());
    assert!(watch.observe(&pad(Some(301)), at(1028)).is_empty());
    // A stack that keeps rewriting is never fought in a loop: at most MAX_REPAIRS per window,
    // counted across reconnects.
    for index in 0..MAX_REPAIRS as u128 - 2 {
        assert_eq!(watch.observe(&pad(Some(400 + index)), at(1030)), repair);
    }
    let held = vec![Decision::Held(STADIA.to_owned())];
    assert_eq!(watch.observe(&pad(Some(500)), at(1031)), held);
    assert!(watch.observe(&[], at(1032)).is_empty());
    assert!(watch.observe(&pad(Some(500)), at(1033)).is_empty());
    assert_eq!(watch.observe(&pad(Some(501)), at(1034)), held);
    // Once the oldest repair is out of the window, repairs run again.
    let later = 1020 + REPAIR_WINDOW.as_secs() + 1;
    assert_eq!(watch.observe(&pad(Some(502)), at(later)), repair);
    // Switched off and on: a new baseline; a cache file that only appears is one too.
    let next = later + REPAIR_WINDOW.as_secs();
    assert!(watch.observe(&[], at(next)).is_empty());
    assert!(watch.watching().is_empty());
    assert!(watch.observe(&pad(None), at(next + 1)).is_empty());
    assert!(watch.observe(&pad(Some(600)), at(next + 2)).is_empty());
    assert_eq!(watch.observe(&pad(Some(700)), at(next + 3)), repair);
}

#[test]
fn bluetooth_repair_keeps_the_le_link_and_restarts_only_hid() {
    use crate::bluetooth::{DROP_SECONDS, RECONNECT_SECONDS, dispatch};
    let f = Fixture::new();
    let reply = dispatch(&f, "repair", Some(STADIA)).unwrap();
    assert_eq!(reply["outcome"], "repaired: HID connected again");
    assert_eq!(reply["repaired"], true);
    let bluetooth: Vec<String> = f
        .calls()
        .into_iter()
        .filter(|call| call.contains("bluetooth2/"))
        .filter(|call| !call.contains("getStatus"))
        .map(|call| {
            call.split_whitespace()
                .find(|part| part.starts_with("luna://"))
                .unwrap()
                .trim_start_matches("luna://com.webos.service.bluetooth2/")
                .to_owned()
        })
        .collect();
    // A second GATT client keeps the LE link up; gatt/disconnect never answered on the TV.
    assert_eq!(bluetooth, ["gatt/connect", "hid/disconnect", "hid/connect"]);
    assert!(
        !f.calls()
            .iter()
            .any(|call| call.contains("gatt/disconnect"))
    );
    assert_eq!(*f.bt_profiles.borrow(), ["gatt", "hid"]);
    // About 3 s between the disconnect and the connect, as measured.
    assert_eq!(f.pauses.get(), 3);
    // HID that never returns is reported, bounded by the waits.
    let g = Fixture::new();
    g.bt_reconnects.set(false);
    let reply = dispatch(&g, "repair", Some(STADIA)).unwrap();
    assert_eq!(reply["outcome"], "failed: HID did not come back");
    assert_eq!(reply["repaired"], false);
    assert!(g.pauses.get() as u32 <= DROP_SECONDS + RECONNECT_SECONDS + 3);
    // Status lists the gamepad with its cache time, never LG's remote.
    let h = Fixture::new();
    h.put(STADIA_CACHE, b"cache");
    let status = dispatch(&h, "status", None).unwrap();
    let pads = status["gamepads"].as_array().unwrap();
    assert_eq!(pads.len(), 1);
    assert_eq!(pads[0]["address"], STADIA);
    assert!(pads[0]["cache_mtime"].is_u64());
    // Bad input and non-root callers change nothing.
    assert!(dispatch(&f, "repair", Some("not-an-address")).is_err());
    assert!(dispatch(&f, "repair", None).is_err());
    assert!(dispatch(&f, "unpair", Some(STADIA)).is_err());
    let calls = f.calls().len();
    f.uid.set(501);
    assert!(dispatch(&f, "repair", Some(STADIA)).is_err());
    assert_eq!(f.calls().len(), calls);
}

#[test]
fn wifi_direct_listening_is_read_and_switched_through_the_wifi_service() {
    use crate::wifi::{dispatch, listen_state};
    let f = Fixture::new();
    assert_eq!(
        listen_state(&dispatch(&f, "state").unwrap()),
        Some("enabled")
    );
    assert_eq!(
        listen_state(&dispatch(&f, "disable").unwrap()),
        Some("disabled")
    );
    assert!(f.calls().iter().any(
        |call| call.contains("p2p/setstate") && call.contains(r#"{"listenState":"disabled"}"#)
    ));
    assert_eq!(
        listen_state(&dispatch(&f, "enable").unwrap()),
        Some("enabled")
    );
    assert!(dispatch(&f, "persistent-off").is_err());
    f.uid.set(501);
    let calls = f.calls().len();
    assert!(dispatch(&f, "disable").is_err());
    assert_eq!(f.calls().len(), calls);
}

#[test]
fn the_stadia_pad_bridge_translates_like_an_xbox_360_pad() {
    use crate::pad::*;
    // Sticks: 0..255 with rest 128 on -32768..32767 with rest 0.
    assert_eq!(stick(128), 0);
    assert_eq!(stick(0), -32768);
    assert_eq!(stick(255), 32767);
    assert_eq!(stick(1), -32766);
    assert_eq!(stick(254), 32508);
    // Left stick unchanged in place; right stick from ABS_Z/RZ to ABS_RX/RY.
    assert_eq!(translate(EV_ABS, ABS_X, 255), Some((EV_ABS, ABS_X, 32767)));
    assert_eq!(translate(EV_ABS, ABS_Y, 0), Some((EV_ABS, ABS_Y, -32768)));
    assert_eq!(translate(EV_ABS, ABS_Z, 128), Some((EV_ABS, ABS_RX, 0)));
    assert_eq!(
        translate(EV_ABS, ABS_RZ, 255),
        Some((EV_ABS, ABS_RY, 32767))
    );
    // Triggers: brake (left) and gas (right) on ABS_Z/RZ, 0..255 unchanged.
    assert_eq!(
        translate(EV_ABS, ABS_BRAKE, 200),
        Some((EV_ABS, ABS_Z, 200))
    );
    assert_eq!(translate(EV_ABS, ABS_GAS, 255), Some((EV_ABS, ABS_RZ, 255)));
    // D-pad hat unchanged.
    assert_eq!(
        translate(EV_ABS, ABS_HAT0X, -1),
        Some((EV_ABS, ABS_HAT0X, -1))
    );
    assert_eq!(
        translate(EV_ABS, ABS_HAT0Y, 1),
        Some((EV_ABS, ABS_HAT0Y, 1))
    );
    // The eleven buttons pass; BTN_TRIGGER_HAPPY and other events do not.
    for key in KEYS {
        assert_eq!(translate(EV_KEY, key, 1), Some((EV_KEY, key, 1)));
    }
    assert_eq!(translate(EV_KEY, 0x2c0, 1), None);
    assert_eq!(translate(EV_ABS, 0x28, 3), None);
    assert_eq!(translate(0x04, 4, 9), None);
    assert_eq!(translate(EV_SYN, 0, 0), Some((EV_SYN, 0, 0)));
    // At rest when the controller goes away: every button up, every axis centred, one sync.
    let rest = rest();
    assert_eq!(rest.len(), KEYS.len() + 8 + 1);
    assert!(rest.iter().all(|(_, _, value)| *value == 0));
    assert_eq!(rest.last(), Some(&(EV_SYN, 0, 0)));
    // Only the Stadia controller over Bluetooth is bridged.
    assert!(is_stadia("0005\n", "18d1\n", "9400\n"));
    assert!(!is_stadia("0003", "18d1", "9400"));
    assert!(!is_stadia("0005", "045e", "028e"));
    assert_eq!(PAD_ID, (0x03, 0x045e, 0x028e, 0x0114));
    assert_eq!(PAD_NAME, "Microsoft X-Box 360 pad");
}

#[test]
fn the_pad_bridge_starts_with_home_and_follows_the_setting() {
    use crate::pad::{OFF, UNIT, dispatch, start};
    let f = Fixture::new();
    let helper = Path::new("/var/lib/luma-home/luma-helper");
    assert!(start(&f, helper).unwrap().starts_with("started"));
    let calls = f.calls();
    let run = calls
        .iter()
        .find(|call| call.starts_with("systemd-run"))
        .unwrap();
    assert_eq!(
        run,
        &format!(
            "systemd-run --unit={UNIT} --collect --property=ExecStopPost=/var/lib/luma-home/luma-helper pad-bridge show /var/lib/luma-home/luma-helper pad-bridge run"
        )
    );
    // A running bridge is replaced, never doubled.
    assert!(
        calls
            .iter()
            .any(|call| call == &format!("systemctl stop {UNIT}"))
    );
    // Off: stopped, and not started again (cold boot) until switched on.
    dispatch(&f, "off", helper).unwrap();
    assert!(system::exists(&f, OFF));
    let before = f.calls().len();
    assert!(start(&f, helper).unwrap().starts_with("off"));
    assert!(
        !f.calls()[before..]
            .iter()
            .any(|call| call.starts_with("systemd-run"))
    );
    dispatch(&f, "on", helper).unwrap();
    assert!(!system::exists(&f, OFF));
    assert!(f.calls().last().unwrap().starts_with("systemd-run"));
    // Status without a running bridge.
    assert_eq!(dispatch(&f, "status", helper).unwrap()["running"], false);
    assert!(dispatch(&f, "fly", helper).is_err());
    f.uid.set(501);
    assert!(dispatch(&f, "on", helper).is_err());
}

#[test]
fn the_real_stadia_controller_is_hidden_from_apps_while_the_bridge_runs() {
    use crate::pad::{HIDE_RULE, HIDE_RULE_TEXT, dispatch, start};
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("run")).unwrap();
    // The real controller (event9, js6), the virtual pad (event10, js7) and another device.
    for (name, ids) in [
        ("event9", ("0005", "18d1", "9400")),
        ("js6", ("0005", "18d1", "9400")),
        ("event10", ("0003", "045e", "028e")),
        ("js7", ("0003", "045e", "028e")),
        ("event3", ("0005", "04e8", "0001")),
    ] {
        for (field, value) in [("bustype", ids.0), ("vendor", ids.1), ("product", ids.2)] {
            f.put(
                &format!("/sys/class/input/{name}/device/id/{field}"),
                format!("{value}\n").as_bytes(),
            );
        }
    }
    let helper = Path::new("/var/lib/luma-home/luma-helper");
    let result = start(&f, helper).unwrap();
    assert!(
        result.contains("controller hidden from apps (event9, js6)"),
        "{result}"
    );
    // The rule as applied by hand on the TV, written to /run (not persistent) at every start.
    assert_eq!(
        String::from_utf8(system::read(&f, HIDE_RULE, 4096).unwrap()).unwrap(),
        HIDE_RULE_TEXT
    );
    assert!(HIDE_RULE_TEXT.contains(r#"ATTRS{id/vendor}=="18d1", ATTRS{id/product}=="9400""#));
    assert!(HIDE_RULE_TEXT.contains(r#"ENV{ID_INPUT_JOYSTICK}="""#));
    assert!(HIDE_RULE_TEXT.contains(r#"MODE="0600""#));
    let calls = f.calls();
    let reload = calls
        .iter()
        .position(|call| call == "udevadm control --reload")
        .unwrap();
    let triggers: Vec<&String> = calls[reload..]
        .iter()
        .filter(|call| call.starts_with("udevadm trigger"))
        .collect();
    assert_eq!(
        triggers,
        [
            "udevadm trigger --action=change /sys/class/input/event9",
            "udevadm trigger --action=change /sys/class/input/js6"
        ]
    );
    // Off: the rule goes and the controller is re-evaluated, so apps get it back.
    dispatch(&f, "off", helper).unwrap();
    assert!(!system::exists(&f, HIDE_RULE));
    assert!(f.calls().last().unwrap().ends_with("/sys/class/input/js6"));
    // The unit's ExecStopPost gives it back however the bridge ends.
    dispatch(&f, "on", helper).unwrap();
    assert!(system::exists(&f, HIDE_RULE));
    assert_eq!(
        dispatch(&f, "show", helper).unwrap()["shown"],
        json!(["event9", "js6"])
    );
    assert!(!system::exists(&f, HIDE_RULE));
    // A systemd without ExecStopPost for transient units: started anyway, and said so.
    let g = Fixture::new();
    fs::create_dir_all(g.root.join("run")).unwrap();
    g.refuse_stop_post.set(true);
    let result = start(&g, helper).unwrap();
    assert!(result.contains("ExecStopPost refused"));
    let plain = format!(
        "systemd-run --unit=luma-pad-bridge --collect {} pad-bridge run",
        helper.display()
    );
    assert!(g.calls().contains(&plain));
}

#[test]
fn rumble_reports_follow_the_stadia_layout() {
    use crate::pad::rumble_report;
    // Report id 5, strong then weak, little-endian: the browser's writes on the TV, such as
    // 006e0000 (strong 0x6e00) and 00000022 (weak 0x2200), fit this layout.
    assert_eq!(rumble_report(0x6e00, 0), [0x05, 0x00, 0x6e, 0x00, 0x00]);
    assert_eq!(rumble_report(0, 0x2200), [0x05, 0x00, 0x00, 0x00, 0x22]);
    assert_eq!(
        rumble_report(0xffff, 0xffff),
        [0x05, 0xff, 0xff, 0xff, 0xff]
    );
    assert_eq!(rumble_report(0, 0), [0x05, 0, 0, 0, 0]);
}

#[test]
fn rumble_effects_are_uploaded_played_timed_and_stopped() {
    use crate::pad::{FF_GAIN, FF_RUMBLE, Rumble, rumble_report};
    use std::time::Instant;
    let start = Instant::now();
    let ms = |value: u64| start + Duration::from_millis(value);
    let mut rumble = Rumble::default();
    // Only rumble effects are accepted.
    assert!(!rumble.upload(0, 0x51, 100, 100, 0));
    assert!(rumble.upload(0, FF_RUMBLE, 0x8000, 0x2000, 500));
    assert!(rumble.upload(1, FF_RUMBLE, 0x1000, 0xc000, 0));
    assert_eq!(rumble.uploaded, 2);
    // Play effect 0: its magnitudes go out, and it ends by itself after its replay length.
    assert_eq!(
        rumble.event(0, 1, ms(0)),
        Some(rumble_report(0x8000, 0x2000))
    );
    assert_eq!(rumble.played, 1);
    assert_eq!(rumble.next_end(), Some(ms(500)));
    assert_eq!(rumble.tick(ms(499)), None);
    assert_eq!(rumble.tick(ms(500)), Some(rumble_report(0, 0)));
    // Two effects at once play their strongest magnitudes; stopping one leaves the other.
    rumble.event(0, 1, ms(1000));
    assert_eq!(
        rumble.event(1, 1, ms(1000)),
        Some(rumble_report(0x8000, 0xc000))
    );
    assert_eq!(
        rumble.event(0, 0, ms(1100)),
        Some(rumble_report(0x1000, 0xc000))
    );
    // No replay length: plays until stopped.
    assert_eq!(rumble.tick(ms(60_000)), None);
    // The gain scales what plays, at once.
    assert_eq!(
        rumble.event(FF_GAIN, 0x8000, ms(60_000)),
        Some(rumble_report(0x0800, 0x6000))
    );
    // Erasing a playing effect stops it.
    assert_eq!(rumble.erase(1), Some(rumble_report(0, 0)));
    assert_eq!(rumble.event(1, 1, ms(60_001)), None);
    // A changed upload in place takes effect at the next play.
    rumble.event(FF_GAIN, 0xffff, ms(60_002));
    assert!(rumble.upload(0, FF_RUMBLE, 0x4000, 0, 0));
    assert_eq!(
        rumble.event(0, 1, ms(60_003)),
        Some(rumble_report(0x4000, 0))
    );
    // The controller reconnects: what plays is sent again; it goes away or the bridge ends:
    // zeros, once.
    assert_eq!(rumble.resend(), rumble_report(0x4000, 0));
    assert_eq!(rumble.stop_all(), Some(rumble_report(0, 0)));
    assert_eq!(rumble.stop_all(), None);
    // Nothing is sent when nothing changes, and unknown effects never play.
    assert_eq!(rumble.event(7, 1, ms(60_004)), None);
    assert_eq!(rumble.event(7, 0, ms(60_005)), None);
}
