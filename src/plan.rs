//! Pure planning logic: given what pacman reports, decide what to do.
//! No I/O here, so every rule is unit-tested.

use crate::state::State;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, PartialEq)]
pub struct ApplyPlan {
    /// Satisfied already (installed, or provided by an installed package).
    pub satisfied: Vec<String>,
    /// Missing and found in the sync databases: pacman will install these.
    pub install: Vec<String>,
    /// Missing and not in any sync database. Apply refuses while any exist.
    pub unknown: Vec<String>,
}

/// `wanted`: the manifest's packages. `unsatisfied`: what `pacman -T` said is
/// missing. `available`: sync-database package names.
pub fn apply_plan(
    wanted: &[String],
    unsatisfied: &[String],
    available: &HashSet<String>,
) -> ApplyPlan {
    let missing: HashSet<&String> = unsatisfied.iter().collect();
    let mut plan = ApplyPlan::default();
    for p in wanted {
        if !missing.contains(p) {
            plan.satisfied.push(p.clone());
        } else if available.contains(p) {
            plan.install.push(p.clone());
        } else {
            plan.unknown.push(p.clone());
        }
    }
    plan
}

#[derive(Debug, Default, PartialEq)]
pub struct RemovePlan {
    /// Kiln installed these for this profile and nothing else claims them.
    pub remove: Vec<String>,
    /// Kiln-managed, but another active profile still wants them.
    pub shared: Vec<String>,
    /// Kiln-managed, but already gone from the system.
    pub gone: Vec<String>,
}

/// Split removal candidates into those pacman can remove and those a package
/// that stays installed still requires. `required_by` maps each candidate to
/// what `pacman -Qi` lists under "Required By". Repeats until stable: keeping
/// one package can make the packages it requires stay too.
///
/// Example: `gdb` is in a profile, but `debugedit` (pulled in by
/// `base-devel`) requires it. `pacman -R base-devel gdb` would refuse the
/// whole transaction; this keeps `gdb` and removes the rest.
pub fn still_required(
    remove: &[String],
    required_by: &HashMap<String, Vec<String>>,
) -> (Vec<String>, Vec<(String, Vec<String>)>) {
    let mut going: HashSet<&String> = remove.iter().collect();
    let mut kept = Vec::new();
    loop {
        let before = kept.len();
        for pkg in remove {
            if !going.contains(pkg) {
                continue;
            }
            let staying: Vec<String> = required_by
                .get(pkg)
                .into_iter()
                .flatten()
                .filter(|r| !going.contains(r))
                .cloned()
                .collect();
            if !staying.is_empty() {
                going.remove(pkg);
                kept.push((pkg.clone(), staying));
            }
        }
        if kept.len() == before {
            break;
        }
    }
    let going = remove
        .iter()
        .filter(|p| going.contains(p))
        .cloned()
        .collect();
    (going, kept)
}

/// Which `candidates` (packages Kiln recorded for `profile`) may be uninstalled:
/// all of them for `kiln remove --purge`, the ones dropped from the manifest
/// for `kiln apply --purge`.
///
/// Only packages Kiln recorded as installed for this profile are candidates.
/// A candidate is kept if another active profile either manages it or lists
/// it in its manifest (`other_wanted`). Manually installed packages are never
/// recorded, so they are never candidates.
pub fn remove_plan<'a>(
    profile: &str,
    candidates: impl IntoIterator<Item = &'a String>,
    state: &State,
    other_wanted: &HashSet<String>,
    installed: &HashSet<String>,
) -> RemovePlan {
    let mut plan = RemovePlan::default();
    let other_managed: HashSet<&String> = state
        .profiles
        .iter()
        .filter(|(name, _)| name.as_str() != profile)
        .flat_map(|(_, p)| &p.managed)
        .collect();
    for pkg in candidates {
        if other_managed.contains(pkg) || other_wanted.contains(pkg) {
            plan.shared.push(pkg.clone());
        } else if installed.contains(pkg) {
            plan.remove.push(pkg.clone());
        } else {
            plan.gone.push(pkg.clone());
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }
    fn set(xs: &[&str]) -> HashSet<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn apply_sorts_packages_into_buckets() {
        let plan = apply_plan(
            &v(&["git", "gcc", "nope"]),
            &v(&["gcc", "nope"]),
            &set(&["git", "gcc"]),
        );
        assert_eq!(plan.satisfied, v(&["git"]));
        assert_eq!(plan.install, v(&["gcc"]));
        assert_eq!(plan.unknown, v(&["nope"]));
    }

    #[test]
    fn apply_on_satisfied_profile_is_a_no_op() {
        let plan = apply_plan(&v(&["git"]), &[], &set(&[]));
        assert!(plan.install.is_empty() && plan.unknown.is_empty());
    }

    fn state(entries: &[(&str, &[&str])]) -> State {
        let mut s = State::default();
        for (name, pkgs) in entries {
            let e = s.profiles.entry(name.to_string()).or_default();
            e.managed.extend(pkgs.iter().map(|p| p.to_string()));
        }
        s
    }

    #[test]
    fn remove_keeps_packages_other_profiles_need() {
        let s = state(&[("a", &["x", "y", "z", "w"]), ("b", &["y"])]);
        // "z" is listed in b's manifest even though Kiln installed it for a.
        let plan = remove_plan(
            "a",
            &s.profiles["a"].managed,
            &s,
            &set(&["z"]),
            &set(&["x", "y", "z"]),
        );
        assert_eq!(plan.remove, v(&["x"]));
        assert_eq!(plan.shared, v(&["y", "z"]));
        assert_eq!(plan.gone, v(&["w"]));
    }

    #[test]
    fn still_required_keeps_what_staying_packages_need() {
        let req = HashMap::from([
            ("gdb".to_string(), v(&["debugedit"])),
            ("base-devel".to_string(), v(&[])),
            ("git".to_string(), v(&[])),
        ]);
        let (going, kept) = still_required(&v(&["base-devel", "gdb", "git"]), &req);
        assert_eq!(going, v(&["base-devel", "git"]));
        assert_eq!(kept, vec![("gdb".to_string(), v(&["debugedit"]))]);
    }

    #[test]
    fn still_required_ignores_requirers_that_go_too() {
        let req = HashMap::from([
            ("lib".to_string(), v(&["app"])),
            ("app".to_string(), v(&[])),
        ]);
        let (going, kept) = still_required(&v(&["app", "lib"]), &req);
        assert_eq!(going, v(&["app", "lib"]));
        assert!(kept.is_empty());
    }

    #[test]
    fn still_required_cascades() {
        // tool stays (outside needs it), so lib, which tool requires, stays too.
        let req = HashMap::from([
            ("tool".to_string(), v(&["outside"])),
            ("lib".to_string(), v(&["tool"])),
        ]);
        let (going, kept) = still_required(&v(&["lib", "tool"]), &req);
        assert!(going.is_empty());
        assert_eq!(kept.len(), 2);
    }

    #[test]
    fn remove_never_touches_unmanaged_packages() {
        // "vim" is installed but Kiln did not install it: never a candidate.
        let s = state(&[("a", &["x"])]);
        let plan = remove_plan(
            "a",
            &s.profiles["a"].managed,
            &s,
            &set(&[]),
            &set(&["x", "vim"]),
        );
        assert_eq!(plan.remove, v(&["x"]));
    }

    #[test]
    fn remove_of_no_candidates_is_empty() {
        assert_eq!(
            remove_plan("a", &[], &State::default(), &set(&[]), &set(&[])),
            RemovePlan::default()
        );
    }
}
