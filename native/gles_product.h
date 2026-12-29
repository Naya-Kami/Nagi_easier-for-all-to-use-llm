#pragma once
// Optional OpenGL ES 3.0 path for dense matrix products. Weights and
// activations stay in the Android process and its graphics driver.
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

namespace nagi_gl {
enum class Type { Float, Half, BFloat };
struct Matrix {
    const void *data;
    Type type;
    int rows, cols;
};
class Product {
    EGLDisplay display = EGL_NO_DISPLAY;
    EGLContext context = EGL_NO_CONTEXT;
    EGLSurface surface = EGL_NO_SURFACE;
    GLint edge = 0;
    GLuint textures[3] = {}, fb = 0, programs[4] = {};

    static GLuint shader(GLenum kind, const char *source) {
        const GLuint id = glCreateShader(kind);
        glShaderSource(id, 1, &source, nullptr);
        glCompileShader(id);
        GLint ok = 0;
        glGetShaderiv(id, GL_COMPILE_STATUS, &ok);
        if (ok)
            return id;
        glDeleteShader(id);
        return 0;
    }
    static GLuint compile(bool aBfloat, bool bBfloat) {
        const char *vertex = R"(#version 300 es
void main() {
    vec2 pos = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(pos * 2.0 - 1.0, 0.0, 1.0);
})";
        std::string fragment = "#version 300 es\nprecision highp float;\nprecision highp int;\n";
        for (int i = 0; i < 2; ++i) {
            const std::string name = i == 0 ? "A" : "B";
            const bool bf = i == 0 ? aBfloat : bBfloat;
            fragment +=
                "uniform highp " + std::string(bf ? "usampler2D" : "sampler2D") + " tex" + name + ";\n";
            std::string read = "texelFetch(tex" + name + ", ivec2(k, row), 0)";
            if (bf)
                read = "uintBitsToFloat(" + read + " << 16u)";
            fragment += "vec4 get" + name + "(int k, int row) { return " + read + "; }\n";
        }
        fragment += R"(
layout(location=0) out highp vec4 color;
uniform int blocks;
void main() {
    int x = int(gl_FragCoord.x) * 4;
    int y = int(gl_FragCoord.y);
    vec4 v = vec4(0.0);
    for (int k=0;k<blocks;++k) {
        vec4 b = getB(k,y);
        v.x += dot(getA(k,x+0),b);
        v.y += dot(getA(k,x+1),b);
        v.z += dot(getA(k,x+2),b);
        v.w += dot(getA(k,x+3),b);
    }
    color = v;
})";
        GLuint v = shader(GL_VERTEX_SHADER, vertex);
        GLuint f = shader(GL_FRAGMENT_SHADER, fragment.c_str());
        if (!v || !f) {
            glDeleteShader(v);
            glDeleteShader(f);
            return 0;
        }
        GLuint p = glCreateProgram();
        glAttachShader(p, v);
        glAttachShader(p, f);
        glLinkProgram(p);
        glDeleteShader(v);
        glDeleteShader(f);
        GLint ok = 0;
        glGetProgramiv(p, GL_LINK_STATUS, &ok);
        if (!ok) {
            glDeleteProgram(p);
            return 0;
        }
        glUseProgram(p);
        glUniform1i(glGetUniformLocation(p, "texA"), 0);
        glUniform1i(glGetUniformLocation(p, "texB"), 1);
        return p;
    }
    void upload(int slot, Matrix m) {
        const bool bf = m.type == Type::BFloat;
        glActiveTexture(GL_TEXTURE0 + slot);
        glBindTexture(GL_TEXTURE_2D, textures[slot]);
        glTexImage2D(GL_TEXTURE_2D, 0,
                     bf                     ? GL_RGBA16UI
                     : m.type == Type::Half ? GL_RGBA16F
                                            : GL_RGBA32F,
                     m.cols / 4, m.rows, 0, bf ? GL_RGBA_INTEGER : GL_RGBA,
                     bf                     ? GL_UNSIGNED_SHORT
                     : m.type == Type::Half ? GL_HALF_FLOAT
                                            : GL_FLOAT,
                     m.data);
    }

  private:
    bool eglReady = false;
    static bool hasExtension(const char *list, const char *name) {
        if (!list || !name || !*name) return false;
        const size_t len = std::strlen(name);
        const char *p = list;
        while (*p) {
            while (*p == ' ') ++p;
            const char *start = p;
            while (*p && *p != ' ') ++p;
            if (size_t(p - start) == len && std::memcmp(start, name, len) == 0)
                return true;
        }
        return false;
    }

  public:
    Product() = default;
    Product(const Product &) = delete;
    Product &operator=(const Product &) = delete;
    bool start() {
        if (eglGetCurrentContext() != EGL_NO_CONTEXT)
            return false;
        display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
        if (display == EGL_NO_DISPLAY || !eglInitialize(display, nullptr, nullptr))
            return false;
        eglReady = true;
        EGLint attrs[] = {EGL_RENDERABLE_TYPE, 0x40, EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_NONE};
        EGLConfig config;
        EGLint count = 0;
        if (!eglChooseConfig(display, attrs, &config, 1, &count) || !count)
            return false;
        EGLint p[] = {EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE};
        surface = eglCreatePbufferSurface(display, config, p);
        EGLint v[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
        context = eglCreateContext(display, config, EGL_NO_CONTEXT, v);
        if (surface == EGL_NO_SURFACE || context == EGL_NO_CONTEXT ||
            !eglMakeCurrent(display, surface, surface, context))
            return false;
        const char *extensions = reinterpret_cast<const char *>(glGetString(GL_EXTENSIONS));
        if (!hasExtension(extensions, "GL_EXT_color_buffer_float"))
            return false;
        glGetIntegerv(GL_MAX_TEXTURE_SIZE, &edge);
        glGenTextures(3, textures);
        glGenFramebuffers(1, &fb);
        glBindFramebuffer(GL_FRAMEBUFFER, fb);
        for (int i = 0; i < 3; ++i) {
            glActiveTexture(GL_TEXTURE0 + i);
            glBindTexture(GL_TEXTURE_2D, textures[i]);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
        }
        glDisable(GL_DITHER);
        return glGetError() == GL_NO_ERROR && edge > 0;
    }
    ~Product() {
        if (!eglReady || display == EGL_NO_DISPLAY)
            return;
        if (context != EGL_NO_CONTEXT) {
            if (context == eglGetCurrentContext()) {
                for (GLuint &prog : programs) {
                    if (prog) {
                        glDeleteProgram(prog);
                        prog = 0;
                    }
                }
                if (fb) {
                    glDeleteFramebuffers(1, &fb);
                    fb = 0;
                }
                if (textures[0] || textures[1] || textures[2]) {
                    glDeleteTextures(3, textures);
                    textures[0] = textures[1] = textures[2] = 0;
                }
                eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
            }
            eglDestroyContext(display, context);
        }
        if (surface != EGL_NO_SURFACE)
            eglDestroySurface(display, surface);
        eglTerminate(display);
    }
    bool tile(Matrix a, Matrix b, float *out) {
        if (!a.data || !b.data || !out || a.cols <= 0 || a.cols != b.cols || a.cols % 4 || a.rows % 4 ||
            a.rows <= 0 || b.rows <= 0 || a.cols / 4 > edge || a.rows > edge || b.rows > edge)
            return false;
        const int idx = (a.type == Type::BFloat) + 2 * (b.type == Type::BFloat);
        auto &prog = programs[idx];
        if (!prog)
            prog = compile(idx & 1, idx & 2);
        if (!prog)
            return false;
        upload(0, a);
        upload(1, b);
        glActiveTexture(GL_TEXTURE2);
        glBindTexture(GL_TEXTURE_2D, textures[2]);
        const int width = a.rows / 4, height = b.rows;
        glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA32F, width, height, 0, GL_RGBA, GL_FLOAT, nullptr);
        glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, textures[2], 0);
        if (glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE)
            return false;
        glViewport(0, 0, width, height);
        glUseProgram(prog);
        glUniform1i(glGetUniformLocation(prog, "blocks"), a.cols / 4);
        glDrawArrays(GL_TRIANGLES, 0, 3);
        if (glGetError() != GL_NO_ERROR)
            return false;
        glReadPixels(0, 0, width, height, GL_RGBA, GL_FLOAT, out);
        return glGetError() == GL_NO_ERROR;
    }
    // A short prompt can have an odd number of tokens (e.g. CLIP's 77).
    // Pack the last partial RGBA texel with zeroes, then drop spare outputs.
    static Matrix pad(Matrix m, int rows, int cols, std::vector<uint8_t> &storage) {
        if (m.rows == rows && m.cols == cols)
            return m;
        const size_t width = m.type == Type::Float ? 4 : 2;
        storage.resize(width * cols * rows);
        for (int y = 0; y < m.rows; ++y)
            std::memcpy(storage.data() + width * cols * y,
                        static_cast<const uint8_t *>(m.data) + width * m.cols * y, width * m.cols);
        return {storage.data(), m.type, rows, cols};
    }

    bool multiply(Matrix a, Matrix b, float *out) {
        if (!out || !a.data || !b.data || a.cols <= 0 || a.cols != b.cols ||
            a.cols > edge * 4 || a.rows <= 0 || b.rows <= 0 || context == EGL_NO_CONTEXT ||
            eglGetCurrentContext() != context)
            return false;
        if (a.cols % 4 == 0 && a.rows % 4 == 0)
            return aligned(a, b, out);
        if (a.rows > 4096 || b.rows > 4096 || a.cols > 4096)
            return false;
        const int m = (a.rows + 3) & ~3, k = (a.cols + 3) & ~3;
        std::vector<uint8_t> left, right;
        std::vector<float> result(size_t(m) * b.rows);
        if (!aligned(pad(a, m, k, left), pad(b, b.rows, k, right), result.data()))
            return false;
        for (int y = 0; y < b.rows; ++y)
            std::memcpy(out + size_t(y) * a.rows, result.data() + size_t(y) * m, a.rows * sizeof(float));
        return true;
    }
    // Limit each transfer to 16 MiB. VAE convolutions can have 65,536 or
    // more rows. A tile covers a set of complete dot products, never partial
    // sums, so splitting a matrix does not change the arithmetic.
    bool aligned(Matrix a, Matrix b, float *out) {
        constexpr int elements = 4 * 1024 * 1024;
        auto part = [](Matrix m, int first, int rows) {
            const auto stride = size_t(m.cols) * (m.type == Type::Float ? 4 : 2);
            return Matrix{static_cast<const uint8_t *>(m.data) + stride * first, m.type, rows, m.cols};
        };
        const int xstep = std::min(edge, elements / a.cols) & ~3;
        if (!xstep)
            return false;
        std::vector<float> packed;
        for (int x = 0; x < a.rows; x += xstep) {
            const int width = std::min(xstep, a.rows - x);
            const int ystep = std::min(edge, elements / std::max(width, b.cols));
            if (!ystep)
                return false;
            for (int y = 0; y < b.rows; y += ystep) {
                const int height = std::min(ystep, b.rows - y);
                float *dest = out + size_t(y) * a.rows + x;
                if (width != a.rows)
                    packed.resize(size_t(width) * height);
                if (!tile(part(a, x, width), part(b, y, height), width == a.rows ? dest : packed.data()))
                    return false;
                if (width != a.rows)
                    for (int i = 0; i < height; i++)
                        std::memcpy(dest + size_t(i) * a.rows, packed.data() + size_t(i) * width,
                                    width * sizeof(float));
            }
        }
        return true;
    }
    bool check() {
        const uint16_t half[16] = {0x3c00, 0, 0, 0, 0, 0x3c00, 0, 0, 0, 0, 0x3c00, 0, 0, 0, 0, 0x3c00};
        const uint16_t bf[4] = {0x3f80, 0xbf00, 0x4040, 0x4080};
        const float expected[4] = {1, -.5, 3, 4};
        float result[4] = {};
        return multiply({half, Type::Half, 4, 4}, {bf, Type::BFloat, 1, 4}, result) &&
               std::equal(result, result + 4, expected);
    }
};
} // namespace nagi_gl
