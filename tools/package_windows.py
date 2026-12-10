"""Package the Windows executable with declared licenses and available package notices."""
import argparse, json, re, shutil, subprocess
from pathlib import Path

def package(exe, destination, toolchain=None):
    root=Path(__file__).resolve().parents[1]
    out=Path(destination).resolve()
    if out.exists(): raise FileExistsError("Choose a new output directory")
    args=["cargo"]+(["+"+toolchain] if toolchain else [])+["metadata","--locked","--format-version","1","--filter-platform","x86_64-pc-windows-msvc"]
    metadata=json.loads(subprocess.check_output(args,cwd=root))
    packages=sorted(metadata["packages"],key=lambda p:(p["name"],p["version"]))
    out.mkdir(parents=True)
    shutil.copyfile(Path(exe).resolve(),out/"nyades-atlas.exe")
    shutil.copyfile(root/"LICENSE",out/"LICENSE")
    notices=["Nyades Atlas Windows distribution","Dependency license declarations and notices from the exact locked Windows graph.","Includes build dependencies conservatively. Each dependency retains its own copyright/license.","Source releases are available at the version-specific crates.io URLs below.",""]
    for p in packages:
        if p["name"]=="nyades-atlas" and p["source"] is None:continue
        crate=Path(p["manifest_path"]).parent
        text_files=[x for x in crate.iterdir() if x.is_file() and re.match(r"(?i)^(license|licence|copying|copyright|notice)(?:[._-].*)?$",x.name)]
        if p["license_file"]:
            explicit=crate/p["license_file"]
            if explicit.is_file() and explicit not in text_files:text_files.append(explicit)
        notices.extend(["="*72,f'{p["name"]} {p["version"]}',f'Declared license: {p["license"] or "see license file"}',f'https://crates.io/crates/{p["name"]}/{p["version"]}'])
        if p.get("repository"):
            repo=p["repository"]
            revision=crate/".cargo_vcs_info.json"
            if revision.is_file():
                vcs=json.loads(revision.read_text(encoding="utf8")).get("git",{}).get("sha1")
                if vcs and repo.startswith("https://github.com/"):repo=repo.removesuffix(".git")+"/tree/"+vcs
            notices.append(f'Source repository: {repo}')
        if not text_files:notices.append("The registry package does not include a root license text; refer to the declared license and exact source link.")
        for f in sorted(text_files,key=lambda x:x.name.lower()):
            notices.extend(["",f"--- {f.name} ---",f.read_text(encoding="utf8",errors="replace")])
    (out/"THIRD-PARTY-NOTICES.txt").write_text("\n".join(notices)+"\n",encoding="utf8")
    print(f"Packaged {len(packages)-1} locked Windows dependencies and their available notices.")
if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--exe",required=True);p.add_argument("--destination",required=True);p.add_argument("--toolchain")
    a=p.parse_args();package(a.exe,a.destination,a.toolchain)
