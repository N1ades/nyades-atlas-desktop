use std::{ffi::c_void, ptr::{null,null_mut}};
use windows_sys::Win32::Networking::WinHttp::*;
use crate::updater::{self, API_PATH, ASSET};
type R<T>=Result<T,String>;
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn os_error(context:&str)->String{format!("{context}: {}",std::io::Error::last_os_error())}
struct Http(*mut c_void);
impl Http{
 fn open(p:*mut c_void,context:&str)->R<Self>{if p.is_null(){Err(os_error(context))}else{Ok(Self(p))}}
}
impl Drop for Http{fn drop(&mut self){unsafe{WinHttpCloseHandle(self.0);}}}
struct Response{status:u32,location:Option<String>,body:Vec<u8>}
fn request(host:&str,path:&str,metadata:bool,limit:u64)->R<Response>{
 let agent=wide("Nyades Atlas updater");
 let h=Http::open(unsafe{WinHttpOpen(agent.as_ptr(),WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,null(),null(),0)},"WinHTTP session")?;
 if unsafe{WinHttpSetTimeouts(h.0,10000,10000,20000,30000)}==0{return Err(os_error("WinHTTP timeouts"))}
 let host=wide(host);let c=Http::open(unsafe{WinHttpConnect(h.0,host.as_ptr(),443,0)},"HTTPS connection")?;
 let get=wide("GET");let path=wide(path);
 let req=Http::open(unsafe{WinHttpOpenRequest(c.0,get.as_ptr(),path.as_ptr(),null(),null(),null(),WINHTTP_FLAG_SECURE)},"HTTPS request")?;
 let policy=WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
 if unsafe{WinHttpSetOption(req.0,WINHTTP_OPTION_REDIRECT_POLICY,(&policy as *const u32).cast(),4)}==0{return Err(os_error("Redirect policy"))}
 let header=wide(if metadata{"Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"}else{"Accept: application/octet-stream\r\n"});
 if unsafe{WinHttpSendRequest(req.0,header.as_ptr(),(header.len()-1)as u32,null(),0,0,0)}==0||unsafe{WinHttpReceiveResponse(req.0,null_mut())}==0{return Err(os_error("GitHub HTTPS response"))}
 let mut status=0u32;let mut len=4u32;
 if unsafe{WinHttpQueryHeaders(req.0,WINHTTP_QUERY_STATUS_CODE|WINHTTP_QUERY_FLAG_NUMBER,null(),(&mut status as *mut u32).cast(),&mut len,null_mut())}==0{return Err(os_error("HTTP status"))}
 if matches!(status,301|302|303|307|308){
  let mut loc=vec![0u16;16384];let mut bytes=(loc.len()*2)as u32;
  if unsafe{WinHttpQueryHeaders(req.0,WINHTTP_QUERY_LOCATION,null(),loc.as_mut_ptr().cast(),&mut bytes,null_mut())}==0{return Err(os_error("Asset redirect"))}
  let n=loc.iter().position(|x|*x==0).unwrap_or(loc.len());
  return Ok(Response{status,location:Some(String::from_utf16(&loc[..n]).map_err(|_|"Invalid redirect")?),body:vec![]})
 }
 if status!=200{return Ok(Response{status,location:None,body:vec![]})}
 let mut body=vec![];let mut chunk=vec![0u8;64*1024];
 loop{
  let mut n=0u32;
  if unsafe{WinHttpReadData(req.0,chunk.as_mut_ptr().cast(),chunk.len()as u32,&mut n)}==0{return Err(os_error("Downloading release"))}
  if n==0{break}
  if (body.len()as u64+n as u64)>limit{return Err("Release response exceeds allowed size".into())}
  body.extend_from_slice(&chunk[..n as usize]);
 }
 Ok(Response{status,location:None,body})
}
pub(crate) fn metadata()->R<Option<Vec<u8>>>{
 let r=request("api.github.com",API_PATH,true,1024*1024)?;
 match r.status{200=>Ok(Some(r.body)),404=>Ok(None),code=>Err(format!("GitHub releases HTTP {code}"))}
}
pub(crate) fn asset(tag:&str,size:u64)->R<Vec<u8>>{
 let p=format!("/N1ades/nyades-atlas-desktop/releases/download/{tag}/{ASSET}");
 let mut r=request("github.com",&p,false,size)?;
 for _ in 0..3 {
  if r.status==200{return Ok(r.body)}
  let loc=r.location.ok_or_else(||format!("GitHub release asset HTTP {}",r.status))?;
  let (host,p)=updater::redirect_target(&loc)?;
  r=request(host,p,false,size)?;
 }
 Err("Too many asset redirects".into())
}
