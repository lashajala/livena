package ge.transcribe

import android.animation.ObjectAnimator
import android.animation.PropertyValuesHolder
import android.animation.ValueAnimator
import android.view.View

/** Turns a round button red, with a gently pulsing halo behind it, while there is recording. */
class RecordLight(private val button: View, private val halo: View) {
    private val atRest = halo.visibility
    private val pulse = ObjectAnimator.ofPropertyValuesHolder(halo,
        PropertyValuesHolder.ofFloat(View.SCALE_X, 0.8f, 1f), PropertyValuesHolder.ofFloat(View.SCALE_Y, 0.8f, 1f)).apply {
        duration = 1100
        repeatMode = ValueAnimator.REVERSE
        repeatCount = ValueAnimator.INFINITE
    }

    fun show(on: Boolean) {
        button.isActivated = on
        halo.isActivated = on
        halo.visibility = if (on) View.VISIBLE else atRest
        if (on) { if (!pulse.isStarted) pulse.start() } else still()
    }

    /** Stops only the movement, for a screen that is not seen. */
    fun still() {
        pulse.cancel()
        halo.scaleX = 1f
        halo.scaleY = 1f
    }
}
