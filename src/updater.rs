use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub const REPO_WEB:&str="https://github.com/N1ades/nyades-atlas-desktop";
pub const API_PATH:&str="/repos/N1ades/nyades-atlas-desktop/releases/latest";
pub const ASSET:&str="Nyades-Atlas-Windows-x64.exe";
pub const VERSION:&str=env!("CARGO_PKG_VERSION");
pub const MAX_EXE:u64=80*1024*1024;
type R<T>=Result<T,String>;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Offer {pub version:String,pub tag:String,pub size:u64,pub sha256:String}
#[derive(Deserialize)]
struct Release {tag_name:String,draft:bool,prerelease:bool,published_at:Option<String>,html_url:String,assets:Vec<Asset>}
#[derive(Deserialize)]
struct Asset {name:String,state:String,size:u64,digest:Option<String>,browser_download_url:String}

pub(crate) fn version(s:&str)->R<[u32;3]> {
    let parts=s.split('.').collect::<Vec<_>>();
    if parts.len()!=3{return Err("Only stable three-part versions are supported".into())}
    let mut out=[0u32;3];
    for (i,p) in parts.iter().enumerate(){
      if p.is_empty()||p.len()>6||(p.len()>1&&p.starts_with('0'))||!p.bytes().all(|b|b.is_ascii_digit()){return Err("Invalid release version".into())}
      out[i]=p.parse().map_err(|_|"Invalid release version")?;
    }
    Ok(out)
}
pub(crate) fn parse_release(raw:&[u8],current:&str)->R<Option<Offer>> {
    let r:Release=serde_json::from_slice(raw).map_err(|_|"Invalid GitHub release metadata")?;
    if r.draft||r.prerelease||r.published_at.as_deref().unwrap_or("").is_empty(){return Err("Only a published stable release may update Atlas".into())}
    let v=r.tag_name.strip_prefix('v').ok_or("Expected vX.Y.Z tag")?;
    let order=version(v)?;
    if r.html_url!=format!("{REPO_WEB}/releases/tag/{}",r.tag_name){return Err("Release origin does not match Atlas repository".into())}
    if order<=version(current)? {return Ok(None)}
    let matches=r.assets.iter().filter(|a|a.name==ASSET).collect::<Vec<_>>();
    if matches.len()!=1{return Err("Exact Windows executable asset missing or duplicated".into())}
    let a=matches[0];
    if a.state!="uploaded"||a.size<1024*1024||a.size>MAX_EXE||a.browser_download_url!=format!("{REPO_WEB}/releases/download/{}/{ASSET}",r.tag_name){return Err("Invalid Atlas Windows release asset".into())}
    let digest=a.digest.as_deref().and_then(|s|s.strip_prefix("sha256:")).filter(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())).ok_or("GitHub SHA-256 digest is required")?;
    Ok(Some(Offer{version:v.into(),tag:r.tag_name.clone(),size:a.size,sha256:digest.to_ascii_lowercase()}))
}
pub(crate) fn redirect_target(url:&str)->R<(&str,&str)> {
    let rest=url.strip_prefix("https://").ok_or("Only HTTPS asset redirects are permitted")?;
    let (host,path)=rest.split_once('/').ok_or("Missing redirect path")?;
    if !matches!(host,"release-assets.githubusercontent.com"|"objects.githubusercontent.com")||path.is_empty()||path.len()>16384||path.contains(['#','\\','\r','\n','\0'])||path.starts_with('/'){return Err("Unexpected asset redirect origin or path".into())}
    Ok((host,&rest[host.len()..]))
}
pub(crate) fn sha(data:&[u8])->String {format!("{:x}",Sha256::digest(data))}
pub(crate) fn verify_payload(offer:&Offer,bytes:&[u8])->R<()> {
    if bytes.len() as u64!=offer.size||sha(bytes)!=offer.sha256{return Err("Downloaded asset size or SHA-256 mismatch".into())}
    if bytes.len()<0x40||&bytes[..2]!=b"MZ"{return Err("Asset is not a Windows executable".into())}
    let p=u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    if p.checked_add(6).filter(|end|*end<=bytes.len()).is_none()||&bytes[p..p+4]!=b"PE\0\0"||u16::from_le_bytes([bytes[p+4],bytes[p+5]])!=0x8664{return Err("Asset is not a Windows x64 executable".into())}
    Ok(())
}
pub(crate) fn latest()->R<Option<Offer>> {
    match crate::updater_win::metadata()? {
       Some(bytes)=>parse_release(&bytes,VERSION),
       None=>Ok(None)
    }
}
pub(crate) fn download(expected:&str)->R<(Offer,Vec<u8>)> {
    let offer=latest()?.ok_or("No newer stable Atlas release")?;
    if offer.version!=expected{return Err("Available version changed; check again before installing".into())}
    let bytes=crate::updater_win::asset(&offer.tag,offer.size)?;
    verify_payload(&offer,&bytes)?;
    Ok((offer,bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn release(tag:&str,digest:Option<&str>)->Vec<u8>{
      serde_json::to_vec(&json!({"tag_name":tag,"draft":false,"prerelease":false,"published_at":"2026-01-01T00:00:00Z",
      "html_url":format!("{REPO_WEB}/releases/tag/{tag}"),"assets":[{"name":ASSET,"state":"uploaded","size":1048576,"digest":digest,"browser_download_url":format!("{REPO_WEB}/releases/download/{tag}/{ASSET}")}]})).unwrap()
    }
    #[test] fn stable_newer_only(){
      let d=format!("sha256:{}","a".repeat(64));let o=parse_release(&release("v0.2.1",Some(&d)),"0.2.0").unwrap().unwrap();
      assert_eq!(o.version,"0.2.1");assert_eq!(o.sha256,"a".repeat(64));
      assert!(parse_release(&release("v0.2.0",Some(&d)),"0.2.0").unwrap().is_none());
      assert!(parse_release(&release("v0.1.9",Some(&d)),"0.2.0").unwrap().is_none());
      assert!(parse_release(&release("v0.2.1-beta",Some(&d)),"0.2.0").is_err());
    }
    #[test] fn rejects_wrong_asset_origin_and_missing_digest(){
      assert!(parse_release(&release("v0.2.1",None),"0.2.0").is_err());
      let d=format!("sha256:{}","a".repeat(64));let mut v:serde_json::Value=serde_json::from_slice(&release("v0.2.1",Some(&d))).unwrap();
      v["assets"][0]["browser_download_url"]=json!("https://example.invalid/app.exe");
      assert!(parse_release(&serde_json::to_vec(&v).unwrap(),"0.2.0").is_err());v["draft"]=json!(true);
      assert!(parse_release(&serde_json::to_vec(&v).unwrap(),"0.2.0").is_err());
    }
    #[test] fn redirects_are_fixed_https_origin(){
      assert!(redirect_target("https://release-assets.githubusercontent.com/github-production-release-asset/a?x=1").is_ok());
      for x in ["http://release-assets.githubusercontent.com/x","https://example.invalid/x","https://release-assets.githubusercontent.com.evil/x","https://release-assets.githubusercontent.com@evil/x","https://release-assets.githubusercontent.com:8443/x","https://release-assets.githubusercontent.com/x#y"]{assert!(redirect_target(x).is_err(),"{x}");}
    }
    #[test] fn verifies_size_digest_and_x64(){
      let mut b=vec![0u8;1024];b[..2].copy_from_slice(b"MZ");b[0x3c..0x40].copy_from_slice(&128u32.to_le_bytes());b[128..132].copy_from_slice(b"PE\0\0");b[132..134].copy_from_slice(&0x8664u16.to_le_bytes());
      let mut o=Offer{version:"0.2.1".into(),tag:"v0.2.1".into(),size:b.len() as u64,sha256:sha(&b)};
      assert!(verify_payload(&o,&b).is_ok());o.size+=1;assert!(verify_payload(&o,&b).is_err());o.size-=1;b[132]=0;o.sha256=sha(&b);assert!(verify_payload(&o,&b).is_err());
    }
}
