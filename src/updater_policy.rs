use crate::updater::VERSION;
use std::{ffi::c_void,os::windows::{ffi::OsStrExt,fs::MetadataExt},path::{Component,Path,PathBuf,Prefix},ptr::{null_mut},mem::size_of};
use windows_sys::Win32::{
 Foundation::{CloseHandle,LocalFree,HANDLE},
 Security::{*,Authorization::{GetNamedSecurityInfoW,SE_FILE_OBJECT}},
 Storage::FileSystem::{GetDriveTypeW,FILE_ATTRIBUTE_REPARSE_POINT},
 System::Threading::{GetCurrentProcess,OpenProcessToken},
 UI::Shell::GetUserProfileDirectoryW,
};
type R<T> = Result<T,String>;
struct Token(HANDLE);
impl Drop for Token {fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
struct Descriptor(*mut c_void);
impl Drop for Descriptor {fn drop(&mut self){unsafe{LocalFree(self.0);}}}
fn err(e:impl std::fmt::Display)->String{e.to_string()}
fn wide(p:&Path)->Vec<u16>{p.as_os_str().encode_wide().chain(Some(0)).collect()}
fn token()->R<Token>{
 let mut h=null_mut();
 if unsafe{OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&mut h)}==0{return Err("Cannot verify Windows user token".into())}
 let t=Token(h);
 let mut e=TOKEN_ELEVATION{TokenIsElevated:0};let mut n=0;
 if unsafe{GetTokenInformation(t.0,TokenElevation,(&mut e as *mut TOKEN_ELEVATION).cast(),size_of::<TOKEN_ELEVATION>()as u32,&mut n)}==0||e.TokenIsElevated!=0 {
  return Err("Automatic updates require a non-elevated Windows session".into())
 }
 Ok(t)
}
fn user_profile(token:&Token)->R<PathBuf>{
 let mut b=vec![0u16;32768];let mut n=b.len()as u32;
 if unsafe{GetUserProfileDirectoryW(token.0,b.as_mut_ptr(),&mut n)}==0{return Err("Cannot verify local Windows user profile".into())}
 let n=b.iter().position(|x|*x==0).ok_or("Invalid Windows profile")?;
 PathBuf::from(String::from_utf16(&b[..n]).map_err(err)?).canonicalize().map_err(err)
}
fn private_acl(p:&Path,user:PSID)->R<()>{
 let mut owner=null_mut();let mut dacl=null_mut();let mut raw=null_mut();
 let s=unsafe{GetNamedSecurityInfoW(wide(p).as_ptr(),SE_FILE_OBJECT,OWNER_SECURITY_INFORMATION|DACL_SECURITY_INFORMATION,&mut owner,null_mut(),&mut dacl,null_mut(),&mut raw)};
 if s!=0||raw.is_null(){return Err("Cannot verify installation permissions".into())}
 let _descriptor=Descriptor(raw);
 let trusted=|sid:PSID|unsafe{!sid.is_null()&&IsValidSid(sid)!=0&&(EqualSid(sid,user)!=0||IsWellKnownSid(sid,WinLocalSystemSid)!=0||IsWellKnownSid(sid,WinBuiltinAdministratorsSid)!=0)};
 if !trusted(owner)||dacl.is_null(){return Err("Install folder is not privately owned".into())}
 const WRITES:u32=0x40000000|0x10000000|0x00010000|0x00040000|0x00080000|2|4|16|64|256;
 for i in 0..unsafe{(*dacl).AceCount}as u32{
  let mut ace=null_mut();
  if unsafe{GetAce(dacl,i,&mut ace)}==0||ace.is_null(){return Err("Cannot verify installation ACL".into())}
  let h=unsafe{&*ace.cast::<ACE_HEADER>()};
  if h.AceFlags&INHERIT_ONLY_ACE as u8!=0{continue}
  match h.AceType{
   0=>{
    if (h.AceSize as usize)<size_of::<ACCESS_ALLOWED_ACE>(){return Err("Invalid installation ACL".into())}
    let a=unsafe{&*ace.cast::<ACCESS_ALLOWED_ACE>()};
    if a.Mask&WRITES!=0&&!trusted((&a.SidStart as *const u32).cast_mut().cast()){return Err("Shared writable installation folders cannot be updated".into())}
   },
   // Deny ACEs do not grant access. Unrecognized ACL forms are deliberately unsupported.
   1|6|10|12=>{},
   _=>return Err("Unsupported installation permissions; install manually".into())
  }
 }
 Ok(())
}
pub(crate) fn private_path(p:&Path)->R<PathBuf>{
 let t=token()?;let profile=user_profile(&t)?;
 let p=p.canonicalize().map_err(err)?;
 let drive=match p.components().next(){Some(Component::Prefix(p))=>match p.kind(){Prefix::Disk(d)|Prefix::VerbatimDisk(d)=>d,_=>return Err("Network or unsupported installation path".into())},_=>return Err("Expected local installation path".into())};
 let root=wide(Path::new(&format!("{}:\\",drive as char)));
 if unsafe{GetDriveTypeW(root.as_ptr())}!=3||p==profile||!p.starts_with(&profile){return Err("Automatic updates require a private local folder inside your Windows profile".into())}
 let mut bytes=0;
 unsafe{GetTokenInformation(t.0,TokenUser,null_mut(),0,&mut bytes)};
 if bytes==0||bytes>65536{return Err("Cannot verify Windows user identity".into())}
 let mut buf=vec![0usize;(bytes as usize).div_ceil(size_of::<usize>())];
 if unsafe{GetTokenInformation(t.0,TokenUser,buf.as_mut_ptr().cast(),bytes,&mut bytes)}==0{return Err("Cannot verify Windows user identity".into())}
 let user=unsafe{(*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid};
 for a in p.ancestors(){
  if !a.starts_with(&profile){break}
  let m=std::fs::symlink_metadata(a).map_err(err)?;
  if m.file_attributes()&FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err("Reparse-point installation path is unsupported".into())}
  private_acl(a,user)?;
 }
 Ok(p)
}
pub(crate) fn identity(args:&[String])->bool{
 args.len()==5&&args[2]=="nyades-atlas"&&args[3]=="public"&&args[4]==VERSION
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn identity_requires_product_edition_and_version(){
  let make=|product:&str,edition:&str,version:&str|["app","--atlas-update-identity",product,edition,version].map(str::to_string);
  assert!(identity(&make("nyades-atlas","public",VERSION)));
  assert!(!identity(&make("nyades-atlas","private",VERSION)));
  assert!(!identity(&make("other","public",VERSION)));
  assert!(!identity(&make("nyades-atlas","public","999.0.0")));
 }
}
