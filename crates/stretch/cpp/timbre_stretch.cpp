// Wrapper mono, extern "C", quanh Signalsmith Stretch.
// Không exception nào được vượt qua biên FFI; process không cấp phát (tmpBuffer
// của thư viện đã reserve đủ trong configure).
#include <signalsmith-stretch/signalsmith-stretch.h>

#include <cstddef>

namespace {
using Stretch = signalsmith::stretch::SignalsmithStretch<float>;

// Chỉ một kênh: inputs[0] trả thẳng con trỏ, không deinterleave.
struct Mono {
    float *p;
    float *operator[](size_t) const { return p; }
};
} // namespace

struct timbre_stretch {
    Stretch s;
    // Seed cố định: kết quả tái lập được (test, render).
    timbre_stretch() : s(12345L) {}
};

extern "C" {

timbre_stretch *timbre_stretch_create(int block, int interval) {
    try {
        auto *h = new timbre_stretch();
        h->s.configure(1, block, interval);
        return h;
    } catch (...) {
        return nullptr;
    }
}

timbre_stretch *timbre_stretch_create_preset_default(float sample_rate) {
    try {
        auto *h = new timbre_stretch();
        h->s.presetDefault(1, sample_rate);
        return h;
    } catch (...) {
        return nullptr;
    }
}

timbre_stretch *timbre_stretch_create_preset_cheaper(float sample_rate) {
    try {
        auto *h = new timbre_stretch();
        h->s.presetCheaper(1, sample_rate);
        return h;
    } catch (...) {
        return nullptr;
    }
}

void timbre_stretch_destroy(timbre_stretch *h) {
    try {
        delete h;
    } catch (...) {
    }
}

void timbre_stretch_reset(timbre_stretch *h) {
    try {
        h->s.reset();
    } catch (...) {
    }
}

size_t timbre_stretch_input_latency(const timbre_stretch *h) {
    try {
        return static_cast<size_t>(h->s.inputLatency());
    } catch (...) {
        return 0;
    }
}

size_t timbre_stretch_output_latency(const timbre_stretch *h) {
    try {
        return static_cast<size_t>(h->s.outputLatency());
    } catch (...) {
        return 0;
    }
}

void timbre_stretch_set_transpose_factor(timbre_stretch *h, float mult, float tonality_limit) {
    try {
        h->s.setTransposeFactor(mult, tonality_limit);
    } catch (...) {
    }
}

void timbre_stretch_set_formant_factor(timbre_stretch *h, float mult, int compensate_pitch) {
    try {
        h->s.setFormantFactor(mult, compensate_pitch != 0);
    } catch (...) {
    }
}

void timbre_stretch_set_formant_base(timbre_stretch *h, float hz) {
    try {
        h->s.setFormantBase(hz);
    } catch (...) {
    }
}

void timbre_stretch_process(timbre_stretch *h, float *in, size_t n_in, float *out, size_t n_out) {
    try {
        h->s.process(Mono{in}, static_cast<int>(n_in), Mono{out}, static_cast<int>(n_out));
    } catch (...) {
    }
}

} // extern "C"
