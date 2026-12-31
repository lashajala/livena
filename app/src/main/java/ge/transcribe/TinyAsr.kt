package ge.transcribe

import java.nio.ByteBuffer

/** Native calls, see cpp/jni.c. Returned arrays are UTF-8 JSON. Handles are freed by the caller. */
object TinyAsr {
    init { System.loadLibrary("geotranscribe") }

    /** Both must be direct buffers; they are not needed after the call. */
    external fun load(asr: ByteBuffer, vad: ByteBuffer): Long
    external fun free(models: Long)
    external fun sessionNew(models: Long): Long
    external fun sessionPush(session: Long, pcm: FloatArray, n: Int): ByteArray?
    external fun sessionFree(session: Long)
    external fun fileNew(models: Long): Long
    external fun filePush(file: Long, pcm: FloatArray, n: Int)
    external fun fileFinish(file: Long)
    external fun fileNext(file: Long): ByteArray?
    external fun fileFree(file: Long)
}
