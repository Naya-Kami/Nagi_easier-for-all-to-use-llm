#pragma once
#include "../performance.h"
#include <ggml-cpu.h>
#include <array>
#include <atomic>
#include <condition_variable>
#include <mutex>
#include <new>
#include <utility>
#include <vector>

namespace wifi {
// One persistent thread per network connection / GPU, plus the CPU team's
// workers. A ticket joins its job even when another part of the operation
// throws. A resource shortage merely makes this lane synchronous.
class Lane {
    std::mutex mutex;
    std::condition_variable cv;
    std::thread thread;
    void* job = nullptr;
    bool (*invoke)(void*) = nullptr;
    bool closing = false, result = false, synchronous = false;

    void loop() {
        std::unique_lock<std::mutex> lock(mutex);
        for (;;) {
            cv.wait(lock, [&] { return job || closing; });
            if (closing) return;
            auto work = job;
            auto call = invoke;
            lock.unlock();
            bool ok = call(work);
            lock.lock();
            result = ok;
            job = nullptr;
            cv.notify_all();
        }
    }
    bool join() {
        std::unique_lock<std::mutex> lock(mutex);
        cv.wait(lock, [&] { return !job; });
        return result;
    }

public:
    struct Ticket {
        Lane* lane = nullptr;
        bool ok = true;
        Ticket() = default;
        Ticket(const Ticket&) = delete;
        Ticket& operator=(const Ticket&) = delete;
        bool wait() {
            if (lane) ok = std::exchange(lane, nullptr)->join();
            return ok;
        }
        ~Ticket() { wait(); }
    };

    // The caller keeps the callable alive until ticket.wait() and submits
    // only one job at a time to a given lane.
    template<class F> void submit(Ticket& ticket, F& task) {
        auto call = [](void* ptr) noexcept {
            try { return (*static_cast<F*>(ptr))(); }
            catch (...) { return false; }
        };
        if (!thread.joinable() && !synchronous) {
            try { thread = std::thread([this] { loop(); }); }
            catch (...) { synchronous = true; }
        }
        if (synchronous) {
            ticket.ok = call(&task);
            return;
        }
        std::lock_guard<std::mutex> lock(mutex);
        ticket.lane = this;
        invoke = call;
        job = &task;
        cv.notify_one();
    }
    ~Lane() {
        if (!thread.joinable()) return;
        {
            std::lock_guard<std::mutex> lock(mutex);
            closing = true;
            cv.notify_one();
        }
        thread.join();
    }
};

// Keep the ordinary ggml weight layout and convert each activation only
// once. Row tiles make single-token decoding parallel too. A dynamic queue
// lets faster cores on heterogeneous CPUs pick up more tiles.
class Cpu {
    static constexpr unsigned maxThreads = 32;
    std::array<Lane, maxThreads-1> workers;
    std::vector<uint8_t> packed;

public:
    const unsigned threads;
    explicit Cpu(unsigned limit) : threads(nagiPoolThreads(
        std::clamp(limit, 1u, maxThreads), nagiMinimum(nagiLiveAvailableMiB(), nagiAvailableMiB()))) {}

    bool multiply(ggml_type type, size_t k, size_t m, size_t n,
                  const uint8_t* weights, const float* x, float* dst,
                  size_t pitch, const std::atomic<bool>* stop = nullptr) {
        if (!m) return true;
        const auto* traits = ggml_get_type_traits_cpu(type);
        const auto dot = traits->vec_dot;
        const auto format = traits->vec_dot_type;
        const auto convert = ggml_get_type_traits_cpu(format)->from_float;
        if (!dot || (format != GGML_TYPE_F32 && !convert)) return false;
        const auto rowBytes = ggml_row_size(type, k);
        const auto inputBytes = ggml_row_size(format, k);
        size_t cols = std::min(n, std::max<size_t>(1, nagiMiB/inputBytes));
        while (format != GGML_TYPE_F32) {
            try {
                packed.resize(cols*inputBytes);
                break;
            } catch (const std::bad_alloc&) {
                if (cols == 1) return false;
                cols = (cols+1)/2;
            }
        }
        for (size_t first = 0; first < n; first += cols) {
            const size_t count = std::min(cols, n-first);
            const uint8_t* input = reinterpret_cast<const uint8_t*>(x+first*k);
            if (format != GGML_TYPE_F32) {
                for (size_t j = 0; j < count; ++j)
                    convert(x+(first+j)*k, packed.data()+j*inputBytes, int(k));
                input = packed.data();
            }
            const size_t tile = std::clamp<size_t>(m*count/(size_t(threads)*4), 8, 128);
            const size_t perColumn = (m+tile-1)/tile;
            const size_t tasks = count*perColumn;
            std::atomic<size_t> next{0};
            auto run = [&] {
                for (;;) {
                    const size_t index = next.fetch_add(1, std::memory_order_relaxed);
                    if (index >= tasks) return true;
                    if (stop && stop->load(std::memory_order_relaxed)) return false;
                    const size_t col = index/perColumn, begin = (index%perColumn)*tile;
                    auto out = dst+(first+col)*pitch;
                    const size_t end = std::min(m, begin+tile);
                    for (size_t row = begin; row < end; ++row)
                        dot(int(k), out+row, 0, weights+row*rowBytes, 0, input+col*inputBytes, 0, 1);
                }
            };
            std::array<Lane::Ticket, maxThreads-1> pending;
            const auto active = std::min<size_t>(threads, tasks);
            for (size_t i = 1; i < active; ++i) workers[i-1].submit(pending[i-1], run);
            bool ok = run();
            for (size_t i = 1; i < active; ++i) ok &= pending[i-1].wait();
            if (!ok) return false;
        }
        return true;
    }
};
} // namespace wifi
