/* Appended to juke_rt.c. Always put the test thread back as it was before returning to Rust. */
#line 3 "tests/rounding.c"
#if defined(__x86_64__) || defined(_M_X64)
#include <xmmintrin.h>
#endif

static void clock_update(VWorld *w, const VBound *b, int from) {
    if (from) return;
    w->row = 0;
    if (fegetround() != FE_TONEAREST || fetestexcept(FE_ALL_EXCEPT)) w->rt->fault(w, 10, "inherited host settings");
    if (w->tick == 2) {
        feraiseexcept(FE_OVERFLOW);
        w->rt->fault(w, 11, "fault on purpose");
    }
    V_AT(float, 0, 0)[0] += w->dt;
    V_AT(float, 0, 1)[0] *= 0.5f;
    feraiseexcept(FE_DIVBYZERO);
}
static const VFieldInfo clock_fields[] = {
    {"x", "number", V_NUM, 0, 0}, {"tiny", "number", V_NUM, 0x1p-149f, sizeof(float)}
};
static const VRows clock_before = {1, sizeof(float), clock_fields}, clock_after = {2, 2 * sizeof(float), clock_fields};
static const VColumnInfo clock_columns[] = {
    {.name="elapsed", .shown="time", .store=V_NUM},
    {.name="small", .shown="number", .store=V_NUM, .first=0x1p-126f},
    {.name="items", .shown="list", .store=V_PARTS, .rows=&clock_before}
};

static int clock_case(int hz, int mode, uint32_t expected, uint64_t *hash) {
    World *w = NULL;
    int result = 0, store, flags, raised = 0;
    size_t n;
    VMessage message;
    VRefusal why;
    VColumnInfo changed[3];
    memcpy(changed, clock_columns, sizeof changed);
    changed[2].rows = &clock_after;
    VKindInfo kind = {.name="Clock", .columns=clock_columns, .column_count=3, .update=clock_update, .update_fails=1};
    VKindInfo edited = kind;
    edited.columns = changed;
    VGame game = {.abi=JUKE_RT_ABI, .kind_count=1, .code=1, .kinds=&kind};
    VGame next = {.abi=JUKE_RT_ABI, .kind_count=1, .code=2, .kinds=&edited};
    const VInput gone = {0};
    const float xs[] = {1, 2};
    uint32_t bits[2];
#define CHECK_CLOCK(x) do { if (!(x)) { result = __LINE__; goto done; } } while (0)
    CHECK_CLOCK(!fesetenv(FE_DFL_ENV) && !fesetround(mode) && !feraiseexcept(FE_INVALID));
    /* On glibc these exercise different units. Check the pre-existing flags after every exit. */
    if (mode == FE_UPWARD) CHECK_CLOCK(!feraiseexcept(FE_INEXACT));
    flags = fetestexcept(FE_ALL_EXCEPT);
    CHECK_CLOCK((flags & FE_INVALID) && (mode != FE_UPWARD || (flags & FE_INEXACT)));
#if defined(__x86_64__) || defined(_M_X64)
    if (mode == FE_DOWNWARD) _mm_setcsr(_mm_getcsr() | 0x8040u); /* flush results and treat tiny inputs as zero */
    unsigned control = _mm_getcsr();
#define CLOCK_CONTROL (_mm_getcsr() == control)
#else
#define CLOCK_CONTROL 1
#endif
#define HOST_OK (fegetround() == mode && fetestexcept(FE_ALL_EXCEPT) == flags && CLOCK_CONTROL)
    w = vr_new(hz, 4, 4, 1);
    CHECK_CLOCK(w && HOST_OK);
    CHECK_CLOCK(vr_adopt(w, &game, &why));
    VLink who = vr_spawn(w, "Clock", "a", 0);
    CHECK_CLOCK(who && !vr_tick(w, &gone, 1) && vr_now(w) == 0 && HOST_OK);
    CHECK_CLOCK(vr_tick(w, NULL, 0) && HOST_OK && !vr_message(w, 0, &message));
    float *elapsed = vr_field(w, who, "elapsed", &store);
    CHECK_CLOCK(elapsed && store == V_NUM);
    memcpy(bits, elapsed, sizeof(float));
    CHECK_CLOCK(bits[0] == expected);
    const float *small = vr_field(w, who, "small", &store);
    CHECK_CLOCK(small && store == V_NUM);
    memcpy(bits, small, sizeof(float));
    CHECK_CLOCK(bits[0] == 0x00400000u);
    CHECK_CLOCK(vr_tick(w, NULL, 0) && HOST_OK);
    CHECK_CLOCK(vr_message(w, 0, &message) && message.is_fault && strstr(message.text, "fault on purpose"));
    CHECK_CLOCK(vr_tick_noting(w, NULL, 0, &raised) && raised == FE_DIVBYZERO && HOST_OK);
    CHECK_CLOCK(!vr_set_list(w, who, "items.x", xs, (size_t)V_MOST_ITEMS + 1));
    CHECK_CLOCK(vr_set_list(w, who, "items.x", xs, 1));
    CHECK_CLOCK(HOST_OK);
    CHECK_CLOCK(vr_adopt(w, &next, &why));
    CHECK_CLOCK(HOST_OK);
    CHECK_CLOCK(vr_set_list(w, who, "items.x", xs, 2));
    CHECK_CLOCK(fegetround() == mode);
    CHECK_CLOCK(fetestexcept(FE_ALL_EXCEPT) == flags);
    CHECK_CLOCK(CLOCK_CONTROL);
    const void *items = vr_list(w, who, "items.tiny", &store, &n);
    CHECK_CLOCK(items && store == V_NUM && n == 2);
    memcpy(bits, items, sizeof bits);
    CHECK_CLOCK(bits[0] == 1); /* item migrated during the edit */
    CHECK_CLOCK(bits[1] == 1); /* item added after the edit */
    CHECK_CLOCK(HOST_OK);
    *hash = vr_hash(w);
    /* A signalling NaN in host data has the same hash as a quiet one and must not raise a host exception. */
    elapsed = vr_field(w, who, "elapsed", &store);
    CHECK_CLOCK(elapsed && !feclearexcept(FE_ALL_EXCEPT));
    bits[0] = 0x7f800001u;
    memcpy(elapsed, bits, sizeof(float));
    uint64_t first = vr_hash(w);
    CHECK_CLOCK(!fetestexcept(FE_INVALID));
    bits[0] = 0x7fc00000u;
    memcpy(elapsed, bits, sizeof(float));
    CHECK_CLOCK(vr_hash(w) == first);
done:
    if (w) vr_free(w);
    return result;
#undef HOST_OK
#undef CLOCK_CONTROL
#undef CHECK_CLOCK
}

V_EXPORT int check_rounding(void) {
    fenv_t original;
    if (fegetenv(&original)) return __LINE__;
    const int modes[] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
    const int hz[] = {30, 60, 120, 64};
    const uint32_t dt[] = {0x3d088889u, 0x3c888889u, 0x3c088889u, 0x3c800000u};
    int failed = 0;
    for (int r = 0; r < 4 && !failed; r++) {
        uint64_t base = 0, hash = 0;
        for (int i = 0; i < 4 && !failed; i++) {
            failed = clock_case(hz[r], modes[i], dt[r], &hash);
            if (failed) fprintf(stderr, "Clock at %d Hz, rounding mode %d, failed at line %d\n", hz[r], modes[i], failed);
            if (!i) base = hash;
            else if (!failed && hash != base) failed = __LINE__;
        }
    }
    return fesetenv(&original) ? __LINE__ : failed;
}

/* What the host does on this thread from now on. 0 is the usual, and 4 more turns tiny numbers into zero. */
V_EXPORT int host_does(int which) {
    const int modes[] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
    if (fesetenv(FE_DFL_ENV) || fesetround(modes[which & 3])) return 0;
#if defined(__x86_64__) || defined(_M_X64)
    if (which & 4) _mm_setcsr(_mm_getcsr() | 0x8040u);
#endif
    return 1;
}
V_EXPORT int host_still_does(int which) {
    const int modes[] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
#if defined(__x86_64__) || defined(_M_X64)
    if (((_mm_getcsr() & 0x8040u) != 0) != ((which & 4) != 0)) return 0;
#endif
    return fegetround() == modes[which & 3] && !fetestexcept(FE_ALL_EXCEPT);
}
