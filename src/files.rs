use crate::vault::{Result, checked};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Stamp {
    len: u64,
    ns: u128,
    hash: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub at: u64,
    pub kind: String,
    pub path: String,
    pub previous: Option<String>,
    pub offline: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Log {
    pub baseline: BTreeMap<String, Stamp>,
    pub events: Vec<Event>,
    pub serial: u64,
}
pub fn clock() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn allowed(path: &str) -> bool {
    if path.split('/').any(|p| {
        p.starts_with('.')
            || ["Backups", "target", "build", "tmp", "node_modules"]
                .iter()
                .any(|n| p.eq_ignore_ascii_case(n))
    }) {
        return false;
    }
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match path.split('/').next().unwrap_or("") {
        "Notes" | "Sources" | "Maps" => ext == "md",
        "Graph" => matches!(path, "Graph/layout.json" | "Graph/edges.json"),
        "Assets" | "Workbench" => matches!(
            ext.as_str(),
            "md" | "txt"
                | "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "mp4"
                | "webm"
                | "gif"
                | "html"
                | "htm"
        ),
        _ => false,
    }
}
fn descend(root: &Path, rel: &str, level: usize, out: &mut BTreeMap<String, Stamp>) -> Result<()> {
    if level > 12 {
        return Ok(());
    }
    for ent in fs::read_dir(root.join(rel)).map_err(|e| e.to_string())? {
        let ent = ent.map_err(|e| e.to_string())?;
        let ft = ent.file_type().map_err(|e| e.to_string())?;
        let name = ent.file_name().to_string_lossy().to_string();
        let path = format!("{rel}/{name}");
        use std::os::windows::fs::MetadataExt;
        let m = fs::symlink_metadata(ent.path()).map_err(|e| e.to_string())?;
        if name.starts_with('.')
            || m.file_attributes() & 0x400 != 0
            || ft.is_symlink()
            || ["Backups", "target", "tmp", "build", "node_modules"]
                .iter()
                .any(|v| name.eq_ignore_ascii_case(v))
        {
            continue;
        }
        if ft.is_dir() {
            if rel != "Graph" {
                descend(root, &path, level + 1, out)?
            }
            continue;
        }
        if !ft.is_file() || !allowed(&path) {
            continue;
        }
        let ns = m
            .modified()
            .unwrap_or(UNIX_EPOCH)
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let mut hash = 0;
        if m.len() <= 2 << 20
            && (path.ends_with(".md") || path.ends_with(".json") || path.ends_with(".txt"))
        {
            let mut b = vec![];
            fs::File::open(ent.path())
                .map_err(|e| e.to_string())?
                .take((2 << 20) + 1)
                .read_to_end(&mut b)
                .map_err(|e| e.to_string())?;
            hash = b.iter().fold(0xcbf29ce484222325u64, |h, x| {
                (h ^ (*x as u64)).wrapping_mul(0x100000001b3)
            })
        }
        out.insert(
            path,
            Stamp {
                len: m.len(),
                ns,
                hash,
            },
        );
        if out.len() > 15000 {
            return Err("Слишком много файлов для индекса Atlas".into());
        }
    }
    Ok(())
}
pub fn scan(root: &Path) -> Result<BTreeMap<String, Stamp>> {
    let mut out = BTreeMap::new();
    for rel in ["Notes", "Maps", "Sources", "Graph", "Assets", "Workbench"] {
        match fs::symlink_metadata(root.join(rel)){
            Ok(m)=>{
                use std::os::windows::fs::MetadataExt;
                if m.file_attributes()&0x400!=0||m.file_type().is_symlink(){return Err(format!("Reparse vault lane refused: {rel}"))}
                if m.is_dir(){crate::vault::ordinary_path(root,rel,false)?;descend(root,rel,0,&mut out)?;}
            },
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            Err(e)=>return Err(e.to_string())
        }
    }
    Ok(out)
}
pub fn delta(
    log: &mut Log,
    new: BTreeMap<String, Stamp>,
    initial: bool,
    offline: bool,
    at: u64,
) -> bool {
    let changed = log.baseline != new;
    if !initial {
        let mut gone: BTreeSet<_> = log
            .baseline
            .keys()
            .filter(|p| !new.contains_key(*p))
            .cloned()
            .collect();
        let mut added: BTreeSet<_> = new
            .keys()
            .filter(|p| !log.baseline.contains_key(*p))
            .cloned()
            .collect();
        let mut rows = vec![];
        for p in added.clone() {
            let s = &new[&p];
            let same = |x: &&String| {
                let v = &log.baseline[*x];
                s.len == v.len
                    && if s.hash != 0 {
                        v.hash == s.hash
                    } else {
                        v.ns == s.ns
                    }
            };
            let candidates: Vec<_> = gone.iter().filter(same).cloned().collect();
            if candidates.len() == 1
                && added
                    .iter()
                    .filter(|x| {
                        let v = &new[*x];
                        v.len == s.len
                            && if s.hash != 0 {
                                v.hash == s.hash
                            } else {
                                v.ns == s.ns
                            }
                    })
                    .count()
                    == 1
            {
                let old = &candidates[0];
                gone.remove(old);
                added.remove(&p);
                rows.push(("renamed", p.clone(), Some(old.clone())))
            }
        }
        for p in gone {
            rows.push(("deleted", p, None))
        }
        for p in added {
            rows.push(("created", p, None))
        }
        for (p, s) in &new {
            if let Some(old) = log.baseline.get(p) {
                if old != s
                    && (old.hash == 0 || s.hash == 0 || old.hash != s.hash || old.len != s.len)
                {
                    rows.push(("modified", p.clone(), None))
                }
            }
        }
        for (kind, path, previous) in rows {
            log.serial += 1;
            log.events.push(Event {
                id: format!("file-{}", log.serial),
                at,
                kind: kind.into(),
                path,
                previous,
                offline,
            })
        }
        if log.events.len() > 600 {
            log.events.drain(..log.events.len() - 600);
        }
    }
    log.baseline = new;
    changed
}
pub fn cache_path(root: &Path) -> Option<PathBuf> {
    let n = root
        .to_string_lossy()
        .to_lowercase()
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, x| {
            (h ^ x as u64).wrapping_mul(0x100000001b3)
        });
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Nyades/Atlas").join(format!("files-{n:016x}.json")))
}
pub fn load(p: &Path) -> Option<Log> {
    let b = fs::read(p).ok()?;
    if b.len() > 12 << 20 {
        return None;
    }
    serde_json::from_slice(&b).ok()
}
pub fn save(path: &Path, log: &Log) -> Result<()> {
    fs::create_dir_all(path.parent().ok_or("Нет папки")?).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&tmp, serde_json::to_vec(log).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::rename(tmp, path).map_err(|e| e.to_string())
}
fn parse_doc(p: &str, s: &str) -> Option<Value> {
    let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (front, body) = s.strip_prefix("---\n")?.split_once("\n---\n")?;
    let mut v = json!({});
    for l in front.lines() {
        if let Some((k, x)) = l.split_once(':') {
            if matches!(
                k,
                "id" | "group" | "kind" | "title" | "summary" | "tags" | "source" | "time" | "url"
            ) {
                v[k] = serde_json::from_str(x.trim()).ok()?
            }
        }
    }
    let id = v["id"].as_str()?;
    if id != Path::new(p).file_stem()?.to_str()?
        || id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return None;
    }
    if v["group"].as_str()?.is_empty() || v["title"].as_str()?.is_empty() {
        return None;
    }
    let body = body.trim_start();
    let body = if body.starts_with("# ") {
        body.split_once('\n').map(|x| x.1.trim()).unwrap_or("")
    } else {
        body
    };
    v["body"] = json!(body);
    v["path"] = json!(p);
    Some(v)
}
pub fn overlay(root: &Path, graph: &mut Value, files: &BTreeMap<String, Stamp>) -> Result<()> {
    let layout_path = checked(root, "Graph/layout.json")?;
    let layout: Value = serde_json::from_slice(&fs::read(layout_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if !layout["groups"].is_array() {
        return Err("Категории пока записываются".into());
    }
    graph["groups"] = layout["groups"].clone();
    let mut notes: Vec<Value> = Vec::new();
    let mut ids = BTreeSet::new();
    let known = graph["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|g| g["id"].as_str().map(String::from))
        .collect::<BTreeSet<_>>();
    for p in files.keys().filter(|s| {
        (s.starts_with("Notes/") || s.starts_with("Sources/") || s.starts_with("Maps/"))
            && s.ends_with(".md")
    }) {
        let real = checked(root, p)?;
        if files[p].len > 2 << 20 {
            continue;
        }
        let raw = fs::read_to_string(real).map_err(|e| e.to_string())?;
        let Some(mut n) = parse_doc(p, &raw) else {
            continue;
        };
        let canonical = n["id"].as_str().unwrap().to_string();
        if !known.contains(n["group"].as_str().unwrap()) {
            continue;
        }
        let nested = p.matches('/').count() > 1;
        let mut id = if nested {
            let hash = p.bytes().fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ b as u64).wrapping_mul(0x100000001b3)
            });
            format!("file-{hash:016x}")
        } else {
            canonical.clone()
        };
        while ids.contains(&id) {
            id.push_str("-x");
        }
        ids.insert(id.clone());
        n["id"] = json!(id);
        n["canonicalId"] = json!(canonical);
        n["folder"] = json!(p.rsplit_once('/').unwrap().0);
        let pos = layout["positions"].get(p).or_else(|| {
            if nested {
                None
            } else {
                layout["positions"].get(&id)
            }
        });
        n["x"] = pos
            .and_then(|pos| pos.get("x"))
            .cloned()
            .unwrap_or(Value::Null);
        n["y"] = pos
            .and_then(|pos| pos.get("y"))
            .cloned()
            .unwrap_or(Value::Null);
        notes.push(n)
    }
    layout_unplaced(&mut notes);
    let edges_file = checked(root, "Graph/edges.json")?;
    let es: Vec<Value> = serde_json::from_slice(&fs::read(edges_file).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let lookup: BTreeMap<String, String> = notes
        .iter()
        .map(|n| {
            (
                n["path"].as_str().unwrap().to_string(),
                n["id"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let mut by_id: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for n in &notes {
        by_id
            .entry(n["canonicalId"].as_str().unwrap().into())
            .or_default()
            .push(n["id"].as_str().unwrap().into());
    }
    let resolve = |v: &str| -> Option<String> {
        if let Some(x) = lookup.get(v) {
            return Some(x.clone());
        }
        if ids.contains(v) {
            return Some(v.into());
        }
        let a = by_id.get(v)?;
        if a.len() == 1 {
            Some(a[0].clone())
        } else {
            None
        }
    };
    for n in &mut notes {
        if let Some(src) = n["source"].as_str() {
            if !src.is_empty() {
                n["source"] = json!(resolve(src).unwrap_or_default())
            }
        }
    }
    graph["notes"] = json!(notes);
    let mut result = Vec::new();
    for mut e in es {
        if let (Some(a), Some(b)) = (
            e["from"].as_str().and_then(resolve),
            e["to"].as_str().and_then(resolve),
        ) {
            if a != b {
                e["from"] = json!(a);
                e["to"] = json!(b);
                result.push(e)
            }
        }
    }
    graph["edges"] = json!(result);
    Ok(())
}
fn layout_unplaced(notes: &mut [Value]) {
    type Rect = (i64, i64, i64, i64);
    let bounds = |n: &Value| -> Option<Rect> {
        Some((n["x"].as_f64()? as i64, n["y"].as_f64()? as i64, 292, 165))
    };
    let mut taken = notes.iter().filter_map(bounds).collect::<Vec<_>>();
    let groups = notes
        .iter()
        .map(|n| n["group"].as_str().unwrap_or("").to_string())
        .collect::<BTreeSet<_>>();
    for group in groups {
        let mut slots = notes
            .iter()
            .enumerate()
            .filter(|(_, n)| n["group"] == group && bounds(n).is_none())
            .map(|(i, n)| (i, n["path"].as_str().unwrap_or("").to_string()))
            .collect::<Vec<_>>();
        if slots.is_empty() {
            continue;
        }
        slots.sort_by(|a, b| a.1.cmp(&b.1));
        let assigned = notes
            .iter()
            .filter(|n| n["group"] == group)
            .filter_map(bounds)
            .collect::<Vec<_>>();
        let mut shape = Vec::new();
        let mut last = String::new();
        let (mut row, mut col) = (0i64, 0i64);
        for (i, path) in slots {
            let folder = path.rsplit_once('/').unwrap().0.to_string();
            if last != folder {
                if !last.is_empty() {
                    row += if col == 0 { 0 } else { 1 };
                    row += 2;
                }
                col = 0;
                last = folder;
            }
            shape.push((i, col * 340, row * 245));
            col += 1;
            if col >= 3 {
                row += 1;
                col = 0
            }
        }
        let w = shape.iter().map(|x| x.1 + 292).max().unwrap_or(292);
        let h = shape.iter().map(|x| x.2 + 165).max().unwrap_or(165);
        let overlaps = |x: i64, y: i64| {
            taken.iter().any(|(a, b, aw, ah)| {
                x < *a + *aw + 40 && x + w + 40 > *a && y < *b + *ah + 40 && y + h + 40 > *b
            })
        };
        let global = taken.iter().map(|x| x.0 + x.2).max().unwrap_or(-160) + 280;
        let mut candidates = vec![];
        if !assigned.is_empty() {
            let l = assigned.iter().map(|x| x.0).min().unwrap();
            let t = assigned.iter().map(|x| x.1).min().unwrap();
            let r = assigned.iter().map(|x| x.0 + x.2).max().unwrap();
            let b = assigned.iter().map(|x| x.1 + x.3).max().unwrap();
            candidates.extend([
                (l, b + 260),
                (r + 260, t),
                (l - w - 260, t),
                (l, t - h - 260),
            ]);
        }
        candidates.push((global, 80));
        let (x, y) = candidates
            .into_iter()
            .find(|(x, y)| !overlaps(*x, *y))
            .unwrap_or((global + w + 500, 80));
        for (i, dx, dy) in shape {
            notes[i]["x"] = json!(x + dx);
            notes[i]["y"] = json!(y + dy);
            taken.push((x + dx, y + dy, 292, 165))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(ns: u128, hash: u64) -> Stamp {
        Stamp { len: 12, ns, hash }
    }
    #[test]
    fn changes_and_rename() {
        let a = BTreeMap::from([("Notes/a.md".into(), item(1, 1))]);
        let mut l = Log::default();
        delta(&mut l, a, true, false, 1);
        assert!(l.events.is_empty());
        delta(
            &mut l,
            BTreeMap::from([("Notes/a.md".into(), item(2, 1))]),
            false,
            false,
            2,
        );
        assert!(l.events.is_empty());
        delta(
            &mut l,
            BTreeMap::from([("Notes/b.md".into(), item(3, 1))]),
            false,
            false,
            3,
        );
        assert_eq!(l.events[0].kind, "renamed");
        delta(
            &mut l,
            BTreeMap::from([("Notes/b.md".into(), item(4, 2))]),
            false,
            false,
            4,
        );
        assert_eq!(l.events[1].kind, "modified");
        delta(&mut l, BTreeMap::new(), false, false, 5);
        assert_eq!(l.events[2].kind, "deleted")
    }
    #[test]
    fn filters_exclude_noise() {
        for x in [
            "Backups/n.md",
            "Graph/index.json",
            "Notes/.draft.md",
            "Workbench/build/x.png",
            "Assets/secret.env",
            "Notes/out.log",
        ] {
            assert!(!allowed(x))
        }
        assert!(allowed("Notes/ok.md"));
        assert!(allowed("Graph/layout.json"))
    }
}
