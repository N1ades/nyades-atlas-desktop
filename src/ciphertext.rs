use crate::vault::Result;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,fs,io::{Cursor,Read,Seek,SeekFrom},path::Path,os::windows::fs::MetadataExt};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
pub const DATABASE:&str="Secrets/vault.kdbx";
pub const MAX:u64=64<<20;
const AES: [u8; 16] = [
    0x31, 0xc1, 0xf2, 0xe6, 0xbf, 0x71, 0x43, 0x50, 0xbe, 0x58, 0x05, 0x21, 0x6a, 0xfc, 0x5a, 0xff,
];
const CHACHA: [u8; 16] = [
    0xd6, 0x03, 0x8a, 0x2b, 0x8b, 0x6f, 0x4c, 0xb5, 0xa5, 0x24, 0x33, 0x9a, 0x31, 0xdb, 0xb5, 0x9a,
];
const ARGON2ID: [u8; 16] = [
    0x9e, 0x29, 0x8b, 0x19, 0x56, 0xdb, 0x47, 0x73, 0xb2, 0x3d, 0xfc, 0x3e, 0xc6, 0xf0, 0xa1, 0xe6,
];
fn failure() -> String {
    "Нужен стандартный KDBX 4.x (AES/ChaCha20, Argon2id) без публичных пользовательских полей. Проверь настройки KeePass; файл не отправлен.".into()
}
fn read_exact<const N: usize, R: Read>(r: &mut R) -> Result<[u8; N]> {
    let mut a = [0; N];
    r.read_exact(&mut a).map_err(|_| failure())?;
    Ok(a)
}
fn u32le<R: Read>(r: &mut R) -> Result<u32> {
    Ok(u32::from_le_bytes(read_exact::<4, _>(r)?))
}
fn variant(bytes: &[u8]) -> Result<()> {
    let mut r = Cursor::new(bytes);
    if u16::from_le_bytes(read_exact::<2, _>(&mut r)?) != 0x100 {
        return Err(failure());
    }
    let mut map = BTreeMap::<String, (u8, Vec<u8>)>::new();
    loop {
        let t = read_exact::<1, _>(&mut r)?[0];
        if t == 0 {
            break;
        }
        let len = u32le(&mut r)? as usize;
        if len == 0 || len > 8 {
            return Err(failure());
        }
        let mut key = vec![0; len];
        r.read_exact(&mut key).map_err(|_| failure())?;
        let k = String::from_utf8(key).map_err(|_| failure())?;
        if !matches!(k.as_str(), "$UUID" | "V" | "S" | "I" | "M" | "P") {
            return Err(failure());
        }
        let len = u32le(&mut r)? as usize;
        if len > 64 {
            return Err(failure());
        }
        let mut v = vec![0; len];
        r.read_exact(&mut v).map_err(|_| failure())?;
        if map.insert(k, (t, v)).is_some() {
            return Err(failure());
        }
    }
    if r.position() != bytes.len() as u64 || map.len() != 6 {
        return Err(failure());
    }
    let get = |k: &str, t: u8, n: usize| -> Result<&[u8]> {
        let (kind, b) = map.get(k).ok_or_else(failure)?;
        if *kind != t || b.len() != n {
            return Err(failure());
        }
        Ok(b)
    };
    if get("$UUID", 0x42, 16)? != ARGON2ID || get("S", 0x42, 32)?.iter().all(|b| *b == 0) {
        return Err(failure());
    }
    let version = u32::from_le_bytes(get("V", 0x04, 4)?.try_into().unwrap());
    let mem = u64::from_le_bytes(get("M", 0x05, 8)?.try_into().unwrap());
    let iterations = u64::from_le_bytes(get("I", 0x05, 8)?.try_into().unwrap());
    let parallel = u32::from_le_bytes(get("P", 0x04, 4)?.try_into().unwrap());
    if version != 0x13
        || !(32 << 20..=0x7fffffff).contains(&mem)
        || !(2..=0xffffffff).contains(&iterations)
        || !(1..=64).contains(&parallel)
    {
        return Err("Выбери Argon2id v1.3, минимум 32 МиБ, 2 итерации, стандартные параметры. Файл не отправлен.".into());
    }
    Ok(())
}
// Deliberately only public format/header metadata and authenticated-block framing.
// No password, KDF computation, decryption, XML parsing, or record access.
fn verify<R: Read + Seek>(r: &mut R, total: u64) -> Result<()> {
    if total < 160 || total > MAX {
        return Err(failure());
    }
    let first = read_exact::<12, _>(r)?;
    if first[..8] != [0x03, 0xd9, 0xa2, 0x9a, 0x67, 0xfb, 0x4b, 0xb5]
        || !matches!(
            u32::from_le_bytes(first[8..12].try_into().unwrap()),
            0x40000 | 0x40001
        )
    {
        return Err(failure());
    }
    let mut header = first.to_vec();
    let mut fields = BTreeMap::<u8, Vec<u8>>::new();
    loop {
        let id = read_exact::<1, _>(r)?[0];
        let nraw = read_exact::<4, _>(r)?;
        let n = u32::from_le_bytes(nraw) as usize;
        if !matches!(id, 0 | 2 | 3 | 4 | 7 | 11) || n > 16384 || header.len() + 5 + n > 32768 {
            return Err(failure());
        }
        let mut v = vec![0; n];
        r.read_exact(&mut v).map_err(|_| failure())?;
        header.push(id);
        header.extend(nraw);
        header.extend(&v);
        if id == 0 {
            if v != [13, 10, 13, 10] {
                return Err(failure());
            }
            break;
        }
        if fields.insert(id, v).is_some() {
            return Err(failure());
        }
    }
    if fields.len() != 5 {
        return Err(failure());
    }
    let cipher = fields.get(&2).ok_or_else(failure)?;
    let iv = if cipher.as_slice() == AES {
        16
    } else if cipher.as_slice() == CHACHA {
        12
    } else {
        return Err(failure());
    };
    if !matches!(
        fields.get(&3).map(Vec::as_slice),
        Some([0, 0, 0, 0] | [1, 0, 0, 0])
    ) || fields
        .get(&4)
        .is_none_or(|v| v.len() != 32 || v.iter().all(|x| *x == 0))
        || fields
            .get(&7)
            .is_none_or(|v| v.len() != iv || v.iter().all(|x| *x == 0))
    {
        return Err(failure());
    }
    variant(fields.get(&11).ok_or_else(failure)?)?;
    let actual = read_exact::<32, _>(r)?;
    if Sha256::digest(&header)[..] != actual {
        return Err(
            "Некорректная контрольная сумма заголовка KDBX; синхронизация остановлена.".into(),
        );
    }
    // Header HMAC needs the master key and is intentionally NOT verified here.
    if read_exact::<32, _>(r)?.iter().all(|x| *x == 0) {
        return Err(failure());
    }
    let mut payload = false;
    loop {
        if read_exact::<32, _>(r)?.iter().all(|x| *x == 0) {
            return Err(failure());
        }
        let n = u32le(r)? as u64;
        let pos = r.stream_position().map_err(|_| failure())?;
        if n == 0 {
            if !payload || pos != total {
                return Err(failure());
            }
            break;
        }
        if n > MAX || pos.checked_add(n).is_none_or(|x| x + 36 > total) {
            return Err(failure());
        }
        // Seek over encrypted blocks. Do not read database content.
        r.seek(SeekFrom::Current(n as i64)).map_err(|_| failure())?;
        payload = true;
    }
    Ok(())
}
pub fn verify_blob(blob: &[u8]) -> Result<()> {
    verify(&mut Cursor::new(blob), blob.len() as u64)
}
pub fn verify_file(root:&Path)->Result<()>{
    let root=root.canonicalize().map_err(|_|failure())?;
    let dir=root.join("Secrets");let path=root.join(DATABASE);
    let dm=fs::symlink_metadata(&dir).map_err(|_|failure())?;
    let fm=fs::symlink_metadata(&path).map_err(|_|failure())?;
    if !dm.is_dir()||!fm.is_file()||(dm.file_attributes()|fm.file_attributes())&FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err(failure())}
    let canonical=path.canonicalize().map_err(|_|failure())?;
    if canonical.parent()!=Some(dir.as_path())||!canonical.starts_with(&root){return Err(failure())}
    let mut f=fs::File::open(&canonical).map_err(|_|failure())?;
    let n=f.metadata().map_err(|_|failure())?.len();
    verify(&mut f,n)
}
#[cfg(test)]
pub fn synthetic_fixture() -> Vec<u8> {
    // Format framing only; deliberately NOT a functioning database, not generated using a password.
    let mut b = vec![3, 217, 162, 154, 103, 251, 75, 181, 1, 0, 4, 0];
    fn field(b: &mut Vec<u8>, id: u8, v: &[u8]) {
        b.push(id);
        b.extend((v.len() as u32).to_le_bytes());
        b.extend(v)
    }
    field(&mut b, 2, &AES);
    field(&mut b, 3, &[1, 0, 0, 0]);
    field(&mut b, 4, &[1; 32]);
    field(&mut b, 7, &[2; 16]);
    let mut k = vec![0, 1];
    fn val(k: &mut Vec<u8>, id: u8, key: &str, v: &[u8]) {
        k.push(id);
        k.extend((key.len() as u32).to_le_bytes());
        k.extend(key.as_bytes());
        k.extend((v.len() as u32).to_le_bytes());
        k.extend(v)
    }
    val(&mut k, 0x42, "$UUID", &ARGON2ID);
    val(&mut k, 0x42, "S", &[3; 32]);
    val(&mut k, 0x04, "V", &0x13u32.to_le_bytes());
    val(&mut k, 0x05, "I", &3u64.to_le_bytes());
    val(&mut k, 0x05, "M", &(64u64 << 20).to_le_bytes());
    val(&mut k, 0x04, "P", &2u32.to_le_bytes());
    k.push(0);
    field(&mut b, 11, &k);
    field(&mut b, 0, &[13, 10, 13, 10]);
    let hash = Sha256::digest(&b);
    b.extend(hash);
    b.extend([8; 32]);
    b.extend([6; 32]);
    b.extend(32u32.to_le_bytes());
    b.extend([0xaa; 32]);
    b.extend([9; 32]);
    b.extend(0u32.to_le_bytes());
    b
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framing_is_fail_closed() {
        let b = synthetic_fixture();
        assert!(verify_blob(&b).is_ok());
        assert!(verify_blob(b"plain text").is_err());
        let mut corrupt = b.clone();
        corrupt[12 + 5] ^= 1;
        assert!(verify_blob(&corrupt).is_err());
        assert!(verify_blob(&b[..b.len() - 1]).is_err());
        let mut trailing = b;
        trailing.push(1);
        assert!(verify_blob(&trailing).is_err())
    }
}
