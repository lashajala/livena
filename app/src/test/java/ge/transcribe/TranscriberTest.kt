package ge.transcribe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files

/** Real engine, real speech (English: the Georgian model also writes English words). */
class TranscriberTest {
    private val speech = javaClass.getResource("/jfk.pcm")!!.readBytes().let {
        ShortArray(it.size / 2).also { a -> ByteBuffer.wrap(it).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer().get(a) }
    }

    private fun run(vararg sound: ShortArray, sentences: Boolean = false): List<String> {
        val log = ArrayList<String>()
        val t = Transcriber(::files, sentences,
            object : Transcriber.Listener {
                override fun onReady() { log += "READY" }
                override fun onNoSpeech() { log += "NO SPEECH" }
                override fun onCleared() { log += "CLEARED" }
                override fun onText(text: String, state: Transcriber.State) { log += "$state $text" }
                override fun onClosed() { log += "CLOSED" }
                override fun onError(message: String) { log += "ERROR $message" }
            })
        for (s in sound) if (s === CLEAR) t.clear() else for (i in s.indices step 1600) t.push(s.copyOfRange(i, minOf(i + 1600, s.size)))
        t.close()
        t.join()
        assertEquals("CLOSED", log.removeAt(log.lastIndex))
        return log
    }
    private companion object {
        val CLEAR = ShortArray(0)
        fun files(): ModelFiles {
            val model = File("src/main/assets/ka-hy.tzf")
            return ModelFiles(model.inputStream().use { ModelFiles.map(it, 0, model.length()) }, ModelFiles.unpack(File("src/main/assets/silero_vad.bin").inputStream()))
        }
    }
    private fun silence(seconds: Int) = ShortArray(Transcriber.RATE * seconds)

    @Test fun aDamagedModelIsRefused() {
        val f = files()
        val half = f.speech.duplicate().apply { limit(capacity() / 2) }.slice()
        TinyAsr.free(TinyAsr.load(f.speech, f.detector))   // the whole one is fine
        assertThrows(IllegalStateException::class.java) { TinyAsr.load(half, f.detector) }
    }

    @Test fun theOldDownloadIsRemoved() {
        val folder = Files.createTempDirectory("old").toFile()
        for (n in listOf("ka-hy.tzf", "ka-hy.tzf.tmp", "silero_vad.onnx", "other")) File(folder, n).writeText("x")
        ModelFiles.removeDownloaded(folder)
        assertEquals(listOf("other"), folder.list()!!.toList())
    }

    @Test fun georgianHasNoCapitals() {
        assertEquals("გამარჯობა. ჰო, Livena", plain("\u1C92ამარჯობა. \u1CB0ო, Livena"))
    }

    @Test fun twoMessagesGiveTwoTexts() {
        val log = run(silence(3), speech, silence(4), speech, silence(3))
        println(log.filter { !it.startsWith("LIVE") }.joinToString("\n"))
        assertEquals("READY", log.first())
        assertTrue(log.count { it.startsWith("LIVE") } > 10)
        val final = log.filter { it.startsWith("FINAL") }
        assertEquals(2, final.size)
        final.forEach { assertTrue(it, "ask what you can do for your country" in it) }
    }

    @Test fun clearForgetsWhatWasSaid() {
        val log = run(speech.copyOf(48000), CLEAR, speech.copyOfRange(120000, speech.size), silence(3))
        val after = log.drop(log.indexOf("CLEARED") + 1)
        assertTrue(log.toString(), "CLEARED" in log && after.last().startsWith("FINAL"))
        assertTrue(after.toString(), after.none { "Americans" in it })
    }

    @Test fun inANoisyRoomThePhraseEndsWithTheSentence() {
        val random = java.util.Random(1)
        val room = (speech + silence(4)).map { (it + random.nextGaussian() * 150).toInt().coerceIn(-32768, 32767).toShort() }.toShortArray()
        fun finals(sentences: Boolean) = run(room, room, sentences = sentences).count { it.startsWith("FINAL") }
        assertEquals(1, finals(false))
        assertEquals(2, finals(true))
    }

    @Test fun stoppingInTheMiddleStillGivesText() {
        assertTrue(run(speech.copyOf(48000)).last().startsWith("FINAL And so my fellow"))
    }

    @Test fun silenceAndTonesGiveNoText() {
        val tone = ShortArray(32000) { (8000 * Math.sin(it * 0.17)).toInt().toShort() }
        assertEquals(listOf("READY", "NO SPEECH"), run(silence(2), tone, silence(3)))
    }
}
