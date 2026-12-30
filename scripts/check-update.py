"""Обновление настоящей программой: вместо GitHub — ответ и файл выпуска из этой сборки.

python scripts/check-update.py dist/файл-выпуска [Программа.app для Mac]
Ставит программу для текущего пользователя, поэтому запускать только на сервере сборки.
"""
import hashlib, json, os, pathlib, shutil, subprocess, sys, tempfile, time

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")
NAME = "Rilux"
NOTES = "### Новое\n- Проверка обновления"
if not os.environ.get("CI"):
    raise SystemExit("Проверка заменяет установленную программу: только для сервера сборки")

asset = pathlib.Path(sys.argv[1]).resolve()
d = pathlib.Path(tempfile.mkdtemp())
web = d / "web"
web.mkdir()
shutil.copy(asset, web / asset.name)
data = asset.read_bytes()
real = hashlib.sha256(data).hexdigest()
for name, digest in ("good", real), ("bad", "0" * 64):
    (web / f"{name}.json").write_text(json.dumps({"tag_name": "v99.0.0", "body": NOTES, "assets": [
        {"browser_download_url": f"{web.as_uri()}/{asset.name}", "size": len(data), "digest": "sha256:" + digest}]}), encoding="utf-8")


def update(exe, name):
    env = dict(os.environ, **{NAME.upper() + "_UPDATE_API": f"{web.as_uri()}/{name}.json"})
    return subprocess.run([str(exe), "--update"], env=env, timeout=120).returncode


def wait(what, ready):
    for _ in range(60):
        if ready():
            return
        time.sleep(1)
    raise SystemExit("не дождались: " + what)


def unpack():
    shutil.unpack_archive(str(asset), d / "first")
    return next(p.parent for p in (d / "first").rglob("install.*") if p.suffix in (".ps1", ".sh"))


if sys.platform == "win32":
    subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(unpack() / "install.ps1"), "-NoSettings"], check=True, timeout=120)
    home = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / NAME
    exe, sign = home / f"{NAME}.exe", home / "uninstall.ps1"
    link = pathlib.Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/Rilux.lnk"
    started = lambda: f"{NAME}.exe".lower().encode() in subprocess.run(["tasklist"], capture_output=True).stdout.lower()
    with open(exe, "ab") as f:
        f.write(b"OLD")
    # На сервере без видеокарты окну может не хватить OpenGL: тогда программа сразу закрывается сама.
    probe = subprocess.Popen([str(exe)], stderr=subprocess.PIPE)
    try:
        code = probe.wait(8)
        window = False
        print("Окно на этом сервере не открывается, код", code, probe.stderr.read().decode("utf-8", "replace").strip()[-300:])
    except subprocess.TimeoutExpired:
        window = True
        print("Окно открыто: обновление должно его закрыть и открыть новое")
    # Ярлык и uninstall.ps1 вернёт только новая установка; ярлык — в самом её конце.
    link.unlink()
    sign.unlink()
    assert update(exe, "bad") != 0 and exe.read_bytes().endswith(b"OLD"), "поставлен файл с чужой контрольной суммой"
    assert update(exe, "good") == 0, "обновление не началось"
    wait("установка новой версии", lambda: link.exists() and sign.exists() and not exe.read_bytes().endswith(b"OLD"))
    if window:
        assert probe.wait(5) is not None, "прежнее окно не закрылось"
        wait("запуск новой версии", started)
    subprocess.run(["taskkill", "/F", "/IM", f"{NAME}.exe"])
elif sys.platform == "darwin":
    app = d / "Applications" / f"{NAME}.app"
    shutil.copytree(sys.argv[2], app, symlinks=True)
    exe, sign = app / "Contents/MacOS" / NAME, app / "Contents/Resources/old"
    sign.touch()
    assert update(exe, "bad") != 0 and sign.exists(), "поставлен файл с чужой контрольной суммой"
    assert update(exe, "good") == 0 and not sign.exists(), "программа не заменилась"
    subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], check=True)
    assert [p.name for p in app.parent.iterdir()] == [f"{NAME}.app"], "остались лишние файлы"
else:
    os.environ["HOME"] = str(d / "home")
    os.environ.pop("XDG_DATA_HOME", None)
    os.environ.pop("XDG_CONFIG_HOME", None)
    (d / "home").mkdir()
    subprocess.run(["sh", str(unpack() / "install.sh"), "--no-default"], check=True, stdin=subprocess.DEVNULL)
    exe = d / "home/.local/bin" / NAME.lower()
    with open(exe, "ab") as f:
        f.write(b"OLD")
    assert update(exe, "bad") != 0 and exe.read_bytes().endswith(b"OLD"), "поставлен файл с чужой контрольной суммой"
    assert update(exe, "good") == 0 and not exe.read_bytes().endswith(b"OLD"), "программа не заменилась"
if sys.platform != "win32":
    left = [p.name for p in pathlib.Path(tempfile.gettempdir()).glob(f"{NAME.lower()}-update-*")]
    assert not left, f"остались временные файлы: {left}"
print("Обновление:", subprocess.run([str(exe), "--version"], capture_output=True, text=True).stdout.strip() or "установлено")
