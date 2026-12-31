package ge.transcribe

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import kotlin.concurrent.thread

/**
 * Text from the microphone, from creation until [stop]. The caller must have the record audio permission.
 * All calls and callbacks are on the main thread.
 */
class Dictation(context: Context, private val listener: Listener) {
    interface Listener {
        /** The microphone is on, or recognition is ready: speak. */
        fun onListening()
        /** The words since the last [onPhrase]; they may still change. */
        fun onLive(text: String)
        /** The final text of what was said since the last one (after a pause, or at the end). */
        fun onPhrase(text: String)
        /** It ended with a problem; nothing follows. */
        fun onError(message: String)
        /** Everything that was said has been delivered. */
        fun onEnd()
    }

    private val main = Handler(Looper.getMainLooper())
    private var muted = false
    private val words = Lang.wrap(context)
    private fun post(what: () -> Unit) { main.post { if (!muted) what() } }

    private fun fail(message: String) = post { muted = true; listener.onError(message) }

    /** The microphone is on. */
    @Volatile var recording = true; private set

    private val transcriber = Transcriber({ ModelFiles.open(context) }, true,
        object : Transcriber.Listener {
            override fun onReady() = post { listener.onListening() }
            override fun onNoSpeech() {}
            override fun onCleared() {}
            override fun onText(text: String, state: Transcriber.State) =
                post { if (state == Transcriber.State.FINAL) listener.onPhrase(text) else listener.onLive(text) }
            override fun onError(message: String) { recording = false; fail(message) }
            override fun onClosed() = post { listener.onEnd() }
        })

    init { thread(name = "microphone") { record() } }

    /** Stops the microphone. The last phrase still arrives, then [Listener.onEnd]. */
    fun stop() { recording = false }

    /** Stops, and calls back no more. */
    fun cancel() { muted = true; recording = false }

    @SuppressLint("MissingPermission")
    private fun record() {
        var mic: AudioRecord? = null
        try {
            mic = AudioRecord.Builder()
                .setAudioSource(MediaRecorder.AudioSource.VOICE_RECOGNITION)
                .setAudioFormat(AudioFormat.Builder().setSampleRate(Transcriber.RATE)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build())
                .setBufferSizeInBytes(Transcriber.RATE * 2)   // 1 s
                .build()
            mic.startRecording()
            check(mic.recordingState == AudioRecord.RECORDSTATE_RECORDING) { words.getString(R.string.mic_in_use) }
            while (recording) {
                val pcm = ShortArray(1600)
                val n = mic.read(pcm, 0, pcm.size)
                check(n >= 0) { words.getString(R.string.mic_stopped, n) }
                if (n > 0) transcriber.push(pcm.copyOf(n))
            }
        } catch (e: Exception) {
            fail(e.message ?: e.toString())
        } finally {
            mic?.release()
            transcriber.close()
        }
    }
}
