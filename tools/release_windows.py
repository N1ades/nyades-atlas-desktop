"""Prepare and publish only the exact stable Atlas CI release artifacts."""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import tomllib
import zipfile
from pathlib import Path

REPO = "N1ades/nyades-atlas-desktop"
EXE = "Nyades-Atlas-Windows-x64.exe"
NOTICES = "Nyades-Atlas-Windows-x64.zip"
SUMS = "SHA256SUMS.txt"
FILES = (EXE, NOTICES, SUMS)
ROOT = Path(__file__).resolve().parents[1]


def version_tag(tag):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    if not re.fullmatch(r"v(?:0|[1-9]\d{0,5})\.(?:0|[1-9]\d{0,5})\.(?:0|[1-9]\d{0,5})", tag) or tag != "v" + version:
        raise ValueError("Release tag must equal the exact stable Cargo package version")
    return version


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def prepare(source, destination, tag):
    version_tag(tag)
    source, destination = Path(source).resolve(), Path(destination).resolve()
    executable = source / "nyades-atlas.exe"
    if not 1048576 <= executable.stat().st_size <= 80 * 1024 * 1024:
        raise ValueError("Unexpected executable size")
    destination.mkdir(parents=True)
    shutil.copyfile(executable, destination / EXE)
    with zipfile.ZipFile(destination / NOTICES, "x", compression=zipfile.ZIP_DEFLATED) as archive:
        for name in ("nyades-atlas.exe", "LICENSE", "THIRD-PARTY-NOTICES.txt"):
            info=zipfile.ZipInfo(name,date_time=(2026,1,1,0,0,0))
            info.compress_type=zipfile.ZIP_DEFLATED
            archive.writestr(info,(source/name).read_bytes())
    (destination / SUMS).write_text("".join(f"{digest(destination / name)}  {name}\n" for name in (EXE, NOTICES)), encoding="ascii")


def verify_assets(release, destination, tag):
    if release.get("tag_name") != tag or release.get("draft") is not True or release.get("prerelease") is not False:
        raise ValueError("Expected the exact newly created stable draft release")
    assets = release["assets"]
    if sorted(a["name"] for a in assets) != sorted(FILES):
        raise ValueError("Unexpected release assets")
    for asset in assets:
        local = destination / asset["name"]
        if asset["state"] != "uploaded" or asset["size"] != local.stat().st_size or asset["digest"] != "sha256:" + digest(local):
            raise ValueError(f"GitHub digest/size mismatch for {asset['name']}")


def order(tag):
    if not re.fullmatch(r"v(?:0|[1-9]\d{0,5})\.(?:0|[1-9]\d{0,5})\.(?:0|[1-9]\d{0,5})",tag):
        raise ValueError("Unexpected stable release tag")
    return tuple(int(x) for x in tag[1:].split("."))


def ensure_newer(pages, tag):
    for page in pages:
        for release in page:
            if not release["draft"] and not release["prerelease"] and order(release["tag_name"]) >= order(tag):
                raise ValueError("A matching or newer stable release already exists")


def remote_releases(tag):
    pages = json.loads(subprocess.check_output(["gh", "api", "--paginate", "--slurp", f"repos/{REPO}/releases?per_page=100"]))
    ensure_newer(pages,tag)
    return pages


def exact_draft_id(pages,tag):
    same=[r for page in pages for r in page if r["tag_name"]==tag]
    if not same:
        return None
    if len(same)!=1 or same[0]["draft"] is not True or same[0]["prerelease"] is not False or type(same[0]["id"]) is not int or same[0]["id"]<=0:
        raise ValueError("Existing release is not the unique expected stable draft")
    return same[0]["id"]


def publish(destination, tag):
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("GITHUB_REPOSITORY") != REPO or os.environ.get("GITHUB_REF") != "refs/tags/" + tag:
        raise ValueError("Release publication runs only for a matching tag on the official GitHub repository")
    version_tag(tag)
    destination = Path(destination).resolve()
    if sorted(p.name for p in destination.iterdir()) != sorted(FILES):
        raise ValueError("Prepared release folder has unexpected files")
    release_id=exact_draft_id(remote_releases(tag),tag)
    # No artifact execution in this contents:write job. No clobber or overwrite.
    # Drafts are listed by the authenticated Releases endpoint, not by the published tag endpoint.
    if release_id is None:
        subprocess.run(["gh", "release", "create", tag, *map(str, (destination / name for name in FILES)), "--draft", "--verify-tag", "--generate-notes", "--repo", REPO], check=True)
        release_id=exact_draft_id(remote_releases(tag),tag)
    if release_id is None:
        raise ValueError("New stable draft was not found")
    check = subprocess.check_output(["gh", "api", f"repos/{REPO}/releases/{release_id}"])
    verify_assets(json.loads(check), destination, tag)
    remote_releases(tag)
    subprocess.run(["gh", "release", "edit", tag, "--draft=false", "--latest", "--repo", REPO], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source")
    parser.add_argument("--destination", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    if args.publish:
        publish(args.destination,args.tag)
    else:
        if not args.source: parser.error("--source is required to prepare")
        prepare(args.source,args.destination,args.tag)
