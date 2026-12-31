// JNI over tinyasr's C API. All calls on one session or file come from the same (engine) thread.
#define _GNU_SOURCE
#include <jni.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>
#include "tinyasr.h"

// Pins the calling thread to the phone's fast cores (as tinyasr.h advises). Returns how many, or 0.
static int pin_to_big_cores(void) {
    int cap[CPU_SETSIZE], n = 0, max = 0, big = 0;
    for (; n < CPU_SETSIZE; n++) {
        char path[64];
        snprintf(path, sizeof path, "/sys/devices/system/cpu/cpu%d/cpu_capacity", n);
        FILE *f = fopen(path, "r");
        if (!f) break;
        if (fscanf(f, "%d", &cap[n]) != 1) cap[n] = 0;
        fclose(f);
        if (cap[n] > max) max = cap[n];
    }
    cpu_set_t set;
    CPU_ZERO(&set);
    for (int i = 0; i < n; i++)
        if (max > 0 && cap[i] * 10 >= max * 9) { CPU_SET(i, &set); big++; }
    if (big > 0 && sched_setaffinity(0, sizeof set, &set) != 0) return 0;
    return big;
}

static void fail(JNIEnv *e, const char *msg) {
    (*e)->ThrowNew(e, (*e)->FindClass(e, "java/lang/IllegalStateException"), msg);
}

// JSON goes over as raw UTF-8 bytes: NewStringUTF expects Java's modified UTF-8.
static jbyteArray json(JNIEnv *e, const char *s) {
    if (!s) return NULL;
    jsize n = (jsize)strlen(s);
    jbyteArray a = (*e)->NewByteArray(e, n);
    if (a) (*e)->SetByteArrayRegion(e, a, 0, n, (const jbyte *)s);
    return a;
}

#define FN(ret, name) JNIEXPORT ret JNICALL Java_ge_transcribe_TinyAsr_##name

FN(jlong, load)(JNIEnv *e, jobject o, jobject asr, jobject vad) {
    char err[512] = "could not load the model";
    const uint8_t *a = (*e)->GetDirectBufferAddress(e, asr), *v = (*e)->GetDirectBufferAddress(e, vad);
    if (!a || !v) { fail(e, err); return 0; }
    tinyasr_models *m = tinyasr_load(a, (size_t)(*e)->GetDirectBufferCapacity(e, asr),
                                     v, (size_t)(*e)->GetDirectBufferCapacity(e, vad), err, sizeof err);
    if (!m) { fail(e, err); return 0; }
    int big = pin_to_big_cores();
    tinyasr_set_threads(m, big > 4 ? 4 : big > 0 ? big : 1);
    return (jlong)m;
}
FN(void, free)(JNIEnv *e, jobject o, jlong m) { tinyasr_free((tinyasr_models *)m); }

FN(jlong, sessionNew)(JNIEnv *e, jobject o, jlong m) {
    char err[512] = "could not start recognition";
    tinyasr_session *s = tinyasr_session_new((tinyasr_models *)m, "ka", NULL, 0, 0, err, sizeof err);
    if (!s) fail(e, err);
    return (jlong)s;
}
FN(jbyteArray, sessionPush)(JNIEnv *e, jobject o, jlong s, jfloatArray pcm, jint n) {
    jfloat *p = (*e)->GetFloatArrayElements(e, pcm, NULL);
    const char *r = tinyasr_session_push((tinyasr_session *)s, p, (size_t)n);
    (*e)->ReleaseFloatArrayElements(e, pcm, p, JNI_ABORT);
    return json(e, r);
}
FN(void, sessionFree)(JNIEnv *e, jobject o, jlong s) { tinyasr_session_free((tinyasr_session *)s); }

FN(jlong, fileNew)(JNIEnv *e, jobject o, jlong m) {
    char err[512] = "could not start recognition";
    tinyasr_file *f = tinyasr_file_new((tinyasr_models *)m, "ka", 0, err, sizeof err);
    if (!f) fail(e, err);
    return (jlong)f;
}
FN(void, filePush)(JNIEnv *e, jobject o, jlong f, jfloatArray pcm, jint n) {
    jfloat *p = (*e)->GetFloatArrayElements(e, pcm, NULL);
    tinyasr_file_push((tinyasr_file *)f, p, (size_t)n);
    (*e)->ReleaseFloatArrayElements(e, pcm, p, JNI_ABORT);
}
FN(void, fileFinish)(JNIEnv *e, jobject o, jlong f) { tinyasr_file_finish((tinyasr_file *)f); }
FN(jbyteArray, fileNext)(JNIEnv *e, jobject o, jlong f) { return json(e, tinyasr_file_next((tinyasr_file *)f)); }
FN(void, fileFree)(JNIEnv *e, jobject o, jlong f) { tinyasr_file_free((tinyasr_file *)f); }
