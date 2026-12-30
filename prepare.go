package main

import (
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"threehopesrecomp/internal/arm64"
	"threehopesrecomp/internal/nso"
)

// These addresses are valid only for the reviewed 1.0.1 main module.
const mainTextHash = "28c22b86edb1cb269307c86c6608a6cfc4b47891895005feb89ffd8a96aeb861"
const titleID = "010071F0143EA000"

var entries = []int64{
	0x5410, 0x83d2c, 0x9d46c, 0xb9d10, 0xc0ba0, 0xc2418, 0xc52ac,
	0xc7ccc, 0xcbd54, 0xd0e54, 0xd6498, 0xdd1a4, 0x11fe60, 0x1ce270,
}

type moduleRecord struct {
	ID, TextSHA256 string
	Segments       [3]nso.Segment
	BSS            uint32
}

type profile struct {
	Root, TitleID, Version string
	Modules                map[string]moduleRecord
	RomFSFiles             int
	RomFSBytes             int64
	Entries                []int64
}

func readAt(path string, off int64, b []byte) error {
	f, err := os.Open(path)
	if err != nil {
		return err
	}
	defer f.Close()
	_, err = f.ReadAt(b, off)
	return err
}

func identify(root string) error {
	var version [16]byte
	if err := readAt(filepath.Join(root, "control.nacp"), 0x3060, version[:]); err != nil {
		return fmt.Errorf("reading display version: %w", err)
	}
	if strings.TrimRight(string(version[:]), "\x00") != "1.0.1" {
		return fmt.Errorf("unsupported display version %q; expected 1.0.1", version)
	}
	path := filepath.Join(root, "exefs", "main.npdm")
	var header [0x80]byte
	if err := readAt(path, 0, header[:]); err != nil {
		return fmt.Errorf("reading NPDM: %w", err)
	}
	off := binary.LittleEndian.Uint32(header[0x70:])
	if string(header[:4]) != "META" || off < 0x80 || binary.LittleEndian.Uint32(header[0x74:]) < 24 {
		return fmt.Errorf("invalid NPDM header")
	}
	var aci [24]byte
	if err := readAt(path, int64(off), aci[:]); err != nil {
		return fmt.Errorf("reading ACI0: %w", err)
	}
	if string(aci[:4]) != "ACI0" || fmt.Sprintf("%016X", binary.LittleEndian.Uint64(aci[16:])) != titleID {
		return fmt.Errorf("expected Three Hopes program ID %s", titleID)
	}
	return nil
}

func checkedModule(path string) (*nso.Module, moduleRecord, error) {
	f, err := os.Open(path)
	if err != nil {
		return nil, moduleRecord{}, err
	}
	defer f.Close()
	st, err := f.Stat()
	if err != nil {
		return nil, moduleRecord{}, err
	}
	m, err := nso.Read(f, st.Size())
	if err != nil {
		return nil, moduleRecord{}, err
	}
	for _, s := range m.Segments {
		if !s.Checked {
			return nil, moduleRecord{}, fmt.Errorf("%s has no segment hash", s.Name)
		}
	}
	return m, moduleRecord{fmt.Sprintf("%x", m.ID), fmt.Sprintf("%x", sha256.Sum256(m.Text)), m.Segments, m.BSS}, nil
}

func prepare(root, out string) error {
	abs, err := filepath.Abs(root)
	if err != nil {
		return err
	}
	if err := identify(abs); err != nil {
		return err
	}
	p := profile{Root: abs, TitleID: titleID, Version: "1.0.1", Modules: make(map[string]moduleRecord), Entries: entries}
	var src []byte
	for _, name := range []string{"main", "rtld", "subsdk0", "sdk"} {
		m, record, err := checkedModule(filepath.Join(abs, "exefs", name))
		if err != nil {
			return fmt.Errorf("%s: %w", name, err)
		}
		p.Modules[name] = record
		if name == "main" {
			if record.TextSHA256 != mainTextHash || record.Segments[0].Address != 0 {
				return fmt.Errorf("unknown main .text %s; refusing to apply 1.0.1 addresses", record.TextSHA256)
			}
			src, err = arm64.LiftSet(m.Text, 0, entries)
			if err != nil {
				return err
			}
		}
	}
	err = filepath.WalkDir(filepath.Join(abs, "romfs"), func(path string, d os.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.Type().IsRegular() {
			st, err := d.Info()
			if err != nil {
				return err
			}
			p.RomFSFiles++
			p.RomFSBytes += st.Size()
		}
		return nil
	})
	if err != nil {
		return err
	}
	if p.RomFSFiles == 0 {
		return fmt.Errorf("empty RomFS")
	}
	report, err := json.MarshalIndent(p, "", "  ")
	if err != nil {
		return err
	}
	if err := os.Mkdir(out, 0700); err != nil {
		return err
	}
	if err := create(filepath.Join(out, "routines.go"), src); err != nil {
		return err
	}
	if err := create(filepath.Join(out, "profile.json"), report); err != nil {
		return err
	}
	fmt.Printf("Three Hopes %s: %d modules, %d RomFS files (%d bytes), %d translated routines in %s\n", p.Version, len(p.Modules), p.RomFSFiles, p.RomFSBytes, len(entries), out)
	return nil
}
