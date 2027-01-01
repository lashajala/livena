package ge.transcribe

import android.view.View

/**
 * Keeps the phone from locking by itself while there is dictation and [view] is on screen. After two minutes without
 * new words it may lock again, which also ends a dictation that was forgotten.
 */
class StayAwake(private val view: View) {
    private val rest = Runnable { view.keepScreenOn = false }

    /** Call when dictation starts, at new words, and with false at the end. */
    fun show(on: Boolean) {
        view.removeCallbacks(rest)
        view.keepScreenOn = on
        if (on) view.postDelayed(rest, QUIET)
    }

    companion object { const val QUIET = 2 * 60_000L }
}
