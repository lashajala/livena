package ge.transcribe

import android.content.Context
import java.io.File
import java.io.FileInputStream
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.util.zip.GZIPInputStream

/** The Georgian model and the small speech detector. Both ship inside the app; the engine reads them from memory. */
class ModelFiles(val speech: ByteBuffer, val detector: ByteBuffer) {
    companion object {
        /** The model lies uncompressed in the installed app (see build.gradle.kts), so it is mapped, not copied. */
        fun open(context: Context): ModelFiles {
            removeDownloaded(context.noBackupFilesDir)
            val speech = context.assets.openFd("ka-hy.tzf").use { map(it.fileDescriptor.let(::FileInputStream), it.startOffset, it.length) }
            return ModelFiles(speech, unpack(context.assets.open("silero_vad.bin")))
        }

        fun map(file: FileInputStream, start: Long, length: Long): ByteBuffer = file.channel.map(FileChannel.MapMode.READ_ONLY, start, length)

        fun unpack(gz: InputStream): ByteBuffer {
            val bytes = GZIPInputStream(gz, 1 shl 16).use { it.readBytes() }
            return ByteBuffer.allocateDirect(bytes.size).put(bytes)
        }

        /** Versions up to 0.5 downloaded the model to [folder]: 43 MB that nothing uses any more. */
        fun removeDownloaded(folder: File) {
            for (name in listOf("ka-hy.tzf", "silero_vad.onnx")) { File(folder, name).delete(); File(folder, "$name.tmp").delete() }
        }
    }
}
