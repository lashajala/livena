package ge.transcribe

import android.view.inputmethod.InputConnection

/** What the keyboard typed, phrase by phrase, so that the last one can be taken back. */
class Typed {
    private val phrases = ArrayDeque<String>()
    val any get() = phrases.isNotEmpty()

    fun type(text: String, to: InputConnection) {
        // A space first if the cursor stands right after a word.
        val before = to.getTextBeforeCursor(1, 0)
        val phrase = (if (before.isNullOrEmpty() || before[0].isWhitespace()) "" else " ") + text
        if (to.commitText(phrase, 1)) phrases.addLast(phrase)
    }

    /** Removes the last phrase if it still stands right before the cursor. If not, the text was changed by hand: leave it. */
    fun undo(from: InputConnection) {
        val phrase = phrases.removeLastOrNull() ?: return
        if (from.getTextBeforeCursor(phrase.length, 0)?.toString() == phrase) from.deleteSurroundingText(phrase.length, 0)
        else forget()
    }

    fun forget() = phrases.clear()
}
