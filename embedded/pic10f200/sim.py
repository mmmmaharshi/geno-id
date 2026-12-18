#!/usr/bin/env python3
"""PIC10F200 instruction-level simulator and GenoID-PIC checker."""
import json
from pathlib import Path


def load_hex(path):
    mem = {}
    for line in Path(path).read_text().splitlines():
        if not line.startswith(":"):
            continue
        raw = bytes.fromhex(line[1:])
        n = raw[0]
        addr = (raw[1] << 8) | raw[2]
        kind = raw[3]
        data = raw[4:4 + n]
        if kind == 0:
            for i in range(0, n, 2):
                word = data[i] | (data[i + 1] << 8)
                waddr = (addr + i) // 2
                if waddr < 0x100:
                    mem[waddr] = word & 0xFFF
        elif kind == 1:
            break
    return mem


class Pic10F200:
    def __init__(self, mem):
        self.mem = dict(mem)
        self.ram = [0] * 0x20
        self.w = 0
        self.pc = 0
        self.stack = []
        self.cycles = 0
        self.gpio = 0
        self.pins = 0
        self.tris = 0xFF
        self.bits = []
        self.edge_cycles = []
        self.prev_clk = 0

    @property
    def status(self):
        return self.ram[3]

    def set_status(self, c=None, z=None):
        v = self.ram[3]
        if c is not None:
            v = (v & ~0x01) | (0x01 if c else 0)
        if z is not None:
            v = (v & ~0x04) | (0x04 if z else 0)
        self.ram[3] = v & 0xFF

    def get_f(self, f):
        f &= 0x1F
        if f == 0x00:
            f = self.ram[4] & 0x1F
        if f == 0x06:
            return (self.gpio & 0x03) | (self.pins & 0x0C)
        return self.ram[f]

    def set_f(self, f, value):
        f &= 0x1F
        if f == 0x00:
            f = self.ram[4] & 0x1F
        value &= 0xFF
        if f == 0x03:
            self.ram[3] = value
        elif f == 0x06:
            old = self.gpio
            self.gpio = value
            new_clk = (self.gpio >> 1) & 1
            if self.prev_clk == 0 and new_clk == 1:
                self.bits.append((self.gpio & 1, self.cycles))
            self.prev_clk = new_clk
        else:
            self.ram[f] = value

    def set_w(self, value):
        self.w = value & 0xFF

    def write_operand(self, f, d, value):
        value &= 0xFF
        if d == 0:
            self.set_w(value)
        else:
            self.set_f(f, value)

    def step(self):
        pc = self.pc
        ins = self.mem.get(pc, 0)
        op = ins >> 8
        f = ins & 0x1F
        d = (ins >> 5) & 1
        k8 = ins & 0xFF
        bit = (ins >> 5) & 7
        page = ins & 0x1FF
        self.pc = (self.pc + 1) & 0x1FF
        cyc = 1
        if ins == 0x000:
            pass
        elif ins == 0x006:
            self.tris = self.w
        elif ins in (0x002, 0x003, 0x004):
            pass
        elif (ins & 0xFE0) == 0x020:
            self.set_f(f, self.w)
        elif (ins & 0xFE0) == 0x060:
            self.set_f(f, 0)
            self.set_status(z=True)
        elif ins & 0xFC0 == 0x080:
            a = self.get_f(f)
            res = (a - self.w) & 0xFF
            self.set_status(c=(a >= self.w), z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x0C0:
            a = self.get_f(f)
            res = (a - 1) & 0xFF
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x100:
            res = self.get_f(f) | self.w
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x140:
            res = self.get_f(f) & self.w
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x180:
            res = self.get_f(f) ^ self.w
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x1C0:
            a = self.get_f(f)
            res = a + self.w
            self.set_status(c=(res > 0xFF), z=((res & 0xFF) == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x200:
            res = self.get_f(f)
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x280:
            res = (self.get_f(f) + 1) & 0xFF
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x2C0:
            res = (self.get_f(f) - 1) & 0xFF
            self.set_status(z=(res == 0))
            self.write_operand(f, d, res)
            if res == 0:
                self.pc = (self.pc + 1) & 0x1FF
                cyc = 2
        elif ins & 0xFC0 == 0x300:
            a = self.get_f(f)
            c = self.status & 1
            res = (a >> 1) | (c << 7)
            self.set_status(c=a & 1)
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x340:
            a = self.get_f(f)
            c = self.status & 1
            res = ((a << 1) & 0xFE) | c
            self.set_status(c=(a >> 7) & 1)
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x380:
            a = self.get_f(f)
            res = ((a << 4) | (a >> 4)) & 0xFF
            self.write_operand(f, d, res)
        elif ins & 0xFC0 == 0x300:
            # unreachable; RRF is 0x300, INCFSZ is 0x300? no: INCFSZ base 0x300? adjust below
            raise RuntimeError("opcode conflict")
        elif ins & 0xFE0 == 0x3C0:
            raise RuntimeError("unused")
        elif (ins & 0xF00) == 0x400:
            # BCF f,b (b in bits 5-7, f in bits 0-4)
            b = (ins >> 5) & 7
            self.set_f(f, self.get_f(f) & ~(1 << b))
        elif (ins & 0xF00) == 0x500:
            b = (ins >> 5) & 7
            self.set_f(f, self.get_f(f) | (1 << b))
        elif (ins & 0xF00) == 0x600:
            b = (ins >> 5) & 7
            if not ((self.get_f(f) >> b) & 1):
                self.pc = (self.pc + 1) & 0x1FF
                cyc = 2
        elif (ins & 0xF00) == 0x700:
            b = (ins >> 5) & 7
            if (self.get_f(f) >> b) & 1:
                self.pc = (self.pc + 1) & 0x1FF
                cyc = 2
        elif op == 0x8:
            self.set_w(k8)
            if not self.stack:
                raise RuntimeError("return stack underflow")
            self.pc = self.stack.pop()
            cyc = 2
        elif op == 0x9:
            self.stack.append(self.pc)
            self.pc = ins & 0xFF
            cyc = 2
        elif op == 0xA:
            self.pc = ins & 0xFF
            cyc = 2
        elif op == 0xC:
            self.set_w(k8)
            self.set_status(z=(self.w == 0))
        elif op == 0xD:
            self.set_w(self.w | k8)
            self.set_status(z=(self.w == 0))
        elif op == 0xE:
            self.set_w(self.w & k8)
            self.set_status(z=(self.w == 0))
        elif op == 0xF:
            self.set_w(self.w ^ k8)
            self.set_status(z=(self.w == 0))
        else:
            raise RuntimeError(f"unhandled opcode {ins:03x} at {pc:03x}")
        self.cycles += cyc
        # Make sure control-flow destination stays within implemented ROM.
        return

    def run_bits(self, want_bits):
        limit = 20_000_000
        while len(self.bits) < want_bits:
            self.step()
            if self.cycles > limit:
                raise RuntimeError("cycle limit")

    def run_with_seed(self, seed, want_bits, start=200, half=100):
        events = []
        t = start
        for byte in seed:
            for j in range(7, -1, -1):
                bit = (byte >> j) & 1
                events.append((t, bit << 2))
                events.append((t + half, (bit << 2) | 0x08))
                events.append((t + 2 * half, bit << 2))
                t += 3 * half
        idx = 0
        limit = 20_000_000
        while len(self.bits) < want_bits:
            while idx < len(events) and events[idx][0] <= self.cycles:
                self.pins = events[idx][1]
                idx += 1
            self.step()
            if self.cycles > limit:
                raise RuntimeError("cycle limit")

    def bytes(self, n):
        out = []
        for i in range(n):
            v = 0
            for j in range(8):
                v = (v << 1) | self.bits[i * 8 + j][0]
            out.append(v)
        return bytes(out)


def rol1(x):
    return ((x << 1) | (x >> 7)) & 0xFF


def rot4(x):
    return ((x << 4) | (x >> 4)) & 0xFF


def layout_params(layout):
    counter = next(f for f in layout["fields"] if f["type"] == "counter")
    shard = next(
        f for f in layout["fields"]
        if f["type"] != "counter" and (f.get("constraint") or {}).get("allowed") is not None
    )
    return counter["start"], shard["start"], list(shard["constraint"]["allowed"])


def stream_ids(n, seed, layout):
    counter_start, shard_start, allowed = layout_params(layout)
    cb = counter_start // 8
    sb = shard_start // 8
    shard_high = shard_start % 8 == 0
    state = list(seed)
    if all(x == 0 for x in state):
        state = [0xF1, 0xEE, 0xEE, 0xEE]
    a, b, c, d = state
    bits = []
    consumed = 0

    def next_byte():
        nonlocal a, b, c, d
        e = (a - rol1(b)) & 0xFF
        a = b ^ rot4(c)
        b = (c + d) & 0xFF
        c = (d + e) & 0xFF
        d = (e + a) & 0xFF
        return d

    def refill():
        v = next_byte()
        for j in range(8):
            bits.append((v >> j) & 1)

    def next_bit():
        nonlocal consumed
        if not bits:
            refill()
        consumed += 1
        return bits.pop(0)

    def fdr(m):
        if m <= 1:
            return 0
        v, cc = 1, 0
        while True:
            v *= 2
            cc = cc * 2 + next_bit()
            if v >= m:
                if cc < m:
                    return cc
                v -= m
                cc -= m

    def next_bits(k):
        val = 0
        for _ in range(k):
            val = ((val << 1) | next_bit()) & 0xFF
        return val

    out = []
    shards = []
    cnt = 0
    for _ in range(n):
        cnt = (cnt + 1) & 0xFFFF
        row = [0] * 16
        shard = None
        for byte_idx in range(16):
            if byte_idx == cb:
                row[byte_idx] = cnt >> 8
            elif byte_idx == cb + 1:
                row[byte_idx] = cnt & 0xFF
            elif byte_idx == 6 and sb == 6:
                shard = allowed[fdr(len(allowed))]
                row[byte_idx] = 0x80 | shard
            elif byte_idx == 8 and sb == 8:
                hi = next_bits(2)
                shard = allowed[fdr(len(allowed))]
                row[byte_idx] = 0x80 | (hi << 4) | shard
            elif byte_idx == 6:
                row[byte_idx] = 0x80 | next_bits(4)
            elif byte_idx == 8:
                row[byte_idx] = 0x80 | next_bits(6)
            elif byte_idx == sb:
                if shard_high:
                    shard = allowed[fdr(len(allowed))]
                    row[byte_idx] = (shard << 4) | next_bits(4)
                else:
                    hi = next_bits(4)
                    shard = allowed[fdr(len(allowed))]
                    row[byte_idx] = (hi << 4) | shard
            else:
                consumed += 8
                row[byte_idx] = next_byte()
        assert shard is not None
        shards.append(shard)
        out.append(bytes(row))
    return out, shards, consumed


def reference_ids(n, seed, layout):
    return stream_ids(n, seed, layout)[0]


def gpr_used(asm_path):
    import re
    used = set()
    for line in Path(asm_path).read_text().splitlines():
        m = re.match(r"\s*[A-Za-z_][A-Za-z0-9_]*\s+EQU\s+0x([0-9A-Fa-f]+)", line)
        if m:
            addr = int(m.group(1), 16)
            if 0x10 <= addr <= 0x1F:
                used.add(addr)
    return len(used)


def main():
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("--hex", default="genoid_pic10f200.hex")
    ap.add_argument("--asm", default="genoid_pic10f200.asm")
    ap.add_argument("--layout", default="layout.json")
    ap.add_argument("--ids", type=int, default=256)
    ap.add_argument("--seed", default="12345678")
    ap.add_argument("--json", default="result.json")
    args = ap.parse_args()
    seed = bytes.fromhex(args.seed)
    assert len(seed) == 4
    mem = load_hex(args.hex)
    sim = Pic10F200(mem)
    want = args.ids * 128
    sim.run_with_seed(seed, want)
    raw = sim.bytes(args.ids * 16)
    got = [raw[i * 16:(i + 1) * 16] for i in range(args.ids)]
    layout = json.loads(Path(args.layout).read_text())
    _, _, allowed_list = layout_params(layout)
    assert 1 <= len(allowed_list) <= 16
    ref = reference_ids(args.ids, seed, layout)
    mismatches = [i for i, (x, y) in enumerate(zip(got, ref)) if x != y]
    # Check layout semantics.
    allowed = set(allowed_list)
    counter_start, shard_start, _ = layout_params(layout)
    cb = counter_start // 8
    sb = shard_start // 8
    shard_shift = 4 if shard_start % 8 == 0 else 0
    shards = [(b[sb] >> shard_shift) & 0x0F for b in got]
    counters = [(b[cb] << 8) | b[cb + 1] for b in got]
    bad_ver = sum(1 for b in got if (b[6] >> 4) != 8)
    bad_var = sum(1 for b in got if (b[8] >> 6) != 2)
    bad_shard = sum(1 for s in shards if s not in allowed)
    bad_counter = sum(1 for i in range(1, len(counters)) if counters[i] != ((counters[i - 1] + 1) & 0xFFFF))
    # Cycle cost: interval between first clock edge of successive identifiers.
    edge_cycles = [c for _, c in sim.bits]
    id_cycles = [edge_cycles[i * 128] for i in range(args.ids)]
    per_id = [id_cycles[i + 1] - id_cycles[i] for i in range(len(id_cycles) - 1)]
    res = {
        "ids": args.ids,
        "seed": args.seed,
        "program_words": max(mem) + 1,
        "program_words_used": len(mem),
        "gpr_bytes_used": gpr_used(args.asm),
        "gpr_bytes_total": 16,
        "exact_match_reference": not mismatches,
        "mismatches": mismatches[:5],
        "bad_version": bad_ver,
        "bad_variant": bad_var,
        "bad_shard": bad_shard,
        "bad_counter_step": bad_counter,
        "cycle_budget": {"min": min(per_id), "max": max(per_id), "mean": sum(per_id) / len(per_id)},
        "shards": shards[:32],
        "allowed": allowed_list,
        "first_ids": [b.hex() for b in got[:4]],
    }
    Path(args.json).write_text(json.dumps(res, indent=2) + "\n")
    print(json.dumps(res, indent=2))
    assert not mismatches
    assert bad_ver == bad_var == bad_shard == bad_counter == 0


if __name__ == "__main__":
    main()
