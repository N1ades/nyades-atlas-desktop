use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::File,
    io::Read,
    path::{Component, Path, PathBuf},
};
pub type Result<T> = std::result::Result<T, String>;

fn data(root: &Path, rel: &str, limit: u64) -> Result<String> {
    let path = checked(root, rel)?;
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| format!("{rel}: {e}"))?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(format!("{rel}: лимит размера превышен"));
    }
    let text = String::from_utf8(bytes).map_err(|_| format!("{rel}: нужен UTF-8"))?;
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}
pub(crate) fn ordinary_path(root:&Path,rel:&str,allow_missing:bool)->Result<()>{
    use std::os::windows::fs::MetadataExt;
    if rel.is_empty()||rel.contains([':', '\\', '\0'])||!Path::new(rel).components().all(|c|matches!(c,Component::Normal(_))){
        return Err("Invalid relative vault path".into())
    }
    let root_meta=std::fs::symlink_metadata(root).map_err(|_|"Cannot inspect vault root")?;
    if !root_meta.is_dir()||root_meta.file_attributes()&0x400!=0{return Err("Vault root is not an ordinary directory".into())}
    let mut path=root.to_path_buf();
    let mut parts=Path::new(rel).components().peekable();
    while let Some(part)=parts.next(){
        path.push(part);
        match std::fs::symlink_metadata(&path){
            Ok(m)=>{
                if m.file_attributes()&0x400!=0||m.file_type().is_symlink()||(parts.peek().is_some()&&!m.is_dir()){
                    return Err(format!("Vault path is not an ordinary local path: {rel}"))
                }
            },
            Err(e) if allow_missing&&e.kind()==std::io::ErrorKind::NotFound=>return Ok(()),
            Err(_)=>return Err(format!("Cannot inspect vault path: {rel}"))
        }
    }
    Ok(())
}
pub fn checked(root: &Path, rel: &str) -> Result<PathBuf> {
    ordinary_path(root,rel,false)?;
    if rel.is_empty()
        || rel.contains([':', '\\', '\0'])
        || !Path::new(rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err("Путь выходит за пределы хранилища".into());
    }
    let path = root
        .join(rel)
        .canonicalize()
        .map_err(|_| format!("Файл не найден: {rel}"))?;
    if !path.starts_with(root) || !path.is_file() {
        return Err("Путь не указывает на файл хранилища".into());
    }
    Ok(path)
}
pub fn shell_path(p: &Path) -> String {
    let s = p.display().to_string();
    if let Some(x) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{x}")
    } else {
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
    }
}
fn json_read(root: &Path, path: &str) -> Result<Value> {
    serde_json::from_str(&data(root, path, 96 << 20)?).map_err(|e| format!("{path}: {e}"))
}
pub fn read_vault(root: &Path) -> Result<Value> {
    let mut graph = json_read(root, "Graph/index.json")?;
    let inventory = crate::files::scan(root)?;
    crate::files::overlay(root, &mut graph, &inventory)?;
    if graph["schemaVersion"] != 1
        || !["notes", "groups", "edges"]
            .into_iter()
            .all(|k| graph[k].is_array())
    {
        return Err("Graph/index.json: неподдерживаемая схема".into());
    }
    let tracker = if root
        .join("Graph/project-tracker.json")
        .try_exists()
        .map_err(|e| e.to_string())?
    {
        let t = json_read(root, "Graph/project-tracker.json")?;
        if t["schemaVersion"] != 1 || !t["projects"].is_object() {
            return Err("project-tracker: неподдерживаемая схема".into());
        }
        Some(t)
    } else {
        None
    };
    let journal = root
        .join("Graph/project-events.jsonl")
        .try_exists()
        .map_err(|e| e.to_string())?;
    let events = if journal {
        parse_lines(&data(root, "Graph/project-events.jsonl", 96 << 20)?)?
    } else {
        vec![]
    };
    Ok(
        json!({"root":shell_path(root),"name":root.file_name().unwrap_or_default().to_string_lossy(),"graph":graph,"tracker":tracker,"events":events,"journalAvailable":journal,"filePaths":inventory.keys().collect::<Vec<_>>()}),
    )
}
fn parse_lines(s: &str) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for (i, line) in s.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Value =
            serde_json::from_str(line).map_err(|e| format!("Лента, строка {}: {e}", i + 1))?;
        let id = v["event_id"]
            .as_str()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("В строке {} нет event_id", i + 1))?;
        if seen.insert(id.to_string()) {
            rows.push(v)
        }
    }
    Ok(rows)
}
fn note_rel(rel: &str) -> Result<()> {
    let v = Path::new(rel);
    if !matches!(v.components().next(),Some(Component::Normal(s)) if s=="Notes"||s=="Maps"||s=="Sources")
        || v.extension().and_then(|s| s.to_str()) != Some("md")
    {
        return Err("Только карточки Markdown из Notes, Maps или Sources".into());
    }
    Ok(())
}
#[derive(Serialize)]
pub struct Detail {
    pub path: String,
    pub relative: String,
    pub uri: String,
    pub raw: String,
}
pub fn detail(root: &Path, rel: &str) -> Result<Detail> {
    note_rel(rel)?;
    let path = checked(root, rel)?;
    let raw = data(root, rel, 2 << 20)?;
    fn enc(s: &str) -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
    let uri = format!(
        "obsidian://open?vault={}&file={}",
        enc(&root.file_name().unwrap_or_default().to_string_lossy()),
        enc(rel)
    );
    Ok(Detail {
        path: shell_path(&path),
        relative: rel.into(),
        uri,
        raw,
    })
}
pub fn locate() -> Result<PathBuf> {
    let arg = std::env::args_os()
        .skip_while(|x| x != "--vault")
        .nth(1)
        .map(PathBuf::from);
    let sibling = std::env::current_exe().ok().and_then(|p| {
        p.ancestors()
            .skip(1)
            .take(4)
            .map(|p| p.join("Nyades Atlas"))
            .find(|p| p.join("Graph/index.json").is_file())
    });
    let p = arg
        .or(sibling)
        .ok_or("Передай папку через --vault")?;
    p.canonicalize()
        .map_err(|_| format!("Хранилище не найдено: {}", p.display()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicates_and_real_order() {
        let s = "{\"event_id\":\"b\"}\n{\"event_id\":\"a\"}\n{\"event_id\":\"b\"}\n";
        let e = parse_lines(s).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0]["event_id"], "b")
    }
    #[test]
    fn incomplete_event_not_fabricated() {
        assert!(parse_lines("{\"event_id\":").is_err());
        assert!(parse_lines("{}").is_err());
        assert!(parse_lines("\n").unwrap().is_empty())
    }
    #[test]
    fn paths_are_local_notes() {
        for x in [
            "../../x",
            "C:/Users/foo",
            "Notes/a.md:stream",
            "Notes/../x.md",
            "Notes/a\\b.md",
        ] {
            assert!(checked(Path::new("Z:/nope"), x).is_err())
        }
        for x in ["Notes/foo.exe", "Tools/readme.md", "Graph/index.json"] {
            assert!(note_rel(x).is_err())
        }
        assert!(note_rel("Maps/Мой проект.md").is_ok())
    }
    #[test]
    fn extended_drive_path_normalizes() {
        assert_eq!(shell_path(Path::new(r"\\?\C:\Users\X")), r"C:\Users\X");
        assert_eq!(
            shell_path(Path::new(r"\\?\UNC\server\share")),
            r"\\server\share"
        )
    }
}
