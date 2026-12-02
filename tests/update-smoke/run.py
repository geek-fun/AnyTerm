import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

BUNDLES = {
    "app": (".app.tar.gz", "darwin-aarch64" if platform.machine() == "arm64" else "darwin-x86_64"),
    "nsis": (".exe", "windows-x86_64-nsis"),
    "msi": (".msi", "windows-x86_64-msi"),
    "appimage": (".AppImage", "linux-x86_64-appimage"),
    "deb": (".deb", "linux-x86_64-deb"),
}
PRODUCT = "AnyTerm Updater Smoke"
PORT = 48251
BASE = f"http://127.0.0.1:{PORT}"
EVIDENCE = Path("smoke-evidence").resolve()
REPORT = EVIDENCE / "app.log"


def instrument_checkout():
    """Set up disposable test builds with their own app ID and loopback-only feed."""
    updates = Path("src-tauri/src/updates.rs")
    source = updates.read_text(encoding="utf-8")
    source = source.replace(
        "https://github.com/geek-fun/AnyTerm/releases/latest/download/latest.json",
        f"{BASE}/latest.json", 1,
    )
    start = source.index("    // A release manifest")
    end = source.index("    let version = update.version", start)
    source = source[:start] + f"""    if update.download_url.as_str() != "{BASE}/candidate" {{
        return Err("Expected the isolated smoke-test asset".into());
    }}

""" + source[end:]
    updates.write_text(source, encoding="utf-8")

    main = Path("src-tauri/src/main.rs")
    source = main.read_text(encoding="utf-8").replace("fn main() {", """
#[tauri::command]
fn smoke_report(app: AppHandle, message: String, done: bool) -> Result<(), String> {
    use std::io::Write;
    let mut report = std::fs::OpenOptions::new()
        .append(true).create(true).open(env!("ANYTERM_SMOKE_REPORT"))
        .map_err(|error| error.to_string())?;
    writeln!(report, "{message}").map_err(|error| error.to_string())?;
    if done {
        app.exit(if message.starts_with("FAIL") { 1 } else { 0 });
    }
    Ok(())
}

fn main() {""").replace(
        "        .manage(SshSessions::default())",
        """        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                webview.eval(include_str!("updater_smoke.js")).expect("start update smoke driver");
            }
        })
        .manage(SshSessions::default())""",
    ).replace("            updates::install_app_update", "            updates::install_app_update,\n            smoke_report")
    main.write_text(source, encoding="utf-8")
    shutil.copyfile("tests/update-smoke/drive.js", "src-tauri/src/updater_smoke.js")


def build(version, bundle, suffix, working_dir, environment, npm):
    config = {
        "productName": PRODUCT,
        "identifier": "club.geekfun.anyterm-updater-smoke",
        "version": version,
        "bundle": {"createUpdaterArtifacts": True},
        "plugins": {"updater": {
            "pubkey": (working_dir / "updater.key.pub").read_text().strip(),
            "dangerousInsecureTransportProtocol": True,
        }},
    }
    config_file = working_dir / "tauri-smoke.json"
    config_file.write_text(json.dumps(config), encoding="utf-8")
    subprocess.run(
        [npm, "run", "tauri", "--", "build", "--ci", "--bundles", bundle,
         "--config", str(config_file), "--", "--locked"], env=environment, check=True,
    )
    root = Path("src-tauri/target/release/bundle") / ("macos" if bundle == "app" else bundle)
    packages = [file for file in root.glob(f"*{suffix}") if bundle == "app" or version in file.name]
    if len(packages) != 1:
        raise RuntimeError(f"Expected one {bundle} package for {version}, got {packages}")
    package = packages[0]
    dest = working_dir / version / package.name
    dest.parent.mkdir()
    shutil.copy2(package, dest)
    return dest, package.with_name(package.name + ".sig").read_text().strip()


def install_initial(bundle, package):
    if bundle == "app":
        subprocess.run(["tar", "-xzf", str(package), "-C", str(package.parent)], check=True)
        return package.parent / f"{PRODUCT}.app" / "Contents" / "MacOS" / "AnyTerm"
    if bundle == "appimage":
        package.chmod(0o755)
        return package
    if bundle == "deb":
        subprocess.run(["sudo", "-n", "dpkg", "-i", str(package)], check=True)
        return Path("/usr/bin/AnyTerm")
    if bundle == "nsis":
        install_dir = Path(os.environ["LOCALAPPDATA"]) / PRODUCT
        subprocess.run([str(package), "/S", "/D=" + str(install_dir)], check=True, timeout=120)
    else:
        install_dir = Path(os.environ["ProgramFiles"]) / PRODUCT
        msiexec = Path(os.environ["SystemRoot"]) / "System32" / "msiexec.exe"
        log = EVIDENCE / "msi-initial.log"
        # Windows Installer parses the raw command line. Quote each path explicitly.
        subprocess.run(
            f'"{msiexec}" /i "{package}" /quiet /norestart /L*V "{log}"',
            check=True, timeout=150,
        )
    return install_dir / "AnyTerm.exe"


def exercise(bundle, target, executable, update, signature, environment):
    payload = update.read_bytes()
    corrupted = payload[:-1] + bytes([payload[-1] ^ 1])
    manifest = json.dumps({
        "version": "1.0.1", "notes": "Signed native update smoke test",
        "platforms": {target: {"url": f"{BASE}/candidate", "signature": signature}},
    }).encode()
    requests = []
    def app_log():
        return REPORT.read_text(encoding="utf-8") if REPORT.exists() else ""

    class Feed(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/latest.json":
                if "Update checks disabled on launch" not in app_log():
                    requests.append("unexpected feed request before opt-in")
                else:
                    requests.append("checked feed")
                body = manifest
            elif self.path == "/candidate":
                first = "downloaded corrupted package" not in requests
                requests.append("downloaded corrupted package" if first else "downloaded signed package")
                body = corrupted if first else payload
            else:
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    with ThreadingHTTPServer(("127.0.0.1", PORT), Feed) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        fingerprint = hashlib.sha256(executable.read_bytes()).digest()
        changed_at = None
        relaunched = False
        with (EVIDENCE / "process.log").open("w", encoding="utf-8") as process_log:
            def launch():
                return subprocess.Popen(
                    [str(executable)], env=environment, stdout=process_log, stderr=process_log,
                )

            processes = [launch()]
            try:
                deadline = time.monotonic() + 180
                while time.monotonic() < deadline:
                    report = app_log()
                    if "FAIL " in report:
                        raise RuntimeError(report)
                    if "Verified installed version 1.0.1" in report:
                        expected = ["checked feed", "downloaded corrupted package",
                                    "downloaded signed package", "checked feed"]
                        if requests != expected:
                            raise RuntimeError(f"Unexpected updater requests: {requests}")
                        for marker in ("Update checks disabled on launch", "Reviewed changelog for 1.0.1",
                                       "Rejected corrupted package"):
                            if marker not in report:
                                raise RuntimeError(f"Missing evidence: {marker}")
                        print(report, end="")
                        print(f"{bundle}: {requests}")
                        return
                    if os.name == "nt" and not relaunched and processes[0].poll() is not None:
                        try:
                            changed = hashlib.sha256(executable.read_bytes()).digest() != fingerprint
                        except OSError:
                            changed = False
                        if changed and changed_at is None:
                            changed_at = time.monotonic()
                        if changed and time.monotonic() - changed_at > 12 and "Launched 1.0.1" not in report:
                            processes.append(launch())
                            relaunched = True
                    time.sleep(0.4)
                raise RuntimeError(f"Installed update did not complete. Requests: {requests}\n{app_log()}")
            finally:
                for process in processes:
                    if process.poll() is None:
                        process.terminate()
                server.shutdown()


def main():
    bundle = sys.argv[1]
    suffix, target = BUNDLES[bundle]
    EVIDENCE.mkdir(exist_ok=True)
    instrument_checkout()
    npm = shutil.which("npm")
    with tempfile.TemporaryDirectory(prefix="anyterm-smoke-") as temporary:
        working_dir = Path(temporary).resolve()
        private_key = working_dir / "updater.key"
        subprocess.run(
            [npm, "run", "tauri", "--", "signer", "generate", "--ci",
             "--password", "", "--write-keys", str(private_key)],
            check=True, stdout=subprocess.DEVNULL,
        )
        environment = os.environ | {
            "ANYTERM_SMOKE_REPORT": str(REPORT),
            "TAURI_SIGNING_PRIVATE_KEY": private_key.read_text().strip(),
            "TAURI_SIGNING_PRIVATE_KEY_PASSWORD": "",
            "WEBKIT_DISABLE_COMPOSITING_MODE": "1",
            "NO_AT_BRIDGE": "1",
        }
        older, _ = build("1.0.0", bundle, suffix, working_dir, environment, npm)
        newer, signature = build("1.0.1", bundle, suffix, working_dir, environment, npm)
        if bundle == "deb":
            # Exercise the real dpkg path using the disposable runner's noninteractive sudo.
            tools = working_dir / "bin"
            tools.mkdir()
            pkexec = tools / "pkexec"
            pkexec.write_text('#!/bin/sh\nexec sudo -n "$@"\n')
            pkexec.chmod(0o755)
            environment["PATH"] = str(tools) + os.pathsep + environment["PATH"]
        executable = install_initial(bundle, older)
        if not executable.is_file():
            raise RuntimeError(f"Installed executable not found: {executable}")
        exercise(bundle, target, executable, newer, signature, environment)


if __name__ == "__main__":
    main()
