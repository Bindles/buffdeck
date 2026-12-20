use super::install::{InstallPlan, find_npm_in_path, install_plan};
use std::path::PathBuf;

#[test]
fn install_plan_uses_npm_on_windows_and_tarball_elsewhere() {
    assert_eq!(install_plan(false, None), InstallPlan::UnixTarball);
    assert_eq!(
        install_plan(false, Some(PathBuf::from("C:/npm/npm.cmd"))),
        InstallPlan::UnixTarball
    );
    assert_eq!(install_plan(true, None), InstallPlan::WindowsNpmMissing);
    let npm = PathBuf::from(r"C:\Program Files\nodejs\npm.cmd");
    assert_eq!(
        install_plan(true, Some(npm.clone())),
        InstallPlan::WindowsNpm { npm }
    );
}

#[test]
fn find_npm_in_path_prefers_cmd_then_exe() {
    let base = std::env::temp_dir().join(format!("bd_npm_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let d1 = base.join("empty");
    let d2 = base.join("npm");
    std::fs::create_dir_all(&d1).unwrap();
    std::fs::create_dir_all(&d2).unwrap();
    std::fs::write(d2.join("npm.exe"), "").unwrap();
    let dirs = vec![d1.clone(), d2.clone()];
    assert_eq!(
        find_npm_in_path(&dirs, |p| p.is_file()),
        Some(d2.join("npm.exe"))
    );
    std::fs::write(d2.join("npm.cmd"), "").unwrap();
    assert_eq!(
        find_npm_in_path(&dirs, |p| p.is_file()),
        Some(d2.join("npm.cmd"))
    );
    assert_eq!(find_npm_in_path(&[d1], |p| p.is_file()), None);
    let _ = std::fs::remove_dir_all(&base);
}
