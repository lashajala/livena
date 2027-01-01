package ge.transcribe

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import kotlin.concurrent.thread
import kotlin.math.abs

/** Captures the sound other apps play, and shows its text in the card on top of the screen. */
class CaptureService : Service(), Transcriber.Listener {
    private val main = Handler(Looper.getMainLooper())
    private val words by lazy { Lang.wrap(this) }
    private var projection: MediaProjection? = null
    private val onProjectionStop = object : MediaProjection.Callback() {
        override fun onStop() = stopSelf()   // the user, a locked screen or another recorder ended it
    }
    private var transcriber: Transcriber? = null
    private var overlay: Overlay? = null
    @Volatile private var capturing = false
    private var clearing = false   // text recognized before Clear took effect is still arriving: ignore it
    private var failed = false     // the card keeps the error, also if last words still arrive

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) { stopSelf(); return START_NOT_STICKY }
        val data = intent?.let {
            if (Build.VERSION.SDK_INT >= 33) it.getParcelableExtra(EXTRA_DATA, Intent::class.java)
            else @Suppress("DEPRECATION") it.getParcelableExtra(EXTRA_DATA)
        }
        if (data == null || capturing) { if (!capturing) stopSelf(); return START_NOT_STICKY }

        // Android wants the foreground service running before the projection is taken.
        startForeground(1, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        overlay?.remove()   // one that still shows an error
        failed = false
        clearing = false
        overlay = Overlay(this, onClear = ::clear, onStop = ::stopSelf).apply {
            status(words.getString(R.string.card_loading), Overlay.Mood.WAITING)
            show()
        }
        setRunning(true)
        try {
            val p = getSystemService(MediaProjectionManager::class.java).getMediaProjection(Activity.RESULT_OK, data)!!
            projection = p
            p.registerCallback(onProjectionStop, main)
            transcriber = Transcriber({ ModelFiles.open(this) }, false, this)
            startCapture(p)
        } catch (e: Exception) {
            Log.e(TAG, "start", e)
            onError(e.message ?: e.toString())
        }
        return START_NOT_STICKY
    }

    @SuppressLint("MissingPermission")   // MainActivity asks for it before it starts this service
    private fun startCapture(p: MediaProjection) {
        val config = AudioPlaybackCaptureConfiguration.Builder(p)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .excludeUid(applicationInfo.uid)
            .build()
        val format = AudioFormat.Builder()
            .setSampleRate(Transcriber.RATE)
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
            .build()
        val record = AudioRecord.Builder()
            .setAudioFormat(format)
            .setBufferSizeInBytes(Transcriber.RATE * 2 * 2)   // 2 s
            .setAudioPlaybackCaptureConfig(config)
            .build()
        record.startRecording()
        capturing = true
        val to = transcriber!!
        thread(name = "capture") {
            val audio = getSystemService(AudioManager::class.java)
            var blockedFor = 0
            var heard = false
            try {
                while (capturing) {
                    val pcm = ShortArray(BLOCK)
                    val n = record.read(pcm, 0, BLOCK)
                    if (n < 0) { onError(words.getString(R.string.card_capture_stopped, n)); break }
                    if (n == 0) continue
                    to.push(if (n == BLOCK) pcm else pcm.copyOf(n))
                    val silent = pcm.all { abs(it.toInt()) <= 1 }
                    if (!silent) heard = true
                    // Something plays but we have only ever got silence: say so instead of showing nothing.
                    blockedFor = if (!heard && audio.activePlaybackConfigurations.isNotEmpty()) blockedFor + 1 else 0
                    if (blockedFor == BLOCKED_BLOCKS) {
                        val usages = audio.activePlaybackConfigurations.map { it.audioAttributes.usage }.distinct()
                        main.post { status(words.getString(R.string.card_silence, usages.joinToString()), Overlay.Mood.WAITING) }
                    }
                }
            } finally {
                record.stop()
                record.release()
                to.close()
            }
        }
    }

    override fun onReady() { main.post { ready() } }

    private fun status(message: String, mood: Overlay.Mood) { if (!failed) overlay?.status(message, mood) }

    private fun ready() { status(words.getString(R.string.card_ready), Overlay.Mood.READY) }

    private fun clear() { clearing = transcriber != null; ready(); transcriber?.clear() }

    override fun onCleared() { main.post { clearing = false } }

    override fun onNoSpeech() { main.post { if (!clearing) status(words.getString(R.string.card_no_speech), Overlay.Mood.READY) } }

    override fun onText(text: String, state: Transcriber.State) {
        main.post {
            if (clearing) return@post
            overlay?.text(text)
            when (state) {
                Transcriber.State.LIVE -> status(words.getString(R.string.listening), Overlay.Mood.LIVE)
                Transcriber.State.IMPROVING -> status(words.getString(R.string.card_improving), Overlay.Mood.LIVE)
                Transcriber.State.FINAL -> status(words.getString(R.string.card_done), Overlay.Mood.READY)
            }
        }
    }

    override fun onClosed() {}

    /** Nothing is recorded after an error. Only the card stays, to tell what happened. */
    override fun onError(message: String) {
        main.post {
            if (overlay == null) return@post   // stopped already
            status(words.getString(R.string.card_error, message), Overlay.Mood.WAITING)
            failed = true
            endCapture()
            stopForeground(STOP_FOREGROUND_REMOVE)
            setRunning(false)
        }
    }

    private fun endCapture() {
        if (capturing) capturing = false else transcriber?.close()
        transcriber = null
        projection?.unregisterCallback(onProjectionStop)
        projection?.stop()
        projection = null
    }

    override fun onDestroy() {
        endCapture()
        overlay?.remove()
        overlay = null
        setRunning(false)
        super.onDestroy()
    }

    private fun notification(): Notification {
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, words.getString(R.string.notification_channel), NotificationManager.IMPORTANCE_LOW))
        val stop = PendingIntent.getService(this, 0, Intent(this, CaptureService::class.java).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_wave)
            .setContentTitle(words.getString(R.string.notification))
            .addAction(Notification.Action.Builder(null, words.getString(R.string.stop), stop).build())
            .setOngoing(true)
            .build()
    }

    private fun setRunning(on: Boolean) { running = on; onRunningChanged?.invoke() }

    companion object {
        /** For the main screen. Both are used on the main thread only. */
        var running = false; private set
        var onRunningChanged: (() -> Unit)? = null

        const val EXTRA_DATA = "data"
        const val ACTION_STOP = "stop"
        private const val CHANNEL = "capture"
        private const val TAG = "Livena"
        private const val BLOCK = 1600             // 0.1 s
        private const val BLOCKED_BLOCKS = 30      // 3 s
    }
}
