//! An anchor denotes where to look. Several installers can share an anchor.
//! Rebuild the ownership index on each side, including apps not selected.
use super::*;
use crate::locations;
use std::collections::{BTreeSet, HashMap};

pub fn identity_key(a: &App) -> String {
    let stable = match a.kind.as_str() {
        "store" => a.family.as_str(),
        "desktop" => a.registry.rsplit('\\').next().unwrap_or_default(),
        _ => "",
    };
    if stable.trim().is_empty() {
        String::new()
    } else {
        digest(format!("{}|{}|{}", a.kind, stable.to_lowercase(), a.arch.to_lowercase()))
    }
}
pub struct Index<'a>(HashMap<String, Vec<&'a App>>);
impl<'a> Index<'a> {
    pub fn build(sys: &System, all: &'a [App], locs: &[locations::Location], job: &Job) -> Result<Self> {
        let mut roots = HashMap::<String, Vec<&App>>::new();
        for app in all {
            job.check()?;
            for root in catalog::roots(sys, app, locs).into_values() {
                if root.components().count() >= 3 {
                    roots.entry(key(root)).or_default().push(app)
                }
            }
            for path in catalog::reg_roots(app).into_values() {
                roots.entry(key(path)).or_default().push(app)
            }
            if !app.location.is_empty() && Path::new(&app.location).components().count() >= 3 {
                roots.entry(key(&app.location)).or_default().push(app)
            }
        }
        Ok(Self(roots))
    }
    pub fn others(&self, p: &str, owner: &str) -> Vec<String> {
        let mut names = BTreeSet::new();
        let path = key(p);
        let mut cursor = path.as_str();
        loop {
            if let Some(list) = self.0.get(cursor) {
                for a in list.iter().filter(|a| a.id != owner) {
                    names.insert(
                        [a.name.as_str(), a.publisher.as_str(), a.version.as_str()]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" · "),
                    );
                }
            }
            let Some((next, _)) = cursor.rsplit_once('\\') else { break };
            cursor = next;
        }
        names.into_iter().collect()
    }
}
pub fn annotate(sys: &System, pack: &mut Bundle, all: &[App], job: &Job) -> Result<()> {
    if pack.files.is_empty() {
        return Ok(());
    }
    let locations = locations::discover(sys, all, job)?;
    let index = Index::build(sys, all, &locations, job)?;
    let owners: HashMap<_, _> = pack.apps.iter().map(|a| (&a.id, a.origin.as_str())).collect();
    for row in &mut pack.files {
        job.check()?;
        row.users = index.others(&row.source, owners[&row.owner]);
    }
    Ok(())
}
