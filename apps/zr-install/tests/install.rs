//! End-to-end installer tests: install into a temporary prefix, check the
//! files, uninstall, and confirm that a file that existed before is restored.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "zr-install-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("from")).unwrap();
        std::fs::create_dir_all(root.join("prefix/bin")).unwrap();
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        Sandbox { root }
    }

    fn from(&self) -> PathBuf {
        self.root.join("from")
    }

    fn prefix(&self) -> PathBuf {
        self.root.join("prefix")
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn config(&self) -> PathBuf {
        self.root.join("config")
    }

    fn fake_binary(&self, name: &str, contents: &str) {
        let path = self.from().join(name);
        std::fs::write(&path, contents).unwrap();
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&path, permissions).unwrap();
    }

    fn all_fake_binaries(&self) {
        for name in [
            "zr-panel",
            "zr-launcher",
            "zr-explorer",
            "zr-taskmgr",
            "zr-du",
            "zr-clean",
        ] {
            self.fake_binary(name, &format!("fake {name}"));
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_zr-install"))
            .args(args)
            .arg("--prefix")
            .arg(self.prefix())
            .arg("--from")
            .arg(self.from())
            .arg("--data-dir")
            .arg(self.data())
            .arg("--no-hooks")
            .env("XDG_CONFIG_HOME", self.config())
            .env("XDG_DATA_HOME", self.data())
            .output()
            .expect("cannot run zr-install")
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "zr-install {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).to_string()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn install_writes_binaries_desktop_files_and_a_unit() {
    let sandbox = Sandbox::new("install");
    sandbox.all_fake_binaries();
    sandbox.ok(&["install"]);

    let panel = sandbox.prefix().join("bin/zr-panel");
    assert_eq!(read(&panel), "fake zr-panel");
    let mode = std::fs::metadata(&panel).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755, "installed binaries must be executable");

    let desktop = sandbox
        .prefix()
        .join("share/applications/zr-explorer.desktop");
    assert!(read(&desktop).contains("Exec=zr-explorer %U"));

    let unit = sandbox
        .config()
        .join("zorinrust/systemd/user/zr-panel.service");
    let unit_text = read(&unit);
    assert!(unit_text.contains("ExecStart="));
    assert!(unit_text.contains("zr-panel"));
    assert!(unit_text.contains("WantedBy=graphical-session.target"));

    assert!(sandbox.data().join("journal/zorinrust.json").exists());
}

#[test]
fn uninstall_removes_everything_it_created() {
    let sandbox = Sandbox::new("uninstall");
    sandbox.all_fake_binaries();
    sandbox.ok(&["install"]);
    let output = sandbox.ok(&["uninstall"]);

    assert!(output.contains("removed"), "unexpected output: {output}");
    assert!(!sandbox.prefix().join("bin/zr-panel").exists());
    assert!(!sandbox
        .prefix()
        .join("share/applications/zr-explorer.desktop")
        .exists());
    assert!(!sandbox
        .data()
        .join("zorinrust/journal/zorinrust.json")
        .exists());
}

#[test]
fn a_file_that_existed_before_is_put_back() {
    let sandbox = Sandbox::new("restore");
    sandbox.all_fake_binaries();
    let panel = sandbox.prefix().join("bin/zr-panel");
    std::fs::write(&panel, "the old build").unwrap();

    sandbox.ok(&["install"]);
    assert_eq!(read(&panel), "fake zr-panel");

    sandbox.ok(&["uninstall"]);
    assert_eq!(read(&panel), "the old build");
}

#[test]
fn dry_run_touches_nothing() {
    let sandbox = Sandbox::new("dry-run");
    sandbox.all_fake_binaries();
    let output = sandbox.ok(&["install", "--dry-run"]);
    assert!(output.contains("would install"));
    assert!(!sandbox.prefix().join("bin/zr-panel").exists());
    assert!(!sandbox.data().join("journal").exists());
}

#[test]
fn only_installs_the_named_components() {
    let sandbox = Sandbox::new("only");
    sandbox.all_fake_binaries();
    sandbox.ok(&["install", "--only", "taskmgr,du"]);
    assert!(sandbox.prefix().join("bin/zr-taskmgr").exists());
    assert!(sandbox.prefix().join("bin/zr-du").exists());
    assert!(!sandbox.prefix().join("bin/zr-panel").exists());
}

#[test]
fn a_missing_binary_skips_its_component_without_failing_the_rest() {
    let sandbox = Sandbox::new("missing");
    sandbox.fake_binary("zr-panel", "fake zr-panel");
    let output = sandbox.run(&["install"]);
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("zr-explorer"), "stderr: {stderr}");
    assert!(sandbox.prefix().join("bin/zr-panel").exists());
    assert!(!sandbox.prefix().join("bin/zr-explorer").exists());
}

#[test]
fn status_reports_what_is_installed() {
    let sandbox = Sandbox::new("status");
    sandbox.all_fake_binaries();
    assert!(sandbox.ok(&["status"]).contains("not installed"));
    sandbox.ok(&["install"]);
    let status = sandbox.ok(&["status"]);
    assert!(status.contains("installed"));
    assert!(status.contains("panel"));
}

#[test]
fn uninstalling_without_an_install_is_harmless() {
    let sandbox = Sandbox::new("nothing");
    let output = sandbox.ok(&["uninstall"]);
    assert!(output.contains("nothing is installed"));
}

#[test]
fn list_shows_every_component() {
    let sandbox = Sandbox::new("list");
    let output = sandbox.ok(&["list"]);
    for id in ["panel", "launcher", "explorer", "taskmgr", "du", "clean"] {
        assert!(output.contains(id), "list misses {id}: {output}");
    }
}
