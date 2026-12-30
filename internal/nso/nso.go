// Package nso reads plain NSO0 modules. Layout: https://switchbrew.org/wiki/NSO0
package nso

import (
	"crypto/sha256"
	"encoding/binary"
	"fmt"
	"io"

	"github.com/pierrec/lz4/v4"
)

const (
	headerSize = 0x100
	maxSegment = 256 << 20
)

type Segment struct {
	Name                  string
	Address, Size, Stored uint32
	Compressed, Checked   bool
}

type Module struct {
	ID       [32]byte
	Segments [3]Segment
	BSS      uint32
	Text     []byte
}

// Read verifies each segment, keeping only .text for translation. Addresses are
// module-relative; no load base or dynamic relocations are applied.
func Read(r io.ReaderAt, length int64) (*Module, error) {
	var h [headerSize]byte
	if _, err := r.ReadAt(h[:], 0); err != nil {
		return nil, fmt.Errorf("reading NSO header: %w", err)
	}
	if string(h[:4]) != "NSO0" {
		return nil, fmt.Errorf("expected a plain NSO0 module")
	}
	word := func(off int) uint32 { return binary.LittleEndian.Uint32(h[off:]) }
	flags := word(0xc)
	if flags & ^uint32(0x7f) != 0 {
		return nil, fmt.Errorf("unsupported NSO flags %#x (only raw or LZ4 segments supported)", flags)
	}

	m := &Module{BSS: word(0x3c)}
	copy(m.ID[:], h[0x40:0x60])
	fileEnd, memEnd := int64(headerSize), int64(0)
	for i, name := range []string{".text", ".rodata", ".data"} {
		base := 0x10 + i*16
		off := int64(word(base))
		s := Segment{
			Name: name, Address: word(base + 4), Size: word(base + 8),
			Compressed: flags&(1<<i) != 0, Checked: flags&(8<<i) != 0,
		}
		s.Stored = s.Size
		if s.Compressed {
			s.Stored = word(0x60 + 4*i)
		}
		m.Segments[i] = s
		if i == 0 && (s.Size == 0 || s.Address%4 != 0 || s.Size%4 != 0) {
			return nil, fmt.Errorf("expected non-empty, word-aligned AArch64 .text")
		}
		if s.Size > maxSegment || s.Stored > maxSegment || (s.Size == 0) != (s.Stored == 0) {
			return nil, fmt.Errorf("%s: invalid size or exceeds 256 MiB limit", name)
		}
		if s.Size != 0 {
			if off < fileEnd || off+int64(s.Stored) > length {
				return nil, fmt.Errorf("%s: overlapping, out-of-order or truncated file range", name)
			}
			fileEnd = off + int64(s.Stored)
			if int64(s.Address) < memEnd || int64(s.Address)+int64(s.Size) > 1<<32 {
				return nil, fmt.Errorf("%s: invalid memory range", name)
			}
			memEnd = int64(s.Address) + int64(s.Size)
		}
		data := make([]byte, s.Stored)
		if len(data) != 0 {
			if _, err := r.ReadAt(data, off); err != nil {
				return nil, fmt.Errorf("%s: %w", name, err)
			}
			if s.Compressed {
				dst := make([]byte, s.Size)
				n, err := lz4.UncompressBlock(data, dst)
				if err != nil || n != len(dst) {
					return nil, fmt.Errorf("%s: invalid LZ4 block or decompressed length", name)
				}
				data = dst
			}
		}
		if s.Checked && sha256.Sum256(data) != [32]byte(h[0xa0+32*i:][:32]) {
			return nil, fmt.Errorf("%s: SHA-256 mismatch", name)
		}
		if i == 0 {
			m.Text = data
		}
	}
	return m, nil
}
