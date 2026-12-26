"""Makes the sound file Descant ships from FluidR3_GM.sf2, keeping only the instruments it needs.

    python3 tools/sounds.py FluidR3_GM.sf2 sounds.sf2

FluidR3 GM is by Frank Wen and others, under the MIT license; see assets/FLUIDR3-LICENSE.txt.
"""
import struct
import sys

# General MIDI programs: every instrument in engine/src/instruments.rs, and one or two of each other
# kind so that imported scores have something close to play.
KEEP = [0, 6, 9, 11, 12, 13, 19, 21, 24, 25, 26, 32, 40, 41, 42, 43, 45, 46, 47, 48, 52, 56, 57, 58, 59, 60,
        64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74]


def chunks(b, at, end):
    while at < end:
        size = struct.unpack_from("<I", b, at + 4)[0]
        yield b[at : at + 4], b[at + 8 : at + 8 + size]
        at += 8 + size + (size & 1)


def chunk(name, data):
    return name + struct.pack("<I", len(data)) + data + b"\0" * (len(data) & 1)


def rows(data, size):
    return [data[i : i + size] for i in range(0, len(data), size)]


def main(src, dst):
    b = open(src, "rb").read()
    lists = {d[:4]: dict(chunks(d, 4, len(d))) for n, d in chunks(b, 12, len(b)) if n == b"LIST"}
    p = lists[b"pdta"]
    smpl = lists[b"sdta"][b"smpl"]
    phdr, pbag, pmod, pgen = rows(p[b"phdr"], 38), rows(p[b"pbag"], 4), rows(p[b"pmod"], 10), rows(p[b"pgen"], 4)
    inst, ibag, imod, igen = rows(p[b"inst"], 22), rows(p[b"ibag"], 4), rows(p[b"imod"], 10), rows(p[b"igen"], 4)
    shdr = rows(p[b"shdr"], 46)

    def copy(heads, bags, mods, gens, wanted, bag_at, link, target):
        """Copy the wanted headers with their zones; `link` is the generator naming the next level down."""
        out = [[], [], [], []]
        for h in wanted:
            a = struct.unpack_from("<H", heads[h], bag_at)[0]
            z = struct.unpack_from("<H", heads[h + 1], bag_at)[0]
            row = bytearray(heads[h])
            struct.pack_into("<H", row, bag_at, len(out[1]))
            out[0].append(bytes(row))
            for g in range(a, z):
                (g0, m0), (g1, m1) = struct.unpack("<HH", bags[g]), struct.unpack("<HH", bags[g + 1])
                out[1].append(struct.pack("<HH", len(out[3]), len(out[2])))
                out[2] += mods[m0:m1]
                for x in gens[g0:g1]:
                    op, v = struct.unpack("<HH", x)
                    out[3].append(struct.pack("<HH", op, target(v) if op == link else v))
        end = bytearray(heads[-1])
        struct.pack_into("<H", end, bag_at, len(out[1]))
        out[0].append(bytes(end))
        out[1].append(struct.pack("<HH", len(out[3]), len(out[2])))
        out[2].append(mods[-1])
        out[3].append(gens[-1])
        return [b"".join(x) for x in out]

    def numbered():
        order = {}
        return order, lambda v: order.setdefault(v, len(order))

    presets = [i for i, h in enumerate(phdr[:-1]) if struct.unpack_from("<HH", h, 20) in {(k, 0) for k in KEEP}]
    insts, inst_no = numbered()
    ph = copy(phdr, pbag, pmod, pgen, presets, 24, 41, inst_no)
    samples, sample_no = numbered()
    ih = copy(inst, ibag, imod, igen, list(insts), 20, 53, sample_no)
    # The other half of a stereo pair must come too.
    for s in list(samples):
        link, kind = struct.unpack_from("<HH", shdr[s], 42)
        if kind & 6:
            sample_no(link)
    pcm, heads = bytearray(), []
    for s in samples:
        a, z, la, lz = struct.unpack_from("<IIII", shdr[s], 20)
        by = len(pcm) // 2 - a
        row = bytearray(shdr[s])
        struct.pack_into("<IIII", row, 20, a + by, z + by, la + by, lz + by)
        link, kind = struct.unpack_from("<HH", shdr[s], 42)
        struct.pack_into("<H", row, 42, samples.get(link, 0) if kind & 6 else 0)
        heads.append(bytes(row))
        pcm += smpl[a * 2 : z * 2] + b"\0" * 92
    heads.append(shdr[-1])
    info = b"".join(chunk(n, d) for n, d in lists[b"INFO"].items())
    sizes = [(b"phdr", ph[0]), (b"pbag", ph[1]), (b"pmod", ph[2]), (b"pgen", ph[3])]
    sizes += [(b"inst", ih[0]), (b"ibag", ih[1]), (b"imod", ih[2]), (b"igen", ih[3]), (b"shdr", b"".join(heads))]
    body = b"sfbk" + chunk(b"LIST", b"INFO" + info) + chunk(b"LIST", b"sdta" + chunk(b"smpl", bytes(pcm)))
    body += chunk(b"LIST", b"pdta" + b"".join(chunk(n, d) for n, d in sizes))
    open(dst, "wb").write(chunk(b"RIFF", body))
    names = [h[:20].split(b"\0")[0].decode() for h in (phdr[i] for i in presets)]
    print(f"{len(presets)} instruments, {len(samples)} samples, {len(body) / 1e6:.1f} MB: {', '.join(names)}")


if __name__ == "__main__":
    main(*sys.argv[1:])
