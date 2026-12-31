package ge.transcribe

import org.json.JSONArray
import java.util.concurrent.LinkedBlockingQueue
import kotlin.concurrent.thread
import kotlin.math.abs

/**
 * Turns the captured sound into text on its own thread. A voice message starts at the first sound and ends after
 * [END_SILENCE] of silence. Text is shown live while it plays; when it ends, the whole message is recognized again
 * with the more accurate full pass, which replaces the live text.
 */
class Transcriber(
    private val files: () -> ModelFiles,
    private val endAtSentence: Boolean,                // for the microphone: a room is never silent, so also end where the
                                                       // engine hears that a sentence is over
    private val listener: Listener,
) {
    interface Listener {
        fun onReady()
        fun onNoSpeech()
        fun onCleared()
        fun onText(text: String, state: State)
        fun onError(message: String)
        /** The last call, after [close] or an error. */
        fun onClosed()
    }
    enum class State { LIVE, IMPROVING, FINAL }

    private val queue = LinkedBlockingQueue<ShortArray>()
    private val worker = thread(name = "transcriber") { run() }

    /** 16 kHz mono samples. Never blocks. */
    fun push(pcm: ShortArray) { queue.put(pcm) }

    /** Forgets the current message; sound after this starts a new one. [Listener.onCleared] tells when it took effect. */
    fun clear() { queue.put(CLEAR) }

    /** Finishes the current message, then frees everything. */
    fun close() { queue.put(STOP) }

    /** Waits until [close] has taken effect. */
    fun join() = worker.join()

    private var models = 0L
    private var session = 0L
    private val message = ArrayList<ShortArray>()
    private var samples = 0
    private var silence = 0
    private var before: ShortArray? = null
    private val committed = StringBuilder()

    private fun run() {
        try {
            models = files().let { TinyAsr.load(it.speech, it.detector) }
            // Sound that arrived while loading is still in the queue, so nothing is lost.
            listener.onReady()
            while (true) {
                val pcm = queue.take()
                if (pcm === STOP) break
                if (pcm === CLEAR) forget() else accept(pcm)
            }
            if (session != 0L) endMessage()
        } catch (e: Exception) {
            listener.onError(e.message ?: e.toString())
        } finally {
            if (session != 0L) TinyAsr.sessionFree(session)
            if (models != 0L) TinyAsr.free(models)
            listener.onClosed()
        }
    }

    private fun forget() {
        if (session != 0L) TinyAsr.sessionFree(session)
        session = 0L
        message.clear()
        before = null
        listener.onCleared()
    }

    private fun accept(pcm: ShortArray) {
        val loud = pcm.any { abs(it.toInt()) > SILENCE_LEVEL }
        if (session == 0L) {
            if (!loud) { before = pcm; return }
            session = TinyAsr.sessionNew(models)
            message.clear(); committed.clear(); samples = 0; silence = 0
            before?.let { feed(it) }   // the block just before, so the first sound is not clipped
            before = null
        }
        silence = if (loud) 0 else silence + pcm.size
        feed(pcm)
        if (sentenceOver || silence >= END_SILENCE || samples >= MAX_MESSAGE) endMessage()
    }

    private var sentenceOver = false

    private fun feed(pcm: ShortArray) {
        message.add(pcm)
        samples += pcm.size
        val events = TinyAsr.sessionPush(session, floats(pcm), pcm.size) ?: return
        val list = JSONArray(String(events, Charsets.UTF_8))
        for (i in 0 until list.length()) {
            val e = list.getJSONObject(i)
            when (e.getString("type")) {
                "commit" -> {
                    val words = e.getJSONArray("words")
                    append(committed, words)
                    listener.onText(committed.toString(), State.LIVE)
                    // Committed in a pause, not in the middle of long speech where a new start could cut a word.
                    if (endAtSentence && words.length() > 0)
                        sentenceOver = samples.toDouble() / RATE - words.getJSONObject(words.length() - 1).getDouble("end") > 0.5
                }
                "partial" -> {
                    val text = StringBuilder(committed)
                    append(text, e.getJSONArray("open"))
                    append(text, e.getJSONArray("tail"))
                    if (text.isNotEmpty()) listener.onText(text.toString(), State.LIVE)
                }
            }
        }
    }

    private fun endMessage() {
        TinyAsr.sessionFree(session)
        session = 0L
        sentenceOver = false
        val live = committed.toString()
        if (live.isNotEmpty()) listener.onText(live, State.IMPROVING)

        val file = TinyAsr.fileNew(models)
        val text = StringBuilder()
        try {
            fun drain() {
                while (true) append(text, JSONArray(String(TinyAsr.fileNext(file) ?: return, Charsets.UTF_8)))
            }
            for (pcm in message) { TinyAsr.filePush(file, floats(pcm), pcm.size); drain() }
            TinyAsr.fileFinish(file)
            drain()
        } finally {
            TinyAsr.fileFree(file)
            message.clear()
        }
        val result = text.toString().ifEmpty { live }
        // Music and noises give no words: the last text stays on screen.
        if (result.isNotEmpty()) listener.onText(result, State.FINAL) else listener.onNoSpeech()
    }

    private fun append(to: StringBuilder, words: JSONArray) {
        for (i in 0 until words.length()) {
            val w = words.getJSONObject(i)
            if (to.isNotEmpty() && !w.optBoolean("join")) to.append(' ')
            to.append(plain(w.getString("text")))
        }
    }

    private fun floats(pcm: ShortArray) = FloatArray(pcm.size) { pcm[it] / 32768f }

    companion object {
        const val RATE = 16000
        private const val SILENCE_LEVEL = 40            // of 32768, about -58 dB
        private const val END_SILENCE = RATE * 2
        private const val MAX_MESSAGE = RATE * 60 * 10  // longer sound continues as a new message
        private val STOP = ShortArray(0)
        private val CLEAR = ShortArray(0)
    }
}

/** The engine starts sentences with a Georgian capital letter (Mtavruli), which normal Georgian text does not use. */
internal fun plain(text: String) = String(CharArray(text.length) { if (text[it] in '\u1C90'..'\u1CBF') text[it] - 0xBC0 else text[it] })
