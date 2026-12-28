//! The `postgresql` component (CFA4-DATA-PG-001 §2.1, §2.8 PG-V3; owner decision 2026-12-28):
//! the server the task queue and the AI features need.
//!
//! - No PostgreSQL on the machine: the plan installs the distributed version (the major version
//!   Ubuntu's `postgresql` package depends on) and its `postgresql-<N>-pgvector`, then runs
//!   `cfa4-db-setup` for the user.
//! - A PostgreSQL of major version 18 or newer is there: nothing is installed. When the user has no
//!   `~/.config/cfa4/db.toml` yet, the plan only runs `cfa4-db-setup`.
//! - Only older than 18 (`DB_SERVER_TOO_OLD`): the helper touches nothing, not even to upgrade.
//!
//! The helper never removes or upgrades a database server (data safety, D-18c), so the component has
//! no undo verb. The install runs only with the user's approval of this exact plan (ADR-0018).

use std::path::Path;

use crate::components::{Action, Check, Ctx, Plan, State};
use crate::sys;

pub const POSTGRESQL: &str = "postgresql";
/// The lowest PostgreSQL major version CFA4 uses.
pub const MIN_MAJOR: u32 = 18;
/// Most major-version directories looked at.
const MAX_MAJORS: usize = 32;
/// The cluster-setup program the `.deb` installs next to the helper.
pub const DB_SETUP: &str = "/usr/libexec/cfa4/cfa4-db-setup";

fn s(x: &str) -> String {
    x.to_string()
}

/// The major versions with a server on this machine (`/usr/lib/postgresql/<N>/bin/initdb`), ascending.
pub fn installed_majors(root: &Path) -> Vec<u32> {
    let Ok(rd) = std::fs::read_dir(sys::under(root, "/usr/lib/postgresql")) else { return Vec::new() };
    let mut majors: Vec<u32> = rd
        .flatten()
        .take(MAX_MAJORS)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|n| n.parse::<u32>().ok())
        .filter(|n| sys::under(root, &format!("/usr/lib/postgresql/{n}/bin/initdb")).is_file())
        .collect();
    majors.sort_unstable();
    majors
}

/// The highest installed major version that is 18 or newer.
pub fn usable_major(majors: &[u32]) -> Option<u32> {
    majors.iter().copied().filter(|m| *m >= MIN_MAJOR).max()
}

pub fn pgvector_package(major: u32) -> String {
    format!("postgresql-{major}-pgvector")
}

/// The packages the helper may install for this component: `postgresql` and `postgresql-<N>-pgvector`
/// with N a major version of 18 or newer.
pub fn package_allowed(package: &str) -> bool {
    if package == POSTGRESQL {
        return true;
    }
    package
        .strip_prefix("postgresql-")
        .and_then(|r| r.strip_suffix("-pgvector"))
        .is_some_and(|n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u32>().is_ok_and(|n| n >= MIN_MAJOR))
}

/// The major version in the output of `apt-cache depends postgresql` (the metapackage depends on
/// `postgresql-<N>`); the highest one when it names several.
pub fn parse_distributed_major(depends: &str) -> Option<u32> {
    depends
        .lines()
        .filter_map(|l| l.trim_start_matches([' ', '|']).strip_prefix("Depends:"))
        .filter_map(|v| v.trim().strip_prefix("postgresql-"))
        .filter(|n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|n| n.parse::<u32>().ok())
        .max()
}

/// The major version of the distributed `postgresql` package, asked from apt (no root needed). Only
/// the real system has an apt: a fake root cannot answer.
pub fn distributed_major(root: &Path) -> Result<u32, String> {
    if !crate::real_root(root) {
        return Err(s("the distributed PostgreSQL version is asked from apt on the real system only"));
    }
    let out = std::process::Command::new("/usr/bin/apt-cache")
        .args(["depends", "--no-recommends", "--no-suggests", "--no-conflicts", "--no-breaks", "--no-replaces", "--no-enhances", POSTGRESQL])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("apt-cache: {e}"))?;
    if !out.status.success() {
        return Err(s("apt-cache cannot tell the version of the distributed postgresql package (run apt update?)"));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    parse_distributed_major(&text).ok_or_else(|| s("the distributed postgresql package names no postgresql-<N> server"))
}

/// `<home>/.config/cfa4/db.toml` of the user, where `cfa4-db-setup` records the cluster (D-2).
fn db_toml(ctx: &Ctx<'_>) -> Option<String> {
    sys::home_dir(ctx.root, &ctx.user.name).map(|h| format!("{}/.config/cfa4/db.toml", h.trim_end_matches('/')))
}

fn set_up(ctx: &Ctx<'_>) -> bool {
    db_toml(ctx).is_some_and(|p| sys::under(ctx.root, &p).is_file())
}

fn list(majors: &[u32]) -> String {
    majors.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

pub fn check(ctx: &Ctx<'_>) -> Check {
    let majors = installed_majors(ctx.root);
    let mut check = Check { component: s(POSTGRESQL), state: State::Ok, details: Vec::new(), guidance: Vec::new(), can_apply: true };
    match usable_major(&majors) {
        Some(n) => {
            check.details.push(format!("PostgreSQL {n} is installed (major versions here: {}).", list(&majors)));
            if set_up(ctx) {
                check.details.push(format!("The CFA4 cluster is set up for {}.", ctx.user.name));
            } else {
                check.state = State::Missing;
                check.details.push(format!("The CFA4 cluster is not set up for {} yet (no db.toml).", ctx.user.name));
            }
        }
        None if !majors.is_empty() => {
            check.state = State::Missing;
            check.can_apply = false;
            check.details.push(format!("PostgreSQL {} is installed; CFA4 needs {MIN_MAJOR} or newer (DB_SERVER_TOO_OLD).", list(&majors)));
            check.guidance.push(format!(
                "CFA4 does not change or upgrade it. Install PostgreSQL {MIN_MAJOR} or newer yourself; until then the task queue and the AI features stay off and editing is not affected."
            ));
        }
        None => {
            check.state = State::Missing;
            check.details.push(s("PostgreSQL is not installed (the task queue and the AI features need it)."));
        }
    }
    check
}

/// The plan with the distributed major version given (tests give it; [`plan`] asks apt).
pub fn plan_with(ctx: &Ctx<'_>, plan: &mut Plan, distributed: impl FnOnce() -> Result<u32, String>) -> Result<(), String> {
    if ctx.user.name == "root" || ctx.user.name == "postgres" {
        return Err(s("the cluster is set up for your own user: start the change from CFA4, not as root"));
    }
    let majors = installed_majors(ctx.root);
    if usable_major(&majors).is_none() {
        if !majors.is_empty() {
            return Err(format!(
                "PostgreSQL {} is installed and older than {MIN_MAJOR}: the helper installs nothing next to it and never upgrades it",
                list(&majors)
            ));
        }
        let n = distributed()?;
        if n < MIN_MAJOR {
            return Err(format!("the distributed PostgreSQL is {n}, CFA4 needs {MIN_MAJOR} or newer: nothing to install"));
        }
        let pgvector = pgvector_package(n);
        plan.actions.push(Action {
            describe: format!("Install PostgreSQL {n} ({POSTGRESQL}) and {pgvector} from Ubuntu's archive"),
            argv: vec![s("apt-get"), s("install"), s("-y"), s("--no-install-recommends"), s(POSTGRESQL), pgvector],
            undo: None,
        });
        plan.notes.push(s("The packages are Ubuntu's own (CFA4 does not ship PostgreSQL). Ubuntu's package also creates its own default cluster `main`; CFA4 uses a separate cluster `cfa4` and never touches `main`."));
    }
    if !set_up(ctx) {
        plan.actions.push(Action {
            describe: format!("Set up the CFA4 PostgreSQL cluster for user {} (cfa4-db-setup)", ctx.user.name),
            argv: vec![s("cfa4-db-setup"), s("--os-user"), ctx.user.name.clone()],
            undo: None,
        });
    }
    if !plan.actions.is_empty() {
        plan.notes.push(s("This change has no undo verb: CFA4 never removes or upgrades a database server, so your data stays yours to manage."));
    }
    Ok(())
}

pub fn plan(ctx: &Ctx<'_>, plan: &mut Plan) -> Result<(), String> {
    plan_with(ctx, plan, || distributed_major(ctx.root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distributed_major_comes_from_the_metapackage_dependency() {
        let out = "postgresql\n  Depends: postgresql-18\n  Depends: postgresql-common\n |Depends: postgresql-client-18\n";
        assert_eq!(parse_distributed_major(out), Some(18));
        assert_eq!(parse_distributed_major("postgresql\n  Depends: postgresql-19\n"), Some(19));
        assert_eq!(parse_distributed_major("postgresql\n  Depends: postgresql-common\n"), None);
        assert_eq!(parse_distributed_major(""), None);
        assert_eq!(parse_distributed_major("  Depends: postgresql-1234567\n"), None);
    }

    #[test]
    fn only_the_server_and_a_new_enough_pgvector_package_may_be_installed() {
        assert!(package_allowed("postgresql"));
        assert!(package_allowed("postgresql-18-pgvector"));
        assert!(package_allowed("postgresql-19-pgvector"));
        assert!(package_allowed("postgresql-100-pgvector"));
        assert!(!package_allowed("postgresql-17-pgvector"));
        assert!(!package_allowed("postgresql-18"));
        assert!(!package_allowed("postgresql--pgvector"));
        assert!(!package_allowed("postgresql-1x-pgvector"));
        assert!(!package_allowed("postgresql-18-pgvector;id"));
        assert!(!package_allowed("postgresql-common"));
    }
}
