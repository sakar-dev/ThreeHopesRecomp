"""Compare the local native build with ARM64 execution of the same leaf routines."""
import hashlib
import json
from pathlib import Path
import random
import struct
import subprocess
import sys

import lz4.block
from unicorn import Uc, UC_ARCH_ARM64, UC_MODE_ARM, UC_PROT_EXEC, UC_PROT_READ
from unicorn.arm64_const import (
    UC_ARM64_REG_LR, UC_ARM64_REG_NZCV, UC_ARM64_REG_PC, UC_ARM64_REG_X0,
)


def cases(entry):
    # Exercise both sides of each reviewed comparison, including unsigned wrap.
    for v in (0, 1, 2, 7, 8, 25, 26, 58, 59, 255, 256, 309, 310, 339, 340,
              399, 400, 401, 402, 1023, 1024, 1025, 2**31-1, 2**31, 2**32-1,
              2**32, 2**64-1):
        yield (v, v, v, v)
    if entry == 0xb9d10:
        for mask in range(256):
            for index in range(10):
                yield (mask, index, 0, 0)
    rng = random.Random(entry)
    for _ in range(512):
        yield tuple(rng.getrandbits(64) for _ in range(4))


def reference(profile):
    path = Path(profile["Root"]) / "exefs" / "main"
    data = path.read_bytes()
    off, addr, size = struct.unpack_from("<III", data, 0x10)
    stored = struct.unpack_from("<I", data, 0x60)[0]
    if data[:4] != b"NSO0" or addr or not data[12] & 1 or size != 26278848:
        raise ValueError("expected a compressed Three Hopes 1.0.1 main")
    text = lz4.block.decompress(data[off:off+stored], uncompressed_size=size)
    if hashlib.sha256(text).hexdigest() != profile["Modules"]["main"]["TextSHA256"]:
        raise ValueError("main changed since preparation")
    base = 0x10000000
    stop = 0x20000000
    cpu = Uc(UC_ARCH_ARM64, UC_MODE_ARM)
    cpu.mem_map(base, (len(text)+4095) & ~4095, UC_PROT_READ | UC_PROT_EXEC)
    cpu.mem_write(base, text)
    cpu.reg_write(UC_ARM64_REG_LR, stop)
    cpu.reg_write(UC_ARM64_REG_NZCV, 0)
    initial = cpu.context_save()
    for entry in profile["Entries"]:
        for args in cases(entry):
            cpu.context_restore(initial)
            for i, value in enumerate(args):
                cpu.reg_write(UC_ARM64_REG_X0+i, value)
            cpu.emu_start(base+entry, stop, count=512)
            if cpu.reg_read(UC_ARM64_REG_PC) != stop:
                raise RuntimeError(f"{entry:#x} did not return within 512 instructions")
            yield (entry, *args), cpu.reg_read(UC_ARM64_REG_X0)


def main(folder):
    profile = json.loads((folder / "profile.json").read_text(encoding="utf-8"))
    expected = list(reference(profile))
    if not expected:
        raise ValueError("no routines to compare")
    rows = "".join(" ".join(map(str, row)) + "\n" for row, _ in expected)
    exe = folder / "routines.exe"
    result = subprocess.run([str(exe), "--batch"], input=rows, text=True,
                            stdout=subprocess.PIPE, check=True, timeout=30)
    counts = {}
    for (row, want), got in zip(expected, result.stdout.splitlines(), strict=True):
        if int(got) != want:
            raise RuntimeError(f"{row[0]:#x} {row[1:]}: native {got}, ARM64 {want}")
        addr = hex(row[0])
        counts[addr] = counts.get(addr, 0) + 1
    report = {"mainTextSHA256": profile["Modules"]["main"]["TextSHA256"],
              "exeSHA256": hashlib.sha256(exe.read_bytes()).hexdigest(),
              "matchedX0": counts, "total": len(expected)}
    (folder / "comparison.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"{len(counts)} routines, {len(expected)} matching X0 returns")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python tools/compare.py <trusted local build folder>")
    main(Path(sys.argv[1]).resolve())
