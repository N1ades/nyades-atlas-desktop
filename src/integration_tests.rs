use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    fs,
    io::Cursor,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NUM: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "nyades-atlas-fixture-{}-{}-{}",
            std::process::id(),
            files::clock(),
            NUM.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        for f in ["Graph", "Notes", "Assets", "Maps", "Sources", "Workbench"] {
            fs::create_dir(path.join(f)).unwrap()
        }
        let r = path.canonicalize().unwrap();
        Self(r)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const ONE: &str = "---\nid: \"test-note\"\ntitle: \"Тест\"\ngroup: \"example\"\nkind: \"idea\"\ntags: []\nsummary: \"ok\"\nsource: \"\"\ntime: \"\"\nurl: \"\"\n---\n\n# Тест\n\nИсходный текст.";
fn write(p: &Path, f: &str, s: &str) {
    fs::write(p.join(f), s).unwrap()
}
fn init(p: &Path) {
    write(
        p,
        "Graph/index.json",
        r##"{"schemaVersion":1,"groups":[],"notes":[],"edges":[]}"##,
    );
    write(
        p,
        "Graph/layout.json",
        r##"{"groups":[{"id":"example","title":"Test","subtitle":"s","color":"#111111"}],"positions":{"test-note":{"x":14,"y":32}}}"##,
    );
    write(p, "Graph/edges.json", "[]");
    write(p, "Notes/test-note.md", ONE);
}
#[test]
fn real_watcher_note_before_rebuild_and_restart() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    let rx = watch::start(p).unwrap();
    let mut log = files::Log::default();
    files::delta(&mut log, files::scan(p).unwrap(), true, false, 1);
    write(
        p,
        "Notes/test-note.md",
        &ONE.replace("Исходный текст.", "Свежий текст."),
    );
    rx.recv_timeout(Duration::from_secs(8)).unwrap().unwrap();
    files::delta(&mut log, files::scan(p).unwrap(), false, false, 2);
    assert_eq!(log.events.len(), 1);
    assert_eq!(log.events[0].kind, "modified");
    let snap = vault::read_vault(p).unwrap();
    let n = &snap["graph"]["notes"][0];
    assert_eq!(n["body"], "Свежий текст.");
    assert_eq!(n["x"], 14);
    let c = p.join("log.test");
    files::save(&c, &log).unwrap();
    let mut saved = files::load(&c).unwrap();
    let p2 = p.join("Notes/other.md");
    fs::write(&p2, ONE.replace("test-note", "other")).unwrap();
    files::delta(&mut saved, files::scan(p).unwrap(), false, true, 3);
    files::save(&c, &saved).unwrap();
    assert_eq!(files::load(&c).unwrap().events.len(), 2);
    assert!(saved.events[1].offline);
    assert_eq!(
        vault::read_vault(p).unwrap()["graph"]["notes"]
            .as_array()
            .unwrap()
            .len(),
        2
    )
}
#[test]
fn attach_twice_preserves_note_image_preview_html_and_restart() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    let img = image::DynamicImage::new_rgba8(8, 4);
    let mut c = Cursor::new(Vec::new());
    img.write_to(&mut c, image::ImageFormat::Png).unwrap();
    let b = STANDARD.encode(c.into_inner());
    let add = |file: &str, v: &str| {
        attachment::attach(p, "Notes/test-note.md", "test-note", file, v).unwrap()
    };
    let a = add("Пример.png", &b);
    let second = add("Пример.png", &b);
    assert_ne!(a, second);
    let h = add(
        "design.html",
        &STANDARD.encode("<style>p{color:red}</style><p>Mockup</p>"),
    );
    let md = fs::read_to_string(p.join("Notes/test-note.md")).unwrap();
    assert!(md.starts_with(ONE));
    for rel in [&a, &second, &h] {
        assert!(md.contains(&format!("(../{rel})")));
        assert!(p.join(rel).is_file())
    }
    assert!(
        attachment::thumb(p, &a)
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert!(
        attachment::view(p, &a).unwrap()["image"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert!(
        attachment::view(p, &h).unwrap()["html"]
            .as_str()
            .unwrap()
            .contains("Mockup")
    );
    assert!(
        vault::read_vault(p).unwrap()["graph"]["notes"][0]["body"]
            .as_str()
            .unwrap()
            .contains(&a)
    );
    let detail = vault::detail(p, "Notes/test-note.md").unwrap();
    assert!(detail.path.ends_with(r"Notes\test-note.md"));
    assert!(detail.uri.contains("Notes%2Ftest-note.md"));
    assert!(attachment::attach(p, "Notes/test-note.md", "another", "x.png", &b).is_err());
    assert!(
        attachment::attach(
            p,
            "Notes/test-note.md",
            "test-note",
            "x.png",
            &STANDARD.encode("plain")
        )
        .is_err()
    );
}

#[test]
fn git_commits_restore_and_restart() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    let command = |args: &[&str]| {
        use std::os::windows::process::CommandExt;
        let o = std::process::Command::new("git")
            .current_dir(p)
            .creation_flags(0x08000000)
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    command(&["init", "-b", "main"]);
    command(&["config", "core.autocrlf", "false"]);
    let mut h = git_history::History::open(p);
    h.cache = Some(p.join("local-index.json"));
    // First actual snapshot is a Git commit with immutable blobs; never claims creation or author.
    let initial = vault::read_vault(p).unwrap();
    let c = git_history::commit(p, &initial["graph"]).unwrap().unwrap();
    h.refresh(p).unwrap();
    let rows = h.entries("Notes/test-note.md").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, "observed");
    assert_eq!(rows[0].author, "unknown");
    assert!(git_history::commit(p, &initial["graph"]).unwrap().is_none());
    write(
        p,
        "Notes/test-note.md",
        &ONE.replace("Исходный текст.", "Обновлённый текст."),
    );
    let s = vault::read_vault(p).unwrap();
    git_history::commit(p, &s["graph"]).unwrap().unwrap();
    h.refresh(p).unwrap();
    let rows = h.entries("Notes/test-note.md").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].kind, "modified");
    assert_eq!(rows[1].commit, c);
    let view = git_history::preview(p, &h, "Notes/test-note.md", &c).unwrap();
    assert_eq!(view["markdown"], ONE);
    assert_eq!(view["canRestore"], false);
    assert!(git_history::restore(p, &h, "Notes/test-note.md", &c).is_err());
    fs::remove_file(p.join("Notes/test-note.md")).unwrap();
    let s = vault::read_vault(p).unwrap();
    git_history::commit(p, &s["graph"]).unwrap().unwrap();
    h.refresh(p).unwrap();
    let tomb = h.entries("Notes/test-note.md").unwrap()[0].clone();
    assert_eq!(tomb.kind, "deleted");
    let mut restarted = git_history::History::open(p);
    restarted.cache = Some(p.join("new-index.json"));
    restarted.refresh(p).unwrap();
    assert_eq!(restarted.entries("Notes/test-note.md").unwrap().len(), 3);
    assert_eq!(
        git_history::preview(p, &restarted, "Notes/test-note.md", &tomb.commit).unwrap()["canRestore"],
        true
    );
    git_history::restore(p, &restarted, "Notes/test-note.md", &tomb.commit).unwrap();
    assert!(
        fs::read_to_string(p.join("Notes/test-note.md"))
            .unwrap()
            .contains("Обновлённый текст.")
    );
    assert!(git_history::restore(p, &restarted, "Notes/test-note.md", &tomb.commit).is_err());
    let s = vault::read_vault(p).unwrap();
    git_history::commit(p, &s["graph"]).unwrap().unwrap();
    restarted.refresh(p).unwrap();
    assert_eq!(restarted.entries("Notes/test-note.md").unwrap().len(), 4);
}

#[test]
fn nested_fixture_preserves_paths_and_git() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    for d in ["Notes/A/Shared/Deep", "Notes/B/Shared/Deep"] {
        fs::create_dir_all(p.join(d)).unwrap();
    }
    let a = "Notes/A/Shared/Deep/same.md";
    let b = "Notes/B/Shared/Deep/same.md";
    let moved = "Notes/A/Shared/Moved/same.md";
    write(
        p,
        a,
        &ONE.replace("test-note", "same")
            .replace("Исходный текст.", "Карточка A."),
    );
    write(
        p,
        b,
        &ONE.replace("test-note", "same")
            .replace("Исходный текст.", "Карточка B."),
    );
    let s = vault::read_vault(p).unwrap();
    let notes = s["graph"]["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 3);
    assert_eq!(
        notes
            .iter()
            .find(|n| n["path"] == "Notes/test-note.md")
            .unwrap()["id"],
        "test-note"
    );
    assert_eq!(
        notes
            .iter()
            .find(|n| n["path"] == "Notes/test-note.md")
            .unwrap()["x"],
        14
    );
    let aa = notes.iter().find(|n| n["path"] == a).unwrap();
    let bb = notes.iter().find(|n| n["path"] == b).unwrap();
    assert_ne!(aa["id"], bb["id"]);
    assert_eq!(aa["canonicalId"], "same");
    assert_eq!(bb["canonicalId"], "same");
    assert_ne!(aa["y"], bb["y"]);
    assert!(
        vault::detail(p, a)
            .unwrap()
            .path
            .ends_with(r"A\Shared\Deep\same.md")
    );
    assert!(
        vault::detail(p, b)
            .unwrap()
            .path
            .ends_with(r"B\Shared\Deep\same.md")
    );
    println!("NESTED_FIXTURE_JSON:{}",serde_json::to_string(&notes.iter().map(|n|json!({"id":n["id"],"canonicalId":n["canonicalId"],"group":n["group"],"path":n["path"],"x":n["x"],"y":n["y"]})).collect::<Vec<_>>()).unwrap());
    let command = |args: &[&str]| {
        use std::os::windows::process::CommandExt;
        let o = std::process::Command::new("git")
            .current_dir(p)
            .creation_flags(0x08000000)
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    command(&["init", "-b", "main"]);
    let mut h = git_history::History::open(p);
    h.cache = Some(p.join("history-fixture.json"));
    git_history::commit(p, &s["graph"]).unwrap().unwrap();
    h.refresh(p).unwrap();
    let mut log = files::Log::default();
    files::delta(&mut log, files::scan(p).unwrap(), true, false, 1);
    let rx = watch::start(p).unwrap();
    fs::rename(
        p.join("Notes/A/Shared/Deep"),
        p.join("Notes/A/Shared/Moved"),
    )
    .unwrap();
    rx.recv_timeout(Duration::from_secs(8)).unwrap().unwrap();
    files::delta(&mut log, files::scan(p).unwrap(), false, false, 2);
    assert!(
        log.events
            .iter()
            .any(|e| e.kind == "renamed" && e.path == moved && e.previous.as_deref() == Some(a))
    );
    let after = vault::read_vault(p).unwrap();
    assert!(
        after["graph"]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["path"] == moved)
    );
    assert!(
        !after["graph"]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["path"] == a)
    );
    git_history::commit(p, &after["graph"]).unwrap().unwrap();
    h.refresh(p).unwrap();
    assert_eq!(h.entries(moved).unwrap()[0].kind, "renamed");
    assert_eq!(h.entries(moved).unwrap().len(), 2);
    let past = h.entries(moved).unwrap()[1].clone();
    assert_eq!(past.file, a);
    assert!(
        git_history::preview(p, &h, moved, &past.commit).unwrap()["markdown"]
            .as_str()
            .unwrap()
            .contains("Карточка A.")
    );
    fs::remove_file(p.join(moved)).unwrap();
    fs::remove_dir(p.join("Notes/A/Shared/Moved")).unwrap();
    let after = vault::read_vault(p).unwrap();
    git_history::commit(p, &after["graph"]).unwrap().unwrap();
    h.refresh(p).unwrap();
    let tomb = h.entries(moved).unwrap()[0].clone();
    assert_eq!(tomb.kind, "deleted");
    let mut reopened = git_history::History::open(p);
    reopened.cache = Some(p.join("reopen-fixture.json"));
    reopened.refresh(p).unwrap();
    git_history::restore(p, &reopened, moved, &tomb.commit).unwrap();
    assert!(p.join(moved).is_file());
    assert!(git_history::restore(p, &reopened, moved, &tomb.commit).is_err());
    let b64 = STANDARD.encode("<p>Nested mockup</p>");
    let attached = attachment::attach(p, moved, "same", "mock.html", &b64).unwrap();
    assert!(
        fs::read_to_string(p.join(moved))
            .unwrap()
            .contains(&format!("../../../../{attached}"))
    );
    let re = vault::read_vault(p).unwrap();
    let restored = re["graph"]["notes"].as_array().unwrap();
    assert_eq!(restored.len(), 3);
    assert!(restored.iter().any(|n| n["path"] == moved));
    assert!(restored.iter().any(|n| n["path"] == b));
    assert!(
        restored
            .iter()
            .any(|n| n["path"] == "Notes/test-note.md" && n["x"] == 14)
    );
}

#[test]
fn attachment_survives_generated_footer_rebuild() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    let foot = "<!-- atlas:wikilinks -->\n\n## Связи\n\n- Служебное описание.\n";
    write(p, "Notes/test-note.md", &format!("{ONE}\n\n{foot}"));
    let b = STANDARD.encode("<section>Preview</section>");
    let a = attachment::attach(p, "Notes/test-note.md", "test-note", "preview.html", &b).unwrap();
    let raw = fs::read_to_string(p.join("Notes/test-note.md")).unwrap();
    assert!(raw.starts_with(ONE));
    assert!(raw.ends_with(foot));
    // The canonical generator discards only the marker and everything after it.
    let user = raw.split("<!-- atlas:wikilinks -->").next().unwrap();
    assert!(user.contains(&a));
    let second =
        attachment::attach(p, "Notes/test-note.md", "test-note", "preview.html", &b).unwrap();
    let raw = fs::read_to_string(p.join("Notes/test-note.md")).unwrap();
    let user = raw.split("<!-- atlas:wikilinks -->").next().unwrap();
    assert!(user.contains(&a) && user.contains(&second));
    assert!(raw.ends_with(foot));
}

#[test]
fn deep_link_validates_existing_canonical_path_without_window() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    let r = Ok(p.clone());
    let good = vec![
        "atlas".into(),
        "--open-card".into(),
        "Notes/test-note.md".into(),
    ];
    assert_eq!(
        requested_card(&r, &good).unwrap().unwrap(),
        "Notes/test-note.md"
    );
    for path in [
        "../../test-note.md",
        "C:/Users/key.md",
        "Notes/../test-note.md",
        "Notes/no-such.md",
        "Assets/test-note.md",
        "Notes/.secret/test-note.md",
    ] {
        let args = vec!["atlas".into(), "--open-card".into(), path.into()];
        assert!(requested_card(&r, &args).is_err(), "{path}")
    }
    let duplicate = vec![
        "--open-card".into(),
        "Notes/test-note.md".into(),
        "--open-card".into(),
        "Notes/test-note.md".into(),
    ];
    assert!(card_arg(&duplicate).is_err());
    assert!(card_arg(&["--open-card".into()]).is_err());
    assert!(card_arg(&["--background".into()]).unwrap().is_none());
    assert_eq!(
        location_for_card("Notes/test-note.md")["openPath"],
        "Notes/test-note.md"
    );
}

#[test]
fn private_files_are_never_auto_staged() {
    let f = Fixture::new();
    let p = &f.0;
    init(p);
    fs::create_dir(p.join("Secrets")).unwrap();
    write(p, ".gitignore", "/Secrets/\n");
    write(p, "Secrets/README.md", "fixture only");
    write(p, "Secrets/vault.kdbx", "synthetic; not a database");
    write(p, "Secrets/.atlas-sync-local", "old fixture flag");
    let git = |args: &[&str]| {
        let o = std::process::Command::new("git").current_dir(p).args(args).output().unwrap();
        assert!(o.status.success());
        String::from_utf8(o.stdout).unwrap()
    };
    git(&["init", "-b", "main"]);
    let snapshot = vault::read_vault(p).unwrap();
    assert!(!snapshot["filePaths"].as_array().unwrap().iter().any(|v|v.as_str().unwrap_or("").starts_with("Secrets/")));
    git_history::commit(p, &snapshot["graph"]).unwrap().unwrap();
    let tracked = git(&["ls-files"]);
    assert!(!tracked.contains("Secrets/"));
    assert!(p.join("Secrets/vault.kdbx").is_file());
}

fn compat_git(root:&Path,args:&[&str])->String{
    use std::os::windows::process::CommandExt;
    let out=std::process::Command::new("git").current_dir(root).creation_flags(0x08000000).args(args).output().unwrap();
    assert!(out.status.success(),"synthetic git {} failed",args[0]);String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
fn compat_init_tracked_cipher(p:&Path){
    init(p);fs::create_dir(p.join("Secrets")).unwrap();
    fs::write(p.join("Secrets/vault.kdbx"),b"fictional opaque frame, not an actual encrypted database A").unwrap();
    fs::write(p.join("Secrets/README.md"),b"fictional store instructions").unwrap();
    compat_git(p,&["init","-b","main"]);
    compat_git(p,&["add","--","Graph/layout.json","Graph/edges.json","Notes/test-note.md","Secrets/vault.kdbx","Secrets/README.md"]);
    compat_git(p,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-m","Synthetic initial"]);
}
#[test]
fn compatibility_default_local_history_preserves_existing_opaque_tracked_store(){
    let f=Fixture::new();let p=&f.0;compat_init_tracked_cipher(p);
    let prior=compat_git(p,&["rev-parse","HEAD"]);
    fs::write(p.join("Secrets/vault.kdbx"),b"fictional opaque changed frame B").unwrap();
    fs::write(p.join("Notes/test-note.md"),format!("{ONE}\n\nOrdinary fictional revision")).unwrap();
    let snap=vault::read_vault(p).unwrap();
    let saved=git_history::commit(p,&snap["graph"]);
    assert!(saved.is_ok(),"ordinary note history must work with an existing excluded opaque store: {:?}",saved.err());
    assert_ne!(compat_git(p,&["rev-parse","HEAD"]),prior);
    assert_eq!(compat_git(p,&["diff","--name-only","HEAD^","HEAD"]),"Notes/test-note.md");
    assert_eq!(fs::read(p.join("Secrets/vault.kdbx")).unwrap(),b"fictional opaque changed frame B");
    assert!(compat_git(p,&["status","--porcelain","--","Secrets/vault.kdbx"]).contains("Secrets/vault.kdbx"));
}

#[test]
fn compatibility_active_filter_attributes_pause_ordinary_automatic_history(){
    let f=Fixture::new();let p=&f.0;compat_init_tracked_cipher(p);
    let before=compat_git(p,&["rev-parse","HEAD"]);
    fs::write(p.join(".gitattributes"),"Notes/*.md filter=fictional-unsupported\n").unwrap();
    fs::write(p.join("Notes/test-note.md"),format!("{ONE}\nOrdinary fixture revision.")).unwrap();
    let snap=vault::read_vault(p).unwrap();
    let err=git_history::commit(p,&snap["graph"]).unwrap_err();
    assert!(err.contains("external filters"));
    assert_eq!(compat_git(p,&["rev-parse","HEAD"]),before);
    assert!(compat_git(p,&["diff","--cached","--name-only"]).is_empty());
    assert!(vault::ordinary_path(p,"Notes/test-note.md",false).is_ok());
    assert!(vault::ordinary_path(p,"Notes/missing.md",true).is_ok());
    assert!(vault::ordinary_path(p,"../outside.md",true).is_err());
    assert!(git_history::validate_git_storage(p).is_ok());
}
#[test]
fn compatibility_staged_excluded_store_blocks_automatic_commit_without_reset(){
    let f=Fixture::new();let p=&f.0;compat_init_tracked_cipher(p);
    let prior=compat_git(p,&["rev-parse","HEAD"]);
    fs::write(p.join("Secrets/vault.kdbx"),b"fictional staged opaque frame C").unwrap();
    compat_git(p,&["add","--","Secrets/vault.kdbx"]);
    fs::write(p.join("Notes/test-note.md"),format!("{ONE}\n\nOrdinary fictional revision")).unwrap();
    let snap=vault::read_vault(p).unwrap();
    assert!(git_history::commit(p,&snap["graph"]).is_err());
    assert_eq!(compat_git(p,&["rev-parse","HEAD"]),prior);
    assert_eq!(compat_git(p,&["diff","--cached","--name-only"]),"Secrets/vault.kdbx");
    assert_eq!(fs::read(p.join("Secrets/vault.kdbx")).unwrap(),b"fictional staged opaque frame C");
}

#[test]
fn compatibility_explicit_preserve_commits_only_existing_valid_opaque_ciphertext(){
    let f=Fixture::new();let p=&f.0;compat_init_tracked_cipher(p);
    let first=ciphertext::synthetic_fixture();fs::write(p.join(ciphertext::DATABASE),&first).unwrap();
    compat_git(p,&["add","--",ciphertext::DATABASE]);compat_git(p,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-m","Existing fictional framing"]);
    let mut next=first.clone();let pos=next.len()-68;next[pos]^=1;assert!(ciphertext::verify_blob(&next).is_ok());
    fs::write(p.join(ciphertext::DATABASE),&next).unwrap();
    fs::write(p.join("Secrets/other-fixture.txt"),"Never stage this synthetic path").unwrap();
    fs::write(p.join("Notes/test-note.md"),format!("{ONE}\n\nOrdinary fictional revision")).unwrap();
    let snap=vault::read_vault(p).unwrap();
    assert!(git_history::commit_with_mode(p,&snap["graph"],sync_compat::EncryptedMode::PreserveExistingCiphertext).is_ok());
    let changed=compat_git(p,&["diff","--name-only","HEAD^","HEAD"]);
    assert!(changed.contains(ciphertext::DATABASE));assert!(changed.contains("Notes/test-note.md"));assert!(!changed.contains("other-fixture"));
    assert_eq!(fs::read(p.join(ciphertext::DATABASE)).unwrap(),next);
    assert!(compat_git(p,&["status","--porcelain","--","Secrets/other-fixture.txt"]).contains("??"));
}

#[test]
fn compatibility_explicit_mode_never_stages_missing_or_invalid_ciphertext(){
    let f=Fixture::new();let p=&f.0;compat_init_tracked_cipher(p);
    let prev=compat_git(p,&["rev-parse","HEAD"]);
    fs::write(p.join(ciphertext::DATABASE),b"fictional invalid frame").unwrap();
    let snap=vault::read_vault(p).unwrap();
    assert!(git_history::commit_with_mode(p,&snap["graph"],sync_compat::EncryptedMode::PreserveExistingCiphertext).is_err());
    assert_eq!(compat_git(p,&["rev-parse","HEAD"]),prev);
    assert!(compat_git(p,&["diff","--cached","--name-only"]).is_empty());
}
