"""Prepare the two AMD FSR 1 compute stages from verified upstream headers."""
import hashlib
import io
from pathlib import Path
import subprocess
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
DEST = ROOT / "local/fsr"
AMD = "https://raw.githubusercontent.com/GPUOpen-Effects/FidelityFX-FSR/a21ffb8f6c13233ba336352bdff293894c706575/"
GLSL = "https://github.com/KhronosGroup/glslang/releases/download/16.7.0/glslang-16.7.0-windows-x86_64-release.zip"
FILES = {
    "ffx-fsr/ffx_a.h": "f60e2722fcd13989523b9164d776ab382b3692791767f3bf8bb19967f763f3fb",
    "ffx-fsr/ffx_fsr1.h": "93c3922362ea7fc99cbcc698ca30c98de4f8c246d1fbb0b09e015ddef38ce3a5",
    "license.txt": "db089274ce766da70f5b7d791029c3486f9f9e27c8c79c652689603d3192e802",
}

def verified(data, digest):
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError("Unexpected source or tool digest")
    return data

def prepare():
    DEST.mkdir(parents=True, exist_ok=True)
    for name, digest in FILES.items():
        path = DEST / Path(name).name
        if not path.exists():
            path.write_bytes(verified(urllib.request.urlopen(AMD + name, timeout=45).read(), digest))
        verified(path.read_bytes(), digest)
    archive = DEST / "glslang.zip"
    if not archive.exists():
        archive.write_bytes(urllib.request.urlopen(GLSL, timeout=90).read())
    data = verified(archive.read_bytes(), "33ac52645145fe2f31f4d7bd451d9b5b8843a38d43efb8945aab49cc9fe28ae1")
    compiler = DEST / "glslang.exe"
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        compiler.write_bytes(z.read("bin/glslang.exe"))
    for name, flags in [("easu", []), ("rcas", ["-DSHARPEN=1"])]:
        subprocess.run([compiler, "-V", *flags, "-I" + str(DEST), ROOT / "native/ports/fsr.comp",
                        "-o", DEST / (name + ".spv")], check=True)
    for name,flags in [("edge",[]),("edge_high",["-DHIGH=1"]),("fxaa",["-DFXAA=1"])]:
        subprocess.run([compiler,"-V",*flags,ROOT/"native/ports/edge.comp","-o",DEST/(name+".spv")],check=True)
    subprocess.run([compiler,"-V","-DBOUNCE=1",ROOT/"native/ports/indirect.comp","-o",DEST/"bounce.spv"],check=True)
    for name in ("depth.vert", "depth.frag", "hdr.comp","indirect.comp","outline.comp"):
        subprocess.run([compiler, "-V", ROOT / "native/ports" / name,
                        "-o", DEST / (name + ".spv")], check=True)

if __name__ == "__main__":
    prepare()
