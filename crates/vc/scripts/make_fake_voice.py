#!/usr/bin/env python3
"""Dựng HAI generator GIẢ có đúng chữ ký của bản export RVC (40 kHz, hop 400), chỉ để đo đường ống.

  voice_fake_light.onnx : sóng sin theo pitchf, biên độ theo năng lượng feats (gần như 0 chi phí; nghe được).
  voice_fake_cost.onnx  : chồng Conv/ConvTranspose kiểu HiFi-GAN với kích thước kênh của RVC v2 40k
                          (512 -> 256 -> 128 -> 64 -> 32, upsample 10,10,2,2, 3 resblock k=3/7/11),
                          trọng số ngẫu nhiên -> ra tiếng ồn, nhưng chi phí tính toán cùng cỡ generator thật.

Chữ ký: feats [1,T,768] f32, p_len [1] i64, pitch [1,T] i64, pitchf [1,T] f32, sid [1] i64,
        rnd [1,192,T] f32 -> audio [1,1,T*400] f32.
Chạy:  python -I make_fake_voice.py <thư mục ra>     (cần: pip install onnx numpy; KHÔNG cần torch)
"""
import sys, os
import numpy as np
import onnx
from onnx import helper as h, TensorProto as TP, numpy_helper as nh

HOP = 400
rng = np.random.default_rng(1234)


def io():
    ins = [
        h.make_tensor_value_info("feats", TP.FLOAT, [1, "T", 768]),
        h.make_tensor_value_info("p_len", TP.INT64, [1]),
        h.make_tensor_value_info("pitch", TP.INT64, [1, "T"]),
        h.make_tensor_value_info("pitchf", TP.FLOAT, [1, "T"]),
        h.make_tensor_value_info("sid", TP.INT64, [1]),
        h.make_tensor_value_info("rnd", TP.FLOAT, [1, 192, "T"]),
    ]
    outs = [h.make_tensor_value_info("audio", TP.FLOAT, [1, 1, "N"])]
    return ins, outs


class G:
    def __init__(self):
        self.nodes, self.inits, self.n = [], [], 0

    def name(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def const(self, arr, dt=None):
        n = self.name("c")
        a = np.asarray(arr)
        self.inits.append(nh.from_array(a, n))
        return n

    def op(self, typ, ins, **kw):
        out = self.name(typ.lower())
        self.nodes.append(h.make_node(typ, ins, [out], **kw))
        return out

    def conv(self, x, cin, cout, k, dil=1):
        w = (rng.standard_normal((cout, cin, k)) * (0.5 / np.sqrt(cin * k))).astype(np.float32)
        b = np.zeros(cout, np.float32)
        pad = dil * (k - 1) // 2
        return self.op("Conv", [x, self.const(w), self.const(b)], dilations=[dil], pads=[pad, pad], kernel_shape=[k])

    def convt(self, x, cin, cout, k, s):
        w = (rng.standard_normal((cin, cout, k)) * (0.5 / np.sqrt(cin * k / s))).astype(np.float32)
        b = np.zeros(cout, np.float32)
        p = (k - s) // 2
        return self.op("ConvTranspose", [x, self.const(w), self.const(b)], strides=[s], pads=[p, p], kernel_shape=[k])

    def lrelu(self, x):
        return self.op("LeakyRelu", [x], alpha=0.1)


def build_light():
    g = G()
    f = g.op("Abs", ["feats"])
    e = g.op("ReduceMean", [f], axes=[2], keepdims=1) if False else g.op(
        "ReduceMean", [f, g.const(np.array([2], np.int64))], keepdims=1)  # opset 18: axes là input
    amp = g.op("Clip", [g.op("Mul", [e, g.const(np.float32(3.0))]), g.const(np.float32(0.0)), g.const(np.float32(0.4))])
    f0 = g.op("Unsqueeze", ["pitchf", g.const(np.array([2], np.int64))])  # [1,T,1]
    ex = g.const(np.array([1, 1, HOP], np.int64))
    sh = g.const(np.array([1, 1, -1], np.int64))
    f0r = g.op("Reshape", [g.op("Expand", [f0, ex]), sh])
    ampr = g.op("Reshape", [g.op("Expand", [amp, ex]), sh])
    inc = g.op("Mul", [f0r, g.const(np.float32(2 * np.pi / 40000))])
    phase = g.op("CumSum", [inc, g.const(np.array(2, np.int64))])
    voiced = g.op("Cast", [g.op("Greater", [f0r, g.const(np.float32(1.0))])], to=TP.FLOAT)
    s = g.op("Mul", [g.op("Mul", [g.op("Sin", [phase]), voiced]), ampr])
    g.nodes.append(h.make_node("Identity", [s], ["audio"]))
    return g


def build_cost():
    g = G()
    x = g.op("MatMul", ["feats", g.const((rng.standard_normal((768, 192)) * 0.03).astype(np.float32))])
    x = g.op("Transpose", [x], perm=[0, 2, 1])  # [1,192,T]
    x = g.op("Add", [x, g.op("Mul", ["rnd", g.const(np.float32(0.1))])])
    x = g.conv(x, 192, 512, 7)
    pf = g.op("Unsqueeze", ["pitchf", g.const(np.array([1], np.int64))])  # [1,1,T]
    pf = g.conv(g.op("Mul", [pf, g.const(np.float32(0.005))]), 1, 512, 1)
    x = g.op("Add", [x, pf])
    chans = [512, 256, 128, 64, 32]
    ups = [(10, 16), (10, 16), (2, 4), (2, 4)]
    for i, (u, k) in enumerate(ups):
        x = g.convt(g.lrelu(x), chans[i], chans[i + 1], k, u)
        c = chans[i + 1]
        outs = []
        for rk in (3, 7, 11):
            r = x
            for d in (1, 3, 5):
                y = g.conv(g.lrelu(r), c, c, rk, d)
                y = g.conv(g.lrelu(y), c, c, rk, 1)
                r = g.op("Add", [r, y])
            outs.append(r)
        x = g.op("Mul", [g.op("Add", [g.op("Add", [outs[0], outs[1]]), outs[2]]), g.const(np.float32(1 / 3))])
    x = g.conv(g.lrelu(x), 32, 1, 7)
    g.nodes.append(h.make_node("Tanh", [x], ["audio"]))
    return g


def save(g, path):
    ins, outs = io()
    graph = h.make_graph(g.nodes, "fake_rvc", ins, outs, g.inits)
    m = h.make_model(graph, opset_imports=[h.make_opsetid("", 18)], producer_name="timbre-vc-fake")
    m.ir_version = 9
    onnx.checker.check_model(m)
    onnx.save(m, path)
    print(path, os.path.getsize(path) // 1024, "KiB")


if __name__ == "__main__":
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)
    save(build_light(), os.path.join(out, "voice_fake_light.onnx"))
    save(build_cost(), os.path.join(out, "voice_fake_cost.onnx"))
