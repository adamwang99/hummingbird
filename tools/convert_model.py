"""Make assets/voice-model-rten.onnx from assets/voice-model.onnx (needs numpy).

rten's 8-bit product is wrong on x86 processors without AVX512-VNNI (it
saturates), so each MatMulInteger becomes a float MatMul of the same whole
numbers. Every partial sum stays below 2**24, where float32 is exact, so the
result is the same on every processor. Weights stay stored as 8 bits; rten turns
them into floats once, while loading.

Four weights of shape [1, 1, 120] become [120], which means the same where they
are used: rten merges them into a LayerNormalization that refuses the long shape.

Prints the byte offsets that src/engine.rs needs.
"""
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools" / "reference"))
from pb import fields, model, var  # noqa: E402

FLAT = {"voc.stem.1.weight", "voc.stem.1.bias", "voc.out_norm.weight", "voc.out_norm.bias"}
FLOAT = 1


def varint(n):
    out = b""
    while n > 127:
        out += bytes([n & 127 | 128])
        n >>= 7
    return out + bytes([n])


def block(field, data):
    return varint(field << 3 | 2) + varint(len(data)) + data


def node(op, inputs, output, attributes=b""):
    body = b"".join(block(1, i.encode()) for i in inputs) + block(2, output.encode())
    return block(1, body + block(3, output.encode()) + block(4, op.encode()) + attributes)


def cast(source, output):
    # AttributeProto: name = "to", i = FLOAT, type = INT
    to = block(1, b"to") + bytes([3 << 3, FLOAT]) + varint(20 << 3) + bytes([2])
    return node("Cast", [source], output, block(5, to))


def main():
    raw = (ROOT / "assets" / "voice-model.onnx").read_bytes()
    tensors, nodes = model(raw)

    def check_exact(weight):
        info = tensors[weight]
        start, end = info["off"]
        assert info["type"] == 2, "weights are expected to be uint8"
        w = np.frombuffer(raw[start:end], np.uint8).reshape(info["dims"]).astype(np.int64)
        # The largest possible sum, whatever the zero points are.
        assert np.maximum(w, 255 - w).sum(0).max() * 255 < 2**24, weight

    done = {}

    def replace(n):
        a, w, a_zero, w_zero = n["i"]
        out = n["o"][0]
        new = b""
        if (w, w_zero) not in done:
            check_exact(w)
            name = done[w, w_zero] = w + "/whole"
            new += cast(w, w + "/f") + cast(w_zero, w + "/zf")
            new += node("Sub", [w + "/f", w + "/zf"], name)
        new += cast(a, out + "/af") + cast(a_zero, out + "/azf")
        new += node("Sub", [out + "/af", out + "/azf"], out + "/a")
        return new + node("MatMul", [out + "/a", done[w, w_zero]], out)

    result = b""
    at = 0
    queue = iter(nodes)
    for field, wire, value, end in fields(raw, 0, len(raw)):
        stop = value[1] if wire == 2 else end
        if field != 7:
            result += raw[at:stop]
            at = stop
            continue
        graph = b""
        inner = value[0]
        for f, w, v, e in fields(raw, *value):
            piece_end = v[1] if w == 2 else e
            piece = raw[inner:piece_end]
            if f == 1:
                n = next(queue)
                if n["t"] == "MatMulInteger":
                    piece = replace(n)
            elif f == 5:
                body = raw[v[0] : v[1]]
                if any(b"\x42" + varint(len(k)) + k.encode() in body for k in FLAT):
                    assert body.startswith(bytes([8, 1, 8, 1, 8, 120])), "unexpected shape"
                    piece = block(5, body[4:])
            graph += piece
            inner = piece_end
        result += block(7, graph)
        at = stop
    out = ROOT / "assets" / "voice-model-rten.onnx"
    out.write_bytes(result)
    tensors, nodes = model(result)
    left = sum(n["t"] == "MatMulInteger" for n in nodes)
    print(f"{out.name}: {len(raw)} -> {len(result)} bytes, MatMulInteger left: {left}")
    for name in ("pred.dur_head.2.bias", "pred.out_head.bias"):
        print(name, tensors[name]["off"][0])


main()
