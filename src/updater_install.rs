use crate::{updater::{self,Offer,VERSION,MAX_EXE},updater_policy};
use std::{fs::{self,OpenOptions},io::{Read,Write},path::{Path,PathBuf},process::{Child,Command},thread,time::{Duration,Instant,SystemTime,UNIX_EPOCH},os::windows::{ffi::OsStrExt,fs::MetadataExt,process::CommandExt},ptr::null};
use windows_sys::Win32::{Foundation::{CloseHandle,WAIT_OBJECT_0},Storage::FileSystem::{ReplaceFileW,FILE_ATTRIBUTE_REPARSE_POINT},System::Threading::{OpenProcess,PROCESS_QUERY_LIMITED_INFORMATION,PROCESS_SYNCHRONIZE,QueryFullProcessImageNameW,WaitForSingleObject}};
type R<T>=Result<T,String>;
const HELPER:&str="apply.exe";
const REPLACEMENT:&str="replacement.exe";
const BACKUP:&str="previous.exe";
const READY:&str="ready.sha256";
const HEALTH:&str="healthy.txt";
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
fn plain_file(p:&Path)->R<()>{
 let m=fs::symlink_metadata(p).map_err(err)?;
 if !m.is_file()||m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err("Update file must be an ordinary local file".into())}
 Ok(())
}
fn limited(p:&Path)->R<Vec<u8>>{
 plain_file(p)?;
 let f=fs::File::open(p).map_err(err)?;
 if f.metadata().map_err(err)?.len()>MAX_EXE{return Err("Executable exceeds update size limit".into())}
 let mut v=vec![];f.take(MAX_EXE+1).read_to_end(&mut v).map_err(err)?;
 if v.len()as u64>MAX_EXE{return Err("Executable changed size".into())}Ok(v)
}
fn write_new(p:&Path,data:&[u8])->R<()>{
 let mut f=OpenOptions::new().write(true).create_new(true).open(p).map_err(err)?;
 f.write_all(data).and_then(|_|f.sync_all()).map_err(err)
}
fn supported_name(p:&Path)->bool{
 p.file_name().and_then(|x|x.to_str()).map(|x|matches!(x.to_ascii_lowercase().as_str(),"nyades-atlas.exe"|"nyades atlas.exe"|"nyades-atlas-windows-x64.exe")).unwrap_or(false)
}
fn stage_name(version:&str,nonce:&str)->String{format!(".atlas-update-v{version}-{nonce}")}
fn valid_stage(stage:&Path,version:&str)->bool{
 let prefix=format!(".atlas-update-v{version}-");
 stage.file_name().and_then(|x|x.to_str()).and_then(|x|x.strip_prefix(&prefix)).is_some_and(|n|!n.is_empty()&&n.len()<=24&&n.bytes().all(|b|b.is_ascii_digit()))
}
pub(crate) struct Prepared{stage:PathBuf,offer:Offer}
pub(crate) fn prepare(expected:&str)->R<Prepared>{
 updater::version(expected)?;
 let exe=updater_policy::private_path(&std::env::current_exe().map_err(err)?)?;
 plain_file(&exe)?;
 if !supported_name(&exe){return Err("Use one of the official Atlas executable filenames for portable updates".into())}
 let (offer,bytes)=updater::download(expected)?;
 let nonce=SystemTime::now().duration_since(UNIX_EPOCH).map_err(err)?.as_millis().to_string();
 let stage=exe.parent().ok_or("Missing installation folder")?.join(stage_name(&offer.version,&nonce));
 fs::create_dir(&stage).map_err(|e|format!("Cannot create update staging folder: {e}"))?;
 updater_policy::private_path(&stage)?;
 write_new(&stage.join(REPLACEMENT),&bytes)?;
 let old=limited(&exe)?;write_new(&stage.join(HELPER),&old)?;
 updater_policy::private_path(&stage.join(REPLACEMENT))?;updater_policy::private_path(&stage.join(HELPER))?;
 Ok(Prepared{stage,offer})
}
pub(crate) fn launch(p:Prepared,root:&Path)->R<()>{
 let root=root.canonicalize().map_err(err)?;
 let mut child=Command::new(p.stage.join(HELPER)).arg("--apply-atlas-update").arg(std::process::id().to_string()).arg(&p.offer.version).arg(&root).creation_flags(0x08000000).spawn().map_err(err)?;
 let deadline=Instant::now()+Duration::from_secs(75);
 while Instant::now()<deadline{
  if let Some(status)=child.try_wait().map_err(err)?{let detail=fs::read_to_string(p.stage.join("update-error.txt")).unwrap_or_default();return Err(format!("Updater stopped before restart: {status} {detail}"))}
  if let Ok(s)=fs::read_to_string(p.stage.join(READY)){
   if s==p.offer.sha256{return Ok(())}
  }
  thread::sleep(Duration::from_millis(150));
 }
 let _=child.kill();let _=child.wait();Err("Update helper did not become ready; Atlas was not closed".into())
}
struct Process(windows_sys::Win32::Foundation::HANDLE);
impl Drop for Process{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
fn open_parent(pid:u32)->R<(Process,PathBuf)>{
 let h=unsafe{OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION|PROCESS_SYNCHRONIZE,0,pid)};
 if h.is_null(){return Err("Original Atlas process is not available".into())}
 let process=Process(h);let mut b=vec![0u16;32768];let mut n=b.len()as u32;
 if unsafe{QueryFullProcessImageNameW(h,0,b.as_mut_ptr(),&mut n)}==0{return Err("Cannot verify original Atlas process path".into())}
 let p=PathBuf::from(String::from_utf16(&b[..n as usize]).map_err(err)?).canonicalize().map_err(err)?;
 Ok((process,p))
}
fn replace(target:&Path,replacement:&Path,backup:&Path)->R<()>{
 plain_file(target)?;plain_file(replacement)?;
 if backup.exists(){return Err("Update backup path already exists".into())}
 let t=wide(target);let r=wide(replacement);let b=wide(backup);
 if unsafe{ReplaceFileW(t.as_ptr(),r.as_ptr(),b.as_ptr(),0,null(),null())}==0{return Err(format!("Atomic replacement failed: {}",std::io::Error::last_os_error()))}
 Ok(())
}
fn wait_child(mut c:Child,seconds:u64)->R<()>{
 let deadline=Instant::now()+Duration::from_secs(seconds);
 while Instant::now()<deadline{
  if let Some(s)=c.try_wait().map_err(err)?{return if s.success(){Ok(())}else{Err(format!("Updated Atlas validation failed: {s}"))}}
  thread::sleep(Duration::from_millis(200));
 }
 let _=c.kill();let _=c.wait();Err("Updated Atlas validation timed out".into())
}
fn validate_new(target:&Path,root:&Path,expected:&str)->R<()>{
 let c=Command::new(target).args(["--atlas-update-identity","nyades-atlas","public",expected]).creation_flags(0x08000000).spawn().map_err(err)?;
 wait_child(c,15)?;
 let c=Command::new(target).arg("--check").arg("--vault").arg(root).creation_flags(0x08000000).spawn().map_err(err)?;
 wait_child(c,120)
}
fn restart(target:&Path,root:&Path)->R<()>{
 Command::new(target).arg("--vault").arg(root).spawn().map_err(err)?;Ok(())
}
fn restart_healthy(target:&Path,root:&Path,stage:&Path,sha:&str)->R<()>{
 let mut c=Command::new(target).arg("--vault").arg(root).arg("--atlas-update-health").arg(stage).spawn().map_err(err)?;
 let expected=format!("{}:{sha}",c.id());
 let result=(||->R<()>{
  let deadline=Instant::now()+Duration::from_secs(120);
  while Instant::now()<deadline{
   if let Some(s)=c.try_wait().map_err(err)?{return Err(format!("Updated Atlas stopped during startup: {s}"))}
   if fs::read_to_string(stage.join(HEALTH)).ok().as_deref()==Some(&expected){
    thread::sleep(Duration::from_millis(400));
    if c.try_wait().map_err(err)?.is_none(){return Ok(())}
    return Err("Updated Atlas exited after its startup handshake".into())
   }
   thread::sleep(Duration::from_millis(200));
  }
  Err("Updated Atlas did not acknowledge healthy graph and watcher startup".into())
 })();
 if result.is_err()&&c.try_wait().ok().flatten().is_none(){let _=c.kill();let _=c.wait();}
 result
}
pub(crate) fn check_install_policy()->R<()>{
 let exe=updater_policy::private_path(&std::env::current_exe().map_err(err)?)?;
 if !supported_name(&exe){return Err("Unrecognized public Atlas executable filename".into())}
 plain_file(&exe)
}
pub(crate) fn health_stage(args:&[String])->R<Option<PathBuf>>{
 let indices:Vec<_>=args.iter().enumerate().filter(|(_,a)|a.as_str()=="--atlas-update-health").map(|(i,_)|i).collect();
 if indices.is_empty(){return Ok(None)}
 if indices.len()!=1{return Err("Duplicate update health stage".into())}
 let stage=updater_policy::private_path(Path::new(args.get(indices[0]+1).ok_or("Missing health stage")?))?;
 let exe=updater_policy::private_path(&std::env::current_exe().map_err(err)?)?;
 if !supported_name(&exe)||!valid_stage(&stage,VERSION)||exe.parent()!=stage.parent()||stage.join(REPLACEMENT).exists(){return Err("Invalid update health stage".into())}
 let sha=updater::sha(&limited(&exe)?);
 if fs::read_to_string(stage.join(READY)).ok().as_deref()!=Some(&sha)||!stage.join(BACKUP).is_file(){return Err("Health stage does not match this exact update".into())}
 Ok(Some(stage))
}
pub(crate) fn report_health(stage:&Path)->R<()>{
 let exe=updater_policy::private_path(&std::env::current_exe().map_err(err)?)?;
 let sha=updater::sha(&limited(&exe)?);
 write_new(&stage.join(HEALTH),format!("{}:{sha}",std::process::id()).as_bytes())
}
pub(crate) fn apply_cli(args:&[String])->R<()>{
 let result=apply_inner(args);
 if let Err(e)=&result{
  if let Ok(exe)=std::env::current_exe().map_err(err).and_then(|p|updater_policy::private_path(&p)){
   if exe.file_name().and_then(|n|n.to_str())==Some(HELPER){
    if let (Some(stage),Some(version))=(exe.parent(),args.get(3)){
     if valid_stage(stage,version)&&updater::version(version).is_ok(){
      let _=write_new(&stage.join("update-error.txt"),e.as_bytes());
     }
    }
   }
  }
 }
 result
}
fn apply_inner(args:&[String])->R<()>{
 if args.len()!=5||args[1]!="--apply-atlas-update"{return Err("Invalid Atlas updater invocation".into())}
 let pid=args[2].parse::<u32>().map_err(|_|"Invalid original process")?;
 let expected=&args[3];if updater::version(expected)?<=updater::version(VERSION)?{return Err("Update downgrade rejected".into())}
 let root=PathBuf::from(&args[4]).canonicalize().map_err(err)?;
 if !root.join("Graph/index.json").is_file(){return Err("Vault root missing before update".into())}
 let helper=updater_policy::private_path(&std::env::current_exe().map_err(err)?)?;
 if helper.file_name().and_then(|x|x.to_str())!=Some(HELPER){return Err("Updater must be the staged Atlas helper".into())}
 let stage=helper.parent().ok_or("Missing update stage")?;
 if !valid_stage(stage,expected){return Err("Unexpected update stage".into())}
 let (parent,target)=open_parent(pid)?;
 let target=updater_policy::private_path(&target)?;
 if !supported_name(&target)||target.parent()!=stage.parent(){return Err("Original process is not the Atlas installation beside this stage".into())}
 let old_sha=updater::sha(&limited(&target)?);
 if updater::sha(&limited(&helper)?)!=old_sha{return Err("Helper must be copied from the running Atlas executable".into())}
 let offer=updater::latest()?.ok_or("No newer stable release")?;
 if offer.version!=*expected{return Err("Release changed before restart".into())}
 let replacement=updater_policy::private_path(&stage.join(REPLACEMENT))?;
 updater::verify_payload(&offer,&limited(&replacement)?)?;
 let journal=serde_json::json!({"product":"nyades-atlas","edition":"public","from":VERSION,"to":expected,"old_sha256":old_sha,"new_sha256":offer.sha256,"target":target.file_name()});
 write_new(&stage.join("update-journal.json"),&serde_json::to_vec_pretty(&journal).map_err(err)?)?;
 write_new(&stage.join(READY),offer.sha256.as_bytes())?;
 if unsafe{WaitForSingleObject(parent.0,60000)}!=WAIT_OBJECT_0{return Err("Original Atlas did not exit; update not applied".into())}
 let backup=stage.join(BACKUP);
 let result=(||->R<()>{
  updater_policy::private_path(&target)?;
  if updater::sha(&limited(&target)?)!=old_sha{return Err("Original Atlas changed while waiting".into())}
  updater_policy::private_path(&replacement)?;
  updater::verify_payload(&offer,&limited(&replacement)?)?;
  replace(&target,&replacement,&backup)?;
  write_new(&stage.join("swapped.sha256"),offer.sha256.as_bytes())?;
  if updater::sha(&limited(&target)?)!=offer.sha256||updater::sha(&limited(&backup)?)!=old_sha{return Err("Post-install hash mismatch".into())}
  validate_new(&target,&root,expected)?;
  restart_healthy(&target,&root,stage,&offer.sha256)?;
  let _=write_new(&stage.join("installed.sha256"),offer.sha256.as_bytes());
  Ok(())
 })();
 if let Err(e)=result{
  let mut message=e;
  if backup.is_file()&&updater::sha(&limited(&backup).unwrap_or_default())==old_sha{
   if !target.exists(){
    if let Err(x)=fs::rename(&backup,&target){message=format!("{message}; rollback failed: {x}")}
   }else if updater::sha(&limited(&target).unwrap_or_default())!=old_sha{
    if let Err(x)=replace(&target,&backup,&stage.join("failed.exe")){message=format!("{message}; rollback failed: {x}")}
   }
  }
  if updater::sha(&limited(&target).unwrap_or_default())==old_sha{
   if let Err(x)=restart(&target,&root){message=format!("{message}; previous executable restored but restart failed: {x}")}
  }else{message=format!("{message}; automatic rollback could not verify previous executable, see durable update journal")}

  let _=write_new(&stage.join("update-error.txt"),message.as_bytes());
  return Err(message)
 }
 Ok(())
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn stage_names_are_narrow(){
  assert!(valid_stage(Path::new(".atlas-update-v0.2.1-123"),"0.2.1"));
  assert!(!valid_stage(Path::new(".atlas-update-v0.2.1-evil"),"0.2.1"));
  assert!(!valid_stage(Path::new(".atlas-update-v0.2.0-123"),"0.2.1"));
 }
 #[test]fn atomic_swap_and_rollback_only_synthetic_files(){
  let dir=std::env::temp_dir().join(format!("atlas-update-fixture-{}",std::process::id()));
  fs::create_dir(&dir).unwrap();let target=dir.join("old.txt");let replacement=dir.join("new.txt");let backup=dir.join("backup.txt");
  write_new(&target,b"old").unwrap();write_new(&replacement,b"new").unwrap();
  replace(&target,&replacement,&backup).unwrap();assert_eq!(fs::read(&target).unwrap(),b"new");assert_eq!(fs::read(&backup).unwrap(),b"old");
  replace(&target,&backup,&dir.join("failed.txt")).unwrap();assert_eq!(fs::read(&target).unwrap(),b"old");assert_eq!(fs::read(dir.join("failed.txt")).unwrap(),b"new");
  for p in [target,dir.join("failed.txt")]{fs::remove_file(p).unwrap()}fs::remove_dir(dir).unwrap();
 }
}
