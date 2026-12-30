package main

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/binary"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"

	"threehopesrecomp/internal/arm64"
	"threehopesrecomp/internal/nso"
)

func TestNativeSum(t *testing.T) {
	dir := t.TempDir()
	input, src := filepath.Join(dir, "sample.nso"), filepath.Join(dir, "sum.go")
	if err := run([]string{"sample", input}); err != nil {
		t.Fatal(err)
	}
	args := []string{"lift", input, "0", src}
	if err := run(args); err != nil {
		t.Fatal(err)
	}
	if err := run(args); !os.IsExist(err) {
		t.Fatalf("expected existing output to be protected, got %v", err)
	}
	testNative(t, src, map[string]string{"0": "0", "1": "1", "10": "55", "100000": "5000050000"})
}

func words(ws ...uint32) []byte {
	var b []byte
	for _, w := range ws {
		b = binary.LittleEndian.AppendUint32(b, w)
	}
	return b
}

func TestNativeRegisterWidths(t *testing.T) {
	// Branch around a literal, wrap W0, replace its high halfword, then
	// subtract X0 from XZR. The input's high 32 bits must disappear.
	code := words(0x14000002, 0xffffffff, 0x11000400, 0x72a00020, 0xcb0003e0, 0xd65f03c0)
	data, err := arm64.Lift(code, 0x1000, 0x1000)
	if err != nil {
		t.Fatal(err)
	}
	src := filepath.Join(t.TempDir(), "width.go")
	if err := os.WriteFile(src, data, 0600); err != nil {
		t.Fatal(err)
	}
	testNative(t, src, map[string]string{
		"0xffffffffffffffff": "18446744073709486080",
		"0x1234567800000000": "18446744073709486079",
	})
}

func testNative(t *testing.T, src string, cases map[string]string) {
	t.Helper()
	exe := filepath.Join(filepath.Dir(src), "func.exe")
	cmd := exec.Command(filepath.Join(runtime.GOROOT(), "bin", "go"), "build", "-o", exe, src)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("native build: %v\n%s", err, out)
	}
	for arg, want := range cases {
		ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		out, err := exec.CommandContext(ctx, exe, arg).CombinedOutput()
		cancel()
		if err != nil || strings.TrimSpace(string(out)) != want {
			t.Fatalf("input %s: got %s (%v), want %s", arg, out, err, want)
		}
	}
}

func TestRejectedCode(t *testing.T) {
	for name, first := range map[string]uint32{
		"call": 0x94000001, "sp": 0x910003e0, "flags": 0xb1000400,
		"adds-reg": 0xab000000, "shift": 0x0b008000, "mov-reserved": 0x52c00000,
		"back-outside": 0x17ffffff, "forward-outside": 0x34000040,
		"no-return": 0x14000000, "modify-lr": 0xd280001e,
	} {
		t.Run(name, func(t *testing.T) {
			if src, err := arm64.Lift(words(first, 0xd65f03c0), 0, 0); err == nil || src != nil {
				t.Fatalf("accepted %#x", first)
			}
		})
	}
}

func TestConditionalBranches(t *testing.T) {
	// CBZ W16 and B.GT both have nonzero bits 4:3. Neither the register
	// nor the condition may contribute to the byte offset.
	code := words(
		0x2a0003f0, // mov w16, w0
		0x34000090, // cbz w16, +16
		0x71000a1f, // cmp w16, #2
		0x5400006c, // b.gt +12
		0x52800120, // mov w0, #9
		0xd65f03c0, // ret
		0x52800060, // mov w0, #3
		0xd65f03c0, // ret
	)
	data, err := arm64.Lift(code, 0, 0)
	if err != nil {
		t.Fatal(err)
	}
	src := filepath.Join(t.TempDir(), "branch.go")
	if err := os.WriteFile(src, data, 0600); err != nil {
		t.Fatal(err)
	}
	testNative(t, src, map[string]string{"0": "0", "1": "9", "2": "9", "3": "3", "0x80000000": "9"})
}

func TestPrepareRejectsDifferentBuild(t *testing.T) {
	root := t.TempDir()
	exefs := filepath.Join(root, "exefs")
	if err := os.Mkdir(exefs, 0700); err != nil {
		t.Fatal(err)
	}
	nacp := make([]byte, 0x3070)
	copy(nacp[0x3060:], "1.0.1")
	npdm := make([]byte, 0x98)
	copy(npdm, "META")
	npdm[0x70], npdm[0x74] = 0x80, 24
	copy(npdm[0x80:], "ACI0")
	binary.LittleEndian.PutUint64(npdm[0x90:], 0x010071f0143ea000)
	module := sample()
	module[12] = 0x38
	empty := sha256.Sum256(nil)
	copy(module[0xc0:], empty[:])
	copy(module[0xe0:], empty[:])
	for name, contents := range map[string][]byte{
		"control.nacp": nacp, "exefs/main.npdm": npdm, "exefs/main": module,
	} {
		if err := create(filepath.Join(root, name), contents); err != nil {
			t.Fatal(err)
		}
	}
	out := filepath.Join(root, "out")
	if err := prepare(root, out); err == nil || !strings.Contains(err.Error(), "unknown main .text") {
		t.Fatalf("expected text hash rejection, got %v", err)
	}
	if _, err := os.Stat(out); !os.IsNotExist(err) {
		t.Fatal("unexpected output from rejected build")
	}
}

func TestReadNSO(t *testing.T) {
	// A literal-only LZ4 block holding the sample, with a truncated copy and
	// a wrong declared size to check both failure modes.
	b := sample()
	b[0xc] |= 1
	b[0x60] += 2
	compressed := append(append(b[:256:256], 0xf0, 13), b[256:]...)
	read := func(data []byte) (*nso.Module, error) {
		return nso.Read(bytes.NewReader(data), int64(len(data)))
	}
	m, err := read(compressed)
	if err != nil || !bytes.Equal(m.Text, sample()[256:]) {
		t.Fatalf("LZ4 read: %v", err)
	}
	wrongSize := bytes.Clone(compressed)
	wrongSize[0x18] += 4
	corrupt := sample()
	corrupt[256] ^= 1
	overlap := append(sample(), 1, 2, 3, 4)
	overlap[0x21], overlap[0x24], overlap[0x28] = 1, 32, 4
	for name, bad := range map[string][]byte{
		"short-header": b[:255], "package": append([]byte("PFS0"), b[4:]...),
		"truncated": compressed[:len(compressed)-1], "size": wrongSize,
		"hash": corrupt, "overlap": overlap,
	} {
		t.Run(name, func(t *testing.T) {
			if _, err := read(bad); err == nil {
				t.Error("accepted malformed input")
			}
		})
	}
}
