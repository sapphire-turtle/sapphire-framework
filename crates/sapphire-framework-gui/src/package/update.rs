//! `update` on the command line inside a package: through the package's updater.

use std::time::Duration;

use corundum_framework_package::{After, Updater};
use corundum_framework_update::{PackageState, PackageStatus};

/// `update` through `updater`, for the app `name` whose command is `command`: look (and
/// download what is found), wait up to `timeout`, then report on `out`; without
/// `check_only`, apply what is ready. The exit code.
pub(super) fn package_update(
    name: &str,
    command: &str,
    updater: &Updater,
    check_only: bool,
    out: &mut dyn std::io::Write,
    timeout: Duration,
) -> i32 {
    // What is downloaded already needs no look.
    let status = if matches!(updater.status().state, PackageState::Ready { .. }) {
        updater.status()
    } else {
        // Wait for *this* check's answer, not for any settled state: a `Failed` an
        // earlier check left already looks settled, so polling would report that older
        // failure instead of the answer just produced (#405).
        updater.wait_for_check(timeout)
    };
    report(name, command, updater, status, check_only, out)
}

/// What `update` says and does for `status`, the updater's answer: the exit code.
fn report(
    name: &str,
    command: &str,
    updater: &Updater,
    status: PackageStatus,
    check_only: bool,
    out: &mut dyn std::io::Write,
) -> i32 {
    let current = status.current.map_or_else(String::new, |v| format!(" {v}"));
    let said = match status.state {
        PackageState::UpToDate => writeln!(out, "{name}{current} is the newest"),
        PackageState::Ready { version } if check_only => writeln!(
            out,
            "{name} {version} is ready; run `{command} update` to install it"
        ),
        PackageState::Ready { version } => {
            let _ = writeln!(out, "installing {name} {version}");
            return match updater.apply(after_update()) {
                Ok(()) => 0,
                Err(err) => {
                    let _ = writeln!(out, "could not install the update: {err}");
                    1
                }
            };
        }
        PackageState::Failed { reason } => {
            let _ = writeln!(out, "could not look for an update: {reason}");
            return 1;
        }
        PackageState::Idle | PackageState::Checking | PackageState::Downloading { .. } => {
            let _ = writeln!(out, "the update did not finish in time");
            return 1;
        }
    };
    if said.is_err() {
        return 1;
    }
    0
}

/// After `update` applies: the new version starts once with `--version`, so its package
/// start starts the services the update stopped (`serve` skips the package start), and exits.
fn after_update() -> After {
    After::RestartWith(vec!["--version".into()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: PackageState, check_only: bool) -> (i32, String) {
        let updater = Updater::for_tests(state);
        let mut out = Vec::new();
        let code = package_update(
            "Sapphire Example",
            "sapphire-example",
            &updater,
            check_only,
            &mut out,
            Duration::from_secs(1),
        );
        (code, String::from_utf8(out).unwrap())
    }

    #[test]
    fn up_to_date_says_so() {
        let (code, out) = run(PackageState::UpToDate, true);
        assert_eq!(code, 0);
        assert!(out.contains("Sapphire Example"), "{out}");
        assert!(out.contains("newest"), "{out}");
    }

    #[test]
    fn ready_with_check_reports_the_version_and_the_command() {
        let ready = PackageState::Ready {
            version: "9.9.9".parse().unwrap(),
        };
        let (code, out) = run(ready, true);
        assert_eq!(code, 0);
        assert!(out.contains("9.9.9"), "{out}");
        assert!(out.contains("`sapphire-example update`"), "{out}");
    }

    #[test]
    fn ready_without_check_applies() {
        let ready = PackageState::Ready {
            version: "9.9.9".parse().unwrap(),
        };
        assert_eq!(run(ready, false).0, 0);
    }

    // On `report` itself: through `package_update` the inert updater's check may answer
    // before the state is read, and it answers up to date (#405).
    #[test]
    fn failed_is_an_error() {
        let updater = Updater::for_tests(PackageState::Idle);
        let status = corundum_framework_update::PackageStatus {
            current: None,
            state: PackageState::Failed {
                reason: "no network".into(),
            },
        };
        let mut out = Vec::new();
        let code = report(
            "Sapphire Example",
            "sapphire-example",
            &updater,
            status,
            true,
            &mut out,
        );
        let out = String::from_utf8(out).unwrap();
        assert_eq!(code, 1);
        assert!(out.contains("no network"), "{out}");
    }

    // The other half of #405: `package_update` waits for the check it asked for and
    // reports *that* answer. A fixture updater answers with the state it was seeded with,
    // so seeding `Failed` and `UpToDate` covers both directions of the race the old poll
    // lost: an earlier `Failed` no longer hides this check's answer, and this check's
    // answer is not mistaken for an earlier state.
    #[test]
    fn the_checks_answer_is_what_gets_reported() {
        for (state, want, code) in [
            (
                PackageState::Failed {
                    reason: "no network".into(),
                },
                "no network",
                1,
            ),
            (PackageState::UpToDate, "newest", 0),
        ] {
            let updater = Updater::for_tests(state);
            let mut out = Vec::new();
            let got = package_update(
                "Sapphire Example",
                "sapphire-example",
                &updater,
                true,
                &mut out,
                Duration::from_secs(5),
            );
            let out = String::from_utf8(out).unwrap();
            assert_eq!(got, code, "{out}");
            assert!(out.contains(want), "{out}");
        }
    }

    // The new version starts once, quietly, so its package start restarts the services the
    // update stopped.
    #[test]
    fn update_restarts_for_the_services() {
        let After::RestartWith(args) = after_update() else {
            panic!("an update from the command line must start the new version");
        };
        assert_eq!(args, ["--version"]);
    }
}
