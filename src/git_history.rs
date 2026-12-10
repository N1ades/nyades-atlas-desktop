use crate::{
    files,
    vault::{self, Result},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::LazyLock,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub file: String,
    pub commit: String,
    pub object: String,
    pub source_commit: String,
    pub at: u64,
    pub kind: String,
    pub previous: Option<String>,
    pub author: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Version {
    object: String,
    metadata: Value,
    commit: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Index {
    tip: String,
    files: BTreeMap<String, Version>,
    pub versions: Vec<Item>,
}
#[derive(Default, Clone)]
pub struct History {
    pub index: Index,
    pub status: String,
    pub cache: Option<PathBuf>,
}
static SECRET: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r#"(?i)(?:api[_-]?key|client[_-]?secret|password|passphrase|access[_-]?token|refresh[_-]?token|authorization)\s*[:=]\s*['"]?[A-Za-z0-9_\-+./=]{12,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9_]{20,}|sk-[A-Za-z0-9_-]{20,}|AKIA[A-Z0-9]{16}"#).unwrap()
});
pub(crate) fn run(root: &Path, name: &str, args: &[&str]) -> Result<Output> {
    if name != "git" { return Err("Only local Git is supported".into()); }
    let executable=crate::sync_compat::standard_git().unwrap_or_else(||PathBuf::from("git"));
    let mut c = Command::new(executable);
    c.current_dir(root)
        .creation_flags(0x08000000)
        .env("GIT_TERMINAL_PROMPT", "0").env("GIT_NO_REPLACE_OBJECTS","1");
    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG_COUNT","GIT_CONFIG_PARAMETERS","GIT_CONFIG_GLOBAL","GIT_CONFIG_SYSTEM","GIT_CONFIG_NOSYSTEM","GIT_CONFIG","GIT_EXEC_PATH","GIT_SSL_NO_VERIFY",
    ] {
        c.env_remove(k);
    }
    if name == "git" {
        c.args([
            "-c",
            "core.hooksPath=NUL",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "commit.gpgsign=false",
        ]);
    }
    c.args(args).output().map_err(|e| format!("{name}: {e}"))
}
pub(crate) fn git_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let r = run(root, "git", args)?;
    if !r.status.success() {
        return Err(format!(
            "Git {}: код {}",
            args.first().copied().unwrap_or(""),
            r.status.code().unwrap_or(-1)
        ));
    }
    Ok(r.stdout)
}
pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(git_bytes(root, args)?)
        .map(|s| s.trim().to_string())
        .map_err(|_| "Git: ожидался UTF-8".into())
}
pub(crate) fn commit_id(x: &str) -> bool {
    matches!(x.len(), 40 | 64) && x.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn card(x: &str) -> bool {
    let parts = x.split('/').collect::<Vec<_>>();
    if parts.len() < 2 || parts.len() > 14 || !matches!(parts[0], "Notes" | "Maps" | "Sources") {
        return false;
    }
    if parts[1..parts.len() - 1].iter().any(|s| {
        s.is_empty()
            || s.starts_with('.')
            || s.ends_with('.')
            || s.ends_with(' ')
            || s.contains(['<', '>', ':', '"', '\\', '|', '?', '*'])
            || s.chars().any(char::is_control)
            || ["Backups", "target", "tmp", "build", "node_modules"]
                .iter()
                .any(|n| s.eq_ignore_ascii_case(n))
    }) {
        return false;
    }
    parts.last().unwrap().strip_suffix(".md").is_some_and(|s| {
        !s.is_empty()
            && s.len() <= 100
            && s.as_bytes()[0].is_ascii_lowercase()
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}
pub(crate) fn attachment(x: &str) -> bool {
    x.strip_prefix("Assets/Attachments/").is_some_and(|f| {
        f.len() < 250
            && f.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
            && matches!(
                f.rsplit('.').next(),
                Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "html" | "htm")
            )
    })
}
fn structural(x: &str) -> bool {
    matches!(
        x,
        "Graph/layout.json"
            | "Graph/edges.json"
            | "Graph/tracker-format.md"
            | "README.md"
            | "AGENTS.md"
            | ".gitignore"
    )
}
pub(crate) fn allowed(x: &str) -> bool {
    card(x) || attachment(x) || structural(x)
}
// Dedicated root encrypted/secret paths are compatibility-preserved metadata only.
// Never add them to ordinary local commit/staging/history and never inspect their values.
pub(crate) fn protected_secret(x:&str)->bool{
    x.split('/').next().is_some_and(|s|s.eq_ignore_ascii_case("Secrets"))
}
fn split0(b: &[u8]) -> Result<Vec<String>> {
    b.split(|x| *x == 0)
        .filter(|x| !x.is_empty())
        .map(|x| String::from_utf8(x.to_vec()).map_err(|_| "Git: путь не UTF-8".to_string()))
        .collect()
}
pub(crate) fn csv(root: &Path, args: &[&str]) -> Result<Vec<String>> {
    split0(&git_bytes(root, args)?)
}
pub(crate) fn validate_git_storage(root:&Path)->Result<()>{
    use std::os::windows::fs::MetadataExt;
    vault::ordinary_path(root,".git",false)?;
    let base=root.join(".git");
    if !base.is_dir(){return Err("Only an ordinary local vault-owned Git directory is supported".into())}
    let mut stack=vec![(base,0usize)];let mut count=0usize;
    while let Some((dir,depth))=stack.pop(){
        if depth>32{return Err("Git metadata directory depth exceeds validation scope".into())}
        let m=fs::symlink_metadata(&dir).map_err(|_|"Cannot inspect Git metadata directory")?;
        if !m.is_dir()||m.file_attributes()&0x400!=0{return Err("Git metadata contains a nonordinary path".into())}
        for entry in fs::read_dir(&dir).map_err(|_|"Cannot inspect Git metadata")?{
            let entry=entry.map_err(|_|"Cannot inspect Git metadata entry")?;
            count+=1;if count>100_000{return Err("Git metadata entry count exceeds validation scope".into())}
            let path=entry.path();let m=fs::symlink_metadata(&path).map_err(|_|"Cannot inspect Git metadata entry")?;
            if m.file_attributes()&0x400!=0||m.file_type().is_symlink(){return Err("Git metadata contains a reparse path; manual review required".into())}
            if m.is_dir(){stack.push((path,depth+1))}else if !m.is_file(){return Err("Git metadata contains a nonordinary entry".into())}
        }
    }
    Ok(())
}
pub(crate) fn is_local_root(root: &Path) -> Result<()> {
    vault::ordinary_path(root,".git",false)?;
    if !root.join(".git").is_dir(){return Err("Only an ordinary local vault-owned Git directory is supported".into())}
    for rel in [".git/HEAD",".git/config",".git/index",".git/packed-refs",".git/objects",".git/refs",".git/objects/info",".git/objects/pack",".git/info"]{
        vault::ordinary_path(root,rel,true)?;
    }
    for rel in [".git/objects/info/alternates",".git/objects/info/http-alternates",".git/info/grafts",".git/shallow"]{
        match fs::symlink_metadata(root.join(rel)){
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            _=>return Err("Git object sources require manual review".into())
        }
    }
    if !git(root,&["for-each-ref","--format=%(refname)","refs/replace"])?.is_empty(){return Err("Git replacement refs require manual review".into())}
    let found = PathBuf::from(git(root, &["rev-parse", "--show-toplevel"])?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if found != root {
        return Err("Git root не совпадает с vault".into());
    }
    Ok(())
}
pub(crate) fn check_text(name: &str, b: &[u8]) -> Result<()> {
    if let Ok(s) = std::str::from_utf8(b) {
        if SECRET.is_match(s) {
            return Err(format!(
                "Пауза: возможный секрет в {name}. Проверь файл перед коммитом."
            ));
        }
    } else {
        return Err(format!("Вместо текста не UTF-8: {name}"));
    }
    Ok(())
}
fn read_checked(root: &Path, name: &str, limit: u64) -> Result<Vec<u8>> {
    let p = vault::checked(root, name)?;
    let m = p.metadata().map_err(|e| e.to_string())?;
    if m.len() > limit {
        return Err(format!("Слишком большой файл: {name}"));
    }
    let mut b = vec![];
    fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(limit + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() as u64 > limit {
        return Err("Размер изменился, повторю позже".into());
    }
    Ok(b)
}
fn requested_paths(
    root: &Path,
    graph: &Value,
    tracked: &BTreeSet<String>,
) -> Result<BTreeSet<String>> {
    let notes = graph["notes"].as_array().ok_or("Нет карточек")?;
    let mut paths = BTreeSet::new();
    for n in notes {
        let path = n["path"].as_str().unwrap_or("");
        if !card(path) {
            continue;
        }
        let b = read_checked(root, path, 2 << 20)?;
        check_text(path, &b)?;
        paths.insert(path.to_string());
        let s = std::str::from_utf8(&b).map_err(|_| "Markdown UTF-8")?;
        for m in s.match_indices("../Assets/Attachments/") {
            let start = m.0 + 3;
            let rel = s[start..]
                .split(|c: char| {
                    !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.' && c != '/'
                })
                .next()
                .unwrap_or("");
            if attachment(rel) && root.join(rel).is_file() {
                paths.insert(rel.into());
            }
        }
    }
    for name in [
        "Graph/layout.json",
        "Graph/edges.json",
        "Graph/tracker-format.md",
        "README.md",
        "AGENTS.md",
        ".gitignore",
    ] {
        if root.join(name).is_file() {
            paths.insert(name.to_string());
        }
    }
    for n in tracked {
        if protected_secret(n){continue}
        if card(n) && root.join(n).exists() && !paths.contains(n) {
            return Err(format!("Карточка пока не валидна: {n}"));
        }
        if root.join(n).exists() {
            paths.insert(n.clone());
        } else {
            paths.insert(n.clone());
        }
    }
    for p in &paths {
        if !root.join(p).exists() {
            continue;
        }
        let lim = if attachment(p) { 16 << 20 } else { 4 << 20 };
        let b = read_checked(root, p, lim)?;
        if !attachment(p) || p.ends_with(".html") || p.ends_with(".htm") {
            check_text(p, &b)?
        }
    }
    Ok(paths)
}
fn check_attrs(root:&Path,paths:&BTreeSet<String>)->Result<()>{
    let names:Vec<&str>=paths.iter().map(String::as_str).collect();
    for batch in names.chunks(64){
        let mut args=vec!["check-attr","-z","filter","working-tree-encoding","--"];
        args.extend_from_slice(batch);
        let fields=csv(root,&args)?;
        if fields.len()!=batch.len()*6||fields.chunks_exact(3).any(|f|!matches!(f[2].as_str(),"unspecified"|"unset")){
            return Err("Automatic Git history refuses active external filters or encoding transforms".into())
        }
    }
    Ok(())
}
pub fn commit(root:&Path,graph:&Value)->Result<Option<String>>{
    commit_with_mode(root,graph,crate::sync_compat::EncryptedMode::LocalOnly)
}
pub(crate) fn commit_with_mode(root: &Path, graph: &Value, mode:crate::sync_compat::EncryptedMode) -> Result<Option<String>> {
    use crate::ciphertext::{self,DATABASE};
    let preserve=mode==crate::sync_compat::EncryptedMode::PreserveExistingCiphertext;
    validate_git_storage(root)?;
    is_local_root(root)?;
    check_storage(root)?;
    if git(root, &["symbolic-ref", "--short", "HEAD"])? != "main" {
        return Err("Автокоммит только на ветке main".into());
    }
    let tracked: BTreeSet<_> = csv(root, &["ls-files", "-z"])?.into_iter().collect();
    if tracked.iter().any(|p| !allowed(p)&&!protected_secret(p)) {
        return Err("Есть файлы Git вне allowlist; автоматизация на паузе".into());
    }
    let pending = csv(root, &["diff", "--cached", "--name-only", "-z"])?;
    if pending.iter().any(|p| !allowed(p)) {
        return Err("Есть неизвестные staged-файлы; автоматизация на паузе".into());
    }
    // Existing tracked ciphertext can be kept in the explicit opt-in mode only.
    // Never force-add a new store or stage a deleted/malformed file.
    if preserve{
        if !tracked.contains(DATABASE){return Err("Existing ciphertext is not tracked; no automatic creation".into())}
        ciphertext::verify_file(root)?;
    }
    let mut desired = requested_paths(root, graph, &tracked)?;
    if preserve{desired.insert(DATABASE.into());}
    for path in &desired{vault::ordinary_path(root,path,true)?;}
    let attr_paths=desired.union(&tracked).cloned().collect();
    check_attrs(root,&attr_paths)?;
    let mut args = vec!["add", "-A", "--"];
    args.extend(
        desired
            .iter()
            .filter(|n|n.as_str()!=DATABASE)
            .map(String::as_str),
    );
    if args.len() > 3 {
        git(root, &args)?;
    }
    let result=(||->Result<Option<String>>{
    if preserve{
        ciphertext::verify_file(root)?;
        git(root,&["add","--",DATABASE])?;
    }
    let staged = csv(root, &["diff", "--cached", "--name-only", "-z"])?;
    if staged.is_empty() {
        return Ok(None);
    }
    for n in &staged {
        if n==DATABASE{
            if !preserve||!desired.contains(n){return Err("Opaque ciphertext was not explicitly selected".into())}
            ciphertext::verify_file(root)?;
            let bytes=git_bytes(root,&["show",&format!(":{DATABASE}")])?;
            ciphertext::verify_blob(&bytes)?;
            continue;
        }
        if !allowed(n) || !desired.contains(n) {
            return Err("Staged-файл вне проверенного набора".into());
        }
        if root.join(n).exists() && (!attachment(n) || n.ends_with(".html") || n.ends_with(".htm"))
        {
            let b = git_bytes(root, &["show", &format!(":{n}")])?;
            check_text(n, &b)?
        }
    }
    if csv(root, &["diff", "--no-ext-diff", "--no-textconv", "--name-only", "-z"])?
        .iter()
        .any(|n| desired.contains(n))
    {
        return Err("Файлы ещё меняются. Коммит отложен до следующего сохранения.".into());
    }
    git(
        root,
        &[
            "-c",
            "user.name=Nyades Atlas Observer",
            "-c",
            "user.email=atlas-observer@users.noreply.github.com",
            "commit",
            "-m",
            &format!(
                "Atlas: observed {} changed paths (author unknown)",
                staged.len()
            ),
        ],
    )?;
    Ok(Some(git(root, &["rev-parse", "HEAD"])?))
    })();
    if result.is_err()&&preserve{
        // No preexisting excluded staged paths were accepted. Undo only our exact index action.
        if csv(root,&["diff","--cached","--name-only","-z"]).ok().is_some_and(|paths|paths.iter().any(|p|p==DATABASE)){
            git(root,&["restore","--staged","--",DATABASE])?;
        }
    }
    result
}
fn tree(root: &Path, c: &str) -> Result<BTreeMap<String, String>> {
    let b = git_bytes(root, &["ls-tree", "-r", "-z", c])?;
    let mut r = BTreeMap::new();
    for item in split0(&b)? {
        let (head, p) = item.split_once('\t').ok_or("Git tree format")?;
        if card(p) {
            if let Some(h) = head.split_whitespace().nth(2) {
                r.insert(p.into(), h.into());
            }
        }
    }
    Ok(r)
}
fn read_json(root: &Path, c: &str, p: &str) -> Value {
    git_bytes(root, &["show", &format!("{c}:{p}")])
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}
fn meta(layout: &Value, edges: &Value, p: &str) -> Value {
    let id = Path::new(p)
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("");
    let mut e = edges
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["from"] == p || e["to"] == p || e["from"] == id || e["to"] == id)
        .cloned()
        .collect::<Vec<_>>();
    e.sort_by_key(Value::to_string);
    json!({"position":layout["positions"].get(p).or_else(||layout["positions"].get(id)),"edges":e})
}
fn track(root: &Path, index: &mut Index, c: &str) -> Result<()> {
    if !commit_id(c) {
        return Err("Invalid commit ID".into());
    }
    let at = git(root, &["show", "-s", "--format=%ct", c])?
        .parse::<u64>()
        .map_err(|_| "Git date")?
        * 1000;
    let layout = read_json(root, c, "Graph/layout.json");
    let edges = read_json(root, c, "Graph/edges.json");
    let next: BTreeMap<_, _> = tree(root, c)?
        .into_iter()
        .map(|(p, h)| {
            let m = meta(&layout, &edges, &p);
            (
                p,
                Version {
                    object: h,
                    metadata: m,
                    commit: c.into(),
                },
            )
        })
        .collect();
    let first = index.tip.is_empty();
    let mut gone: BTreeSet<_> = index
        .files
        .keys()
        .filter(|p| !next.contains_key(*p))
        .cloned()
        .collect();
    let entry = |file: &str, v: &Version, kind: &str, prev: Option<String>| Item {
        file: file.into(),
        commit: c.into(),
        object: v.object.clone(),
        source_commit: v.commit.clone(),
        at,
        kind: kind.into(),
        previous: prev,
        author: "unknown".into(),
    };
    for (p, v) in &next {
        let old = index.files.get(p);
        if let Some(old) = old {
            if old.object != v.object || old.metadata != v.metadata {
                index.versions.push(entry(p, v, "modified", None))
            }
        } else if !first {
            let matches = gone
                .iter()
                .filter(|g| index.files[*g].object == v.object)
                .cloned()
                .collect::<Vec<_>>();
            if matches.len() == 1
                && next
                    .iter()
                    .filter(|(p, x)| !index.files.contains_key(*p) && x.object == v.object)
                    .count()
                    == 1
            {
                let prev = &matches[0];
                gone.remove(prev);
                index
                    .versions
                    .push(entry(p, v, "renamed", Some(prev.clone())))
            } else {
                index.versions.push(entry(p, v, "created", None))
            }
        } else {
            index.versions.push(entry(p, v, "observed", None))
        }
    }
    for p in gone {
        index
            .versions
            .push(entry(&p, &index.files[&p], "deleted", None))
    }
    index.files = next;
    index.tip = c.into();
    Ok(())
}
fn save(p: &Path, i: &Index) -> Result<()> {
    let parent = p.parent().ok_or("History path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut out, i).map_err(|e| e.to_string())?;
    out.sync_all().map_err(|e| e.to_string())?;
    fs::rename(tmp, p).map_err(|e| e.to_string())
}
impl History {
    pub fn open(root: &Path) -> Self {
        let cache = files::cache_path(root).map(|p| p.with_extension("git-history.json"));
        let index = cache
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            index,
            status: "Инициализация Git".into(),
            cache,
        }
    }
    pub fn refresh(&mut self, root: &Path) -> Result<()> {
        is_local_root(root)?;
        let head = git(root, &["rev-parse", "HEAD"])?;
        if self.index.tip == head {
            return Ok(());
        }
        validate_git_storage(root)?;
        let span;
        if self.index.tip.is_empty() {
            span = head.clone()
        } else {
            let r = run(
                root,
                "git",
                &["merge-base", "--is-ancestor", &self.index.tip, &head],
            )?;
            if !r.status.success() {
                return Err(
                    "История Git изменилась извне; кеш сохранён. Автокоммиты приостановлены."
                        .into(),
                );
            }
            span = format!("{}..{}", self.index.tip, head)
        }
        let list = git(root, &["rev-list", "--reverse", "--first-parent", &span])?;
        let mut next = self.index.clone();
        for c in list.lines() {
            track(root, &mut next, c)?;
        }
        if let Some(cache) = &self.cache {
            save(cache, &next)?;
        }
        self.index = next;
        Ok(())
    }
    pub fn sync(&mut self, root: &Path) {
        use crate::sync_compat::{self,EncryptedMode,SyncOutcome};
        let res=(||->Result<String>{
            let _exclusive=sync_compat::operation_lock(root)?;
            self.refresh(root)?;
            let snapshot=vault::read_vault(root)?;
            let config=sync_compat::configured(root);
            let mode=config.as_ref().ok().and_then(|p|p.as_ref()).map(|p|p.mode()).unwrap_or(EncryptedMode::LocalOnly);
            if let Err(e)=commit_with_mode(root,&snapshot["graph"],mode){
                if mode==EncryptedMode::PreserveExistingCiphertext{
                    // Preserve ordinary note history, but never hide the encrypted/remote blocker.
                    commit(root,&snapshot["graph"])?;
                    self.refresh(root)?;
                    return Ok(format!("Git: local notes saved; encrypted sync paused: {e}"));
                }
                return Err(e)
            }
            self.refresh(root)?;
            match config{
                Ok(Some(p))=>match sync_compat::sync_configured(root,&p){
                    Ok(SyncOutcome::AlreadyCurrent)=>Ok("Git: private origin current".into()),
                    Ok(SyncOutcome::Synced)=>Ok("Git: saved to verified private origin".into()),
                    Err(e)=>Ok(format!("Git: local commit saved; private sync paused: {e}")),
                },
                Ok(None) if sync_compat::prior_encrypted_choice(root)=>Ok("Git: local history; choose how to preserve the existing encrypted-store preference".into()),
                Ok(None)=>Ok("Git: local history".into()),
                Err(e)=>Ok(format!("Git: local history; sync preference paused: {e}")),
            }
        })();
        self.status=res.unwrap_or_else(|e|format!("Git: {e}"));
    }
    pub fn recent(&self) -> Value {
        let mut m = Map::new();
        for i in &self.index.versions {
            m.insert(
                i.file.clone(),
                json!({"at":i.at,"kind":i.kind,"author":i.author,"commit":i.commit}),
            );
        }
        Value::Object(m)
    }
    pub fn entries(&self, file: &str) -> Result<Vec<Item>> {
        if !card(file) {
            return Err("Некорректный путь карточки".into());
        }
        let mut path = file.to_owned();
        let mut result = Vec::new();
        for i in self.index.versions.iter().rev() {
            if i.file == path {
                result.push(i.clone());
                if i.kind == "renamed" {
                    if let Some(old) = &i.previous {
                        path = old.clone();
                    }
                }
            }
        }
        Ok(result)
    }
}
pub fn preview(root: &Path, h: &History, file: &str, commit: &str) -> Result<Value> {
    let i = h
        .entries(file)?
        .into_iter()
        .find(|i| i.commit == commit)
        .ok_or("Версия не найдена")?;
    let b = git_bytes(root, &["show", &format!("{}:{}", i.source_commit, i.file)])?;
    let raw = String::from_utf8(b).map_err(|_| "Markdown UTF-8")?;
    let path = root.join(file);
    let current = if path.exists() {
        Some(String::from_utf8(read_checked(root, file, 2 << 20)?).map_err(|_| "Markdown UTF-8")?)
    } else {
        None
    };
    let l = read_json(root, &i.source_commit, "Graph/layout.json");
    let e = read_json(root, &i.source_commit, "Graph/edges.json");
    Ok(
        json!({"record":i,"markdown":raw,"current":current,"metadata":meta(&l,&e,&i.file),"restoreTarget":file,"canRestore":!path.exists()}),
    )
}
pub fn restore(root: &Path, h: &History, file: &str, commit: &str) -> Result<()> {
    let v = preview(root, h, file, commit)?;
    if v["canRestore"] != true {
        return Err("Файл уже существует; перезапись запрещена".into());
    }
    if !card(file) {
        return Err("Некорректный путь карточки".into());
    }
    vault::ordinary_path(root,file,true)?;
    let mut parent = root.to_path_buf();
    for part in file.split('/').take(file.split('/').count() - 1) {
        parent.push(part);
        if !parent.exists() {
            fs::create_dir(&parent).map_err(|e| e.to_string())?;
        }
        let real = parent.canonicalize().map_err(|e| e.to_string())?;
        if !real.starts_with(root) || !real.is_dir() {
            return Err("Папка вне vault".into());
        }
        parent = real;
    }
    let raw = v["markdown"].as_str().ok_or("Нет данных")?;
    let p = root.join(file);
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(p)
        .map_err(|e| format!("Восстановление не выполнено: {e}"))?;
    f.write_all(raw.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}

fn check_storage(root: &Path) -> Result<()> {
    let text = git(root, &["count-objects", "-v"])?;
    let kb = text
        .lines()
        .filter_map(|l| l.split_once(": "))
        .filter(|(k, _)| *k == "size" || *k == "size-pack")
        .filter_map(|(_, s)| s.parse::<u64>().ok())
        .sum::<u64>();
    if kb > 512 * 1024 {
        return Err(
            "История достигла 512 МиБ. Новые автокоммиты приостановлены; старые данные сохранены."
                .into(),
        );
    }
    Ok(())
}
