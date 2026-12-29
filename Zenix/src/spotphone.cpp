// Zenix - Spotify on the phone (1.38.0): while your character's phone is out, a second phone screen shows what plays, with
// the cover, the progress and the controls. It is Zenix's own drawing beside the game's phone: the game's phone screen itself
// isn't changed. music.cpp talks to Windows; nothing here knows an account. The pictures are painted once with GDI+, on
// music's thread, and kept in Zenix\ui_cache.
#include "kerosene.h"

#include <objidl.h>
#include <algorithm>
namespace Gdiplus { using std::max; using std::min; }
#include <gdiplus.h>
#include <atomic>

namespace spotphone {
namespace {
constexpr float kTall = 0.50f, kRatio = 0.48f;   // the phone's height (of the screen's), and width / height
constexpr int kW = 480, kH = 1000;               // the body's picture
constexpr int kPlay = 0x0200 | 0x4000, kNext = 0x0200 | 0x8000, kPrev = 0x0100 | 0x4000;  // R1+X, R1+Y, L1+X
constexpr int kMostCovers = 80;                  // a texture stays with ViceHook for good
bool g_with = true, g_always = false, g_right = true;
bool g_up = false;
double g_poll = 0, g_last = 0;
float g_in = 0;                                  // 0 away .. 1 fully in
std::atomic<bool> g_painted{false};
enum Pic { Body, Play, Pause, Next, Prev, NoCover, PicCount };
const char* const kFiles[] = {"body", "play", "pause", "next", "prev", "nocover"};
int g_tex[PicCount] = {-1, -1, -1, -1, -1, -1};
bool g_loaded = false;
int g_cover = -1, g_covers = 0;
unsigned g_coverSerial = 0;

std::wstring dir() { return util::dataDir() + L"ui_cache\\"; }
std::wstring fileOf(int i) { return dir() + L"phone1_" + util::toWide(kFiles[i]) + L".png"; }

void round(Gdiplus::GraphicsPath& p, float x, float y, float w, float h, float r) {
    const float d = r * 2;
    p.AddArc(x, y, d, d, 180, 90);
    p.AddArc(x + w - d, y, d, d, 270, 90);
    p.AddArc(x + w - d, y + h - d, d, d, 0, 90);
    p.AddArc(x, y + h - d, d, d, 90, 90);
    p.CloseFigure();
}
bool savePng(Gdiplus::Bitmap& b, const std::wstring& path) {
    static const CLSID png = {0x557cf406, 0x1a04, 0x11d3, {0x9a, 0x73, 0x00, 0x00, 0xf8, 0x1e, 0xf3, 0x2e}};
    const std::wstring part = path + L".part";
    if (b.Save(part.c_str(), &png, nullptr) != Gdiplus::Ok) return false;
    return MoveFileExW(part.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING) != FALSE;
}
void note(Gdiplus::Graphics& g, float x, float y, float s, Gdiplus::Color c) {  // a music note in an s x s box
    using namespace Gdiplus;
    Pen p(c, s * 0.09f);
    p.SetLineJoin(LineJoinRound);
    PointF l[] = {{x + s * 0.36f, y + s * 0.76f}, {x + s * 0.36f, y + s * 0.2f}, {x + s * 0.82f, y + s * 0.11f}, {x + s * 0.82f, y + s * 0.66f}};
    g.DrawLines(&p, l, 4);
    SolidBrush b(c);
    g.FillEllipse(&b, x + s * 0.13f, y + s * 0.64f, s * 0.27f, s * 0.23f);
    g.FillEllipse(&b, x + s * 0.59f, y + s * 0.54f, s * 0.27f, s * 0.23f);
}
bool paint(int what) {
    using namespace Gdiplus;
    const int w = what == Body ? kW : what == NoCover ? 384 : 128, h = what == Body ? kH : w;
    Bitmap bmp(w, h, PixelFormat32bppARGB);
    Graphics g(&bmp);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.Clear(Color(0, 0, 0, 0));
    SolidBrush white(Color(255, 255, 255, 255)), dark(Color(255, 14, 12, 18));
    const float s = float(w);
    if (what == Body) {
        GraphicsPath frame, screen, isle;
        round(frame, 1, 1, kW - 2.f, kH - 2.f, 62);
        LinearGradientBrush metal(PointF(0, 0), PointF(float(kW), float(kH)), Color(255, 96, 92, 106), Color(255, 34, 32, 40));
        g.FillPath(&metal, &frame);
        round(screen, 11, 11, kW - 22.f, kH - 22.f, 53);
        LinearGradientBrush glass(PointF(0, 0), PointF(0, float(kH)), Color(255, 24, 92, 56), Color(255, 12, 12, 16));
        const Color mix[] = {Color(255, 26, 98, 58), Color(255, 17, 34, 27), Color(255, 12, 12, 16)};
        const REAL at[] = {0.f, 0.55f, 1.f};
        glass.SetInterpolationColors(mix, at, 3);
        g.FillPath(&glass, &screen);
        round(isle, kW * 0.5f - 62, 30, 124, 34, 17);
        SolidBrush black(Color(255, 0, 0, 0));
        g.FillPath(&black, &isle);
        GraphicsPath bar;
        round(bar, kW * 0.5f - 70, kH - 32.f, 140, 8, 4);
        SolidBrush soft(Color(150, 255, 255, 255));
        g.FillPath(&soft, &bar);
    } else if (what == NoCover) {
        GraphicsPath p;
        round(p, 0, 0, s - 1, s - 1, 26);
        LinearGradientBrush b(PointF(0, 0), PointF(s, s), Color(255, 52, 58, 56), Color(255, 26, 28, 30));
        g.FillPath(&b, &p);
        note(g, s * 0.27f, s * 0.25f, s * 0.46f, Color(190, 255, 255, 255));
    } else if (what == Play || what == Pause) {
        g.FillEllipse(&white, 2.f, 2.f, s - 4, s - 4);
        if (what == Play) {
            PointF t[] = {{s * 0.40f, s * 0.29f}, {s * 0.73f, s * 0.5f}, {s * 0.40f, s * 0.71f}};
            g.FillPolygon(&dark, t, 3);
        } else {
            g.FillRectangle(&dark, s * 0.34f, s * 0.31f, s * 0.11f, s * 0.38f);
            g.FillRectangle(&dark, s * 0.55f, s * 0.31f, s * 0.11f, s * 0.38f);
        }
    } else {
        const float m = what == Next ? 1.f : -1.f, c = s * 0.5f;
        PointF t[] = {{c - m * s * 0.26f, s * 0.24f}, {c + m * s * 0.18f, s * 0.5f}, {c - m * s * 0.26f, s * 0.76f}};
        g.FillPolygon(&white, t, 3);
        g.FillRectangle(&white, c + (m > 0 ? s * 0.18f : -s * 0.28f), s * 0.24f, s * 0.10f, s * 0.52f);
    }
    return savePng(bmp, fileOf(what));
}
struct Gdi {
    ULONG_PTR token = 0;
    bool ok = false;
    Gdi() { Gdiplus::GdiplusStartupInput in; ok = Gdiplus::GdiplusStartup(&token, &in, nullptr) == Gdiplus::Ok; }
    ~Gdi() { if (ok) Gdiplus::GdiplusShutdown(token); }
};

void image(int t, float x, float y, float w, float h, float a) { if (t >= 0) drawImage(t, x, y, w, h, a); }
uint32_t faded(uint32_t rgb, float a) { return (rgb & 0xFFFFFF00u) | uint32_t(std::clamp(a, 0.f, 1.f) * float(rgb & 0xFF)); }
std::string shorten(const std::string& s, size_t n) {
    const std::string cut = util::utf8Prefix(s, n);
    return cut.size() == s.size() ? s : util::utf8Prefix(s, n - 1) + "\xE2\x80\xA6";
}
std::string clock(double s) { const int t = int(std::max(0.0, s)); return util::fmt("%d:%02d", t / 60, t % 60); }
bool phoneOut() {
    const Ped me = game::me();
    return me.valid() && PED::IS_PED_RUNNING_MOBILE_PHONE_TASK(me, FALSE);
}
bool shown() { return g_always || (g_with && g_up); }
}  // namespace

// ---- music's thread ----
void paintAll() {
    CreateDirectoryW(dir().c_str(), nullptr);
    bool need = false;
    for (int i = 0; i < PicCount; ++i) need |= !util::fileExists(fileOf(i));
    if (need) {
        Gdi gdi;
        if (!gdi.ok) return;
        for (int i = 0; i < PicCount; ++i) if (!util::fileExists(fileOf(i))) paint(i);
    }
    g_painted = true;
}
// The cover as Windows gives it (any picture file) -> a square PNG with round corners.
bool paintCover(const std::vector<uint8_t>& raw, const std::wstring& path) {
    using namespace Gdiplus;
    if (raw.empty() || raw.size() > (8u << 20)) return false;
    Gdi gdi;
    if (!gdi.ok) return false;
    HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, raw.size());
    if (!mem) return false;
    if (void* p = GlobalLock(mem)) { memcpy(p, raw.data(), raw.size()); GlobalUnlock(mem); }
    IStream* st = nullptr;
    if (FAILED(CreateStreamOnHGlobal(mem, TRUE, &st))) { GlobalFree(mem); return false; }
    bool ok = false;
    {
        Bitmap src(st);
        const int sw = int(src.GetWidth()), sh = int(src.GetHeight()), side = std::min(sw, sh);
        if (src.GetLastStatus() == Ok && side > 0) {
            Bitmap fit(384, 384, PixelFormat32bppARGB), out(384, 384, PixelFormat32bppARGB);
            { Graphics g(&fit);
              g.SetInterpolationMode(InterpolationModeHighQualityBicubic);
              g.SetPixelOffsetMode(PixelOffsetModeHalf);
              g.DrawImage(&src, Rect(0, 0, 384, 384), (sw - side) / 2, (sh - side) / 2, side, side, UnitPixel); }
            Graphics g(&out);
            g.SetSmoothingMode(SmoothingModeAntiAlias);
            g.Clear(Color(0, 0, 0, 0));
            TextureBrush b(&fit);
            GraphicsPath p;
            round(p, 0, 0, 383, 383, 26);
            g.FillPath(&b, &p);
            ok = savePng(out, path);
        }
    }
    st->Release();
    return ok;
}

// ---- the game's thread ----
bool wanted() { return shown() || g_in > 0.f; }

void tick(double now) {
    if (now >= g_poll) {
        g_poll = now + 0.1;
        const bool up = g_with && phoneOut();
        if (up && !g_up) {
            static bool said = false;
            if (!said) util::log("spotphone: the phone is out");
            said = true;
        }
        g_up = up;
    }
    const float dt = float(std::clamp(now - g_last, 0.0, 0.1));
    g_last = now;
    g_in = std::clamp(g_in + (shown() ? dt : -dt) / 0.28f, 0.f, 1.f);
    if (!shown() || ui::isOpen() || ui::textInputActive() || ui::hidden()) return;
    const bool any = music::now().found;
    if (ui::padComboPressed(kPlay) || ui::keyPressed('K')) { if (any) music::playPause(); else music::signIn(); }
    if (any && (ui::padComboPressed(kNext) || ui::keyPressed('L'))) music::next();
    if (any && (ui::padComboPressed(kPrev) || ui::keyPressed('J'))) music::previous();
}

void draw() {
    if (g_in <= 0.f || ui::hidden() || !g_painted.load()) return;
    if (!g_loaded) {
        g_loaded = true;
        for (int i = 0; i < PicCount; ++i) g_tex[i] = createTexture(util::toUtf8(fileOf(i)).c_str());
    }
    const music::Now n = music::now();
    if (n.coverSerial != g_coverSerial) {
        g_coverSerial = n.coverSerial;
        g_cover = -1;
        if (!n.cover.empty() && g_covers < kMostCovers) { ++g_covers; g_cover = createTexture(util::toUtf8(n.cover).c_str()); }
    }
    const float a = ui::winAspect(), e = 1.f - (1.f - g_in) * (1.f - g_in) * (1.f - g_in), o = e;
    const float h = kTall, w = h * kRatio / a;
    const float x = g_right ? 1.f - w - 0.025f / a : 0.025f / a, y = 0.965f - h + (1.f - e) * 0.10f;
    const float cx = x + w * 0.5f, pad = w * 0.1f, left = x + pad, wide = w - pad * 2;
    auto Y = [&](float f) { return y + h * f; };
    auto words = [&](const std::string& s, float px, float py, float size, uint32_t c, int al) { ui::text(s, px, Y(py), size, faded(c, o), al); };
    if (g_tex[Body] >= 0) image(g_tex[Body], x, y, w, h, o);
    else ui::rect(x, y, w, h, faded(0x101014F0, o));
    const std::string app = n.app.empty() || util::lower(n.app).find("spotify") != std::string::npos ? "Spotify" : i18n::tr("Music");
    words(app, cx, 0.098f, 0.0155f, 0xFFFFFFFF, 1);
    const float side = wide * a, coverY = 0.135f;            // the cover, square on screen
    if (!n.found) {
        image(g_tex[NoCover], left, Y(coverY), wide, side, o);
        words(i18n::tr("Connect Spotify"), cx, 0.615f, 0.0190f, 0xFFFFFFFF, 1);
        words(i18n::tr("Its sign-in page opens,"), cx, 0.665f, 0.0130f, 0xC8CCC8FF, 1);
        words(i18n::tr("then start a song"), cx, 0.697f, 0.0130f, 0xC8CCC8FF, 1);
        ui::rect(left, Y(0.755f), wide, h * 0.075f, faded(0x1ED760FF, o));
        words(i18n::tr("Sign In") + "  (K)", cx, 0.7925f, 0.0155f, 0x08120CFF, 1);
        words(ui::padComboName(kPlay), cx, 0.862f, 0.0120f, 0xA0A6A2FF, 1);
        return;
    }
    image(g_cover >= 0 ? g_cover : g_tex[NoCover], left, Y(coverY), wide, side, o);
    words(shorten(n.title.empty() ? i18n::tr("Nothing") : n.title, 21), left, 0.590f, 0.0175f, 0xFFFFFFFF, 0);
    words(shorten(n.artist, 28), left, 0.632f, 0.0135f, 0xB9C2BCFF, 0);
    if (n.length > 1) {
        const float part = float(std::clamp(n.position / n.length, 0.0, 1.0)), by = Y(0.678f), bh = h * 0.007f;
        ui::rect(left, by, wide, bh, faded(0xFFFFFF40, o));
        if (part > 0.002f) ui::rect(left, by, wide * part, bh, faded(0x1ED760FF, o));
        words(clock(n.position), left, 0.706f, 0.0110f, 0xB9C2BCFF, 0);
        words(clock(n.length), left + wide, 0.706f, 0.0110f, 0xB9C2BCFF, 2);
    }
    const float big = h * 0.105f, sm = h * 0.056f, my = Y(0.785f);
    image(g_tex[n.playing ? Pause : Play], cx - big * 0.5f / a, my - big * 0.5f, big / a, big, o);
    image(g_tex[Prev], cx - w * 0.29f - sm * 0.5f / a, my - sm * 0.5f, sm / a, sm, o);
    image(g_tex[Next], cx + w * 0.29f - sm * 0.5f / a, my - sm * 0.5f, sm / a, sm, o);
    words("J", cx - w * 0.29f, 0.868f, 0.0125f, 0xFFFFFFFF, 1);
    words("K", cx, 0.868f, 0.0125f, 0xFFFFFFFF, 1);
    words("L", cx + w * 0.29f, 0.868f, 0.0125f, 0xFFFFFFFF, 1);
    words(ui::padComboName(kPrev), cx - w * 0.29f, 0.901f, 0.0095f, 0xA0A6A2FF, 1);
    words(ui::padComboName(kPlay), cx, 0.901f, 0.0095f, 0xA0A6A2FF, 1);
    words(ui::padComboName(kNext), cx + w * 0.29f, 0.901f, 0.0095f, 0xA0A6A2FF, 1);
}

void rows(ui::Menu& m) {
    m.toggle("Spotify on the Phone", &g_with, "Take your phone out: Spotify comes up beside it, with the cover and the controls. J, K and L: "
             "previous, play / pause and next.").markNew("1.38.0");
    m.toggle("Keep It on Screen", &g_always, "Shows the Spotify phone all the time, even with your own phone put away.").markNew("1.38.0");
    m.toggle("Spotify Phone on the Right", &g_right, "Off: on the left.").markNew("1.38.0");
}
}  // namespace spotphone
