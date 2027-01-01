#![cfg(not(miri))]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use proptest::prelude::*;
use tempfile::tempdir;

fn project(path: &Path, config: &str) {
    fs::create_dir_all(path).unwrap();
    fs::write(path.join("dev.yml"), config).unwrap();
}

fn check(path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dev"))
        .current_dir(path)
        .arg("check")
        .output()
        .unwrap()
}

fn assert_rejected(path: &Path, reason: &str) {
    let output = check(path);
    let error = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(error.contains(reason), "{error}");
    assert!(output.stdout.is_empty(), "{output:?}");
}

#[test]
fn rejects_a_sibling_of_the_root_even_with_a_common_prefix() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("app");
    project(&root, "subprojects: [../app-extra]");
    project(
        &tmp.path().join("app-extra"),
        "commands:\n  check: echo outside",
    );
    assert_rejected(&root, "outside");
}

#[test]
fn rejects_direct_and_indirect_cycles() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    project(root, "subprojects: ['.']");
    assert_rejected(root, "cycle");

    project(root, "subprojects: [a]");
    project(&root.join("a"), "subprojects: [../b]");
    project(&root.join("b"), "subprojects: [../a]");
    assert_rejected(root, "cycle");
}

#[test]
fn allows_two_branches_to_visit_the_same_project() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    project(root, "subprojects: [a, b]");
    project(&root.join("a"), "subprojects: [../shared]");
    project(&root.join("b"), "subprojects: [../shared]");
    project(&root.join("shared"), "commands:\n  check: echo shared");
    let output = check(root);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"shared\nshared\n");
}

#[cfg(unix)]
#[test]
fn resolves_symlinks_before_checking_the_project_path() {
    use std::os::unix::fs::symlink;

    let tmp = tempdir().unwrap();
    let root = tmp.path().join("app");
    let other = tmp.path().join("other");
    project(&root, "subprojects: [link]");
    project(&other, "commands:\n  check: echo outside");
    symlink(&other, root.join("link")).unwrap();
    assert_rejected(&root, "outside");
    fs::remove_file(root.join("link")).unwrap();
    symlink(&root, root.join("link")).unwrap();
    assert_rejected(&root, "cycle");

    project(&root, "subprojects: [child]");
    fs::create_dir(root.join("child")).unwrap();
    symlink(other.join("dev.yml"), root.join("child/dev.yml")).unwrap();
    assert_rejected(&root, "outside");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn rejects_aliases_of_the_current_directory(
        parts in prop::collection::vec(prop_oneof![Just("."), Just("child/..")], 1..6)
    ) {
        let tmp = tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir(root.join("child")).unwrap();
        project(root, &format!("subprojects: ['{}']", parts.join("/")));
        assert_rejected(root, "cycle");
    }
}
