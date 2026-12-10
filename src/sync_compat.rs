use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{path::{Path,PathBuf},fs,io::{Read,Write},os::windows::fs::MetadataExt};
use sha2::{Digest,Sha256};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

type R<T>=Result<T,String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="kebab-case")]
pub(crate) enum EncryptedMode {#[default] LocalOnly, PreserveExistingCiphertext}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RemoteIdentity {owner:String, repo:String, url:String}
impl RemoteIdentity{
 pub(crate) fn from_existing(fetch:&str,push:&str)->R<Self>{
  if fetch!=push{return Err("The existing GitHub fetch and push destinations differ".into())}
  let rest=fetch.strip_prefix("https://github.com/").ok_or("Only an existing HTTPS GitHub origin is supported")?;
  let (owner,repo)=rest.split_once('/').ok_or("Expected GitHub owner/repository")?;
  let repo=repo.strip_suffix(".git").unwrap_or(repo);
  if owner.is_empty()||owner.len()>39||owner.starts_with('-')||owner.ends_with('-')||!owner.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-')||
     repo.is_empty()||repo.len()>100||repo=="."||repo==".."||!repo.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)){
      return Err("Invalid or ambiguous GitHub repository identity".into())
  }
  Ok(Self{owner:owner.into(),repo:repo.into(),url:fetch.into()})
 }
 pub(crate) fn private_id(&self,v:&Value)->R<String>{
  if v["isPrivate"]!=true||v["visibility"]!="PRIVATE"||!v["nameWithOwner"].as_str().is_some_and(|n|n.eq_ignore_ascii_case(&self.name())){
   return Err("Existing origin is not the verified private GitHub repository".into())
  }
  let id=v["id"].as_str().filter(|s|valid_repo_id(s)).ok_or("Immutable GitHub repository identity is unavailable")?;
  Ok(id.into())
 }
 fn name(&self)->String{format!("{}/{}",self.owner,self.repo)}
 fn valid(&self)->bool{Self::from_existing(&self.url,&self.url).ok().as_ref()==Some(self)}
}
fn valid_repo_id(s:&str)->bool{!s.is_empty()&&s.len()<=200&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-+/=".contains(&b))}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preference {schema: u8, vault_key:String, remote:RemoteIdentity, repository_id:String, encrypted:EncryptedMode}
impl Preference{
 pub(crate) fn new(root:&Path,remote:RemoteIdentity,repository_id:String,mode:EncryptedMode)->R<Self>{
  if !remote.valid()||!valid_repo_id(&repository_id){return Err("Invalid existing repository identity".into())}
  Ok(Self{schema:2,vault_key:root_key(root)?,remote,repository_id,encrypted:mode})
 }
 pub(crate) fn matches(&self,root:&Path,remote:&RemoteIdentity)->bool{
  self.schema==2&&valid_repo_id(&self.repository_id)&&self.remote.valid()&&&self.remote==remote&&root_key(root).ok().as_ref()==Some(&self.vault_key)
 }
 pub(crate) fn mode(&self)->EncryptedMode{self.encrypted}
 fn valid_root(&self,root:&Path)->bool{self.matches(root,&self.remote)}
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all="kebab-case")]
pub(crate) enum Assessment {NeedsEncryptedDecision, NeedsRemoteOptIn, PreferenceMismatch, UnsupportedTracked, MissingExistingCiphertext, LocalCompatible}
const CIPHER:&str="Secrets/vault.kdbx";
const PRIOR_MARKER:&str="Secrets/.atlas-sync-local";
fn root_key(root:&Path)->R<String>{
 let canonical=root.canonicalize().map_err(|_|"Cannot identify the existing vault root")?;
 Ok(format!("{:x}",Sha256::digest(canonical.to_string_lossy().to_lowercase().as_bytes())))
}
pub(crate) fn assess_metadata(root:&Path,tracked:&[String],prior_marker:bool,remote:Option<&RemoteIdentity>,pref:Option<&Preference>)->Assessment{
 if tracked.iter().any(|p|!crate::git_history::allowed(p)&&!crate::git_history::protected_secret(p)){return Assessment::UnsupportedTracked}
 let Some(p)=pref else{
  return if prior_marker{Assessment::NeedsEncryptedDecision}else if remote.is_some(){Assessment::NeedsRemoteOptIn}else{Assessment::LocalCompatible};
 };
 if !remote.is_some_and(|r|p.matches(root,r)){return Assessment::PreferenceMismatch}
 if p.encrypted==EncryptedMode::PreserveExistingCiphertext&&!tracked.iter().any(|n|n==CIPHER){return Assessment::MissingExistingCiphertext}
 Assessment::LocalCompatible
}
fn preference_path(root:&Path)->R<PathBuf>{
 crate::files::cache_path(root).map(|p|p.with_extension("sync.json")).ok_or("Local preference storage unavailable".into())
}
fn check_pref_parent(path:&Path,root:&Path)->R<()>{
 let parent=path.parent().ok_or("Local preference parent missing")?.canonicalize().map_err(|_|"Cannot resolve local preference storage")?;
 let vault=root.canonicalize().map_err(|_|"Cannot resolve vault")?;
 if parent.starts_with(&vault){return Err("Sync preference must remain outside the vault".into())}
 Ok(())
}
fn plain_file(path:&Path)->R<()>{
 let m=fs::symlink_metadata(path).map_err(|_|"Local preference unavailable")?;
 if !m.is_file()||m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err("Local preference must be an ordinary file".into())}
 Ok(())
}
fn load_from(path:&Path,root:&Path)->R<Option<Preference>>{
 if !path.try_exists().map_err(|_|"Cannot inspect sync preference")?{return Ok(None)}
 check_pref_parent(path,root)?;plain_file(path)?;
 let mut bytes=Vec::new();fs::File::open(path).map_err(|_|"Cannot read local sync preference")?.take(8193).read_to_end(&mut bytes).map_err(|_|"Cannot read local sync preference")?;
 if bytes.len()>8192{return Err("Local sync preference too large".into())}
 let p:Preference=serde_json::from_slice(&bytes).map_err(|_|"Invalid local sync preference")?;
 if !p.valid_root(root){return Err("Sync preference belongs to a different vault or invalid origin".into())}
 Ok(Some(p))
}
fn save_to(path:&Path,root:&Path,pref:&Preference)->R<()>{
 if !pref.valid_root(root){return Err("Sync preference belongs to another vault".into())}
 check_pref_parent(path,root)?;
 if path.try_exists().map_err(|_|"Cannot inspect local sync preference")?{plain_file(path)?;load_from(path,root)?;}
 let data=serde_json::to_vec_pretty(pref).map_err(|_|"Cannot encode sync preference")?;
 let temp=path.with_extension(format!("sync-{}.tmp",std::process::id()));
 let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|_|"Cannot create local sync preference staging")?;
 if f.write_all(&data).and_then(|_|f.sync_all()).is_err(){drop(f);let _=fs::remove_file(&temp);return Err("Cannot write local sync preference".into())}
 drop(f);
 if let Err(_)=fs::rename(&temp,path){let _=fs::remove_file(&temp);return Err("Cannot atomically save local sync preference".into())}
 Ok(())
}
pub(crate) fn load(root:&Path)->R<Option<Preference>>{load_from(&preference_path(root)?,root)}
fn lock_path(path:&Path,root:&Path)->R<fs::File>{
 use std::os::windows::fs::OpenOptionsExt;
 fs::create_dir_all(path.parent().ok_or("Local sync lock parent missing")?).map_err(|_|"Cannot create local sync lock folder")?;
 check_pref_parent(path,root)?;
 if path.try_exists().map_err(|_|"Cannot inspect sync lock")?{plain_file(path)?;}
 let file=fs::OpenOptions::new().read(true).write(true).create(true).share_mode(0).open(path).map_err(|_|"Another Atlas operation is active; retry after it finishes")?;
 let m=file.metadata().map_err(|_|"Cannot inspect opened sync lock")?;
 if !m.is_file()||m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err("Invalid local sync lock".into())}
 Ok(file)
}
pub(crate) fn operation_lock(root:&Path)->R<fs::File>{lock_path(&preference_path(root)?.with_extension("sync.lock"),root)}
fn has_preference(root:&Path)->R<bool>{
 let path=preference_path(root)?;
 path.try_exists().map_err(|_|"Cannot inspect local sync preference".into())
}
fn revoke_at(path:&Path,root:&Path)->R<()>{
 if !path.try_exists().map_err(|_|"Cannot inspect local sync preference")?{return Ok(())}
 check_pref_parent(path,root)?;plain_file(path)?;
 fs::remove_file(path).map_err(|_|"Cannot disable local sync preference".into())
}


#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::json;
 fn remote()->RemoteIdentity{RemoteIdentity::from_existing("https://github.com/example-org/atlas-vault.git","https://github.com/example-org/atlas-vault.git").unwrap()}
 #[test]fn only_exact_existing_https_github_identity_and_private_metadata(){
  let r=remote();
  assert_eq!(r.private_id(&json!({"id":"R_fixture","nameWithOwner":"example-org/atlas-vault","isPrivate":true,"visibility":"PRIVATE"})).unwrap(),"R_fixture");
  for v in [json!({"nameWithOwner":"example-org/atlas-vault","isPrivate":false,"visibility":"PUBLIC"}),json!({"nameWithOwner":"different/atlas-vault","isPrivate":true,"visibility":"PRIVATE"}),json!({"nameWithOwner":"example-org/atlas-vault","isPrivate":true,"visibility":"INTERNAL"})]{assert!(r.private_id(&v).is_err())}
  for x in ["file:///synthetic","http://github.com/example-org/atlas-vault.git","https://github.com.evil/example-org/atlas-vault.git","https://someone@github.com/example-org/atlas-vault.git","https://github.com/example-org/../atlas-vault.git","https://github.com/example-org/atlas-vault.git?x=1","https://github.com/example-org/atlas-vault.git\nhttps://github.com/other/other.git"]{assert!(RemoteIdentity::from_existing(x,x).is_err(),"{x}")}
  assert!(RemoteIdentity::from_existing(&r.url,"https://github.com/other/atlas-vault.git").is_err());
 }
 #[test]fn previous_encrypted_mode_requires_explicit_decision_and_bound_identity(){
  let root=std::env::temp_dir().canonicalize().unwrap();let r=remote();
  let tracked=vec!["Notes/example.md".into(),"Secrets/vault.kdbx".into(),"Secrets/README.md".into()];
  assert_eq!(assess_metadata(&root,&tracked,true,Some(&r),None),Assessment::NeedsEncryptedDecision);
  assert_eq!(assess_metadata(&root,&tracked,false,Some(&r),None),Assessment::NeedsRemoteOptIn);
  let p=Preference::new(&root,r.clone(),"R_fixture".into(),EncryptedMode::LocalOnly).unwrap();
  assert!(p.matches(&root,&r));
  assert_eq!(assess_metadata(&root,&tracked,true,Some(&r),Some(&p)),Assessment::LocalCompatible);
  let other=RemoteIdentity::from_existing("https://github.com/example-org/other.git","https://github.com/example-org/other.git").unwrap();
  assert!(!p.matches(&root,&other));
  assert_eq!(assess_metadata(&root,&tracked,true,Some(&other),Some(&p)),Assessment::PreferenceMismatch);
  let p2=Preference::new(&root,r.clone(),"R_fixture".into(),EncryptedMode::PreserveExistingCiphertext).unwrap();
  assert_eq!(assess_metadata(&root,&tracked,true,Some(&r),Some(&p2)),Assessment::LocalCompatible);
  assert_eq!(assess_metadata(&root,&["Notes/example.md".into()],true,Some(&r),Some(&p2)),Assessment::MissingExistingCiphertext);
 }
}
fn optional_config(root:&Path,key:&str)->R<Option<String>>{
 use crate::git_history as git;
 let out=git::run(root,"git",&["config","--local","--get-all",key])?;
 match out.status.code(){
  Some(0)=>String::from_utf8(out.stdout).map(|s|Some(s.trim().into())).map_err(|_|"Invalid local Git config".into()),
  Some(1)=>Ok(None),_=>Err("Cannot inspect existing Git origin".into())
 }
}
fn existing_origin(root:&Path)->R<Option<RemoteIdentity>>{
 use crate::git_history as git;
 git::is_local_root(root)?;
 if !git::git(root,&["remote"])?.lines().any(|s|s=="origin"){return Ok(None)}
 let fetch=optional_config(root,"remote.origin.url")?.ok_or("Existing origin URL missing")?;
 let push=optional_config(root,"remote.origin.pushurl")?.unwrap_or_else(||fetch.clone());
 let effective_fetch=git::git(root,&["remote","get-url","--all","origin"])?;
 let effective_push=git::git(root,&["remote","get-url","--push","--all","origin"])?;
 if fetch!=effective_fetch||push!=effective_push{return Err("Existing origin URL rewriting is unsupported".into())}
 // Inspect only config key names, never values of credential/header settings.
 let unsafe_names=git::run(root,"git",&["config","--name-only","--get-regexp",r"^(remote\.origin\.(receivepack|uploadpack|proxy|vcs|mirror|push)|http(\..+)?\.(sslverify|extraheader)|url\..+\.(insteadof|pushinsteadof))$"])?;
 if unsafe_names.status.success()||unsafe_names.status.code()!=Some(1){return Err("Existing Git transport requires manual review".into())}
 let extra=git::run(root,"git",&["config","--local","--name-only","--get-regexp",r"^(credential\.|include(if)?\.|core\.(worktree|attributesfile)|extensions\.)"])?;
 if extra.status.code()!=Some(1){return Err("Local Git configuration requires manual review".into())}
 Ok(Some(RemoteIdentity::from_existing(&fetch,&push)?))
}
fn local_metadata(root:&Path)->R<(Vec<String>,bool)>{
 use crate::git_history as git;
 git::is_local_root(root)?;
 if git::git(root,&["symbolic-ref","--short","HEAD"])?!="main"{return Err("Only the existing main branch is supported".into())}
 let tracked=git::csv(root,&["ls-files","-z"])?;
 // Marker existence only; never inspect old marker or encrypted contents.
 Ok((tracked,root.join(PRIOR_MARKER).is_file()))
}
pub(crate) fn compatibility_status(root:&Path)->R<Value>{
 let present=has_preference(root)?;
 let local=local_metadata(root);let origin=existing_origin(root);let pref=load(root);
 let (tracked,marker)=local.as_ref().map(|(t,m)|(t.as_slice(),*m)).unwrap_or((&[],false));
 let remote=origin.as_ref().ok().and_then(Option::as_ref);
 let saved=pref.as_ref().ok().and_then(Option::as_ref);
 let error=local.as_ref().err().or_else(||origin.as_ref().err()).or_else(||pref.as_ref().err());
 let assessment=if error.is_some(){Assessment::PreferenceMismatch}else{assess_metadata(root,tracked,marker,remote,saved)};
 Ok(serde_json::json!({"assessment":assessment,"existingOrigin":remote.map(RemoteIdentity::name),"priorEncryptedPreference":marker,"existingCipherTracked":tracked.iter().any(|n|n==CIPHER),"configured":present,"enabled":saved.is_some()&&assessment==Assessment::LocalCompatible,"mode":saved.map(Preference::mode),"remoteVisibilityVerified":false,"error":error}))
}
pub(crate) fn configured(root:&Path)->R<Option<Preference>>{
 let Some(pref)=load(root)? else{return Ok(None)};
 let (tracked,marker)=local_metadata(root)?;
 let origin=existing_origin(root)?;
 if assess_metadata(root,&tracked,marker,origin.as_ref(),Some(&pref))!=Assessment::LocalCompatible{return Err("Saved sync preference no longer matches this vault or existing origin".into())}
 Ok(Some(pref))
}
pub(crate) fn prior_encrypted_choice(root:&Path)->bool{root.join(PRIOR_MARKER).is_file()}

trait SyncTransport{
 fn verify_private(&self,remote:&RemoteIdentity)->R<String>;
 fn remote_head(&self,root:&Path,remote:&RemoteIdentity)->R<String>;
 fn push_fast_forward(&self,root:&Path,remote:&RemoteIdentity,head:&str)->R<()>;
}
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum SyncOutcome{AlreadyCurrent,Synced}
fn tree_blob(root:&Path,commit:&str,path:&str)->R<Option<String>>{
 use crate::git_history as git;
 let entries=git::csv(root,&["ls-tree","-z",commit,"--",path])?;
 if entries.is_empty(){return Ok(None)}
 if entries.len()!=1{return Err("Unexpected outgoing Git tree entry".into())}
 let (meta,name)=entries[0].split_once('\t').ok_or("Invalid outgoing Git tree entry")?;
 let parts:Vec<_>=meta.split_whitespace().collect();
 if name!=path||parts.len()!=3||!matches!(parts[0],"100644"|"100755")||parts[1]!="blob"||!git::commit_id(parts[2]){return Err("Sync refuses nonordinary outgoing Git entries".into())}
 Ok(Some(parts[2].into()))
}
fn checked_blob(root:&Path,oid:&str,limit:u64)->R<Vec<u8>>{
 use crate::git_history as git;
 let size=git::git(root,&["cat-file","-s",oid])?.parse::<u64>().map_err(|_|"Invalid outgoing Git blob size")?;
 if size>limit{return Err("Sync refuses oversized outgoing content".into())}
 let bytes=git::git_bytes(root,&["cat-file","blob",oid])?;
 if bytes.len()as u64!=size{return Err("Outgoing Git blob size mismatch".into())}
 Ok(bytes)
}
fn audit_outgoing(root:&Path,from:&str,head:&str,mode:EncryptedMode)->R<()>{
 use crate::git_history as git;
 use crate::ciphertext;
 if !git::commit_id(from)||!git::commit_id(head){return Err("Invalid audited commit identity".into())}
 let span=format!("{from}..{head}");
 let list=git::git(root,&["rev-list","--reverse",&span])?;
 if list.lines().count()>5000{return Err("Outgoing history exceeds automatic audit scope".into())}
 let mut verified_baseline=false;
 for commit in list.lines(){
  if !git::commit_id(commit){return Err("Invalid outgoing commit identity".into())}
  let paths=git::csv(root,&["diff-tree","--root","-m","--no-renames","--no-ext-diff","--no-textconv","--no-commit-id","--name-only","-r","-z",commit])?;
  for path in paths{
   let opaque=git::protected_secret(&path);
   if opaque&&(mode!=EncryptedMode::PreserveExistingCiphertext||path!=CIPHER){return Err("Sync blocked: outgoing history contains an excluded root secret path".into())}
   if !opaque&&!git::allowed(&path){return Err("Sync blocked: outgoing history contains an excluded path".into())}
   let object=tree_blob(root,commit,&path)?;
   if opaque{
    if !verified_baseline{
     let prior=tree_blob(root,from,CIPHER)?.ok_or("Ciphertext sync may only preserve an already-existing remote tracked file")?;
     ciphertext::verify_blob(&checked_blob(root,&prior,ciphertext::MAX)?)?;
     verified_baseline=true;
    }
    let oid=object.ok_or("Ciphertext deletion is not permitted by automatic sync")?;
    ciphertext::verify_blob(&checked_blob(root,&oid,ciphertext::MAX)?)?;
    continue
   }
   let Some(oid)=object else{continue};
   let limit=if git::attachment(&path){16<<20}else{4<<20};
   if !git::attachment(&path)||path.ends_with(".html")||path.ends_with(".htm"){
    git::check_text(&path,&checked_blob(root,&oid,limit)?)?;
   }else{
    let size=git::git(root,&["cat-file","-s",&oid])?.parse::<u64>().map_err(|_|"Invalid outgoing Git blob size")?;
    if size>limit{return Err("Sync refuses oversized outgoing attachment".into())}
   }
  }
 }
 Ok(())
}
fn verify_bound<T:SyncTransport>(pref:&Preference,t:&T)->R<()>{
 if t.verify_private(&pref.remote)?!=pref.repository_id{return Err("Private repository identity changed; renew explicit opt-in".into())} Ok(())
}
fn sync_with<T:SyncTransport>(root:&Path,pref:&Preference,t:&T)->R<SyncOutcome>{
 use crate::git_history as git;
 if !pref.valid_root(root){return Err("Sync opt-in is not bound to this vault".into())}
 git::validate_git_storage(root)?;
 git::is_local_root(root)?;
 if git::git(root,&["symbolic-ref","--short","HEAD"])?!="main"{return Err("Sync supports the existing main branch only".into())}
 if git::csv(root,&["diff","--cached","--name-only","-z"])?.iter().any(|p|git::protected_secret(p)){return Err("Sync paused: an excluded path is staged".into())}
 verify_bound(pref,t)?;
 let head=git::git(root,&["rev-parse","HEAD"])?;
 let remote=t.remote_head(root,&pref.remote)?;
 if !git::commit_id(&head)||!git::commit_id(&remote){return Err("Existing remote commit unavailable".into())}
 if head==remote{return Ok(SyncOutcome::AlreadyCurrent)}
 let ancestor=git::run(root,"git",&["merge-base","--is-ancestor",&remote,&head])?;
 if !ancestor.status.success(){return Err("Remote advanced or diverged; local history preserved; no automatic fetch or merge".into())}
 audit_outgoing(root,&remote,&head,pref.mode())?;
 if git::git(root,&["rev-parse","HEAD"])?!=head{return Err("Local history changed while auditing; retry".into())}
 git::validate_git_storage(root)?;
 git::is_local_root(root)?;
 verify_bound(pref,t)?;
 t.push_fast_forward(root,&pref.remote,&head)?;
 verify_bound(pref,t)?;
 if t.remote_head(root,&pref.remote)?!=head{return Err("Push readback differs; local commit retained".into())}
 Ok(SyncOutcome::Synced)
}

// Production network boundary: only trusted installed tools, verified existing HTTPS GitHub origin.
// No test/local transport is available outside cfg(test).
struct GitHubTransport<'a>{root:&'a Path}
fn trusted_tool(name:&str)->R<PathBuf>{
 let base=std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(||PathBuf::from(r"C:\Program Files")).canonicalize().map_err(|_|"Trusted tool folder unavailable")?;
 let rel=match name{"git"=>"Git/cmd/git.exe","gh"=>"GitHub CLI/gh.exe",_=>return Err("Unknown sync tool".into())};
 let file=base.join(rel).canonicalize().map_err(|_|"Install Git for Windows and GitHub CLI before enabling sync")?;
 if !file.starts_with(&base){return Err("Trusted sync tool escaped its installation folder".into())}
 plain_file(&file)?;
 Ok(file)
}
pub(crate) fn standard_git()->Option<PathBuf>{trusted_tool("git").ok()}
fn bounded_tool(root:&Path,name:&str,args:&[&str],seconds:u64)->R<String>{
 use std::{process::{Command,Stdio},os::windows::process::CommandExt,time::{Duration,Instant},thread,sync::mpsc};
 let mut c=Command::new(trusted_tool(name)?);
 c.current_dir(root).creation_flags(0x08000000).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
 for key in ["GIT_DIR","GIT_WORK_TREE","GIT_INDEX_FILE","GIT_COMMON_DIR","GIT_OBJECT_DIRECTORY","GIT_ALTERNATE_OBJECT_DIRECTORIES","GIT_CONFIG_COUNT","GIT_CONFIG_PARAMETERS","GIT_CONFIG_GLOBAL","GIT_CONFIG_SYSTEM","GIT_CONFIG_NOSYSTEM","GIT_CONFIG","GIT_EXEC_PATH","GIT_SSL_NO_VERIFY","GIT_SSH","GIT_SSH_COMMAND","GIT_PROXY_COMMAND","GIT_ASKPASS","SSH_ASKPASS"]{c.env_remove(key);}
 c.env("GIT_NO_REPLACE_OBJECTS","1").env("GIT_TERMINAL_PROMPT","0").env("GCM_INTERACTIVE","Never").env("GH_PROMPT_DISABLED","1").env("GH_HOST","github.com").env("GIT_HTTP_LOW_SPEED_LIMIT","1024").env("GIT_HTTP_LOW_SPEED_TIME","15");
 if name=="git"{
  c.args(["-c","protocol.allow=never","-c","protocol.https.allow=always","-c","http.sslVerify=true","-c","http.followRedirects=false","-c","core.hooksPath=NUL","-c","core.fsmonitor=false","-c","push.followTags=false","-c","push.recurseSubmodules=no"]);
 }
 let mut child=c.args(args).spawn().map_err(|_|"Cannot start trusted sync tool")?;
 let stdout=child.stdout.take().ok_or("Sync tool output unavailable")?;
 let (tx,rx)=mpsc::channel();thread::spawn(move||{let mut b=Vec::new();let result=stdout.take(2*1024*1024+1).read_to_end(&mut b).map(|_|b);let _=tx.send(result);});
 let deadline=Instant::now()+Duration::from_secs(seconds);
 let exit=loop{
  match child.try_wait(){Ok(Some(x))=>break x,Ok(None)=>{},Err(_)=>{let _=child.kill();let _=child.wait();return Err("Cannot wait for sync tool".into())}}
  if Instant::now()>=deadline{let _=child.kill();let _=child.wait();return Err("Sync network operation timed out; local history preserved".into())}
  thread::sleep(Duration::from_millis(100));
 };
 if !exit.success(){return Err("Private GitHub verification or sync request failed; local history preserved".into())}
 let bytes=rx.recv_timeout(Duration::from_secs(2)).map_err(|_|"Sync output did not complete")?.map_err(|_|"Cannot read sync output")?;
 if bytes.len()>2*1024*1024{return Err("Sync metadata output too large".into())}
 String::from_utf8(bytes).map(|s|s.trim().into()).map_err(|_|"Invalid sync metadata encoding".into())
}
impl GitHubTransport<'_>{
 fn verify_origin(&self,expected:&RemoteIdentity)->R<()>{
  if existing_origin(self.root)?.as_ref()!=Some(expected){return Err("Existing GitHub origin changed; sync disabled until new explicit approval".into())}
  Ok(())
 }
}
impl SyncTransport for GitHubTransport<'_>{
 fn verify_private(&self,remote:&RemoteIdentity)->R<String>{
  self.verify_origin(remote)?;
  let value=bounded_tool(self.root,"gh",&["repo","view",&remote.name(),"--json","id,nameWithOwner,visibility,isPrivate"],20)?;
  let meta:Value=serde_json::from_str(&value).map_err(|_|"Invalid GitHub repository verification")?;
  remote.private_id(&meta)
 }
 fn remote_head(&self,root:&Path,remote:&RemoteIdentity)->R<String>{
  if root!=self.root{return Err("Sync vault changed".into())}self.verify_origin(remote)?;
  let response=bounded_tool(root,"git",&["ls-remote","--refs",&remote.url,"refs/heads/main"],45)?;
  let (oid,reference)=response.split_once('\t').ok_or("Existing main is unavailable")?;
  if reference!="refs/heads/main"||!crate::git_history::commit_id(oid){return Err("Unexpected remote main identity".into())}
  Ok(oid.into())
 }
 fn push_fast_forward(&self,root:&Path,remote:&RemoteIdentity,head:&str)->R<()>{
  if root!=self.root||!crate::git_history::commit_id(head){return Err("Invalid audited sync target".into())}
  self.verify_origin(remote)?;
  bounded_tool(root,"git",&["push","--no-verify","--no-follow-tags","--recurse-submodules=no","--porcelain",&remote.url,&format!("{head}:refs/heads/main")],120).map(|_|())
 }
}
pub(crate) fn enable(root:&Path,confirmed_origin:&str,mode:EncryptedMode)->R<()>{
 let _exclusive=operation_lock(root)?;
 crate::git_history::validate_git_storage(root)?;
 trusted_tool("git")?;trusted_tool("gh")?;
 let (tracked,marker)=local_metadata(root)?;
 let origin=existing_origin(root)?.ok_or("Configure the private GitHub origin outside Atlas first")?;
 if origin.name()!=confirmed_origin{return Err("Confirm the exact existing repository before enabling sync".into())}
 let repository_id=GitHubTransport{root}.verify_private(&origin)?;
 let pref=Preference::new(root,origin.clone(),repository_id,mode)?;
 if assess_metadata(root,&tracked,marker,Some(&origin),Some(&pref))!=Assessment::LocalCompatible{return Err("Selected mode is not compatible with the existing Git history".into())}
 if mode==EncryptedMode::PreserveExistingCiphertext{crate::ciphertext::verify_file(root)?;}
 verify_bound(&pref,&GitHubTransport{root})?;
 let path=preference_path(root)?;fs::create_dir_all(path.parent().ok_or("Local preference folder missing")?).map_err(|_|"Cannot create local preference folder")?;
 save_to(&path,root,&pref)
}
pub(crate) fn disable(root:&Path)->R<()>{
 let _exclusive=operation_lock(root)?;
 revoke_at(&preference_path(root)?,root)
}
pub(crate) fn sync_configured(root:&Path,pref:&Preference)->R<SyncOutcome>{
 trusted_tool("git")?;trusted_tool("gh")?;
 if configured(root)?.as_ref()!=Some(pref){return Err("Local sync preference changed; retry".into())}
 sync_with(root,pref,&GitHubTransport{root})
}
pub(crate) fn sync_now(root:&Path)->R<SyncOutcome>{
 let _exclusive=operation_lock(root)?;
 let pref=configured(root)?.ok_or("Private Git sync has not been explicitly enabled")?;
 let snap=crate::vault::read_vault(root)?;
 crate::git_history::commit_with_mode(root,&snap["graph"],pref.mode())?;
 sync_configured(root,&pref)
}
pub(crate) fn cli(args:&[String])->Option<R<Value>>{
 let commands=["--sync-compatibility","--enable-existing-private-sync","--disable-git-sync","--sync-now"];
 let selected:Vec<_>=args.iter().enumerate().filter(|(_,x)|commands.contains(&x.as_str())).collect();
 if selected.is_empty(){return None}
 Some((||->R<Value>{
  if selected.len()!=1||args.iter().filter(|x|x.as_str()=="--vault").count()!=1{return Err("Sync commands require exactly one action and explicit --vault".into())}
  let root=crate::vault::locate()?;
  let (index,command)=selected[0];
  match command.as_str(){
   "--sync-compatibility"=>compatibility_status(&root),
   "--enable-existing-private-sync"=>{
    let origin=args.get(index+1).ok_or("Supply the exact existing owner/repository")?;
    let modes:Vec<_>=args.iter().enumerate().filter(|(_,x)|x.as_str()=="--encrypted-store").collect();
    if modes.len()!=1{return Err("Choose --encrypted-store local-only or preserve-existing-ciphertext explicitly".into())}
    let mode=match args.get(modes[0].0+1).map(String::as_str){
     Some("local-only")=>EncryptedMode::LocalOnly,Some("preserve-existing-ciphertext")=>EncryptedMode::PreserveExistingCiphertext,
     _=>return Err("Unknown encrypted-store choice".into())
    };
    enable(&root,origin,mode)?;
    Ok(serde_json::json!({"enabled":true,"origin":origin,"mode":mode,"remoteVerified":true,"pushed":false}))
   },
   "--disable-git-sync"=>{disable(&root)?;Ok(serde_json::json!({"enabled":false,"existingGitHistoryUnchanged":true}))},
   "--sync-now"=>{
    let result=sync_now(&root)?;
    Ok(serde_json::json!({"remoteVerified":true,"result":match result{SyncOutcome::AlreadyCurrent=>"already-current",SyncOutcome::Synced=>"synced"}}))
   },
   _=>Err("Unknown sync command".into())
  }
 })())
}
#[cfg(test)]
mod native_sync_tests{
 use super::*;
 use std::{process::Command,os::windows::process::CommandExt,sync::atomic::{AtomicU64,Ordering}};
 static NEXT:AtomicU64=AtomicU64::new(0);
 struct Repo{base:PathBuf,local:PathBuf,bare:PathBuf}
 fn g(root:&Path,args:&[&str])->String{
  let out=Command::new("git").current_dir(root).creation_flags(0x08000000).args(args).output().unwrap();
  assert!(out.status.success(),"synthetic git {} failed: {}",args[0],String::from_utf8_lossy(&out.stderr));String::from_utf8(out.stdout).unwrap().trim().to_owned()
 }
 fn commit(root:&Path,paths:&[&str]){
  let mut a=vec!["add","--"];a.extend(paths);g(root,&a);
  g(root,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-m","Synthetic revision"]);
 }
 impl Repo{
  fn new()->Self{
   let base=std::env::temp_dir().join(format!("atlas-sync-fixture-{}-{}",std::process::id(),NEXT.fetch_add(1,Ordering::Relaxed)));
   fs::create_dir(&base).unwrap();let base=base.canonicalize().unwrap();
   let local=base.join("local");let bare=base.join("bare");fs::create_dir(&local).unwrap();fs::create_dir(&bare).unwrap();
   fs::create_dir(local.join("Notes")).unwrap();fs::create_dir(local.join("Secrets")).unwrap();
   fs::write(local.join("Notes/example.md"),"Fictional notes only.").unwrap();fs::write(local.join(CIPHER),b"Fictional opaque baseline A").unwrap();
   g(&local,&["init","-b","main"]);g(&bare,&["init","--bare","-b","main"]);commit(&local,&["Notes/example.md",CIPHER]);
   g(&local,&["remote","add","origin",&crate::vault::shell_path(&bare)]);g(&local,&["push","origin","refs/heads/main:refs/heads/main"]);
   Self{base,local,bare}
  }
  fn pref(&self,mode:EncryptedMode)->Preference{let r=RemoteIdentity::from_existing("https://github.com/example-org/fixture.git","https://github.com/example-org/fixture.git").unwrap();Preference::new(&self.local,r,"R_fixture".into(),mode).unwrap()}
  fn remote_oid(&self)->String{g(&self.bare,&["rev-parse","refs/heads/main"])}
 }
 impl Drop for Repo{fn drop(&mut self){let expected=std::env::temp_dir().canonicalize().unwrap();if self.base.starts_with(expected)&&self.base.file_name().is_some_and(|n|n.to_string_lossy().starts_with("atlas-sync-fixture-")){let _=fs::remove_dir_all(&self.base);}}}
 struct FixtureTransport<'a>{repo:&'a Repo,verified:bool}
 impl SyncTransport for FixtureTransport<'_>{
  fn verify_private(&self,_:&RemoteIdentity)->R<String>{if self.verified{Ok("R_fixture".into())}else{Err("Synthetic verification refused".into())}}
  fn remote_head(&self,root:&Path,_:&RemoteIdentity)->R<String>{assert_eq!(root,self.repo.local);Ok(self.repo.remote_oid())}
  fn push_fast_forward(&self,root:&Path,_:&RemoteIdentity,head:&str)->R<()>{assert_eq!(root,self.repo.local);g(root,&["push","--no-follow-tags","--recurse-submodules=no","origin",&format!("{head}:refs/heads/main")]);Ok(())}
 }
 #[test]fn ordinary_user_tags_remain_local_during_exact_main_sync(){
  let r=Repo::new();fs::write(r.local.join("Notes/example.md"),"Fictional second note").unwrap();commit(&r.local,&["Notes/example.md"]);
  g(&r.local,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","tag","-a","local-reference","-m","Fictional tag"]);
  g(&r.local,&["config","push.followTags","true"]);
  let p=r.pref(EncryptedMode::LocalOnly);let t=FixtureTransport{repo:&r,verified:true};
  assert_eq!(sync_with(&r.local,&p,&t).unwrap(),SyncOutcome::Synced);
  assert_eq!(g(&r.local,&["tag","--list"]),"local-reference");
  assert_eq!(g(&r.bare,&["tag","--list"]),"");
 }
 #[test]fn real_git_fast_forward_with_private_verification_and_ordinary_notes(){
  let r=Repo::new();fs::write(r.local.join("Notes/example.md"),"Fictional second note").unwrap();commit(&r.local,&["Notes/example.md"]);
  let p=r.pref(EncryptedMode::LocalOnly);let t=FixtureTransport{repo:&r,verified:true};
  assert_eq!(sync_with(&r.local,&p,&t).unwrap(),SyncOutcome::Synced);
  assert_eq!(r.remote_oid(),g(&r.local,&["rev-parse","HEAD"]));
  assert_eq!(g(&r.bare,&["show","HEAD:Secrets/vault.kdbx"]),"Fictional opaque baseline A");
  assert_eq!(sync_with(&r.local,&p,&t).unwrap(),SyncOutcome::AlreadyCurrent);
 }
 #[test]fn excluded_outgoing_revision_refuses_even_if_tip_restores_the_opaque_file(){
  let r=Repo::new();let orig=r.remote_oid();
  fs::write(r.local.join(CIPHER),b"Fictional opaque revision B").unwrap();commit(&r.local,&[CIPHER]);
  fs::write(r.local.join(CIPHER),b"Fictional opaque baseline A").unwrap();commit(&r.local,&[CIPHER]);
  fs::write(r.local.join("Notes/example.md"),"Fictional later note").unwrap();commit(&r.local,&["Notes/example.md"]);
  let head=g(&r.local,&["rev-parse","HEAD"]);let p=r.pref(EncryptedMode::LocalOnly);let t=FixtureTransport{repo:&r,verified:true};
  assert!(sync_with(&r.local,&p,&t).is_err());assert_eq!(r.remote_oid(),orig);assert_eq!(g(&r.local,&["rev-parse","HEAD"]),head);
 }
 #[test]fn public_or_unverified_remote_refuses_before_push(){
  let r=Repo::new();let orig=r.remote_oid();
  fs::write(r.local.join("Notes/example.md"),"Fictional later note").unwrap();commit(&r.local,&["Notes/example.md"]);
  let p=r.pref(EncryptedMode::LocalOnly);let t=FixtureTransport{repo:&r,verified:false};
  assert!(sync_with(&r.local,&p,&t).is_err());assert_eq!(r.remote_oid(),orig);
 }
 #[test]fn local_preference_persists_outside_vault_and_wrong_vault_refused(){
  let r=Repo::new();let path=r.base.join("sync-preference.json");let p=r.pref(EncryptedMode::LocalOnly);
  assert!(load_from(&path,&r.local).unwrap().is_none());save_to(&path,&r.local,&p).unwrap();
  assert_eq!(load_from(&path,&r.local).unwrap(),Some(p.clone()));
  let next=r.pref(EncryptedMode::PreserveExistingCiphertext);save_to(&path,&r.local,&next).unwrap();assert_eq!(load_from(&path,&r.local).unwrap(),Some(next));
  assert!(load_from(&path,&r.bare).is_err());assert!(save_to(&r.local.join("not-in-vault.json"),&r.local,&p).is_err());
 }
 #[test]fn immutable_identity_mismatch_refuses_before_writes_and_revocation_is_local(){
  let r=Repo::new();let old=r.remote_oid();
  fs::write(r.local.join("Notes/example.md"),"Fictional later note").unwrap();commit(&r.local,&["Notes/example.md"]);
  let mut p=r.pref(EncryptedMode::LocalOnly);p.repository_id="R_different".into();
  let t=FixtureTransport{repo:&r,verified:true};
  assert!(sync_with(&r.local,&p,&t).is_err());assert_eq!(r.remote_oid(),old);
  let path=r.base.join("preference.json");fs::write(&path,b"invalid preference").unwrap();
  assert!(load_from(&path,&r.local).is_err());revoke_at(&path,&r.local).unwrap();assert!(!path.exists());
  let lock=r.base.join("sync.lock");let first=lock_path(&lock,&r.local).unwrap();
  assert!(lock_path(&lock,&r.local).is_err());drop(first);assert!(lock_path(&lock,&r.local).is_ok());
 }
 #[test]fn divergent_remote_refuses_without_merge_force_or_overwrite(){
  let r=Repo::new();let other=r.base.join("other");
  g(&r.base,&["clone",&crate::vault::shell_path(&r.bare),&crate::vault::shell_path(&other)]);
  fs::write(other.join("Notes/example.md"),"Fictional remote revision").unwrap();commit(&other,&["Notes/example.md"]);g(&other,&["push","origin","refs/heads/main:refs/heads/main"]);
  let remote=r.remote_oid();fs::write(r.local.join("Notes/example.md"),"Fictional independent local revision").unwrap();commit(&r.local,&["Notes/example.md"]);
  let head=g(&r.local,&["rev-parse","HEAD"]);let p=r.pref(EncryptedMode::LocalOnly);let t=FixtureTransport{repo:&r,verified:true};
  assert!(sync_with(&r.local,&p,&t).is_err());assert_eq!(r.remote_oid(),remote);assert_eq!(g(&r.local,&["rev-parse","HEAD"]),head);
 }

 fn install_fictional_existing_cipher(r:&Repo)->Vec<u8>{
  let bytes=crate::ciphertext::synthetic_fixture();fs::write(r.local.join(CIPHER),&bytes).unwrap();commit(&r.local,&[CIPHER]);
  g(&r.local,&["push","origin","refs/heads/main:refs/heads/main"]);bytes
 }
 #[test]fn explicit_existing_opaque_ciphertext_can_sync_to_verified_synthetic_private_remote(){
  let r=Repo::new();let mut next=install_fictional_existing_cipher(&r);let at=next.len()-68;next[at]^=1;
  fs::write(r.local.join(CIPHER),&next).unwrap();commit(&r.local,&[CIPHER]);
  let p=r.pref(EncryptedMode::PreserveExistingCiphertext);let t=FixtureTransport{repo:&r,verified:true};
  assert_eq!(sync_with(&r.local,&p,&t).unwrap(),SyncOutcome::Synced);
  let bytes=Command::new("git").current_dir(&r.bare).creation_flags(0x08000000).args(["show","HEAD:Secrets/vault.kdbx"]).output().unwrap();
  assert!(bytes.status.success());assert_eq!(bytes.stdout,next);
 }
 #[test]fn explicit_cipher_mode_never_transmits_new_secret_paths_deletion_or_bad_frames(){
  for case in 0..3{
   let r=Repo::new();install_fictional_existing_cipher(&r);let old=r.remote_oid();
   match case{
    0=>{fs::write(r.local.join("Secrets/another-fixture.txt"),"Fictional excluded path").unwrap();commit(&r.local,&["Secrets/another-fixture.txt"]);},
    1=>{fs::remove_file(r.local.join(CIPHER)).unwrap();commit(&r.local,&[CIPHER]);},
    _=>{fs::write(r.local.join(CIPHER),b"Bad synthetic framing").unwrap();commit(&r.local,&[CIPHER]);}
   }
   let head=g(&r.local,&["rev-parse","HEAD"]);let p=r.pref(EncryptedMode::PreserveExistingCiphertext);let t=FixtureTransport{repo:&r,verified:true};
   assert!(sync_with(&r.local,&p,&t).is_err());assert_eq!(r.remote_oid(),old);assert_eq!(g(&r.local,&["rev-parse","HEAD"]),head);
  }
 }
 #[test]fn existing_local_origin_is_exact_private_github_shape_and_no_push_redirection(){
  let r=Repo::new();
  assert!(existing_origin(&r.local).is_err()); // fixture file transport must never be accepted by production
  g(&r.local,&["remote","set-url","origin","https://github.com/example-org/fixture.git"]);
  let found=existing_origin(&r.local).unwrap().unwrap();assert_eq!(found.name(),"example-org/fixture");
  g(&r.local,&["remote","set-url","--push","origin","https://github.com/example-org/different.git"]);
  assert!(existing_origin(&r.local).is_err());
  g(&r.local,&["remote","set-url","--push","origin","https://github.com/example-org/fixture.git"]);
  g(&r.local,&["config","remote.origin.receivepack","fixture-custom-receive"]);
  assert!(existing_origin(&r.local).is_err());
 }}
