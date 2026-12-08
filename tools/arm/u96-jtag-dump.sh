#!/bin/bash
# Capture a hung Ultra96-V2 over JTAG: halt the four A53 cores (read-only), dump registers, walk each core's
# frame-pointer chain, and symbolize with the kernel.sym of the EXACT build that is running (rebuild it from the
# same tree with the same KERNEL_CARGO_FEATURES; the addresses must match).
# usage: tools/arm/u96-jtag-dump.sh KERNEL_SYM [OUTDIR=/tmp/u96-jtag]
# Needs xsdb (PetaLinux xsct) at $XSDB or the default path. Do not reset the board before running this.
# Reading the result (old-tracker#28): DAIF is in cpsr bits 9:6 (0x3c0 = everything masked); a core spinning in an
# ordered lock shows RwLock/Mutex::{read,write,lock}; cores in startup::run_userspace are idle. NOTE: the linker merges
# identical generic lock bodies, so the lock type in a symbol name may be another instantiation; use the call chain.
set -e
SYM=${1:?kernel.sym}; OUT=${2:-/tmp/u96-jtag}; XSDB=${XSDB:-/var/storage/petalinux/2026.1/components/xsct/bin/xsdb}
mkdir -p "$OUT"
cat > "$OUT/dump.tcl" <<'TCL'
connect
after 3000
foreach n {0 1 2 3} {
  targets -set -filter [format {name =~ "Cortex-A53 #%d"} $n]
  catch {stop}
  after 300
  puts "=== core $n: [state]"
  puts [rrd]
}
proc rd64 {addr} { return [mrd -force -value -size d $addr] }
foreach n {0 1 2 3} {
  targets -set -filter [format {name =~ "Cortex-A53 #%d"} $n]
  set fp [lindex [regexp -inline {r29:\s*([0-9a-f]+)} [rrd r29]] 1]
  puts "=== core $n frames"
  set cur [expr "0x$fp"]
  for {set i 0} {$i < 24} {incr i} {
    if {[catch {set next [rd64 $cur]; set ret [rd64 [expr {$cur+8}]]} err]} { puts "  read failed at [format %x $cur]"; break }
    puts [format "  #%d fp=%x ret=%x" $i $cur $ret]
    if {$next <= $cur || $next == 0} { break }
    set cur $next
  }
}
TCL
if [ -n "${RESUME:-}" ]; then   # RESUME=1: let the cores run again afterwards (for a board that is not hung)
  cat >> "$OUT/dump.tcl" <<'TCL'
foreach n {0 1 2 3} { targets -set -filter [format {name =~ "Cortex-A53 #%d"} $n]; catch {con} }
TCL
fi
"$XSDB" "$OUT/dump.tcl" > "$OUT/raw.txt" 2>&1
nm -n -C "$SYM" | grep -v ' [$]' > "$OUT/sym.nm"
python3 - "$OUT" <<'PY'
import re, sys, bisect
out = sys.argv[1]
syms = []
for l in open(out + "/sym.nm"):
    p = l.split(None, 2)
    if len(p) == 3:
        try: syms.append((int(p[0], 16), p[2].strip()))
        except ValueError: pass
addrs = [a for a, _ in syms]
def sym(a):
    i = bisect.bisect_right(addrs, a) - 1
    return "%s +%#x" % (syms[i][1][:140], a - syms[i][0]) if i >= 0 else "?"
core = None
for l in open(out + "/raw.txt", errors="replace"):
    m = re.match(r"=== core (\d+): (.*)", l)
    if m: core = m.group(1); print("core %s: %s" % (core, m.group(2))); continue
    m = re.search(r"pc:\s*([0-9a-f]{16})\s+cpsr:\s*([0-9a-f]+)", l)
    if m: print("  pc %s = %s ; cpsr %s (DAIF %#x)" % (m.group(1), sym(int(m.group(1), 16)), m.group(2), (int(m.group(2), 16) >> 6) & 0xf))
    m = re.match(r"\s+#\d+ fp=\S+ ret=([0-9a-f]+)", l)
    if m: print("    ret %s = %s" % (m.group(1), sym(int(m.group(1), 16))))
PY
echo "raw output: $OUT/raw.txt"
