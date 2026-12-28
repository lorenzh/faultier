"""Bundle the CLI and exercise the files users will actually unpack."""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def check_package(directory, exe, version):
    def run(*args):
        return subprocess.check_output(
            [str(directory / exe), *args], cwd=directory, text=True, encoding="utf-8"
        ).strip()

    if run("--version") != f"faultier {version}":
        raise RuntimeError("The binary and release versions differ")
    run("validate", "examples/break.yaml")
    checks = [
        (["run", "examples/sunday.yaml", "--fast"], "waiting"),
        (["approve", "return-to-work", "present_me"], "waiting"),
        (["veto", "return-to-work", "future_me"], "staying_on_sofa"),
    ]
    for args, expected in checks:
        result = json.loads(run("--json", *args))
        if result["status"] != expected or result["elapsed"] != 6540:
            raise RuntimeError(f"Unexpected result from {args}: {result}")


def package(target, version):
    arch, _, system, *_ = target.split("-")
    system = {"darwin": "macos"}.get(system, system)
    windows = system == "windows"
    exe = "faultier.exe" if windows else "faultier"
    name = f"faultier-v{version}-{system}-{arch}"
    out = Path("dist").resolve()
    out.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        root = Path(work).resolve()
        bundle = root / name
        bundle.mkdir()
        shutil.copy2(Path("target") / target / "release" / exe, bundle / exe)
        shutil.copy2("README.md", bundle)
        for folder in ("docs", "examples"):
            shutil.copytree(folder, bundle / folder)
        archive = shutil.make_archive(
            str(out / name), "zip" if windows else "gztar", root, name
        )
        unpacked = root / "unpacked"
        shutil.unpack_archive(archive, unpacked)
        check_package(unpacked / name, exe, version)
        print(f"Verified {archive}")


if __name__ == "__main__":
    package(*sys.argv[1:])
