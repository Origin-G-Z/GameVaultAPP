"""Build metadata and tag-only publishing for the GameVault Windows updater."""
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import sys
import tomllib
from urllib.parse import urlencode

ROOT = Path(__file__).resolve().parents[1]
REPO = "Origin-G-Z/GameVaultAPP"
SUMS = "SHA256SUMS.txt"
MARKER = "<!-- GameVault release workflow -->"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def version_tuple(value):
    require(re.fullmatch(r"(?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2}", value),
            "Use a numeric version such as 1.0.1")
    numbers = tuple(map(int, value.split(".")))
    require(numbers[0] <= 255 and numbers[1] <= 255 and numbers[2] <= 65535,
            "Windows Installer requires major/minor <= 255 and build <= 65535")
    return numbers


def version(root=ROOT):
    manifest = tomllib.loads((root / "Cargo.toml").read_text("utf-8"))["package"]
    locked = tomllib.loads((root / "Cargo.lock").read_text("utf-8"))["package"]
    value = manifest["version"]
    version_tuple(value)
    require([p["version"] for p in locked if p["name"] == "gamevault"] == [value],
            "Cargo.lock does not match Cargo.toml. Update the lockfile and commit both.")
    if os.getenv("GITHUB_EVENT_NAME") == "push":
        require(os.getenv("GITHUB_REF") == f"refs/tags/v{value}",
                f"Expected tag v{value} to match Cargo.toml")
    return value


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def assets(directory, value, write=False):
    exe, msi = [directory / f"GameVault-{value}-x64.{ext}" for ext in ("exe", "msi")]
    require(64 <= exe.stat().st_size <= 96 * 1024**2, "Unexpected EXE size")
    with exe.open("rb") as stream:
        header = stream.read(64)
        stream.seek(int.from_bytes(header[60:64], "little"))
        require(header[:2] == b"MZ" and stream.read(6) == b"PE\x00\x00\x64\x86",
                "Expected a Windows x64 executable")
    with msi.open("rb") as stream:
        require(stream.read(8) == bytes.fromhex("d0cf11e0a1b11ae1"), "Invalid MSI container")
    files = {exe: digest(exe), msi: digest(msi)}
    content = "".join(f"{sha}  {path.name}\n" for path, sha in files.items()).encode("ascii")
    sums = directory / SUMS
    if write:
        sums.write_bytes(content)
        print(content.decode("ascii"), end="")
    require(sums.read_bytes() == content, "SHA256SUMS mismatch")
    files[sums] = digest(sums)
    return files


def github(method, route, body=None, *, upload=None, optional=False):
    # Tokens are sent only to GitHub's API hosts; do not follow redirects.
    headers = {"Authorization": "Bearer " + os.environ["GH_TOKEN"],
               "Accept": "application/vnd.github+json", "User-Agent": "GameVault-release",
               "X-GitHub-Api-Version": "2022-11-28"}
    if upload:
        headers["Content-Type"] = "application/octet-stream"
        payload = upload.read_bytes()
    elif body is not None:
        headers["Content-Type"] = "application/json"
        payload = json.dumps(body).encode()
    else:
        payload = None
    conn = http.client.HTTPSConnection("uploads.github.com" if upload else "api.github.com",
                                      timeout=150)
    try:
        conn.request(method, f"/repos/{REPO}{route}", payload, headers)
        response = conn.getresponse()
        data = response.read()
        if optional and response.status == 404:
            return None
        require(200 <= response.status < 300,
                f"{method} {route} failed: HTTP {response.status} {response.reason}")
        return json.loads(data)
    finally:
        conn.close()


def notes(value, previous, api):
    tag = f"v{value}"
    custom = ROOT / "release-notes" / f"{tag}.md"
    if custom.is_file():
        changes = custom.read_text("utf-8-sig").strip()
    else:
        args = {"tag_name": tag}
        if previous:
            args["previous_tag_name"] = previous
        changes = api("POST", "/releases/generate-notes", args)["body"].strip()
    return f"""{MARKER}
## GameVault {tag}

适用于 Windows 10 / 11 x64，需要 Microsoft Edge WebView2 Runtime。

- 独立版请下载 `GameVault-{value}-x64.exe`，直接运行。
- 需要安装版和快捷方式时，请下载 `GameVault-{value}-x64.msi`。
- 升级前请完全退出旧版。校验值见 `{SUMS}`，两个文件均未签名。

{changes}

[使用说明](https://github.com/{REPO}/blob/{tag}/README.md) · [OneDrive 配置](https://github.com/{REPO}/blob/{tag}/OneDrive.md)
"""


def check_asset(item, path, sha):
    require(item["name"] == path.name and item["state"] == "uploaded"
            and item["size"] == path.stat().st_size and item["digest"] == f"sha256:{sha}",
            f"GitHub asset validation failed for {path.name}; draft not published")


def publish(value, files, api=github):
    tag = f"v{value}"
    require(os.environ.get("GITHUB_REPOSITORY") == REPO
            and os.environ.get("GITHUB_EVENT_NAME") == "push"
            and os.environ.get("GITHUB_REF") == "refs/tags/" + tag,
            "Publishing requires a version tag push in the upstream repository")
    sha = os.environ["GITHUB_SHA"]

    def check_target():
        require(api("GET", f"/commits/{tag}")["sha"] == sha, "Tag target changed")
        latest = api("GET", "/releases/latest", optional=True)
        if latest:
            previous = latest["tag_name"]
            require(version_tuple(value) > version_tuple(previous.removeprefix("v")),
                    f"Refusing to replace or downgrade Latest ({previous})")
            return previous

    previous = check_target()
    matches = []
    page = 1
    while True:
        batch = api("GET", f"/releases?per_page=100&page={page}")
        matches.extend(r for r in batch if r["tag_name"] == tag)
        if len(batch) < 100:
            break
        page += 1
    require(len(matches) <= 1, "Multiple releases for this tag; inspect drafts manually")
    if matches:
        draft = matches[0]
    else:
        draft = api("POST", "/releases", {
            "tag_name": tag, "target_commitish": sha, "name": f"GameVault {tag}",
            "body": notes(value, previous, api), "draft": True, "prerelease": False,
        })

    def verify_draft(release):
        require(release["draft"] and not release["prerelease"]
                and release["tag_name"] == tag and release["target_commitish"] == sha
                and (release["body"] or "").startswith(MARKER),
                "Refusing to modify an existing public release or unrelated draft")
        items = {item["name"]: item for item in release["assets"]}
        require(len(items) == len(release["assets"])
                and set(items) <= {p.name for p in files}, "Unexpected assets in draft")
        return items

    existing = verify_draft(draft)
    route = f"/releases/{int(draft['id'])}"
    for path, checksum in files.items():
        item = existing.get(path.name)
        if item is None:
            item = api("POST", route + "/assets?" + urlencode({"name": path.name}), upload=path)
        check_asset(item, path, checksum)
        print(f"Verified {path.name} ({checksum})")
    check_target()
    uploaded = verify_draft(api("GET", route))
    for path, checksum in files.items():
        check_asset(uploaded[path.name], path, checksum)
    release = api("PATCH", route, {"draft": False, "prerelease": False, "make_latest": "true"})
    require(not release["draft"] and not release["prerelease"], "Release did not publish")
    print(release["html_url"])


if __name__ == "__main__":
    command, = sys.argv[1:]
    value = version()
    if command == "version":
        print(value)
    elif command == "checksums":
        assets(ROOT / "dist", value, write=True)
    elif command == "publish":
        publish(value, assets(ROOT / "dist", value))
    else:
        raise SystemExit("Expected version, checksums or publish")
