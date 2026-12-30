// Package arm64 translates a small register-only subset of AArch64 to Go.
package arm64

import (
	"encoding/binary"
	"fmt"
	"go/format"
	"math/bits"
	"sort"
	"strings"
)

const maxWords = 4096

// Lift follows direct edges from entry, ignoring unreachable bytes (which may
// include literal pools). Every reachable instruction must be understood.
func Lift(text []byte, base, entry int64) ([]byte, error) {
	body, err := function(text, base, entry)
	if err != nil {
		return nil, err
	}
	return format.Source([]byte(prelude + "var routines = map[uint64]func([31]uint64)uint64{0:run}\nfunc run(x [31]uint64) uint64 {\n" + body))
}

// LiftSet emits one standalone native test harness for a reviewed list of
// module-relative entry points. The dispatch happens only at function entry.
func LiftSet(text []byte, base int64, entries []int64) ([]byte, error) {
	if len(entries) == 0 {
		return nil, fmt.Errorf("no entries")
	}
	var b strings.Builder
	b.WriteString(prelude)
	b.WriteString("var routines = map[uint64]func([31]uint64)uint64{\n")
	for _, pc := range entries {
		body, err := function(text, base, pc)
		if err != nil {
			return nil, fmt.Errorf("entry %#x: %w", pc, err)
		}
		fmt.Fprintf(&b, "%#x: func(x [31]uint64) uint64 {\n%s,\n", pc, body)
	}
	b.WriteString("}\n")
	return format.Source([]byte(b.String()))
}

func function(text []byte, base, entry int64) (string, error) {
	if base < 0 || base%4 != 0 || base > 0xffffffff || len(text)%4 != 0 || int64(len(text))+base > 1<<32 {
		return "", fmt.Errorf("invalid AArch64 text range")
	}
	code := make(map[int64]string)
	var order []int64
	pending := []int64{entry}
	hasReturn := false
	for len(pending) > 0 {
		pc := pending[0]
		pending = pending[1:]
		if _, seen := code[pc]; seen {
			continue
		}
		if pc < base || pc%4 != 0 || pc-base >= int64(len(text)) {
			return "", fmt.Errorf("address %#x is not a word in .text", pc)
		}
		if len(code) == maxWords {
			return "", fmt.Errorf("function exceeds %d reachable instructions", maxWords)
		}
		w := binary.LittleEndian.Uint32(text[pc-base:])
		stmt, edges, err := decode(pc, w)
		if err != nil {
			return "", fmt.Errorf("at %#x (word %08x): %w", pc, w, err)
		}
		hasReturn = hasReturn || len(edges) == 0
		order = append(order, pc)
		code[pc] = stmt
		pending = append(pending, edges...)
	}
	if !hasReturn {
		return "", fmt.Errorf("no reachable RET X30")
	}
	sort.Slice(order, func(i, j int) bool { return order[i] < order[j] })
	var b strings.Builder
	b.WriteString("var f flags\n_ = f\n")
	fmt.Fprintf(&b, "goto L%x\n", entry)
	for _, pc := range order {
		fmt.Fprintf(&b, "L%x:\n%s\n", pc, code[pc])
	}
	return b.String() + "}", nil
}

func decode(pc int64, w uint32) (string, []int64, error) {
	rd, rn, rm := w&31, w>>5&31, w>>16&31
	wide := w>>31 != 0
	width := uint32(32)
	if wide {
		width = 64
	}
	read := func(reg uint32) string {
		if reg == 31 {
			return fmt.Sprintf("uint%d(zero)", width)
		}
		if !wide {
			return fmt.Sprintf("uint32(x[%d])", reg)
		}
		return fmt.Sprintf("x[%d]", reg)
	}
	next := func(stmt string) (string, []int64, error) {
		return fmt.Sprintf("%s\ngoto L%x", stmt, pc+4), []int64{pc + 4}, nil
	}
	write := func(expr string) (string, []int64, error) {
		if rd == 30 {
			return "", nil, fmt.Errorf("writing the return address is unsupported")
		}
		if rd == 31 {
			return next("") // XZR/WZR discards writes
		}
		if !wide {
			expr = "uint32(" + expr + ")"
		}
		return next(fmt.Sprintf("x[%d] = uint64(%s)", rd, expr))
	}
	switch {
	case w == 0xd65f03c0: // RET X30
		return "return x[0]", nil, nil
	case w == 0xd503201f: // NOP
		return next("")
	case w>>26 == 0x05: // B: sign-extend imm26, scaled by 4
		target := pc + int64(int32(w<<6)>>4)
		return fmt.Sprintf("goto L%x", target), []int64{target}, nil
	case w&0x7e000000 == 0x34000000: // CBZ, CBNZ
		target := pc + int64(int32(w<<8)>>13)*4
		cond := "=="
		if w&(1<<24) != 0 {
			cond = "!="
		}
		return fmt.Sprintf("if %s %s 0 { goto L%x }; goto L%x", read(rd), cond, target, pc+4),
			[]int64{target, pc + 4}, nil
	case w&0xff000010 == 0x54000000: // B.cond
		target := pc + int64(int32(w<<8)>>13)*4
		return fmt.Sprintf("if f.test(%d) {goto L%x}; goto L%x", w&15, target, pc+4),
			[]int64{target, pc + 4}, nil
	case w&0x7f80001f == 0x7100001f: // CMP immediate
		if rn == 31 {
			return "", nil, fmt.Errorf("stack pointer is unsupported")
		}
		imm := (w >> 10 & 0xfff) << (12 * (w >> 22 & 1))
		return next(fmt.Sprintf("f = cmp(uint64(%s), %d, %d)", read(rn), imm, width))
	case w&0x7fe00800 == 0x1a800000: // CSEL, CSINC (including CSET)
		if rd == 30 {
			return "", nil, fmt.Errorf("writing the return address is unsupported")
		}
		if rd == 31 {
			return next("")
		}
		return next(fmt.Sprintf("if f.test(%d) { x[%d] = uint64(%s) } else { x[%d] = uint64(uint%d(%s) + %d) }",
			w>>12&15, rd, read(rn), rd, width, read(rm), w>>10&1))
	case w&0x7f800000 == 0x52800000 || w&0x7f800000 == 0x72800000 || w&0x7f800000 == 0x12800000:
		shift := (w >> 21 & 3) * 16
		if !wide && shift >= 32 {
			return "", nil, fmt.Errorf("reserved move-wide shift")
		}
		imm := uint64(w>>5&0xffff) << shift
		if w&(1<<30) == 0 { // MOVN
			imm = ^imm >> (64 - width)
		}
		if w&(1<<29) != 0 {
			return write(fmt.Sprintf("(%s &^ %#x) | %#x", read(rd), uint64(0xffff)<<shift, imm))
		}
		return write(fmt.Sprintf("%#x", imm))
	case w&0x7fe0ffe0 == 0x2a0003e0: // MOV (ORR with zero register)
		return write(read(rm))
	case w&0x3f800000 == 0x11000000: // ADD, SUB immediate, without flags
		if rd == 31 || rn == 31 {
			return "", nil, fmt.Errorf("stack pointer is unsupported")
		}
		imm := w >> 10 & 0xfff
		if w&(1<<22) != 0 {
			imm <<= 12
		}
		return write(fmt.Sprintf("%s %s %d", read(rn), operator(w), imm))
	case w&0x3fe00000 == 0x0b000000: // ADD, SUB register, LSL
		sh := w >> 10 & 63
		if sh >= width {
			return "", nil, fmt.Errorf("invalid shift")
		}
		return write(fmt.Sprintf("%s %s (%s << %d)", read(rn), operator(w), read(rm), sh))
	case w&0x7fe08000 == 0x1b000000: // MADD (including MUL)
		return write(fmt.Sprintf("%s * %s + %s", read(rn), read(rm), read(w>>10&31)))
	case w&0xffe0fc00 == 0x9ba07c00: // UMULL
		return write(fmt.Sprintf("uint64(uint32(%s)) * uint64(uint32(%s))", read(rn), read(rm)))
	case w&0x7f800000 == 0x53000000 && w>>22&1 == w>>31: // UBFM aliases
		r, s := w>>16&63, w>>10&63
		if r < width && s == width-1 {
			return write(fmt.Sprintf("%s >> %d", read(rn), r))
		}
		if r < width && s+1 == r {
			return write(fmt.Sprintf("%s << %d", read(rn), width-r))
		}
		return "", nil, fmt.Errorf("unsupported bitfield")
	case w&0x7fe0fc00 == 0x0a200000: // BIC
		return write(fmt.Sprintf("%s &^ %s", read(rn), read(rm)))
	case w&0x7fe0fc1f == 0x6a00001f: // TST register
		return next(fmt.Sprintf("f = logical(uint64(%s & %s),%d)", read(rn), read(rm), width))
	case w&0x1f800000 == 0x12000000: // logical immediate
		mask, ok := logicalMask(w, width)
		if !ok {
			return "", nil, fmt.Errorf("invalid logical immediate")
		}
		op := w >> 29 & 3
		if op == 3 && rd == 31 {
			return next(fmt.Sprintf("f = logical(uint64(%s) & %#x,%d)", read(rn), mask, width))
		}
		if op == 3 || rd == 31 {
			return "", nil, fmt.Errorf("unsupported logical destination or flags")
		}
		return write(fmt.Sprintf("%s %s %#x", read(rn), [...]string{"&", "|", "^"}[op], mask))
	default:
		return "", nil, fmt.Errorf("unsupported AArch64 instruction")
	}
}

// Decode the rotated run of ones repeated across an ARM logical immediate.
func logicalMask(w, width uint32) (uint64, bool) {
	n, r, s := w>>22&1, w>>16&63, w>>10&63
	length := bits.Len32(n<<6 | (^s & 63))
	if length < 2 {
		return 0, false
	}
	size := uint32(1) << (length - 1)
	s &= size - 1
	r &= size - 1
	if size > width || s == size-1 {
		return 0, false
	}
	ones := uint64(1)<<(s+1) - 1
	elem := (ones>>r | ones<<(size-r)) & (uint64(1)<<size - 1)
	for size < width {
		elem |= elem << size
		size *= 2
	}
	return elem, true
}

func operator(w uint32) string {
	if w&(1<<30) != 0 {
		return "-"
	}
	return "+"
}

const prelude = `// Code generated by ThreeHopesRecomp. DO NOT EDIT.
package main
import ("bufio"; "fmt"; "os"; "strconv"; "strings")

var zero uint64
type flags struct { n,z,c,v bool }

func logical(v uint64, width uint) flags {
	return flags{n:v>>(width-1)!=0,z:v==0}
}

func cmp(a,b uint64,width uint) flags {
	sign:=uint64(1)<<(width-1)
	d:=a-b
	return flags{d&sign!=0,a==b,a>=b,(a^b)&(a^d)&sign!=0}
}

func (f flags) test(c int) bool {
	switch c {
	case 0: return f.z
	case 1: return !f.z
	case 2: return f.c
	case 3: return !f.c
	case 4: return f.n
	case 5: return !f.n
	case 6: return f.v
	case 7: return !f.v
	case 8: return f.c && !f.z
	case 9: return !f.c || f.z
	case 10: return f.n==f.v
	case 11: return f.n!=f.v
	case 12: return !f.z && f.n==f.v
	case 13: return f.z || f.n!=f.v
	default: return true
	}
}

func main() {
	if len(os.Args)==2 && os.Args[1]=="--batch" {
		s:=bufio.NewScanner(os.Stdin)
		for s.Scan() { invoke(strings.Fields(s.Text())) }
		if s.Err()!=nil { fail(s.Err()) }
		return
	}
	invoke(os.Args[1:])
}

func fail(message any) {
	fmt.Fprintln(os.Stderr,message)
	os.Exit(2)
}
func invoke(args []string) {
	var pc uint64
	if routines[0]==nil || len(routines)>1 {
		if len(args)==0 { fail("expected module-relative entry and up to eight integer arguments") }
		var err error
		pc,err=strconv.ParseUint(args[0],0,32)
		if err!=nil || routines[pc]==nil { fail("unknown routine") }
		args=args[1:]
	}
	var x [31]uint64
	if len(args) > 8 {
		fail("expected up to eight unsigned integers for X0..X7")
	}
	for i, arg := range args {
		v, err := strconv.ParseUint(arg, 0, 64)
		if err != nil {
			fail(err)
		}
		x[i] = v
	}
	fmt.Println(routines[pc](x))
}
`
