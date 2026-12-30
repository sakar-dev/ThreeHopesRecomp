package main

import (
	"crypto/sha256"
	"encoding/binary"
	"fmt"
	"os"
	"strconv"

	"threehopesrecomp/internal/arm64"
	"threehopesrecomp/internal/nso"
)

const usage = `usage:
  hopes prepare <extracted-game-folder> <new-output-folder>
  hopes sample <new-sample.nso>
  hopes inspect <NSO>
  hopes lift <NSO> <module-relative-entry> <new-output.go>`

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

func run(args []string) error {
	if len(args) == 3 && args[0] == "prepare" {
		return prepare(args[1], args[2])
	}
	if len(args) == 2 && args[0] == "sample" {
		return create(args[1], sample())
	}
	if !(len(args) == 2 && args[0] == "inspect" || len(args) == 4 && args[0] == "lift") {
		return fmt.Errorf("%s", usage)
	}
	f, err := os.Open(args[1])
	if err != nil {
		return err
	}
	defer f.Close()
	info, err := f.Stat()
	if err != nil {
		return err
	}
	m, err := nso.Read(f, info.Size())
	if err != nil {
		return err
	}
	if args[0] == "inspect" {
		fmt.Printf("Module ID:   %x\n.text SHA256: %x\n", m.ID, sha256.Sum256(m.Text))
		for _, s := range m.Segments {
			fmt.Printf("%-7s address=%#08x size=%d stored=%d lz4=%t hashChecked=%t\n",
				s.Name, s.Address, s.Size, s.Stored, s.Compressed, s.Checked)
		}
		fmt.Printf(".bss    size=%d\n", m.BSS)
		return nil
	}
	entry, err := strconv.ParseUint(args[2], 0, 32)
	if err != nil {
		return fmt.Errorf("invalid entry: %w", err)
	}
	src, err := arm64.Lift(m.Text, int64(m.Segments[0].Address), int64(entry))
	if err != nil {
		return err
	}
	return create(args[3], src)
}

func create(path string, data []byte) error {
	f, err := os.OpenFile(path, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600)
	if err != nil {
		return err
	}
	_, err = f.Write(data)
	closeErr := f.Close()
	if err != nil || closeErr != nil {
		os.Remove(path)
		if err != nil {
			return err
		}
		return closeErr
	}
	return nil
}

// Original sum from 1 through X0, in a minimal NSO test container. There is
// no platform startup code; only the leaf function at module address zero.
func sample() []byte {
	words := []uint32{
		0xd2800001, // movz x1, #0
		0xb4000080, // cbz  x0, done
		0x8b000021, // loop: add x1, x1, x0
		0xd1000400, // sub  x0, x0, #1
		0xb5ffffc0, // cbnz x0, loop
		0xaa0103e0, // done: mov x0, x1
		0xd65f03c0, // ret
	}
	b := make([]byte, 0x100+4*len(words))
	copy(b, "NSO0")
	put := binary.LittleEndian.PutUint32
	put(b[0x0c:], 8)
	put(b[0x10:], 0x100)
	put(b[0x18:], uint32(4*len(words)))
	put(b[0x60:], uint32(4*len(words)))
	for i, w := range words {
		put(b[0x100+i*4:], w)
	}
	hash := sha256.Sum256(b[0x100:])
	copy(b[0xa0:], hash[:])
	return b
}
